use super::discovery::{LiveMonitor, discover_monitors, remap_to_hw};
use super::{
    ControlBackend, HdrState, MonitorCommand, MonitorSnapshot, WM_LUMA_MONITORS_UPDATED, ddcci,
    gamma, win32_display, wmi,
};
use crate::config::AppConfig;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum PendingTarget {
    Brightness(String),
    SdrLevel(String),
    Contrast(String),
}

fn config_affects_monitors(old: &AppConfig, new: &AppConfig) -> bool {
    old.hdr_sdr_control != new.hdr_sdr_control
        || old.software_gamma_fallback != new.software_gamma_fallback
        || old.show_contrast != new.show_contrast
        || old.show_input_source != new.show_input_source
        || old.monitor_overrides != new.monitor_overrides
}

fn flush_pending_writes(live: &mut [LiveMonitor], pending: &mut HashMap<PendingTarget, u32>) -> bool {
    let batch: Vec<(PendingTarget, u32)> = pending.drain().collect();
    let mut need_re_enum = false;
    for (target, val) in batch {
        if apply_hardware_write(live, &target, val) {
            need_re_enum = true;
        }
    }
    need_re_enum
}

pub(super) fn worker_loop(
    rx: mpsc::Receiver<MonitorCommand>,
    snapshots: Arc<Mutex<Vec<MonitorSnapshot>>>,
    hwnd_raw: isize,
    mut cfg: AppConfig,
) {
    let mut sdr_toggles: HashMap<String, bool> = HashMap::new();
    let (mut _pool, mut live) = discover_monitors(&cfg, &sdr_toggles);
    publish_snapshots(&live, &snapshots, hwnd_raw);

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

        if let Some(deadline) = debounced_refresh_at
            && Instant::now() >= deadline {
                debounced_refresh_at = None;
                live.clear();
                _pool = ddcci::PhysicalMonitorPool::empty();
                let (new_pool, new_live) = discover_monitors(&cfg, &sdr_toggles);
                _pool = new_pool;
                live = new_live;
                publish_snapshots(&live, &snapshots, hwnd_raw);
            }

        if !pending.is_empty() && last_write.elapsed() >= Duration::from_millis(45) {
            let need_re_enum = flush_pending_writes(&mut live, &mut pending);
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
            live.clear();
            *pool = ddcci::PhysicalMonitorPool::empty();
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
        MonitorCommand::ToggleHdr { key } => {
            if let Some(mon) = live.iter_mut().find(|m| m.snapshot.key == key)
                && mon.snapshot.hdr_state != HdrState::Unsupported
            {
                let enable = mon.snapshot.hdr_state != HdrState::Active;
                if win32_display::set_hdr_enabled(mon.adapter_id, mon.target_id, enable) {
                    mon.snapshot.hdr_state = if enable {
                        HdrState::Active
                    } else {
                        HdrState::Supported
                    };
                    publish_snapshots(live, snapshots, hwnd_raw);
                    *debounced_refresh_at = Some(Instant::now() + Duration::from_millis(650));
                }
            }
        }
        MonitorCommand::UpdateConfig(new_cfg) => {
            let needs_rescan = config_affects_monitors(cfg, &new_cfg);
            let had_gamma = cfg.software_gamma_fallback;
            *cfg = new_cfg;
            if !needs_rescan {
                return true;
            }
            if !pending.is_empty() {
                let _ = flush_pending_writes(live, pending);
            }
            if had_gamma && !cfg.software_gamma_fallback {
                for mon in live.iter() {
                    if matches!(mon.snapshot.backend, ControlBackend::SoftwareGamma) {
                        gamma::set_gamma_brightness(&mon.snapshot.gdi_name, 100);
                    }
                }
            }
            live.clear();
            *pool = ddcci::PhysicalMonitorPool::empty();
            let (new_pool, new_live) = discover_monitors(cfg, sdr_toggles);
            *pool = new_pool;
            *live = new_live;
            publish_snapshots(live, snapshots, hwnd_raw);
        }
        MonitorCommand::TurnOffDisplays => {
            ddcci::turn_off_displays();
        }
        MonitorCommand::TurnOffMonitor { key } => {
            let visible_count = live.iter().filter(|m| !m.snapshot.hidden).count();
            let target_handle = live
                .iter()
                .find(|m| m.snapshot.key == key)
                .and_then(|m| m.handle);
            if visible_count > 1
                && let Some(h) = target_handle
            {
                let _ = ddcci::set_vcp_with_retry(
                    h,
                    ddcci::VCP_POWER_MODE,
                    ddcci::VCP_POWER_DPM_OFF,
                );
            } else {
                ddcci::turn_off_displays();
            }
        }
    }
    true
}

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
            if let Some(mon) = live.iter().find(|m| &m.snapshot.key == key)
                && let Some(h) = mon.handle
                    && let Err(err) = ddcci::set_vcp_with_retry(h, ddcci::VCP_CONTRAST, value) {
                        return ddcci::is_stale_handle_error(err);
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
