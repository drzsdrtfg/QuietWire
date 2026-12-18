//! Signed update metadata is verified before constructing the fixed download URL.
//! The private update key is never part of a build. See Sign-Update.ps1.
use crate::{download, strong};
use ring::{
    digest::{digest, SHA256},
    signature::{RsaPublicKeyComponents, RSA_PKCS1_2048_8192_SHA256},
};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
};
use windows_sys::Win32::Storage::FileSystem::MoveFileW;

type Result<T> = std::result::Result<T, &'static str>;
const REPO: &str = "https://github.com/drzsdrtfg/QuietWire/releases";
const KEY: &[u8; 384] = include_bytes!("../android/res/raw/update_key.bin");
const VERIFY: &str = "Update verification failed. Nothing was installed.";
const WRITE: &str =
    "Could not save this update. Check that the app folder is writable and try again.";
const PLUGIN:&str="https://github.com/Rikorose/DeepFilterNet/releases/download/v0.5.6/deep_filter_ladspa-0.5.6-x86_64-pc-windows-msvc.dll";
const SIZE: usize = 50671104;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub struct Release {
    pub version: String,
    pub size: usize,
    hash: String,
}
fn version(s: &str) -> Result<[u16; 3]> {
    let mut parts = s.split('.');
    let mut out = [0; 3];
    for p in &mut out {
        let v = parts.next().ok_or(VERIFY)?;
        *p = v.parse().map_err(|_| VERIFY)?;
        if p.to_string() != v {
            return Err(VERIFY);
        }
    }
    if parts.next().is_some() {
        return Err(VERIFY);
    }
    Ok(out)
}
fn verify(data: &[u8]) -> Result<Release> {
    let (body, sig) = data.split_at(data.len().checked_sub(KEY.len()).ok_or(VERIFY)?);
    let public = RsaPublicKeyComponents {
        n: &KEY[..],
        e: &[1, 0, 1][..],
    };
    public
        .verify(&RSA_PKCS1_2048_8192_SHA256, body, sig)
        .map_err(|_| VERIFY)?;
    let fields = std::str::from_utf8(body)
        .map_err(|_| VERIFY)?
        .split(' ')
        .collect::<Vec<_>>();
    let ["QWU1", name, _, size, hash, _, _] = fields[..] else {
        return Err(VERIFY);
    };
    version(name)?;
    let size = size.parse().map_err(|_| VERIFY)?;
    if !(1..=128 * 1024 * 1024).contains(&size)
        || hash.len() != 64
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(VERIFY);
    }
    Ok(Release {
        version: name.to_owned(),
        size,
        hash: hash.to_owned(),
    })
}
fn checked(bytes: Vec<u8>, len: usize, hash: &str) -> Result<Vec<u8>> {
    let sha = digest(&SHA256, &bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if bytes.len() != len || !sha.eq_ignore_ascii_case(hash) || !bytes.starts_with(b"MZ") {
        return Err(VERIFY);
    }
    Ok(bytes)
}
pub enum Request {
    Check,
    Download(Release),
    Plugin,
}
pub enum Outcome {
    Current,
    Available(Release),
    Ready(Verified),
    PluginInstalled,
}
pub struct Verified(Vec<u8>);
pub struct Job {
    rx: Receiver<Result<Outcome>>,
    progress: Arc<AtomicUsize>,
}
impl Job {
    pub fn start(request: Request) -> Self {
        let (send, rx) = mpsc::channel();
        let progress = Arc::new(AtomicUsize::new(0));
        let p = progress.clone();
        thread::spawn(move || {
            let _ = send.send(run(request, &p));
        });
        Self { rx, progress }
    }
    pub fn percent(&self) -> usize {
        self.progress.load(Ordering::Relaxed)
    }
    pub fn poll(&self) -> Option<Result<Outcome>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(_) => Some(Err("Update interrupted. Please try again.")),
        }
    }
}
fn run(request: Request, p: &AtomicUsize) -> Result<Outcome> {
    let (url, len, hash, plugin) = match request {
        Request::Check => {
            let data = download::get(format!("{REPO}/latest/download/QuietWire.qwu"), 896, |_| {})?;
            let release = verify(&data)?;
            return Ok(if version(&release.version)? > version(VERSION)? {
                Outcome::Available(release)
            } else {
                Outcome::Current
            });
        }
        Request::Download(r) => {
            if version(&r.version)? <= version(VERSION)? {
                return Err(VERIFY);
            }
            (
                format!("{REPO}/download/v{}/QuietWire.exe", r.version),
                r.size,
                r.hash,
                false,
            )
        }
        Request::Plugin => (PLUGIN.to_owned(), SIZE, strong::HASH.to_owned(), true),
    };
    let bytes = download::get(url, len, |n| p.store(n * 100 / len, Ordering::Relaxed))?;
    let bytes = checked(bytes, len, &hash)?;
    if !plugin {
        return Ok(Outcome::Ready(Verified(bytes)));
    }
    let path = strong::local_path().map_err(|_| WRITE)?;
    fs::create_dir_all(path.parent().ok_or(WRITE)?).map_err(|_| WRITE)?;
    stage(&bytes, &path, |temp| move_new(temp, &path))?;
    Ok(Outcome::PluginInstalled)
}
// MoveFileW never overwrites an existing destination, including a previous backup.
fn move_new(from: &Path, to: &Path) -> Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        Err(WRITE)
    } else {
        Ok(())
    }
}
fn stage(data: &[u8], path: &Path, apply: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = path.with_extension(format!("{}.partial", std::process::id()));
    // Hold the staged file against write access through the rename.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(1 | 4)
        .open(&temp)
        .map_err(|_| WRITE)?;
    let result = file
        .write_all(data)
        .and_then(|_| file.sync_all())
        .map_err(|_| WRITE)
        .and_then(|_| apply(&temp));
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
fn replace(path: &Path, data: &[u8]) -> Result<()> {
    let backup = path.with_extension(format!("{VERSION}.bak"));
    stage(data, path, |temp| {
        move_new(path, &backup)?;
        if move_new(temp, path).is_err() {
            move_new(&backup,path).map_err(|_|"Could not restore the app. Your previous version is saved in the .bak file beside it.")?;
            return Err(WRITE);
        }
        Ok(())
    })
}
impl Verified {
    pub fn install(self, muted: bool) -> Result<bool> {
        let exe = std::env::current_exe().map_err(|_| WRITE)?;
        replace(&exe, &self.0)?;
        // Use the normal Windows shell to open the verified update.
        let path: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
        use windows_sys::{
            core::w,
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        };
        let args = if muted {
            w!("--updated-muted")
        } else {
            w!("--updated")
        };
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                w!("open"),
                path.as_ptr(),
                args,
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        Ok(result as isize > 32)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_order_and_rejections() {
        assert!(version("1.10.1").unwrap() > version("1.9.9").unwrap());
        for v in ["1.4", "01.4.0", "1.4.0/evil", "1.4.0.0", "+1.0.0"] {
            assert!(version(v).is_err())
        }
        assert!(verify(b"unsigned").is_err());
        assert!(verify(&[0; 520]).is_err());
        assert!(checked(b"MZbad".to_vec(), 5, strong::HASH).is_err());
    }
    #[test]
    fn safe_replacement_and_backup() {
        let dir = std::env::temp_dir().join(format!(
            "QuietWireTest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("QuietWire.exe");
        let backup = file.with_extension(format!("{VERSION}.bak"));
        fs::write(&file, b"previous").unwrap();
        replace(&file, b"current").unwrap();
        assert!(replace(&file, b"bad").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"current");
        assert_eq!(fs::read(&backup).unwrap(), b"previous");
        fs::remove_file(file).unwrap();
        fs::remove_file(backup).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn replace_running_image() {
        // Run this test in an expendable copy of the test binary.
        const FLAG: &str = "QUIETWIRE_TEST_REPLACE";
        let exe = std::env::current_exe().unwrap();
        if let Some(dir) = std::env::var_os(FLAG) {
            let path = std::path::PathBuf::from(dir).join("running-test.exe");
            assert_eq!(exe, path);
            replace(&path, b"replaced").unwrap();
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "QuietWireRunningTest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let copy = dir.join("running-test.exe");
        fs::copy(&exe, &copy).unwrap();
        let status = std::process::Command::new(&copy)
            .env(FLAG, &dir)
            .args(["--exact", "updates::tests::replace_running_image"])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(fs::read(&copy).unwrap(), b"replaced");
        fs::remove_file(copy.with_extension(format!("{VERSION}.bak"))).unwrap();
        fs::remove_file(copy).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    #[ignore = "test a published manifest using the actual Windows downloader"]
    fn check_published_release() {
        assert!(matches!(
            run(Request::Check, &AtomicUsize::new(0)),
            Ok(Outcome::Current)
        ));
    }
    #[test]
    #[ignore = "run after signing the distribution files"]
    fn check_signed_release() {
        let mut bytes = fs::read("dist/QuietWire.qwu").unwrap();
        let release = verify(&bytes).unwrap();
        assert_eq!(release.version, VERSION);
        checked(
            fs::read("dist/QuietWire.exe").unwrap(),
            release.size,
            &release.hash,
        )
        .unwrap();
        bytes[7] ^= 1;
        assert!(verify(&bytes).is_err());
    }
}
