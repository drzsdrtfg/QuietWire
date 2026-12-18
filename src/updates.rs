//! Signed update metadata is verified before constructing the fixed download URL.
//! The private update key is never part of a build. See Sign-Update.ps1.
use crate::{download, strong, studio, ui};
use ring::{
    digest::{digest, SHA256},
    signature::{RsaPublicKeyComponents, RSA_PKCS1_2048_8192_SHA256},
};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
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
    reuse: Vec<(usize, &'static [u8])>,
}
impl Release {
    pub fn transfer_size(&self) -> usize {
        self.size - self.reuse.iter().map(|(_, data)| data.len()).sum::<usize>()
    }
    fn url(&self, name: &str) -> String {
        format!("{REPO}/download/v{}/QuietWire.{name}", self.version)
    }
    fn assemble(&self, mut fetch: impl FnMut(usize, usize) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(self.size);
        for (start, data) in self.reuse.iter().copied().chain([(self.size, &[][..])]) {
            if start > bytes.len() {
                let chunk = fetch(bytes.len(), start - bytes.len())?;
                if chunk.len() != start - bytes.len() {
                    return Err(VERIFY);
                }
                bytes.extend_from_slice(&chunk);
            }
            if bytes.len() != start || data.len() > self.size - start {
                return Err(VERIFY);
            }
            bytes.extend_from_slice(data);
        }
        checked(bytes, self.size, &self.hash)
    }
    fn load_index(&mut self, data: &[u8]) -> Result<()> {
        if data.len() > 2048 {
            return Err(VERIFY);
        }
        let body = signed(data)?;
        let mut lines = body.lines();
        if lines.next().and_then(|l| l.strip_prefix("QWI1 ")) != Some(self.hash.as_str()) {
            return Err(VERIFY);
        }
        let mut end = 0;
        let mut matches = Vec::new();
        // Only use immutable bytes already compiled into this app. The map
        // contains no file names, URLs, paths or executable instructions.
        let mut assets = [studio::MODEL, studio::RUNTIME, studio::NOTICES, ui::APK];
        for (i, line) in lines.enumerate() {
            if i >= assets.len() {
                return Err(VERIFY);
            }
            let mut fields = line.split(' ');
            let mut number = || {
                fields
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .ok_or(VERIFY)
            };
            let start = number()?;
            let len = number()?;
            let hash = fields.next().ok_or(VERIFY)?;
            if fields.next().is_some()
                || hash.len() != 64
                || !hash.bytes().all(|c| c.is_ascii_hexdigit())
                || start < end
                || len == 0
                || start >= self.size
                || len > self.size - start
            {
                return Err(VERIFY);
            }
            end = start + len;
            if let Some(asset) = assets
                .iter_mut()
                .find(|x| x.len() == len && sha256(x) == hash)
            {
                matches.push((start, std::mem::take(asset)));
            }
        }
        self.reuse = matches;
        Ok(())
    }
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
fn signed(data: &[u8]) -> Result<&str> {
    let (body, sig) = data.split_at(data.len().checked_sub(KEY.len()).ok_or(VERIFY)?);
    let public = RsaPublicKeyComponents {
        n: &KEY[..],
        e: &[1, 0, 1][..],
    };
    public
        .verify(&RSA_PKCS1_2048_8192_SHA256, body, sig)
        .map_err(|_| VERIFY)?;
    std::str::from_utf8(body).map_err(|_| VERIFY)
}
fn verify(data: &[u8]) -> Result<Release> {
    let fields = signed(data)?.split(' ').collect::<Vec<_>>();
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
        reuse: Vec::new(),
    })
}
fn sha256(bytes: &[u8]) -> String {
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}
fn checked(bytes: Vec<u8>, len: usize, hash: &str) -> Result<Vec<u8>> {
    if bytes.len() != len || !sha256(&bytes).eq_ignore_ascii_case(hash) || !bytes.starts_with(b"MZ")
    {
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
    RetryFull(Release),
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
fn download_ranges(r: &Release, p: &AtomicUsize) -> Result<Vec<u8>> {
    let mut total = 0;
    let transfer = r.transfer_size().max(1);
    r.assemble(|start, len| {
        let chunk = download::range(r.url("exe"), start, len, |n| {
            p.store((total + n) * 100 / transfer, Ordering::Relaxed)
        })?;
        total += chunk.len();
        Ok(chunk)
    })
}
fn run(request: Request, p: &AtomicUsize) -> Result<Outcome> {
    let (url, len, hash, plugin) = match request {
        Request::Check => {
            let data = download::get(format!("{REPO}/latest/download/QuietWire.qwu"), 896, |_| {})?;
            let mut release = verify(&data)?;
            return Ok(if version(&release.version)? > version(VERSION)? {
                if let Ok(index) = download::get(release.url("qwi"), 2048, |_| {}) {
                    let _ = release.load_index(&index);
                }
                Outcome::Available(release)
            } else {
                Outcome::Current
            });
        }
        Request::Download(mut r) => {
            if version(&r.version)? <= version(VERSION)? {
                return Err(VERIFY);
            }
            if !r.reuse.is_empty() {
                return match download_ranges(&r, p) {
                    Ok(bytes) => Ok(Outcome::Ready(Verified(bytes))),
                    Err(_) => {
                        r.reuse.clear();
                        Ok(Outcome::RetryFull(r))
                    }
                };
            }
            (r.url("exe"), r.size, r.hash, false)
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
    let temp = path.with_extension(format!(
        "{}.{}.partial",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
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
fn replace(path: &Path, data: &[u8]) -> Result<PathBuf> {
    let mut backup = path.with_extension(format!("{VERSION}.bak"));
    // A previous attempt can leave a backup with the same version. Never overwrite it.
    for n in 1..=100 {
        if !backup.exists() {
            break;
        }
        backup = path.with_extension(format!("{VERSION}.{n}.bak"));
    }
    stage(data, path, |temp| {
        move_new(path, &backup)?;
        if move_new(temp, path).is_err() {
            move_new(&backup, path).map_err(|_| RESTORE)?;
            return Err(WRITE);
        }
        Ok(())
    })?;
    Ok(backup)
}
const RESTORE: &str =
    "Could not restore the app. Your previous version is saved in the .bak file beside it.";
const RESTART:&str="Windows could not start the update. The previous version has been restored. Close any other copies and try again.";
fn replace_and_launch(
    path: &Path,
    data: &[u8],
    launch: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<()> {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    let backup = replace(path, data)?;
    let start = || -> std::io::Result<()> {
        // Keep the installed image locked against changes from comparison through process creation.
        let mut file = OpenOptions::new().read(true).share_mode(1).open(path)?;
        if file.metadata()?.len() != data.len() as u64 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut buf = vec![0; 65536];
        for piece in data.chunks(buf.len()) {
            file.read_exact(&mut buf[..piece.len()])?;
            if buf[..piece.len()] != *piece {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
        }
        launch(path)
    };
    if start().is_err() {
        let failed = backup.with_extension("failed-update");
        move_new(path, &failed).map_err(|_| RESTORE)?;
        move_new(&backup, path).map_err(|_| RESTORE)?;
        if fs::read(&failed).is_ok_and(|b| b == data) {
            let _ = fs::remove_file(failed);
        }
        return Err(RESTART);
    }
    Ok(())
}
impl Verified {
    pub fn install(self, muted: bool) -> Result<()> {
        let exe = std::env::current_exe().map_err(|_| WRITE)?;
        replace_and_launch(&exe, &self.0, |path| {
            std::process::Command::new(path)
                .arg(if muted {
                    "--updated-muted"
                } else {
                    "--updated"
                })
                .arg(std::process::id().to_string())
                .spawn()
                .map(|_| ())
        })
    }
}
pub fn wait_for_exit(pid: u32) {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    if pid == std::process::id() || pid == 0 {
        return;
    }
    unsafe {
        let previous = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !previous.is_null() {
            WaitForSingleObject(previous, 15000);
            CloseHandle(previous);
        }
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
    fn reconstruct_only_missing_ranges() {
        let target = b"MZ--local--tail";
        let release = Release {
            version: VERSION.into(),
            size: target.len(),
            hash: sha256(target),
            reuse: vec![(4, b"local"), (11, b"tail")],
        };
        let mut requests = vec![];
        let result = release
            .assemble(|start, len| {
                requests.push((start, len));
                Ok(target[start..start + len].to_vec())
            })
            .unwrap();
        assert_eq!(requests, [(0, 4), (9, 2)]);
        assert_eq!(release.transfer_size(), 6);
        assert_eq!(result, target);
        assert!(release.assemble(|_, len| Ok(vec![0; len])).is_err());
        assert!(release.assemble(|_, len| Ok(vec![0; len - 1])).is_err());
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
        let second = replace(&file, b"next").unwrap();
        assert_eq!(fs::read(&second).unwrap(), b"current");
        fs::remove_file(&second).unwrap();
        assert_eq!(
            replace_and_launch(&file, b"broken", |_| Err(
                std::io::ErrorKind::PermissionDenied.into()
            )),
            Err(RESTART)
        );
        assert_eq!(fs::read(&file).unwrap(), b"next");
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
            let marker = path.with_extension("restarted");
            if let Ok(pid) = std::env::var("QUIETWIRE_TEST_PARENT") {
                wait_for_exit(pid.parse().unwrap());
                assert!(path.with_extension("exiting").exists());
                fs::write(marker, b"restart ok").unwrap();
                return;
            }
            let data = fs::read(&exe).unwrap();
            replace_and_launch(&path, &data, |p| {
                std::process::Command::new(p)
                    .env("QUIETWIRE_TEST_PARENT", std::process::id().to_string())
                    .args(["--exact", "updates::tests::replace_running_image"])
                    .spawn()
                    .map(|_| ())
            })
            .unwrap();
            thread::sleep(std::time::Duration::from_millis(300));
            assert!(!marker.exists());
            fs::write(path.with_extension("exiting"), b"exiting").unwrap();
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
        let marker = copy.with_extension("restarted");
        for _ in 0..100 {
            if marker.exists() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(fs::read(&marker).unwrap(), b"restart ok");
        fs::remove_file(marker).unwrap();
        fs::remove_file(copy.with_extension("exiting")).unwrap();
        fs::remove_file(copy.with_extension(format!("{VERSION}.bak"))).unwrap();
        for _ in 0..100 {
            if fs::remove_file(&copy).is_ok() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    #[ignore = "test a published manifest using the actual Windows downloader"]
    fn check_published_release() {
        assert!(matches!(
            run(Request::Check, &AtomicUsize::new(0)),
            Ok(Outcome::Current)
        ));
        let mut release = verify(
            &download::get(format!("{REPO}/latest/download/QuietWire.qwu"), 896, |_| {}).unwrap(),
        )
        .unwrap();
        release
            .load_index(&download::get(release.url("qwi"), 2048, |_| {}).unwrap())
            .unwrap();
        assert_eq!(release.reuse.len(), 4);
        let bytes = download_ranges(&release, &AtomicUsize::new(0)).unwrap();
        assert_eq!(
            sha256(&bytes),
            sha256(&fs::read("dist/QuietWire.exe").unwrap())
        );
        println!(
            "GitHub partial update reconstructed {} bytes from {} downloaded bytes",
            release.size,
            release.transfer_size()
        );
    }
    #[test]
    #[ignore = "run after signing the distribution files"]
    fn check_signed_release() {
        let mut bytes = fs::read("dist/QuietWire.qwu").unwrap();
        let mut release = verify(&bytes).unwrap();
        assert_eq!(release.version, VERSION);
        let mut index = fs::read("dist/QuietWire.qwi").unwrap();
        release.load_index(&index).unwrap();
        assert_eq!(release.reuse.len(), 4);
        let exe = fs::read("dist/QuietWire.exe").unwrap();
        release
            .assemble(|offset, len| Ok(exe[offset..offset + len].to_vec()))
            .unwrap();
        println!(
            "Reused {} bytes, {} bytes to download",
            release.size - release.transfer_size(),
            release.transfer_size()
        );
        index[20] ^= 1;
        assert!(release.load_index(&index).is_err());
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
