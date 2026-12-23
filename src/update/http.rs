//! Streaming HTTPS GET over Windows WinHTTP (system proxy & certificate trust store),
//! feeding chunks directly into the streaming SHA-256 verifier without buffering unverified payloads.
use super::Error;
use std::{ffi::c_void, ptr};
use windows::Win32::Networking::WinHttp::*;
use windows_core::{HSTRING, PCWSTR, w};

struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Result<Self, Error> {
        if raw.is_null() {
            Err(Error::Network)
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

impl From<windows_core::Error> for Error {
    fn from(_: windows_core::Error) -> Self {
        Self::Network
    }
}

/// Parses an `https://host[:port][/path]` URL into `(host, port, path)`.
fn parse_https_url(url: &str) -> Result<(&str, u16, &str), Error> {
    let rest = url.strip_prefix("https://").ok_or(Error::Invalid)?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(Error::Invalid);
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') => {
            let port = p.parse::<u16>().map_err(|_| Error::Invalid)?;
            (h, port)
        }
        _ => (authority, INTERNET_DEFAULT_HTTPS_PORT),
    };
    if host.is_empty() {
        return Err(Error::Invalid);
    }
    Ok((host, port, path))
}

/// Streams an HTTPS GET response chunk-by-chunk (WinHTTP automatically follows HTTPS redirects).
pub(super) fn stream_https(
    url: &str,
    mut on_chunk: impl FnMut(&[u8]) -> Result<(), Error>,
) -> Result<(), Error> {
    let (host, port, path) = parse_https_url(url)?;
    let ua = HSTRING::from(concat!("Luma/", env!("CARGO_PKG_VERSION")));
    let host = HSTRING::from(host);
    let path = HSTRING::from(path);
    unsafe {
        let session = Handle::new(WinHttpOpen(
            &ua,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 8000, 10000, 10000, 20000)?;
        let conn = Handle::new(WinHttpConnect(session.0, &host, port, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(req.0, ptr::null_mut())?;
        let mut code = 0u32;
        let mut size = 4;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut code as *mut u32).cast()),
            &mut size,
            ptr::null_mut(),
        )?;
        match code {
            200 => (),
            403 | 429 => return Err(Error::RateLimit),
            404 => return Err(Error::Missing),
            _ => return Err(Error::Network),
        }
        let mut chunk = [0u8; 32768];
        loop {
            let mut read = 0;
            WinHttpReadData(
                req.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            )?;
            if read == 0 {
                break;
            }
            on_chunk(&chunk[..read as usize])?;
        }
        Ok(())
    }
}

/// Fetches a small HTTPS resource into memory with an upper byte limit.
pub(super) fn get_https(url: &str, limit: usize) -> Result<Vec<u8>, Error> {
    let mut buf = Vec::new();
    stream_https(url, |chunk| {
        if buf.len().saturating_add(chunk.len()) > limit {
            return Err(Error::Invalid);
        }
        buf.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_https_urls_and_rejects_non_https() {
        assert_eq!(
            parse_https_url(
                "https://github.com/alexticker/luma/releases/latest/download/latest.json"
            ),
            Ok((
                "github.com",
                443,
                "/alexticker/luma/releases/latest/download/latest.json"
            ))
        );
        assert_eq!(
            parse_https_url("https://example.com:8443/a.exe"),
            Ok(("example.com", 8443, "/a.exe"))
        );
        assert_eq!(
            parse_https_url("http://example.com/a.exe"),
            Err(Error::Invalid)
        );
        assert_eq!(
            parse_https_url("https://user:pass@example.com/a.exe"),
            Err(Error::Invalid)
        );
    }
}
