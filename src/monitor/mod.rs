pub mod ddcci;
mod discovery;
pub mod gamma;
pub mod win32_display;
pub mod wmi;
mod worker;

use crate::config::AppConfig;
use crate::i18n::{EN_US, Strings};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

pub use win32_display::HdrState;

pub const WM_LUMA_MONITORS_UPDATED: u32 = 0x8000 + 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlBackend {
    DdcCi { vcp_code: u8, high_level: bool },
    Wmi,
    HdrSdr,
    SoftwareGamma,
    None,
}

#[derive(Debug, Clone)]
pub struct MonitorSnapshot {
    pub key: String,
    pub model_code: String,
    pub gdi_name: String,
    pub display_name: String,
    pub original_name: String,
    pub is_primary: bool,
    pub is_internal: bool,
    pub backend: ControlBackend,
    pub brightness: u32,
    pub raw_max: u32,
    pub hdr_state: HdrState,
    pub sdr_level: Option<u32>,
    pub using_sdr: bool,
    pub contrast: Option<u32>,
    pub input_source: Option<u32>,
    pub min_remap: u32,
    pub max_remap: u32,
    pub hidden: bool,
}

impl MonitorSnapshot {
    pub fn backend_badge(&self) -> &'static str {
        self.backend_badge_i18n(&EN_US)
    }

    pub fn backend_badge_i18n(&self, s: &Strings) -> &'static str {
        if self.using_sdr {
            "HDR · SDR"
        } else {
            match self.backend {
                ControlBackend::DdcCi { .. } => "DDC/CI",
                ControlBackend::Wmi => s.backend_internal,
                ControlBackend::HdrSdr => "HDR · SDR",
                ControlBackend::SoftwareGamma => s.backend_software,
                ControlBackend::None => s.backend_unsupported,
            }
        }
    }

    pub fn is_controllable(&self) -> bool {
        self.using_sdr || !matches!(self.backend, ControlBackend::None)
    }
}

pub enum MonitorCommand {
    Refresh,
    RefreshDebounced(u64),
    SetBrightness { key: String, percent: u32 },
    OffsetAll { delta: i32 },
    SetContrast { key: String, percent: u32 },
    SetInputSource { key: String, code: u32 },
    ToggleSdrMode { key: String },
    UpdateConfig(AppConfig),
    TurnOffDisplays,
    Shutdown,
}

pub struct MonitorManager {
    tx: mpsc::Sender<MonitorCommand>,
    snapshots: Arc<Mutex<Vec<MonitorSnapshot>>>,
}

impl MonitorManager {
    pub fn spawn(notify_hwnd: HWND, initial_config: AppConfig) -> Self {
        let (tx, rx) = mpsc::channel::<MonitorCommand>();
        let snapshots = Arc::new(Mutex::new(Vec::new()));
        let snapshots_bg = Arc::clone(&snapshots);
        let hwnd_raw = notify_hwnd.0 as isize;

        thread::Builder::new()
            .name("luma-monitor-worker".to_string())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                worker::worker_loop(rx, snapshots_bg, hwnd_raw, initial_config);
                unsafe {
                    CoUninitialize();
                }
            })
            .expect("Failed to spawn Luma monitor worker thread");

        Self { tx, snapshots }
    }

    pub fn snapshots(&self) -> Vec<MonitorSnapshot> {
        self.snapshots
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn visible_snapshots(&self) -> Vec<MonitorSnapshot> {
        self.snapshots()
            .into_iter()
            .filter(|m| !m.hidden)
            .collect()
    }

    pub fn primary_brightness(&self) -> u32 {
        let list = self.visible_snapshots();
        if let Some(m) = list.iter().find(|m| m.is_primary && m.is_controllable()) {
            return m.brightness;
        }
        if let Some(m) = list.iter().find(|m| m.is_controllable()) {
            return m.brightness;
        }
        50
    }

    pub fn send(&self, cmd: MonitorCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn set_brightness_optimistic(&self, key: &str, percent: u32, linked: bool) {
        let pct = percent.min(100);
        let mut to_send: Vec<(String, u32)> = Vec::new();
        if let Ok(mut list) = self.snapshots.lock() {
            if linked {
                let delta = list
                    .iter()
                    .find(|m| m.key == key)
                    .map(|m| pct as i32 - m.brightness as i32)
                    .unwrap_or(0);
                for m in list.iter_mut() {
                    if m.hidden || !m.is_controllable() {
                        continue;
                    }
                    let next = if m.key == key {
                        pct
                    } else {
                        (m.brightness as i32 + delta).clamp(0, 100) as u32
                    };
                    m.brightness = next;
                    if m.using_sdr {
                        m.sdr_level = Some(next);
                    }
                    to_send.push((m.key.clone(), next));
                }
            } else if let Some(m) = list.iter_mut().find(|m| m.key == key) {
                m.brightness = pct;
                if m.using_sdr {
                    m.sdr_level = Some(pct);
                }
                to_send.push((m.key.clone(), pct));
            }
        }
        for (k, val) in to_send {
            let _ = self.tx.send(MonitorCommand::SetBrightness {
                key: k,
                percent: val,
            });
        }
    }

    pub fn set_contrast_optimistic(&self, key: &str, percent: u32) {
        let pct = percent.min(100);
        if let Ok(mut list) = self.snapshots.lock() {
            if let Some(m) = list.iter_mut().find(|m| m.key == key) {
                m.contrast = Some(pct);
            }
        }
        let _ = self.tx.send(MonitorCommand::SetContrast {
            key: key.to_string(),
            percent: pct,
        });
    }

    pub fn set_input_optimistic(&self, key: &str, code: u32) {
        if let Ok(mut list) = self.snapshots.lock() {
            if let Some(m) = list.iter_mut().find(|m| m.key == key) {
                m.input_source = Some(code);
            }
        }
        let _ = self.tx.send(MonitorCommand::SetInputSource {
            key: key.to_string(),
            code,
        });
    }

    pub fn offset_all_optimistic(&self, delta: i32) -> u32 {
        let mut primary_after = 50;
        if let Ok(mut list) = self.snapshots.lock() {
            for m in list.iter_mut() {
                if m.hidden || !m.is_controllable() {
                    continue;
                }
                let next = (m.brightness as i32 + delta).clamp(0, 100) as u32;
                m.brightness = next;
                if m.using_sdr {
                    m.sdr_level = Some(next);
                }
            }
            if let Some(p) = list
                .iter()
                .find(|m| !m.hidden && m.is_primary && m.is_controllable())
                .or_else(|| list.iter().find(|m| !m.hidden && m.is_controllable()))
            {
                primary_after = p.brightness;
            }
        }
        let _ = self.tx.send(MonitorCommand::OffsetAll { delta });
        primary_after
    }
}

pub fn diagnose_displays(cfg: &AppConfig) -> Vec<MonitorSnapshot> {
    let (_pool, live) = discovery::discover_monitors(cfg, &HashMap::new());
    live.into_iter().map(|m| m.snapshot).collect()
}
