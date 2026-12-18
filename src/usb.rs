//! Windows USB MIDI 1.0 transport. No ADB server, network or custom device driver.
//! All WinMM input and buffer ownership changes happen on the connection thread.
use crate::framing::{encode, Channel, Decoder, Message, Result};
use std::{
    collections::VecDeque,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::{
            CM_Get_Device_IDW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_Locate_DevNodeW,
        },
        Properties::{DEVPKEY_Device_InstanceId, DEVPROP_TYPE_STRING},
    },
    Media::{
        Audio::*,
        Multimedia::{DRV_QUERYDEVICEINTERFACE, DRV_QUERYDEVICEINTERFACESIZE},
        MM_MIM_CLOSE, MM_MIM_LONGDATA, MM_MIM_LONGERROR,
    },
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::*,
};

pub const MISSING: &str = "On Android, open USB preferences and select MIDI.";
const OCCUPIED: &str = "USB MIDI is busy. Close other MIDI apps and retry.";
pub const LOST: &str = "USB MIDI disconnected. Check the cable and try again.";
const HS: u32 = size_of::<MIDIHDR>() as u32;

fn interface(id: u32, input: bool) -> Option<String> {
    // WinMM query messages take a port *index* cast to a handle, not an open handle.
    let query = |msg, buf, size| unsafe {
        if input {
            midiInMessage(id as _, msg, buf, size)
        } else {
            midiOutMessage(id as _, msg, buf, size)
        }
    };
    let mut bytes = 0u32;
    if query(DRV_QUERYDEVICEINTERFACESIZE, (&raw mut bytes) as usize, 0) != 0
        || !(4..=8192).contains(&bytes)
        || !bytes.is_multiple_of(2)
    {
        return None;
    }
    let mut path = vec![0u16; bytes as usize / 2 + 1];
    if query(
        DRV_QUERYDEVICEINTERFACE,
        path.as_mut_ptr() as usize,
        bytes as usize,
    ) != 0
    {
        return None;
    }
    let mut instance = [0u16; 512];
    let mut size = size_of_val(&instance) as u32;
    let mut kind = 0;
    let r = unsafe {
        CM_Get_Device_Interface_PropertyW(
            path.as_ptr(),
            &DEVPKEY_Device_InstanceId,
            &mut kind,
            instance.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    if r != 0 || kind != DEVPROP_TYPE_STRING {
        // Some WinMM drivers return a legacy interface path without properties.
        // Resolve its full instance against present PnP devices before trusting it.
        let value = String::from_utf16(&path[..path.iter().position(|v| *v == 0)?]).ok()?;
        let value = legacy_usb_id(&value)?;
        let wide: Vec<_> = value.encode_utf16().chain([0]).collect();
        let mut node = 0;
        return (unsafe { CM_Locate_DevNodeW(&mut node, wide.as_ptr(), 0) } == 0).then_some(value);
    }
    for _ in 0..4 {
        let name = String::from_utf16(&instance[..instance.iter().position(|v| *v == 0)?])
            .ok()?
            .to_ascii_uppercase();
        if name.starts_with("USB\\VID_") {
            return Some(name);
        }
        // Windows MIDI Services may expose a software endpoint below the USB device.
        if !name.starts_with("SWD\\") {
            return None;
        }
        let (mut node, mut parent) = (0, 0);
        unsafe {
            if CM_Locate_DevNodeW(&mut node, instance.as_ptr(), 0) != 0
                || CM_Get_Parent(&mut parent, node, 0) != 0
                || CM_Get_Device_IDW(parent, instance.as_mut_ptr(), instance.len() as u32, 0) != 0
            {
                return None;
            }
        }
    }
    None
}

fn legacy_usb_id(path: &str) -> Option<String> {
    let path = path.to_ascii_uppercase();
    let (id, _) = path.strip_prefix(r"\\?\")?.split_once("#{")?;
    let name = id.replace('#', "\\");
    (name.starts_with("USB\\VID_") && name.split('\\').count() == 3).then_some(name)
}

#[test]
fn legacy_interfaces_require_a_usb_instance() {
    assert_eq!(
        legacy_usb_id(r"\\?\usb#vid_1234&pid_5678#device#{guid}\midi").as_deref(),
        Some(r"USB\VID_1234&PID_5678\DEVICE")
    );
    assert_eq!(
        legacy_usb_id(r"\\?\bth#vid_1234&pid_5678#device#{guid}"),
        None
    );
    assert_eq!(legacy_usb_id(r"\\?\usb#vid_1234&pid_5678#{guid}"), None);
}

fn ports() -> Result<(u32, u32, String)> {
    let mut found = None;
    let count_in = unsafe { midiInGetNumDevs() };
    let count_out = unsafe { midiOutGetNumDevs() };
    for input in 0..count_in {
        let Some(id) = interface(input, true) else {
            continue;
        };
        for output in 0..count_out {
            if interface(output, false).as_ref() != Some(&id) {
                continue;
            }
            if found.is_some() {
                return Err("Use one USB MIDI device. Disconnect other MIDI gear.");
            }
            found = Some((input, output, id.clone()));
        }
    }
    found.ok_or(MISSING)
}

// MIDIHDR and its data must not move or be freed while the driver owns them.
// Raw allocations stay pinned until unprepare succeeds, including error paths.
#[repr(C, align(8))]
struct Buffer {
    header: MIDIHDR,
    data: [u8; 1536],
}
impl Buffer {
    fn allocate() -> *mut Buffer {
        let p = Box::into_raw(Box::new(Self {
            header: MIDIHDR::default(),
            data: [0; 1536],
        }));
        unsafe {
            (*p).header.lpData = (&raw mut (*p).data).cast();
            (*p).header.dwBufferLength = 1536;
        }
        p
    }
}

pub struct Bridge {
    input: HMIDIIN,
    output: HMIDIOUT,
    buffers: Vec<*mut Buffer>,
    decoder: Decoder,
    messages: VecDeque<Message>,
    pub id: String,
}
impl Bridge {
    pub fn open() -> Result<Self> {
        let (input, output, id) = ports()?;
        let mut dev = Self {
            input: null_mut(),
            output: null_mut(),
            buffers: Vec::new(),
            decoder: Decoder::default(),
            messages: VecDeque::new(),
            id,
        };
        unsafe {
            // Make the thread queue before giving its ID to WinMM.
            let mut msg = MSG::default();
            PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
            if midiInOpen(
                &mut dev.input,
                input,
                GetCurrentThreadId() as usize,
                0,
                CALLBACK_THREAD,
            ) != 0
            {
                return Err(OCCUPIED);
            }
            if midiOutOpen(&mut dev.output, output, 0, 0, CALLBACK_NULL) != 0 {
                return Err(OCCUPIED);
            }
            if interface(input, true).as_ref() != Some(&dev.id)
                || interface(output, false).as_ref() != Some(&dev.id)
            {
                return Err(LOST);
            }
            for _ in 0..32 {
                let b = Buffer::allocate();
                if midiInPrepareHeader(dev.input, b.cast(), HS) != 0 {
                    drop(Box::from_raw(b));
                    return Err(LOST);
                }
                dev.buffers.push(b);
                if midiInAddBuffer(dev.input, b.cast(), HS) != 0 {
                    return Err(LOST);
                }
            }
            if midiInStart(dev.input) != 0 {
                return Err(OCCUPIED);
            }
        }
        Ok(dev)
    }
    pub fn present(&self) -> bool {
        ports().is_ok_and(|(_, _, id)| id == self.id)
    }
    unsafe fn deliver(&mut self, msg: &MSG) -> Result<()> {
        if msg.wParam != self.input as usize {
            return Ok(());
        }
        if msg.message == MM_MIM_CLOSE {
            return Err(LOST);
        }
        if !matches!(msg.message, MM_MIM_LONGDATA | MM_MIM_LONGERROR) {
            return Ok(());
        }
        let Some(&b) = self.buffers.iter().find(|p| **p as isize == msg.lParam) else {
            return Ok(());
        };
        if (*b).header.dwFlags & MHDR_DONE == 0 {
            return Ok(());
        }
        let count = (*b).header.dwBytesRecorded as usize;
        if count > 1536 {
            return Err(LOST);
        }
        if msg.message == MM_MIM_LONGDATA {
            for &byte in &(&(*b).data)[..count] {
                if let Some(packet) = self.decoder.push(byte) {
                    if self.messages.len() >= 64 {
                        return Err("USB message queue full. Reconnect in Voice mode.");
                    }
                    self.messages.push_back(packet);
                }
            }
        } else {
            self.decoder = Decoder::default();
        }
        (*b).header.dwBytesRecorded = 0;
        if midiInAddBuffer(self.input, b.cast(), HS) != 0 {
            return Err(LOST);
        }
        Ok(())
    }
}
impl Channel for Bridge {
    fn send(&mut self, kind: u8, payload: &[u8]) -> Result<()> {
        let wire = encode(kind, payload);
        unsafe {
            let b = Buffer::allocate();
            (&mut (*b).data)[..wire.len()].copy_from_slice(&wire);
            (*b).header.dwBufferLength = wire.len() as u32;
            if midiOutPrepareHeader(self.output, b.cast(), HS) != 0 {
                drop(Box::from_raw(b));
                return Err(LOST);
            }
            let result = midiOutLongMsg(self.output, b.cast(), HS);
            let start = Instant::now();
            // The output may be asynchronous. Keep ownership with the driver until returned.
            while midiOutUnprepareHeader(self.output, b.cast(), HS) != 0 {
                if start.elapsed() > Duration::from_millis(300) {
                    midiOutReset(self.output);
                    if midiOutUnprepareHeader(self.output, b.cast(), HS) == 0 {
                        drop(Box::from_raw(b));
                    }
                    return Err(LOST);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            drop(Box::from_raw(b));
            if result != 0 {
                return Err(LOST);
            }
        }
        Ok(())
    }
    fn next(&mut self, wait: Duration) -> Result<Option<Message>> {
        let end = Instant::now() + wait;
        loop {
            if let Some(m) = self.messages.pop_front() {
                return Ok(Some(m));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            unsafe {
                let mut msg = MSG::default();
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    self.deliver(&msg)?;
                } else {
                    MsgWaitForMultipleObjectsEx(
                        0,
                        null(),
                        left.as_millis().max(1) as u32,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
            }
        }
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        unsafe {
            if !self.input.is_null() {
                midiInStop(self.input);
                midiInReset(self.input);
                for b in self.buffers.drain(..) {
                    if midiInUnprepareHeader(self.input, b.cast(), HS) == 0 {
                        drop(Box::from_raw(b));
                    }
                }
                midiInClose(self.input);
            }
            if !self.output.is_null() {
                midiOutClose(self.output);
            }
        }
    }
}

#[test]
#[ignore = "reads the active USB MIDI devices without sending any messages"]
fn probe() {
    match Bridge::open() {
        Ok(mut d) => {
            println!("USB MIDI ports opened");
            let _ = d.next(Duration::from_millis(150)).unwrap();
        }
        Err(e) => println!("{e}"),
    }
}
