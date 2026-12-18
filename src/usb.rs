use ring::digest::{digest, SHA256};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::*,
};

const HELPER: &str = "USB helper unavailable. Check the adb folder.";
const CONNECT: &str = "Plug in one phone with USB debugging enabled.";
pub const PHONE: &str = "Open QuietWire on Android and tap Prepare USB.";
const FILES: [(&str, &str); 3] = [
    (
        "adb.exe",
        "850DE62FF164027A78F23F4FF3E38B1C0B697D84B3271E72F27C345AAC02BB5A",
    ),
    (
        "AdbWinApi.dll",
        "440711D973A1BEC0AA50BA6CC9092C6B20FCC9CABBD96774630EF1EAA3F93E9F",
    ),
    (
        "AdbWinUsbApi.dll",
        "FBDD4B8E9646DF7C8BFBEFAE742727FEB0EC23A364C33885DE62DAB86AF902A5",
    ),
];
fn check(dir: &Path) -> Result<(), &'static str> {
    for (name, expected) in FILES {
        let bytes = std::fs::read(dir.join(name)).map_err(|_| HELPER)?;
        let hash = digest(&SHA256, &bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<String>();
        if hash != expected {
            return Err("USB helper integrity check failed.");
        }
    }
    Ok(())
}

pub struct Bridge {
    child: Child,
    job: HANDLE,
    addr: SocketAddr,
}
impl Bridge {
    pub fn start(dir: &Path) -> Result<Self, &'static str> {
        check(dir)?;
        let addr = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|l| l.local_addr())
            .map_err(|_| HELPER)?;
        let child = Command::new(dir.join("adb.exe"))
            .current_dir(dir)
            .args([
                "-L",
                &format!("tcp:localhost:{}", addr.port()),
                "server",
                "nodaemon",
            ])
            .env("ADB_MDNS", "0")
            .env("ADB_MDNS_AUTO_CONNECT", "0")
            .env("ADB_EMU", "0")
            .env("ADB_USB", "1")
            .env_remove("ADB_SERVER_SOCKET")
            .env_remove("ADB_TRACE")
            .env_remove("ADB_VENDOR_KEYS")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|_| HELPER)?;
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let bridge = Self { child, job, addr };
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if job.is_null()
                || SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                ) == 0
                || AssignProcessToJobObject(job, bridge.child.as_raw_handle()) == 0
            {
                return Err("Could not isolate the USB helper.");
            }
            Ok(bridge)
        }
    }
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
    pub fn connect(&self) -> Result<TcpStream, &'static str> {
        let mut stream = TcpStream::connect_timeout(&self.addr, Duration::from_millis(300))
            .map_err(|_| HELPER)?;
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(|_| HELPER)?;
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .map_err(|_| HELPER)?;
        stream.set_nodelay(true).map_err(|_| HELPER)?;
        service(&mut stream, "host:transport-usb", CONNECT)?;
        service(&mut stream, "localabstract:app.quietwire.usb.v1", PHONE)?;
        Ok(stream)
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        unsafe {
            if !self.job.is_null() {
                CloseHandle(self.job);
            }
        }
        let _ = self.child.wait();
    }
}

fn service(
    socket: &mut (impl Read + Write),
    name: &str,
    err: &'static str,
) -> Result<(), &'static str> {
    write!(socket, "{:04x}{}", name.len(), name).map_err(|_| err)?;
    let mut status = [0; 4];
    socket.read_exact(&mut status).map_err(|_| err)?;
    if &status == b"OKAY" {
        return Ok(());
    }
    if &status == b"FAIL" {
        socket.read_exact(&mut status).map_err(|_| err)?;
        let len = usize::from_str_radix(std::str::from_utf8(&status).map_err(|_| err)?, 16)
            .map_err(|_| err)?;
        let mut data = [0; 512];
        let msg = data.get_mut(..len).ok_or(err)?;
        socket.read_exact(msg).map_err(|_| err)?;
        let msg = String::from_utf8_lossy(msg);
        if msg.contains("unauthorized") {
            return Err("Unlock your phone and allow USB debugging.");
        }
        if msg.contains("more than one") {
            return Err("Connect just one USB phone at a time.");
        }
    }
    Err(err)
}

#[test]
#[ignore = "uses the pinned SDK tools"]
fn check_helper() {
    let mut bridge = Bridge::start(
        &std::env::current_dir()
            .unwrap()
            .join(".build/platform-tools"),
    )
    .unwrap();
    let addr = bridge.addr;
    std::thread::sleep(Duration::from_millis(1300));
    assert!(bridge.alive());
    let mut sock = TcpStream::connect(addr).unwrap();
    service(&mut sock, "host:version", HELPER).unwrap();
    drop(sock);
    drop(bridge);
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_err());
}
