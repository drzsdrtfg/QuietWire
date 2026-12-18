//! Isolated worker client for DeepFilterNet3 and DPDFNet2 HR.
//! The optional DeepFilterNet3 LADSPA host follows the common client.
//! The child receives one 10 ms block at a time over anonymous pipes.
//! Give each stream a fresh process because the plugin owns a permanent worker thread.
use ring::digest::{Context, SHA256};
use std::{
    ffi::c_void,
    fs::OpenOptions,
    io::{self, Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, process::CommandExt},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{sync_channel, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::LibraryLoader::*;

const HASH: &str = "F97E34275EB884B6076A96D261683D2A43C6B2D97DDF9E346BC06F7C8057EB04";
const FAIL: &str = "Voice model failed. Choose Light or Off and reconnect.";
fn path() -> io::Result<std::path::PathBuf> {
    let beside = std::env::current_exe()?.with_file_name("DeepFilter.dll");
    if !beside.exists() {
        if let Some(base) = std::env::var_os("LOCALAPPDATA") {
            let local = std::path::PathBuf::from(base)
                .join("Programs")
                .join("QuietWire")
                .join("DeepFilter.dll");
            if local.is_absolute() && local.is_file() {
                return Ok(local);
            }
        }
    }
    Ok(beside)
}
pub fn installed() -> bool {
    path().is_ok_and(|p| p.is_file())
}
pub struct Worker {
    pub studio: bool,
    child: Child,
    tx: ChildStdin,
    rx: Receiver<[u8; 960]>,
    ready: bool,
    started: Instant,
}
impl Worker {
    pub fn spawn(studio: bool) -> Result<Self, &'static str> {
        let exe = std::env::current_exe().map_err(|_| FAIL)?;
        let mut child = Command::new(&exe)
            .arg(if studio {
                "--studio-worker"
            } else {
                "--strong-worker"
            })
            .env("ORT_DISABLE_TELEMETRY", "1")
            .current_dir(exe.parent().ok_or(FAIL)?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("RUST_LOG", "off")
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|_| FAIL)?;
        let tx = child.stdin.take().ok_or(FAIL)?;
        let mut reader = child.stdout.take().ok_or(FAIL)?;
        let (send, rx) = sync_channel(1);
        thread::spawn(move || {
            let mut hello = [0; 4];
            if reader.read_exact(&mut hello).is_err() || &hello != b"DFOK" {
                return;
            }
            if send.send([0; 960]).is_err() {
                return;
            }
            let mut pcm = [0; 960];
            while reader.read_exact(&mut pcm).is_ok() {
                if send.send(pcm).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            child,
            studio,
            tx,
            rx,
            ready: false,
            started: Instant::now(),
        })
    }
    pub fn process(&mut self, pcm: &[u8]) -> Result<Option<[u8; 960]>, &'static str> {
        if !self.ready {
            match self.rx.try_recv() {
                Ok(_) => self.ready = true,
                Err(TryRecvError::Empty) if self.started.elapsed() < Duration::from_secs(8) => {
                    return Ok(None)
                }
                _ => return Err(FAIL),
            }
        }
        if pcm.len() != 960 {
            return Err(FAIL);
        }
        self.tx.write_all(pcm).map_err(|_| FAIL)?;
        self.rx
            .recv_timeout(Duration::from_millis(180))
            .map(Some)
            .map_err(|_| FAIL)
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Win64 LADSPA ABI. Windows C unsigned long is 32 bits.
type Handle = *mut c_void;
#[repr(C)]
struct Descriptor {
    id: u32,
    label: Handle,
    properties: i32,
    name: Handle,
    maker: Handle,
    copyright: Handle,
    count: u32,
    kinds: *const i32,
    names: Handle,
    hints: Handle,
    implementation: Handle,
    instantiate: unsafe extern "C" fn(*const Descriptor, u32) -> Handle,
    connect: unsafe extern "C" fn(Handle, u32, *mut f32),
    activate: Option<unsafe extern "C" fn(Handle)>,
    run: unsafe extern "C" fn(Handle, u32),
    run_adding: Handle,
    adding_gain: Handle,
    deactivate: Handle,
    cleanup: Handle,
}

pub fn worker() -> io::Result<()> {
    let path = path()?;
    // Disallow write/delete sharing while checking the pinned file and loading.
    let mut file = OpenOptions::new().read(true).share_mode(1).open(&path)?;
    if file.metadata()?.len() != 50671104 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut hash = Context::new(&SHA256);
    let mut buf = [0; 32768];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<String>()
        != HASH
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // Only the pinned module is accepted. Its dependencies must come from System32.
    let descriptor = unsafe {
        let dll = LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if dll.is_null() {
            return Err(io::Error::last_os_error());
        }
        let symbol = GetProcAddress(dll, c"ladspa_descriptor".as_ptr().cast())
            .ok_or(io::ErrorKind::InvalidData)?;
        let get: unsafe extern "C" fn(u32) -> *const Descriptor = std::mem::transmute(symbol);
        get(0).as_ref().ok_or(io::ErrorKind::InvalidData)?
    };
    if descriptor.id != 7843795
        || descriptor.count != 8
        || descriptor.kinds.is_null()
        || unsafe { std::slice::from_raw_parts(descriptor.kinds, 8) } != [9, 10, 5, 5, 5, 5, 5, 5]
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut audio_in = [0.0f32; 480];
    let mut audio_out = [0.0f32; 480];
    // The upstream model polls its queue every 2 ms. Coarse Windows timer
    // ticks can otherwise stretch that wait beyond a full 10 ms block.
    struct Timer;
    impl Drop for Timer {
        fn drop(&mut self) {
            unsafe {
                windows_sys::Win32::Media::timeEndPeriod(1);
            }
        }
    }
    let _timer = if unsafe { windows_sys::Win32::Media::timeBeginPeriod(1) } == 0 {
        Some(Timer)
    } else {
        None
    };
    let mut params = [60.0f32, -15., 35., 35., 1., 0.02];
    // Buffers live through every synchronous call. The module stays loaded for
    // this process lifetime. Its asynchronous worker uses internal sample copies.
    let plugin = unsafe {
        let instance = (descriptor.instantiate)(descriptor, 48000);
        if instance.is_null() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        (descriptor.connect)(instance, 0, audio_in.as_mut_ptr());
        (descriptor.connect)(instance, 1, audio_out.as_mut_ptr());
        for (i, p) in params.iter_mut().enumerate() {
            (descriptor.connect)(instance, i as u32 + 2, p);
        }
        if let Some(activate) = descriptor.activate {
            activate(instance);
        }
        instance
    };
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    output.write_all(b"DFOK")?;
    output.flush()?;
    let mut frame = [0u8; 960];
    while input.read_exact(&mut frame).is_ok() {
        for (p, sample) in frame.as_chunks::<2>().0.iter().zip(&mut audio_in) {
            *sample = i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.;
        }
        unsafe {
            (descriptor.run)(plugin, 480);
        }
        for (p, sample) in frame.as_chunks_mut::<2>().0.iter_mut().zip(&audio_out) {
            if !sample.is_finite() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            p.copy_from_slice(&((sample * 32768.).round() as i16).to_le_bytes());
        }
        output.write_all(&frame)?;
        output.flush()?;
    }
    Ok(())
}
