use super::{ControlBackend, HdrState, MonitorSnapshot, ddcci, gamma, win32_display, wmi};
use crate::config::AppConfig;
use std::collections::HashMap;
use windows::Win32::Foundation::{HANDLE, LUID};

pub(super) struct LiveMonitor {
    pub snapshot: MonitorSnapshot,
    pub handle: Option<HANDLE>,
    pub wmi_instance: Option<String>,
    pub adapter_id: LUID,
    pub target_id: u32,
    pub hw_min: u32,
    pub hw_max: u32,
}

pub(super) fn remap_to_hw(
    ui_pct: u32,
    min_remap: u32,
    max_remap: u32,
    hw_min: u32,
    hw_max: u32,
) -> u32 {
    let lo = min_remap.min(99) as f32;
    let hi = max_remap.max(min_remap + 1).min(100) as f32;
    let remapped_pct = lo + (ui_pct.min(100) as f32 / 100.0) * (hi - lo);
    let span = hw_max.saturating_sub(hw_min).max(1) as f32;
    let raw = hw_min as f32 + (remapped_pct / 100.0) * span;
    (raw.round() as u32).clamp(hw_min, hw_max)
}

pub(super) fn hw_to_ui(
    raw: u32,
    min_remap: u32,
    max_remap: u32,
    hw_min: u32,
    hw_max: u32,
) -> u32 {
    let span = hw_max.saturating_sub(hw_min).max(1) as f32;
    let pct = ((raw.saturating_sub(hw_min)) as f32 / span) * 100.0;
    let lo = min_remap.min(99) as f32;
    let hi = max_remap.max(min_remap + 1).min(100) as f32;
    let ui = ((pct - lo) / (hi - lo)) * 100.0;
    (ui.round() as i32).clamp(0, 100) as u32
}

pub(super) fn discover_monitors(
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
            format!("Display {}", idx + 1)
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

        // 4. Optional Software Gamma fallback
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

    live_list.sort_by(|a, b| {
        b.snapshot
            .is_primary
            .cmp(&a.snapshot.is_primary)
            .then_with(|| a.snapshot.gdi_name.cmp(&b.snapshot.gdi_name))
    });

    (pool, live_list)
}
