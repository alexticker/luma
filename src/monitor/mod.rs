pub mod ddcci;
pub mod gamma;
pub mod win32_display;
pub mod wmi;

use crate::config::AppConfig;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LUID, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub use win32_display::HdrState;

pub const WM_LUMA_MONITORS_UPDATED: u32 = 0x8000 + 10; // WM_APP + 10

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
    /// Normalized UI brightness 0..=100
    pub brightness: u32,
    pub raw_max: u32,
    pub hdr_state: HdrState,
    pub sdr_level: Option<u32>,
    /// True if currently controlling Windows SDR White Level instead of DDC/CI
    pub using_sdr: bool,
    pub contrast: Option<u32>,
    pub input_source: Option<u32>,
    pub min_remap: u32,
    pub max_remap: u32,
    pub hidden: bool,
}

impl MonitorSnapshot {
    pub fn backend_badge(&self) -> &'static str {
        if self.using_sdr {
            "HDR · SDR"
        } else {
            match self.backend {
                ControlBackend::DdcCi { .. } => "DDC/CI",
                ControlBackend::Wmi => "内置屏",
                ControlBackend::HdrSdr => "HDR · SDR",
                ControlBackend::SoftwareGamma => "软件调光",
                ControlBackend::None => "不支持",
            }
        }
    }

    pub fn is_controllable(&self) -> bool {
        self.using_sdr || !matches!(self.backend, ControlBackend::None)
    }
}

struct LiveMonitor {
    snapshot: MonitorSnapshot,
    handle: Option<HANDLE>,
    wmi_instance: Option<String>,
    adapter_id: LUID,
    target_id: u32,
    hw_min: u32,
    hw_max: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum PendingTarget {
    Brightness(String),
    SdrLevel(String),
    Contrast(String),
    InputSource(String),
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
                worker_loop(rx, snapshots_bg, hwnd_raw, initial_config);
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

    /// Optimistically updates the shared snapshot immediately for 160Hz zero-lag UI feedback
    /// while dispatching the hardware write to the coalescing background queue.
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

fn remap_to_hw(ui_pct: u32, min_remap: u32, max_remap: u32, hw_min: u32, hw_max: u32) -> u32 {
    let lo = min_remap.min(99) as f32;
    let hi = max_remap.max(min_remap + 1).min(100) as f32;
    let remapped_pct = lo + (ui_pct.min(100) as f32 / 100.0) * (hi - lo);
    let span = hw_max.saturating_sub(hw_min).max(1) as f32;
    let raw = hw_min as f32 + (remapped_pct / 100.0) * span;
    (raw.round() as u32).clamp(hw_min, hw_max)
}

fn hw_to_ui(raw: u32, min_remap: u32, max_remap: u32, hw_min: u32, hw_max: u32) -> u32 {
    let span = hw_max.saturating_sub(hw_min).max(1) as f32;
    let pct = ((raw.saturating_sub(hw_min)) as f32 / span) * 100.0;
    let lo = min_remap.min(99) as f32;
    let hi = max_remap.max(min_remap + 1).min(100) as f32;
    let ui = ((pct - lo) / (hi - lo)) * 100.0;
    (ui.round() as i32).clamp(0, 100) as u32
}

fn notify_ui(hwnd_raw: isize) {
    if hwnd_raw != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut _)),
                WM_LUMA_MONITORS_UPDATED,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn diagnose_displays(cfg: &AppConfig) -> Vec<MonitorSnapshot> {
    let (_pool, live) = discover_monitors(cfg, &HashMap::new());
    live.into_iter().map(|m| m.snapshot).collect()
}

fn discover_monitors(
    cfg: &AppConfig,
    prev_sdr_toggles: &HashMap<String, bool>,
) -> (ddcci::PhysicalMonitorPool, Vec<LiveMonitor>) {
    let targets = win32_display::query_active_displays();
    let pool = ddcci::PhysicalMonitorPool::enumerate();
    let has_internal = targets.iter().any(|t| t.is_internal);
    let wmi_info = if has_internal {
        wmi::get_internal_brightness()
    } else {
        None
    };

    let mut live_list = Vec::new();
    let mut used_slots = vec![false; pool.slots.len()];

    for (idx, tgt) in targets.iter().enumerate() {
        let ov = cfg.override_for(&tgt.stable_key);
        let slot_idx = pool
            .slots
            .iter()
            .enumerate()
            .find(|(i, s)| !used_slots[*i] && s.gdi_name.eq_ignore_ascii_case(&tgt.gdi_name))
            .map(|(i, _)| i);

        let (handle, is_primary, slot_desc) = if let Some(si) = slot_idx {
            used_slots[si] = true;
            let s = &pool.slots[si];
            (Some(s.handle), s.is_primary, s.description.clone())
        } else {
            (None, idx == 0, String::new())
        };

        let original_name = if !tgt.friendly_name.is_empty() {
            tgt.friendly_name.clone()
        } else if !slot_desc.is_empty() && slot_desc != "Generic PnP Monitor" {
            slot_desc
        } else {
            format!("显示器 {}", idx + 1)
        };
        let display_name = ov
            .custom_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| original_name.clone());

        let mut backend = ControlBackend::None;
        let mut hw_min = 0u32;
        let mut hw_max = 100u32;
        let mut raw_cur = 50u32;
        let mut wmi_instance = None;
        let mut contrast = None;
        let mut input_source = None;

        // 1. Internal panel -> native COM WMI
        if tgt.is_internal {
            if let Some(ref wi) = wmi_info {
                backend = ControlBackend::Wmi;
                raw_cur = wi.brightness;
                wmi_instance = Some(wi.instance_name.clone());
            }
        }

        // 2. External monitor -> DDC/CI (low-level VCP first, high-level fallback)
        if matches!(backend, ControlBackend::None) && !ov.disable_ddcci {
            if let Some(h) = handle {
                if let Some((vcp_code, cur, max)) =
                    ddcci::probe_brightness_vcp(h, &tgt.model_code, ov.custom_vcp)
                {
                    backend = ControlBackend::DdcCi {
                        vcp_code,
                        high_level: false,
                    };
                    raw_cur = cur;
                    hw_max = max.max(1);
                } else if let Some((min, cur, max)) = ddcci::get_high_level_brightness(h) {
                    backend = ControlBackend::DdcCi {
                        vcp_code: ddcci::VCP_LUMINANCE,
                        high_level: true,
                    };
                    hw_min = min;
                    raw_cur = cur;
                    hw_max = max;
                }

                // Optional extra VCP features when requested
                if matches!(backend, ControlBackend::DdcCi { .. }) {
                    if cfg.show_contrast {
                        if let Ok((c_cur, c_max)) = ddcci::get_vcp_with_retry(h, ddcci::VCP_CONTRAST)
                        {
                            let pct = ((c_cur as f32 / c_max.max(1) as f32) * 100.0).round() as u32;
                            contrast = Some(pct.min(100));
                        }
                    }
                    if cfg.show_input_source {
                        if let Ok((in_cur, _)) =
                            ddcci::get_vcp_with_retry(h, ddcci::VCP_INPUT_SOURCE)
                        {
                            input_source = Some(in_cur & 0xFF);
                        }
                    }
                }
            }
        }

        // 3. HDR active & SDR White Level available
        let hdr_active = tgt.hdr_state == HdrState::Active;
        let user_pref_sdr = prev_sdr_toggles
            .get(&tgt.stable_key)
            .copied()
            .unwrap_or(cfg.hdr_sdr_control && ov.use_sdr_when_hdr);
        let using_sdr = hdr_active && tgt.sdr_level_pct.is_some() && user_pref_sdr;

        if matches!(backend, ControlBackend::None) && hdr_active && tgt.sdr_level_pct.is_some() {
            backend = ControlBackend::HdrSdr;
            raw_cur = tgt.sdr_level_pct.unwrap_or(50);
        }

        // 4. Optional Software Gamma fallback (only when hardware DDC/CI/WMI unavailable & not HDR)
        if matches!(backend, ControlBackend::None) && cfg.software_gamma_fallback && !hdr_active {
            if let Some(g) = gamma::get_gamma_brightness(&tgt.gdi_name) {
                backend = ControlBackend::SoftwareGamma;
                raw_cur = g;
                hw_min = gamma::SOFTWARE_BRIGHTNESS_MIN;
                hw_max = 100;
            }
        }

        let brightness = if using_sdr {
            tgt.sdr_level_pct.unwrap_or(50)
        } else {
            hw_to_ui(raw_cur, ov.min_brightness, ov.max_brightness, hw_min, hw_max)
        };

        let snapshot = MonitorSnapshot {
            key: tgt.stable_key.clone(),
            model_code: tgt.model_code.clone(),
            gdi_name: tgt.gdi_name.clone(),
            display_name,
            original_name,
            is_primary,
            is_internal: tgt.is_internal,
            backend,
            brightness,
            raw_max: hw_max,
            hdr_state: tgt.hdr_state,
            sdr_level: tgt.sdr_level_pct,
            using_sdr,
            contrast,
            input_source,
            min_remap: ov.min_brightness,
            max_remap: ov.max_brightness,
            hidden: ov.hidden,
        };

        live_list.push(LiveMonitor {
            snapshot,
            handle,
            wmi_instance,
            adapter_id: tgt.adapter_id,
            target_id: tgt.target_id,
            hw_min,
            hw_max,
        });
    }

    // Sort primary display first, then by GDI name
    live_list.sort_by(|a, b| {
        b.snapshot
            .is_primary
            .cmp(&a.snapshot.is_primary)
            .then_with(|| a.snapshot.gdi_name.cmp(&b.snapshot.gdi_name))
    });

    (pool, live_list)
}

fn worker_loop(
    rx: mpsc::Receiver<MonitorCommand>,
    snapshots: Arc<Mutex<Vec<MonitorSnapshot>>>,
    hwnd_raw: isize,
    mut cfg: AppConfig,
) {
    let mut sdr_toggles: HashMap<String, bool> = HashMap::new();
    let (mut _pool, mut live) = discover_monitors(&cfg, &sdr_toggles);
    publish_snapshots(&live, &snapshots, hwnd_raw);

    // Coalescing write queue: latest target value wins + 45ms throttle per hardware bus!
    let mut pending: HashMap<PendingTarget, u32> = HashMap::new();
    let mut last_write = Instant::now() - Duration::from_secs(1);
    let mut debounced_refresh_at: Option<Instant> = None;

    loop {
        let timeout = if !pending.is_empty() {
            let elapsed = last_write.elapsed();
            if elapsed >= Duration::from_millis(45) {
                Duration::from_millis(0)
            } else {
                Duration::from_millis(45) - elapsed
            }
        } else if let Some(deadline) = debounced_refresh_at {
            deadline.saturating_duration_since(Instant::now())
        } else {
            Duration::from_millis(500)
        };

        match rx.recv_timeout(timeout) {
            Ok(cmd) => {
                if !handle_cmd(
                    cmd,
                    &mut cfg,
                    &mut _pool,
                    &mut live,
                    &mut sdr_toggles,
                    &mut pending,
                    &mut debounced_refresh_at,
                    &snapshots,
                    hwnd_raw,
                ) {
                    break;
                }
                // Drain any burst of queued commands immediately for instant coalescing
                while let Ok(more) = rx.try_recv() {
                    if !handle_cmd(
                        more,
                        &mut cfg,
                        &mut _pool,
                        &mut live,
                        &mut sdr_toggles,
                        &mut pending,
                        &mut debounced_refresh_at,
                        &snapshots,
                        hwnd_raw,
                    ) {
                        return;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        // Handle debounced wake/hotplug refresh
        if let Some(deadline) = debounced_refresh_at {
            if Instant::now() >= deadline {
                debounced_refresh_at = None;
                let (new_pool, new_live) = discover_monitors(&cfg, &sdr_toggles);
                _pool = new_pool;
                live = new_live;
                publish_snapshots(&live, &snapshots, hwnd_raw);
            }
        }

        // Flush coalesced hardware writes at <= ~22Hz (45ms interval) so I2C never jams
        if !pending.is_empty() && last_write.elapsed() >= Duration::from_millis(45) {
            let batch: Vec<(PendingTarget, u32)> = pending.drain().collect();
            let mut need_re_enum = false;
            for (target, val) in batch {
                if apply_hardware_write(&mut live, &target, val) {
                    need_re_enum = true;
                }
            }
            last_write = Instant::now();
            if need_re_enum {
                debounced_refresh_at = Some(Instant::now() + Duration::from_millis(400));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_cmd(
    cmd: MonitorCommand,
    cfg: &mut AppConfig,
    pool: &mut ddcci::PhysicalMonitorPool,
    live: &mut Vec<LiveMonitor>,
    sdr_toggles: &mut HashMap<String, bool>,
    pending: &mut HashMap<PendingTarget, u32>,
    debounced_refresh_at: &mut Option<Instant>,
    snapshots: &Arc<Mutex<Vec<MonitorSnapshot>>>,
    hwnd_raw: isize,
) -> bool {
    match cmd {
        MonitorCommand::Shutdown => return false,
        MonitorCommand::Refresh => {
            *debounced_refresh_at = None;
            let (new_pool, new_live) = discover_monitors(cfg, sdr_toggles);
            *pool = new_pool;
            *live = new_live;
            publish_snapshots(live, snapshots, hwnd_raw);
        }
        MonitorCommand::RefreshDebounced(ms) => {
            *debounced_refresh_at = Some(Instant::now() + Duration::from_millis(ms));
        }
        MonitorCommand::SetBrightness { key, percent } => {
            let pct = percent.min(100);
            if let Some(mon) = live.iter_mut().find(|m| m.snapshot.key == key) {
                mon.snapshot.brightness = pct;
                if mon.snapshot.using_sdr {
                    mon.snapshot.sdr_level = Some(pct);
                    pending.insert(PendingTarget::SdrLevel(key), pct);
                } else {
                    pending.insert(PendingTarget::Brightness(key), pct);
                }
            }
        }
        MonitorCommand::OffsetAll { delta } => {
            for mon in live.iter_mut() {
                if mon.snapshot.hidden || !mon.snapshot.is_controllable() {
                    continue;
                }
                let next = (mon.snapshot.brightness as i32 + delta).clamp(0, 100) as u32;
                mon.snapshot.brightness = next;
                let key = mon.snapshot.key.clone();
                if mon.snapshot.using_sdr {
                    mon.snapshot.sdr_level = Some(next);
                    pending.insert(PendingTarget::SdrLevel(key), next);
                } else {
                    pending.insert(PendingTarget::Brightness(key), next);
                }
            }
            publish_snapshots(live, snapshots, hwnd_raw);
        }
        MonitorCommand::SetContrast { key, percent } => {
            let pct = percent.min(100);
            if let Some(mon) = live.iter_mut().find(|m| m.snapshot.key == key) {
                mon.snapshot.contrast = Some(pct);
                pending.insert(PendingTarget::Contrast(key), pct);
            }
        }
        MonitorCommand::SetInputSource { key, code } => {
            if let Some(mon) = live.iter_mut().find(|m| m.snapshot.key == key) {
                mon.snapshot.input_source = Some(code);
                pending.insert(PendingTarget::InputSource(key), code);
            }
        }
        MonitorCommand::ToggleSdrMode { key } => {
            if let Some(mon) = live.iter_mut().find(|m| m.snapshot.key == key) {
                if mon.snapshot.hdr_state == HdrState::Active && mon.snapshot.sdr_level.is_some() {
                    let next_sdr = !mon.snapshot.using_sdr;
                    sdr_toggles.insert(key.clone(), next_sdr);
                    mon.snapshot.using_sdr = next_sdr;
                    if next_sdr {
                        if let Some(sdr) =
                            win32_display::query_sdr_white_level(mon.adapter_id, mon.target_id)
                        {
                            mon.snapshot.sdr_level = Some(sdr);
                            mon.snapshot.brightness = sdr;
                        }
                    } else if let (Some(h), ControlBackend::DdcCi { vcp_code, .. }) =
                        (mon.handle, mon.snapshot.backend)
                    {
                        if let Ok((cur, max)) = ddcci::get_vcp_with_retry(h, vcp_code) {
                            mon.hw_max = max.max(1);
                            mon.snapshot.brightness = hw_to_ui(
                                cur,
                                mon.snapshot.min_remap,
                                mon.snapshot.max_remap,
                                mon.hw_min,
                                mon.hw_max,
                            );
                        }
                    }
                    publish_snapshots(live, snapshots, hwnd_raw);
                }
            }
        }
        MonitorCommand::UpdateConfig(new_cfg) => {
            let had_gamma = cfg.software_gamma_fallback;
            *cfg = new_cfg;
            // Restore gamma ramps cleanly if user turned off software fallback
            if had_gamma && !cfg.software_gamma_fallback {
                for mon in live.iter() {
                    if matches!(mon.snapshot.backend, ControlBackend::SoftwareGamma) {
                        gamma::set_gamma_brightness(&mon.snapshot.gdi_name, 100);
                    }
                }
            }
            let (new_pool, new_live) = discover_monitors(cfg, sdr_toggles);
            *pool = new_pool;
            *live = new_live;
            publish_snapshots(live, snapshots, hwnd_raw);
        }
        MonitorCommand::TurnOffDisplays => {
            ddcci::turn_off_displays();
        }
    }
    true
}

/// Executes a single hardware write. Returns `true` if a stale handle error suggests re-enumeration.
fn apply_hardware_write(live: &mut [LiveMonitor], target: &PendingTarget, value: u32) -> bool {
    match target {
        PendingTarget::SdrLevel(key) => {
            if let Some(mon) = live.iter().find(|m| &m.snapshot.key == key) {
                win32_display::set_sdr_white_level(mon.adapter_id, mon.target_id, value);
            }
            false
        }
        PendingTarget::Brightness(key) => {
            let Some(mon) = live.iter().find(|m| &m.snapshot.key == key) else {
                return false;
            };
            match mon.snapshot.backend {
                ControlBackend::DdcCi {
                    vcp_code,
                    high_level,
                } => {
                    if let Some(h) = mon.handle {
                        let hw_val = remap_to_hw(
                            value,
                            mon.snapshot.min_remap,
                            mon.snapshot.max_remap,
                            mon.hw_min,
                            mon.hw_max,
                        );
                        if high_level {
                            let _ = ddcci::set_high_level_brightness(h, hw_val);
                        } else if let Err(err) = ddcci::set_vcp_with_retry(h, vcp_code, hw_val) {
                            return ddcci::is_stale_handle_error(err);
                        }
                    }
                }
                ControlBackend::Wmi => {
                    if let Some(ref inst) = mon.wmi_instance {
                        let hw_val = remap_to_hw(
                            value,
                            mon.snapshot.min_remap,
                            mon.snapshot.max_remap,
                            0,
                            100,
                        );
                        wmi::set_internal_brightness(inst, hw_val);
                    }
                }
                ControlBackend::HdrSdr => {
                    win32_display::set_sdr_white_level(mon.adapter_id, mon.target_id, value);
                }
                ControlBackend::SoftwareGamma => {
                    gamma::set_gamma_brightness(&mon.snapshot.gdi_name, value);
                }
                ControlBackend::None => {}
            }
            false
        }
        PendingTarget::Contrast(key) => {
            if let Some(mon) = live.iter().find(|m| &m.snapshot.key == key) {
                if let Some(h) = mon.handle {
                    if let Err(err) = ddcci::set_vcp_with_retry(h, ddcci::VCP_CONTRAST, value) {
                        return ddcci::is_stale_handle_error(err);
                    }
                }
            }
            false
        }
        PendingTarget::InputSource(key) => {
            if let Some(mon) = live.iter().find(|m| &m.snapshot.key == key) {
                if let Some(h) = mon.handle {
                    if let Err(err) = ddcci::set_vcp_with_retry(h, ddcci::VCP_INPUT_SOURCE, value) {
                        return ddcci::is_stale_handle_error(err);
                    }
                }
            }
            false
        }
    }
}

fn publish_snapshots(
    live: &[LiveMonitor],
    snapshots: &Arc<Mutex<Vec<MonitorSnapshot>>>,
    hwnd_raw: isize,
) {
    let list: Vec<MonitorSnapshot> = live.iter().map(|m| m.snapshot.clone()).collect();
    if let Ok(mut guard) = snapshots.lock() {
        *guard = list;
    }
    notify_ui(hwnd_raw);
}
