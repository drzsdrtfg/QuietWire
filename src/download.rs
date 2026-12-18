//! Explicit downloads only. No shell, browser session, credentials or automatic redirects.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{core::w, Win32::Networking::WinHttp::*};

const ERROR: &str = "Could not reach GitHub. Check your internet connection and try again.";
type Result<T> = std::result::Result<T, &'static str>;
struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Result<Self> {
        if raw.is_null() {
            Err(ERROR)
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn ok(value: i32) -> Result<()> {
    if value == 0 {
        Err(ERROR)
    } else {
        Ok(())
    }
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn target(url: &str) -> Result<(&str, &str)> {
    let url = url.strip_prefix("https://").ok_or(ERROR)?;
    let (host, path) = url.split_at(url.find('/').ok_or(ERROR)?);
    let allowed = match host {
        "github.com" => {
            path.starts_with("/drzsdrtfg/QuietWire/releases/")
                || path.starts_with("/Rikorose/DeepFilterNet/releases/download/v0.5.6/")
        }
        "release-assets.githubusercontent.com" => {
            path.starts_with("/github-production-release-asset/")
        }
        _ => false,
    };
    if !allowed || path.len() > 8192 || path.bytes().any(|b| !b.is_ascii_graphic() || b == b'\\') {
        return Err(ERROR);
    }
    Ok((host, path))
}

pub fn get(url: String, limit: usize, progress: impl FnMut(usize)) -> Result<Vec<u8>> {
    fetch(url, limit, None, progress)
}

pub fn range(
    url: String,
    start: usize,
    length: usize,
    progress: impl FnMut(usize),
) -> Result<Vec<u8>> {
    let end = start
        .checked_add(length)
        .filter(|_| length != 0)
        .ok_or(ERROR)?;
    let data = fetch(url, length, Some((start, end - 1)), progress)?;
    if data.len() != length {
        return Err(ERROR);
    }
    Ok(data)
}

fn fetch(
    mut url: String,
    limit: usize,
    part: Option<(usize, usize)>,
    mut progress: impl FnMut(usize),
) -> Result<Vec<u8>> {
    let start = Instant::now();
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("QuietWire"),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 10000, 10000, 10000, 20000))?;
        for _ in 0..5 {
            let (host, path) = target(&url)?;
            let conn = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
            let req = Handle::new(WinHttpOpenRequest(
                conn.0,
                w!("GET"),
                wide(path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY,
            ))?;
            let disable = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_AUTHENTICATION;
            ok(WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disable).cast(),
                4,
            ))?;
            if let Some((start, end)) = part {
                let header = wide(&format!(
                    "Range: bytes={start}-{end}\r\nAccept-Encoding: identity\r\n"
                ));
                ok(WinHttpAddRequestHeaders(
                    req.0,
                    header.as_ptr(),
                    (header.len() - 1) as u32,
                    WINHTTP_ADDREQ_FLAG_ADD,
                ))?;
            }
            ok(WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0))?;
            ok(WinHttpReceiveResponse(req.0, null_mut()))?;
            let mut status = 0u32;
            let mut n = 4u32;
            ok(WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut n,
                null_mut(),
            ))?;
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let mut location = vec![0u16; 8193];
                n = (location.len() * 2) as u32;
                ok(WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_LOCATION,
                    null(),
                    location.as_mut_ptr().cast(),
                    &mut n,
                    null_mut(),
                ))?;
                url = String::from_utf16(&location[..n as usize / 2]).map_err(|_| ERROR)?;
                continue;
            }
            if status != if part.is_some() { 206 } else { 200 } {
                return Err(ERROR);
            }
            let mut buf = vec![0u8; 65536];
            let mut bytes = Vec::with_capacity(limit);
            loop {
                if start.elapsed() > Duration::from_secs(300) {
                    return Err("Download timed out. Try again.");
                }
                let mut count = 0;
                ok(WinHttpReadData(
                    req.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut count,
                ))?;
                if count == 0 {
                    return Ok(bytes);
                }
                if bytes.len() + count as usize > limit {
                    return Err("Unexpected download size. Nothing was installed.");
                }
                bytes.extend_from_slice(&buf[..count as usize]);
                progress(bytes.len());
            }
        }
    }
    Err(ERROR)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_redirects() {
        for url in [
            "http://github.com/drzsdrtfg/QuietWire/releases/",
            "https://github.com.evil.test/drzsdrtfg/QuietWire/releases/",
            "https://github.com@localhost/test",
            "https://127.0.0.1/test",
            "https://github.com/wrong/repo/releases/",
        ] {
            assert!(target(url).is_err())
        }
    }
    #[test]
    #[ignore = "explicit network test against published GitHub assets"]
    fn github_redirects() {
        let bytes = get(
            "https://github.com/drzsdrtfg/QuietWire/releases/latest/download/QuietWire.apk".into(),
            16 * 1024 * 1024,
            |_| {},
        )
        .unwrap();
        assert!(bytes.starts_with(b"PK"));
        let part = range(
            "https://github.com/drzsdrtfg/QuietWire/releases/latest/download/QuietWire.apk".into(),
            1024,
            4096,
            |_| {},
        )
        .unwrap();
        assert_eq!(part, bytes[1024..5120]);
    }
}
