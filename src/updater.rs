use serde::Deserialize;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS,
    BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData, BCryptOpenAlgorithmProvider,
};
use windows::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows_core::{PCWSTR, w};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API_URL: &str = "https://api.github.com/repos/alexticker/luma/releases/latest";
pub const WM_LUMA_UPDATE_STATE: u32 = 0x8000 + 40;
pub const WM_LUMA_UPDATE_RELAUNCH: u32 = 0x8000 + 41;

const MAX_BINARY_BYTES: u64 = 32 * 1024 * 1024;
const MIN_BINARY_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseInfo {
    pub version: String,
    pub asset_name: String,
    pub download_url: String,
    pub sha256_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateErrorKind {
    Network,
    NoMatchingAsset,
    WriteProtected,
    ChecksumMismatch,
    InstallFailed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Downloading { version: String, progress: f32 },
    Installing { version: String },
    Error(UpdateErrorKind),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn target_asset_candidates() -> &'static [&'static str] {
    #[cfg(target_arch = "aarch64")]
    {
        &["luma-arm64.exe"]
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        &["luma-x64.exe", "luma.exe"]
    }
}

pub fn target_arch_label() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "ARM64"
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        "x64"
    }
}

pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let main = clean.split(['-', '+']).next()?;
    let mut parts = main.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver(remote), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

/// Removes leftover `<exe>.old` left behind by a previous self-update.
pub fn cleanup_old_binary() {
    if let Ok(cur) = std::env::current_exe() {
        let old = append_ext(&cur, ".old");
        if old.exists() {
            let _ = fs::remove_file(&old);
        }
        let partial = append_ext(&cur, ".new");
        if partial.exists() {
            let _ = fs::remove_file(&partial);
        }
    }
}

fn append_ext(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn to_wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Manages non-blocking background update checks & in-place atomic self-updates (0 idle threads).
pub struct UpdateManager {
    notify_hwnd: isize,
    state: Arc<Mutex<UpdateState>>,
}

impl UpdateManager {
    pub fn new(notify_hwnd: HWND) -> Self {
        Self {
            notify_hwnd: notify_hwnd.0 as isize,
            state: Arc::new(Mutex::new(UpdateState::Idle)),
        }
    }

    pub fn state(&self) -> UpdateState {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(UpdateState::Idle)
    }

    pub fn available_version(&self) -> Option<String> {
        match self.state() {
            UpdateState::Available(r) => Some(r.version),
            _ => None,
        }
    }

    /// Starts an asynchronous GitHub Releases check.
    /// When `silent` is true (startup auto-check), network errors stay `Idle` unobtrusively.
    pub fn check_for_updates(&self, silent: bool) {
        {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            if matches!(
                *st,
                UpdateState::Checking
                    | UpdateState::Downloading { .. }
                    | UpdateState::Installing { .. }
            ) {
                return;
            }
            if !silent {
                *st = UpdateState::Checking;
            }
        }
        if !silent {
            post_notify(self.notify_hwnd, WM_LUMA_UPDATE_STATE);
        }

        let state_bg = Arc::clone(&self.state);
        let hwnd_raw = self.notify_hwnd;
        let _ = thread::Builder::new()
            .name("luma-update-check".to_string())
            .spawn(move || {
                let next = match fetch_latest_release() {
                    Ok(Some(info)) => UpdateState::Available(info),
                    Ok(None) => {
                        if silent {
                            UpdateState::Idle
                        } else {
                            UpdateState::UpToDate
                        }
                    }
                    Err(kind) => {
                        if silent {
                            UpdateState::Idle
                        } else {
                            UpdateState::Error(kind)
                        }
                    }
                };
                if let Ok(mut st) = state_bg.lock() {
                    *st = next;
                }
                post_notify(hwnd_raw, WM_LUMA_UPDATE_STATE);
            });
    }

    /// Downloads, verifies SHA-256, atomically swaps the running binary, and requests relaunch.
    pub fn start_download_and_install(&self) {
        let info = {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            match st.clone() {
                UpdateState::Available(r) => {
                    *st = UpdateState::Downloading {
                        version: r.version.clone(),
                        progress: 0.0,
                    };
                    r
                }
                _ => return,
            }
        };
        post_notify(self.notify_hwnd, WM_LUMA_UPDATE_STATE);

        let state_bg = Arc::clone(&self.state);
        let hwnd_raw = self.notify_hwnd;
        let _ = thread::Builder::new()
            .name("luma-update-install".to_string())
            .spawn(move || {
                let res = perform_download_and_swap(&info, &state_bg, hwnd_raw);
                match res {
                    Ok(()) => {
                        post_notify(hwnd_raw, WM_LUMA_UPDATE_RELAUNCH);
                    }
                    Err(kind) => {
                        if let Ok(mut st) = state_bg.lock() {
                            *st = UpdateState::Error(kind);
                        }
                        post_notify(hwnd_raw, WM_LUMA_UPDATE_STATE);
                    }
                }
            });
    }
}

fn post_notify(hwnd_raw: isize, msg: u32) {
    if hwnd_raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut std::ffi::c_void)),
                msg,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

fn fetch_latest_release() -> Result<Option<ReleaseInfo>, UpdateErrorKind> {
    let body = winhttp_get_bytes(RELEASES_API_URL, true, 512 * 1024, |_, _| {})
        .map_err(|_| UpdateErrorKind::Network)?;
    let rel: GhRelease =
        serde_json::from_slice(&body).map_err(|_| UpdateErrorKind::Network)?;

    if !is_newer_version(&rel.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let candidates = target_asset_candidates();
    let matched = candidates.iter().find_map(|wanted| {
        rel.assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(wanted))
    });
    let asset = matched.ok_or(UpdateErrorKind::NoMatchingAsset)?;
    let sha256_url = rel
        .assets
        .iter()
        .find(|a| {
            a.name.eq_ignore_ascii_case("SHA256SUMS.txt")
                || a.name.eq_ignore_ascii_case("SHA256SUMS")
        })
        .map(|a| a.browser_download_url.clone());

    let version = if rel.tag_name.starts_with('v') || rel.tag_name.starts_with('V') {
        rel.tag_name
    } else {
        format!("v{}", rel.tag_name)
    };
    Ok(Some(ReleaseInfo {
        version,
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        sha256_url,
    }))
}

fn perform_download_and_swap(
    info: &ReleaseInfo,
    state_bg: &Arc<Mutex<UpdateState>>,
    hwnd_raw: isize,
) -> Result<(), UpdateErrorKind> {
    let cur_exe = std::env::current_exe().map_err(|_| UpdateErrorKind::InstallFailed)?;
    let new_exe = append_ext(&cur_exe, ".new");
    let old_exe = append_ext(&cur_exe, ".old");

    // Probe write access in target directory before downloading
    let mut out_file = File::create(&new_exe).map_err(|_| UpdateErrorKind::WriteProtected)?;

    // Fetch optional SHA256SUMS.txt first (tiny file)
    let expected_sha = if let Some(ref url) = info.sha256_url {
        let txt_bytes = winhttp_get_bytes(url, false, 64 * 1024, |_, _| {})
            .map_err(|_| UpdateErrorKind::Network)?;
        let text = String::from_utf8_lossy(&txt_bytes);
        parse_sha256_for_file(&text, &info.asset_name)
    } else {
        None
    };

    let mut hasher = Sha256Hasher::new().map_err(|_| UpdateErrorKind::InstallFailed)?;
    let mut total_written: u64 = 0;
    let mut header = [0u8; 2];
    let mut header_len = 0usize;
    let mut last_pct: i32 = -1;

    let dl_res = winhttp_get_stream(&info.download_url, false, MAX_BINARY_BYTES, |chunk, total| {
        if header_len < 2 {
            let take = (2 - header_len).min(chunk.len());
            header[header_len..header_len + take].copy_from_slice(&chunk[..take]);
            header_len += take;
        }
        hasher.update(chunk);
        out_file.write_all(chunk)?;
        total_written += chunk.len() as u64;

        let frac = match total {
            Some(t) if t > 0 => (total_written as f32 / t as f32).clamp(0.0, 0.99),
            _ => 0.0,
        };
        let pct = (frac * 100.0).round() as i32;
        if pct != last_pct {
            last_pct = pct;
            if let Ok(mut st) = state_bg.lock() {
                *st = UpdateState::Downloading {
                    version: info.version.clone(),
                    progress: frac,
                };
            }
            post_notify(hwnd_raw, WM_LUMA_UPDATE_STATE);
        }
        Ok(())
    });

    drop(out_file);
    if dl_res.is_err() {
        let _ = fs::remove_file(&new_exe);
        return Err(UpdateErrorKind::Network);
    }

    if total_written < MIN_BINARY_BYTES || header != *b"MZ" {
        let _ = fs::remove_file(&new_exe);
        return Err(UpdateErrorKind::ChecksumMismatch);
    }

    if let Some(expected) = expected_sha {
        let actual = hasher.finish_hex().map_err(|_| UpdateErrorKind::InstallFailed)?;
        if !actual.eq_ignore_ascii_case(&expected) {
            let _ = fs::remove_file(&new_exe);
            return Err(UpdateErrorKind::ChecksumMismatch);
        }
    }

    if let Ok(mut st) = state_bg.lock() {
        *st = UpdateState::Installing {
            version: info.version.clone(),
        };
    }
    post_notify(hwnd_raw, WM_LUMA_UPDATE_STATE);

    // Atomic in-place swap: Windows allows renaming a running .exe!
    let cur_w = to_wide_null(cur_exe.as_os_str());
    let old_w = to_wide_null(old_exe.as_os_str());
    let new_w = to_wide_null(new_exe.as_os_str());

    unsafe {
        if MoveFileExW(
            PCWSTR(cur_w.as_ptr()),
            PCWSTR(old_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING,
        )
        .is_err()
        {
            let _ = fs::remove_file(&new_exe);
            return Err(UpdateErrorKind::WriteProtected);
        }
        if MoveFileExW(
            PCWSTR(new_w.as_ptr()),
            PCWSTR(cur_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING,
        )
        .is_err()
        {
            // Roll back so the user is never left without luma.exe
            let _ = MoveFileExW(
                PCWSTR(old_w.as_ptr()),
                PCWSTR(cur_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING,
            );
            let _ = fs::remove_file(&new_exe);
            return Err(UpdateErrorKind::InstallFailed);
        }
    }

    Ok(())
}

fn parse_sha256_for_file(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if hash.len() == 64 && name.eq_ignore_ascii_case(filename) {
            return Some(hash.to_lowercase());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Native Windows WinHTTP HTTPS client (obeys system proxy & TLS 1.3 natively)
// ---------------------------------------------------------------------------

struct WinHttpHandle(*mut std::ffi::c_void);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn winhttp_get_bytes<F>(
    url: &str,
    github_api: bool,
    max_bytes: u64,
    mut on_progress: F,
) -> std::io::Result<Vec<u8>>
where
    F: FnMut(u64, Option<u64>),
{
    let mut buf = Vec::new();
    winhttp_get_stream(url, github_api, max_bytes, |chunk, total| {
        buf.extend_from_slice(chunk);
        on_progress(buf.len() as u64, total);
        Ok(())
    })?;
    Ok(buf)
}

fn winhttp_get_stream<F>(
    url: &str,
    github_api: bool,
    max_bytes: u64,
    mut on_chunk: F,
) -> std::io::Result<()>
where
    F: FnMut(&[u8], Option<u64>) -> std::io::Result<()>,
{
    let wide_url = to_wide_str(url);
    let mut host_buf = vec![0u16; 256];
    let mut path_buf = vec![0u16; 2048];
    let mut comps = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: windows_core::PWSTR(host_buf.as_mut_ptr()),
        dwHostNameLength: host_buf.len() as u32,
        lpszUrlPath: windows_core::PWSTR(path_buf.as_mut_ptr()),
        dwUrlPathLength: path_buf.len() as u32,
        ..Default::default()
    };

    unsafe {
        WinHttpCrackUrl(&wide_url[..wide_url.len() - 1], 0, &mut comps)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
    }
    let host_len = comps.dwHostNameLength as usize;
    let path_len = comps.dwUrlPathLength as usize;
    host_buf.truncate(host_len);
    host_buf.push(0);
    path_buf.truncate(path_len);
    path_buf.push(0);

    let port = if comps.nPort == 0 {
        INTERNET_DEFAULT_HTTPS_PORT
    } else {
        comps.nPort
    };

    unsafe {
        let ua = to_wide_str(&format!("Luma/{CURRENT_VERSION}"));
        let h_session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if h_session.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let _session = WinHttpHandle(h_session);
        let _ = WinHttpSetTimeouts(h_session, 10_000, 15_000, 15_000, 30_000);

        let h_connect = WinHttpConnect(h_session, PCWSTR(host_buf.as_ptr()), port, 0);
        if h_connect.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let _connect = WinHttpHandle(h_connect);

        let h_req = WinHttpOpenRequest(
            h_connect,
            w!("GET"),
            PCWSTR(path_buf.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_req.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let _req = WinHttpHandle(h_req);

        if github_api {
            let hdr = to_wide_str("Accept: application/vnd.github+json\r\n");
            let _ = WinHttpAddRequestHeaders(
                h_req,
                &hdr[..hdr.len() - 1],
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            );
        }

        WinHttpSendRequest(h_req, None, None, 0, 0, 0)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        WinHttpReceiveResponse(h_req, std::ptr::null_mut())
            .map_err(|e| std::io::Error::other(e.to_string()))?;

        let mut status: u32 = 0;
        let mut status_sz = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut status_sz,
            std::ptr::null_mut(),
        )
        .map_err(|e| std::io::Error::other(e.to_string()))?;

        if status != 200 {
            return Err(std::io::Error::other(format!("HTTP {status}")));
        }

        let mut content_len_buf = [0u16; 32];
        let mut cl_bytes = (content_len_buf.len() * 2) as u32;
        let total_len = if WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_CONTENT_LENGTH,
            PCWSTR::null(),
            Some(content_len_buf.as_mut_ptr() as *mut _),
            &mut cl_bytes,
            std::ptr::null_mut(),
        )
        .is_ok()
        {
            let chars = (cl_bytes as usize) / 2;
            String::from_utf16_lossy(&content_len_buf[..chars])
                .trim_matches('\0')
                .trim()
                .parse::<u64>()
                .ok()
        } else {
            None
        };

        if let Some(t) = total_len {
            if t > max_bytes {
                return Err(std::io::Error::other("response too large"));
            }
        }

        let mut downloaded: u64 = 0;
        let mut chunk = vec![0u8; 32 * 1024];
        loop {
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(h_req, &mut avail)
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            if avail == 0 {
                break;
            }
            let mut remaining = avail as usize;
            while remaining > 0 {
                let to_read = remaining.min(chunk.len()) as u32;
                let mut read: u32 = 0;
                WinHttpReadData(h_req, chunk.as_mut_ptr() as *mut _, to_read, &mut read)
                    .map_err(|e| std::io::Error::other(e.to_string()))?;
                if read == 0 {
                    break;
                }
                downloaded += read as u64;
                if downloaded > max_bytes {
                    return Err(std::io::Error::other("download limit exceeded"));
                }
                on_chunk(&chunk[..read as usize], total_len)?;
                remaining -= read as usize;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Native Windows CNG BCrypt SHA-256 hasher (zero external crypto crates)
// ---------------------------------------------------------------------------

struct Sha256Hasher {
    alg: BCRYPT_ALG_HANDLE,
    hash: BCRYPT_HASH_HANDLE,
}

impl Sha256Hasher {
    fn new() -> windows_core::Result<Self> {
        unsafe {
            let mut alg = BCRYPT_ALG_HANDLE::default();
            BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_SHA256_ALGORITHM,
                PCWSTR::null(),
                BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
            )
            .ok()?;
            let mut hash = BCRYPT_HASH_HANDLE::default();
            if let Err(e) = BCryptCreateHash(alg, &mut hash, None, None, 0).ok() {
                let _ = BCryptCloseAlgorithmProvider(alg, 0);
                return Err(e);
            }
            Ok(Self { alg, hash })
        }
    }

    fn update(&mut self, data: &[u8]) {
        if !data.is_empty() {
            unsafe {
                let _ = BCryptHashData(self.hash, data, 0);
            }
        }
    }

    fn finish_hex(self) -> windows_core::Result<String> {
        let mut digest = [0u8; 32];
        unsafe {
            BCryptFinishHash(self.hash, &mut digest, 0).ok()?;
        }
        let mut out = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut out, "{b:02x}");
        }
        Ok(out)
    }
}

impl Drop for Sha256Hasher {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.hash);
            let _ = BCryptCloseAlgorithmProvider(self.alg, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("v0.1.6", "0.1.5"));
        assert!(is_newer_version("v1.0.0", "0.9.9"));
        assert!(!is_newer_version("v0.1.5", "0.1.5"));
        assert!(!is_newer_version("v0.1.4", "0.1.5"));
        assert!(!is_newer_version("v0.1.5", "0.1.6"));
    }

    #[test]
    fn sha256_sum_parsing_and_bcrypt_work() {
        let sample = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824  luma-x64.exe\n\
                      aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa *luma-arm64.exe\n";
        assert_eq!(
            parse_sha256_for_file(sample, "luma-x64.exe").as_deref(),
            Some("2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824")
        );
        assert_eq!(
            parse_sha256_for_file(sample, "luma-arm64.exe").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        let mut h = Sha256Hasher::new().expect("BCrypt SHA-256 init failed");
        h.update(b"hel");
        h.update(b"lo");
        assert_eq!(
            h.finish_hex().unwrap(),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
