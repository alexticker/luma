//! Self-updater speaking the `nsh-updater` `latest.json` manifest protocol over WinHTTP,
//! verifying SHA-256 via Windows CNG (`bcrypt.dll`) and restarting cleanly via `nsh_core::restart`.
mod http;
mod install;
pub use install::clean_leftovers;

use serde::Deserialize;
use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
    thread,
};
use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS,
    BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData, BCryptOpenAlgorithmProvider,
};
use windows_core::PCWSTR;

pub const APP_ID: &str = "com.alexticker.luma";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};
const PLATFORM: &str = if cfg!(target_arch = "aarch64") {
    "windows-aarch64"
} else {
    "windows-x86_64"
};
const MANIFEST_LIMIT: usize = 512 * 1024;
const BINARY_LIMIT: u64 = 64 * 1024 * 1024;
const RELEASE_BASE: &str = "https://github.com/alexticker/luma/releases/latest/download/";
const MANIFEST_URL: &str =
    "https://github.com/alexticker/luma/releases/latest/download/latest.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Network,
    RateLimit,
    Missing,
    Invalid,
    Checksum,
    Install,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub version: String,
    #[allow(dead_code)]
    pub notes: Option<String>,
    url: String,
    sha256: String,
    size: Option<u64>,
}

impl Package {
    pub fn preview(version: &str) -> Self {
        Self {
            version: version.to_string(),
            notes: None,
            url: String::new(),
            sha256: String::new(),
            size: None,
        }
    }

    pub fn display_tag(&self) -> String {
        if self.version.starts_with('v') {
            self.version.clone()
        } else {
            format!("v{}", self.version)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Unpublished,
    Available(Package),
    Downloading(u8),
    Failed(Error),
}

pub enum UpdateEvent {
    State(State),
    Installed,
}

#[derive(Deserialize)]
struct Manifest {
    id: String,
    version: String,
    #[serde(default)]
    notes: Option<String>,
    platforms: HashMap<String, PlatformAsset>,
}

#[derive(Deserialize)]
struct PlatformAsset {
    url: String,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

fn parse_stable_semver(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.strip_prefix('v').unwrap_or(v);
    let mut parts = v.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn resolve_asset_url(raw: &str) -> Result<String, Error> {
    let url = raw.trim();
    if url.is_empty() {
        return Err(Error::Invalid);
    }
    if url.contains("://") {
        if url.starts_with("https://") {
            Ok(url.to_owned())
        } else {
            Err(Error::Invalid)
        }
    } else if url.starts_with('/') || url.contains("..") {
        Err(Error::Invalid)
    } else {
        Ok(format!("{RELEASE_BASE}{url}"))
    }
}

fn check_manifest(current_version: &str, manifest: &[u8], platform: &str) -> Result<State, Error> {
    let parsed: Manifest = serde_json::from_slice(manifest).map_err(|_| Error::Invalid)?;
    if parsed.id != APP_ID {
        return Err(Error::Invalid);
    }
    let current = parse_stable_semver(current_version).ok_or(Error::Invalid)?;
    let remote = parse_stable_semver(&parsed.version).ok_or(Error::Invalid)?;
    if remote <= current {
        return Ok(State::Current);
    }
    let Some(asset) = parsed.platforms.get(platform) else {
        return Ok(State::Current);
    };
    let url = resolve_asset_url(&asset.url)?;
    let sha256 = asset
        .sha256
        .as_deref()
        .map(str::trim)
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(Error::Checksum)?
        .to_ascii_lowercase();
    if let Some(size) = asset.size
        && !(65536..=BINARY_LIMIT).contains(&size)
    {
        return Err(Error::Invalid);
    }
    Ok(State::Available(Package {
        version: parsed.version,
        notes: parsed.notes,
        url,
        sha256,
        size: asset.size,
    }))
}

/// Streaming SHA-256 verifier backed by Windows CNG (`bcrypt.dll`) — zero crypto crate bloat.
struct DownloadVerifier {
    alg: BCRYPT_ALG_HANDLE,
    hash: BCRYPT_HASH_HANDLE,
    expected_sha256: String,
    expected_size: Option<u64>,
    received: u64,
}

impl DownloadVerifier {
    fn new(expected_sha256: &str, expected_size: Option<u64>) -> Result<Self, Error> {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let mut hash = BCRYPT_HASH_HANDLE::default();
        unsafe {
            BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_SHA256_ALGORITHM,
                PCWSTR::null(),
                BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
            )
            .ok()
            .map_err(|_| Error::Checksum)?;
            if BCryptCreateHash(alg, &mut hash, None, None, 0).is_err() {
                let _ = BCryptCloseAlgorithmProvider(alg, 0);
                return Err(Error::Checksum);
            }
        }
        Ok(Self {
            alg,
            hash,
            expected_sha256: expected_sha256.to_ascii_lowercase(),
            expected_size,
            received: 0,
        })
    }

    fn update(&mut self, chunk: &[u8]) -> Result<u64, Error> {
        self.received = self.received.saturating_add(chunk.len() as u64);
        if let Some(limit) = self.expected_size
            && self.received > limit
        {
            return Err(Error::Checksum);
        }
        unsafe {
            BCryptHashData(self.hash, chunk, 0)
                .ok()
                .map_err(|_| Error::Checksum)?;
        }
        Ok(self.received)
    }

    fn finish(self) -> Result<(), Error> {
        if let Some(expected) = self.expected_size
            && self.received != expected
        {
            return Err(Error::Checksum);
        }
        let mut digest = [0u8; 32];
        unsafe {
            BCryptFinishHash(self.hash, &mut digest, 0)
                .ok()
                .map_err(|_| Error::Checksum)?;
        }
        let mut hex = String::with_capacity(64);
        for b in digest {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            hex.push(HEX[(b >> 4) as usize] as char);
            hex.push(HEX[(b & 0x0f) as usize] as char);
        }
        if hex == self.expected_sha256 {
            Ok(())
        } else {
            Err(Error::Checksum)
        }
    }
}

impl Drop for DownloadVerifier {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.hash);
            let _ = BCryptCloseAlgorithmProvider(self.alg, 0);
        }
    }
}

fn check() -> Result<State, Error> {
    let manifest = match http::get_https(MANIFEST_URL, MANIFEST_LIMIT) {
        Ok(bytes) => bytes,
        Err(Error::Missing) => return Ok(State::Unpublished),
        Err(e) => return Err(e),
    };
    check_manifest(VERSION, &manifest, PLATFORM)
}

fn download_verified(pkg: &Package, mut progress: impl FnMut(u8)) -> Result<Vec<u8>, Error> {
    let cap = pkg.size.unwrap_or(BINARY_LIMIT).min(BINARY_LIMIT);
    let mut verifier = DownloadVerifier::new(&pkg.sha256, pkg.size)?;
    let mut bytes = Vec::with_capacity(pkg.size.unwrap_or(0).min(16 * 1024 * 1024) as usize);
    let mut last_pct = 0u8;

    http::stream_https(&pkg.url, |chunk| {
        let received = verifier.update(chunk)?;
        if received > cap {
            return Err(Error::Invalid);
        }
        bytes.extend_from_slice(chunk);
        if let Some(total) = pkg.size
            && total > 0
        {
            let pct = ((received.saturating_mul(100)) / total).min(100) as u8;
            if pct != last_pct {
                progress(pct);
                last_pct = pct;
            }
        }
        Ok(())
    })?;

    verifier.finish()?;
    Ok(bytes)
}

/// Minimal thread-safe async channel that wakes NSH's single-threaded executor directly.
struct QueueInner<T> {
    items: VecDeque<T>,
    closed: bool,
    waker: Option<Waker>,
}

pub struct AsyncRx<T>(Arc<Mutex<QueueInner<T>>>);

impl<T> AsyncRx<T> {
    pub fn next(&self) -> impl Future<Output = Option<T>> + '_ {
        struct NextFut<'a, T>(&'a Arc<Mutex<QueueInner<T>>>);
        impl<T> Future for NextFut<'_, T> {
            type Output = Option<T>;
            fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
                let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(item) = g.items.pop_front() {
                    Poll::Ready(Some(item))
                } else if g.closed {
                    Poll::Ready(None)
                } else {
                    g.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }
        NextFut(&self.0)
    }
}

fn async_channel<T: Send + 'static>() -> (
    impl Fn(T) + Send + 'static,
    impl FnOnce() + Send + 'static,
    AsyncRx<T>,
) {
    let inner = Arc::new(Mutex::new(QueueInner {
        items: VecDeque::new(),
        closed: false,
        waker: None,
    }));
    let tx_inner = inner.clone();
    let close_inner = inner.clone();
    let send = move |val: T| {
        let waker = {
            let mut g = tx_inner.lock().unwrap_or_else(|e| e.into_inner());
            g.items.push_back(val);
            g.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    };
    let close = move || {
        let waker = {
            let mut g = close_inner.lock().unwrap_or_else(|e| e.into_inner());
            g.closed = true;
            g.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    };
    (send, close, AsyncRx(inner))
}

/// Spawns a background update check or download+install job.
pub fn spawn_job(package: Option<Package>, automatic: bool) -> AsyncRx<UpdateEvent> {
    let (send, close, rx) = async_channel();
    let res = thread::Builder::new()
        .name("luma-update".into())
        .spawn(move || {
            if let Some(pkg) = package {
                match download_verified(&pkg, |pct| {
                    send(UpdateEvent::State(State::Downloading(pct)))
                }) {
                    Ok(bytes) => {
                        if install::install_verified(APP_ID, &bytes).is_ok() {
                            send(UpdateEvent::Installed);
                        } else {
                            send(UpdateEvent::State(State::Failed(Error::Install)));
                        }
                    }
                    Err(e) => send(UpdateEvent::State(State::Failed(e))),
                }
            } else {
                match check() {
                    Ok(st) => send(UpdateEvent::State(st)),
                    Err(e) => send(UpdateEvent::State(if automatic {
                        State::Idle
                    } else {
                        State::Failed(e)
                    })),
                }
            }
            close();
        });
    if res.is_err() {
        let (s2, c2, rx2) = async_channel();
        s2(UpdateEvent::State(State::Failed(Error::Network)));
        c2();
        return rx2;
    }
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha256_hex(data: &[u8]) -> String {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let mut hash = BCRYPT_HASH_HANDLE::default();
        let mut digest = [0u8; 32];
        unsafe {
            BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_SHA256_ALGORITHM,
                PCWSTR::null(),
                BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
            )
            .ok()
            .unwrap();
            BCryptCreateHash(alg, &mut hash, None, None, 0)
                .ok()
                .unwrap();
            BCryptHashData(hash, data, 0).ok().unwrap();
            BCryptFinishHash(hash, &mut digest, 0).ok().unwrap();
            let _ = BCryptDestroyHash(hash);
            let _ = BCryptCloseAlgorithmProvider(alg, 0);
        }
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn sample_manifest(version: &str, platform: &str, url: &str, sha256: Option<&str>) -> Vec<u8> {
        let mut entry = serde_json::json!({
            "url": url,
            "size": 100_000,
        });
        if let Some(hash) = sha256 {
            entry["sha256"] = serde_json::Value::String(hash.to_owned());
        }
        serde_json::to_vec(&serde_json::json!({
            "id": APP_ID,
            "version": version,
            "platforms": { platform: entry }
        }))
        .unwrap()
    }

    #[test]
    fn config_points_at_github_latest_json_without_api_rate_limit() {
        assert_eq!(
            MANIFEST_URL,
            "https://github.com/alexticker/luma/releases/latest/download/latest.json"
        );
    }

    #[test]
    fn ignores_same_version_and_missing_platform() {
        let hash = sha256_hex(b"payload");
        let same = sample_manifest(VERSION, "windows-x86_64", "luma-x64.exe", Some(&hash));
        assert_eq!(
            check_manifest(VERSION, &same, "windows-x86_64"),
            Ok(State::Current)
        );
        let newer = sample_manifest("99.0.0", "windows-x86_64", "luma-x64.exe", Some(&hash));
        assert_eq!(
            check_manifest(VERSION, &newer, "windows-aarch64"),
            Ok(State::Current)
        );
        let found = check_manifest(VERSION, &newer, "windows-x86_64").unwrap();
        assert!(matches!(found, State::Available(pkg) if pkg.display_tag() == "v99.0.0"));
    }

    #[test]
    fn requires_sha256_and_https_urls() {
        let missing_hash = sample_manifest("99.0.0", "windows-x86_64", "luma-x64.exe", None);
        assert_eq!(
            check_manifest(VERSION, &missing_hash, "windows-x86_64"),
            Err(Error::Checksum)
        );
        let plain_http = sample_manifest(
            "99.0.0",
            "windows-x86_64",
            "http://example.com/luma-x64.exe",
            Some(&sha256_hex(b"x")),
        );
        assert_eq!(
            check_manifest(VERSION, &plain_http, "windows-x86_64"),
            Err(Error::Invalid)
        );
    }

    #[test]
    fn download_verifier_rejects_tampering_and_truncation() {
        let data = b"MZ-example-payload";
        let hash = sha256_hex(data);

        let mut ok = DownloadVerifier::new(&hash, Some(data.len() as u64)).unwrap();
        ok.update(data).unwrap();
        assert!(ok.finish().is_ok());

        let mut tampered = DownloadVerifier::new(&hash, Some(data.len() as u64)).unwrap();
        tampered.update(b"MZ-Example-payload").unwrap();
        assert!(tampered.finish().is_err());

        let mut truncated = DownloadVerifier::new(&hash, Some((data.len() + 1) as u64)).unwrap();
        truncated.update(data).unwrap();
        assert!(truncated.finish().is_err());
    }
}
