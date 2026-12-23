use std::mem::size_of;
use std::thread;
use std::time::Duration;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR,
    SetMonitorBrightness, SetVCPFeature,
};
use windows::Win32::Foundation::{GetLastError, HANDLE, INVALID_HANDLE_VALUE, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, MONITORINFOF_PRIMARY, SC_MONITORPOWER, SendNotifyMessageW, WM_SYSCOMMAND,
};
use windows_core::BOOL;

pub const VCP_LUMINANCE: u8 = 0x10;
pub const VCP_CONTRAST: u8 = 0x12;
pub const VCP_BACKLIGHT: u8 = 0x13;
pub const VCP_INPUT_SOURCE: u8 = 0x60;
pub const VCP_BACKLIGHT_WHITE: u8 = 0x6B;
pub const VCP_POWER_MODE: u8 = 0xD6;
pub const VCP_POWER_DPM_OFF: u32 = 0x04;

/// Known monitor quirks from Twinkle Tray's monitor-rules.json
pub fn known_brightness_vcp_override(model_code: &str) -> Option<u8> {
    match model_code {
        "FUS087C" => Some(0x6B),
        "FUS06AB" => Some(0x13),
        "SPT0ACD" => Some(0x10),
        _ => None,
    }
}

/// Standard MCCS v2.2a input source presets for quick switching
pub const COMMON_INPUTS: &[(u32, &str)] = &[
    (0x0F, "DP1"),
    (0x10, "DP2"),
    (0x11, "HDMI1"),
    (0x12, "HDMI2"),
    (0x1B, "USB-C"),
    (0x03, "DVI"),
    (0x01, "VGA"),
];

pub fn input_source_label(code: u32) -> String {
    // Low byte carries the standard MCCS input value on most monitors
    let low = code & 0xFF;
    for &(c, name) in COMMON_INPUTS {
        if c == low {
            return name.to_string();
        }
    }
    format!("IN{:02X}", low)
}

/// DXVA2 physical monitor handles are 0-based table indices (`HANDLE(0)` is the valid first
/// monitor), NOT Win32 kernel handles. Calling `HANDLE::is_invalid()` rejects `HANDLE(0)` and
/// drops the primary display; only `INVALID_HANDLE_VALUE` (`-1`) is invalid here.
fn is_valid_physical_monitor_handle(handle: HANDLE) -> bool {
    handle != INVALID_HANDLE_VALUE
}

#[derive(Debug, Clone)]
pub struct PhysicalMonitorSlot {
    pub handle: HANDLE,
    pub gdi_name: String,
    pub description: String,
    pub is_primary: bool,
    #[allow(dead_code)]
    pub rect: RECT,
}

// Physical monitor handles are owned strictly by the single background MonitorManager thread.
unsafe impl Send for PhysicalMonitorSlot {}

pub struct PhysicalMonitorPool {
    pub slots: Vec<PhysicalMonitorSlot>,
}

impl PhysicalMonitorPool {
    pub fn empty() -> Self {
        Self { slots: Vec::new() }
    }

    pub fn enumerate() -> Self {
        let mut hmonitors: Vec<(HMONITOR, String, bool, RECT)> = Vec::new();
        unsafe extern "system" fn enum_proc(
            hmon: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let list = unsafe { &mut *(lparam.0 as *mut Vec<(HMONITOR, String, bool, RECT)>) };
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo).as_bool() } {
                let end = info
                    .szDevice
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.szDevice.len());
                let name = String::from_utf16_lossy(&info.szDevice[..end]);
                let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
                list.push((hmon, name, is_primary, info.monitorInfo.rcMonitor));
            }
            BOOL(1)
        }

        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(enum_proc),
                LPARAM(&mut hmonitors as *mut _ as isize),
            );
        }

        let mut slots = Vec::new();
        for (hmon, gdi_name, is_primary, rect) in hmonitors {
            unsafe {
                let mut count: u32 = 0;
                if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
                    continue;
                }
                let mut raw = vec![PHYSICAL_MONITOR::default(); count as usize];
                if GetPhysicalMonitorsFromHMONITOR(hmon, &mut raw).is_err() {
                    continue;
                }
                for pm in raw {
                    let h = pm.hPhysicalMonitor;
                    if !is_valid_physical_monitor_handle(h) {
                        continue;
                    }
                    let desc_arr = pm.szPhysicalMonitorDescription;
                    let end = desc_arr
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(desc_arr.len());
                    let desc = String::from_utf16_lossy(&desc_arr[..end])
                        .trim()
                        .to_string();
                    slots.push(PhysicalMonitorSlot {
                        handle: h,
                        gdi_name: gdi_name.clone(),
                        description: desc,
                        is_primary,
                        rect,
                    });
                }
            }
        }

        Self { slots }
    }
}

impl Drop for PhysicalMonitorPool {
    fn drop(&mut self) {
        if self.slots.is_empty() {
            return;
        }
        let raw: Vec<PHYSICAL_MONITOR> = self
            .slots
            .iter()
            .map(|s| PHYSICAL_MONITOR {
                hPhysicalMonitor: s.handle,
                szPhysicalMonitorDescription: [0; 128],
            })
            .collect();
        unsafe {
            let _ = DestroyPhysicalMonitors(&raw);
        }
    }
}

fn is_transient_ddc_error(code: u32) -> bool {
    matches!(
        code,
        0xC0262582 | 0xC0262583 | 0xC0262585 | 0xC0262586 | 0xC026258A | 0xC026258B
    )
}

pub fn is_stale_handle_error(code: u32) -> bool {
    matches!(code, 0xC026258C | 0xC026258D)
}

/// Reads a VCP code with short retries for transient I2C bus errors.
/// Returns `Ok((current, max))` or `Err(win32_error_code)`.
pub fn get_vcp_with_retry(handle: HANDLE, code: u8) -> Result<(u32, u32), u32> {
    for attempt in 0..3 {
        let mut cur: u32 = 0;
        let mut max: u32 = 0;
        let ok = unsafe {
            GetVCPFeatureAndVCPFeatureReply(handle, code, None, &mut cur, Some(&mut max))
        };
        if ok != 0 {
            return Ok((cur, if max == 0 { 100 } else { max }));
        }
        let err = unsafe { GetLastError().0 };
        if !is_transient_ddc_error(err) || attempt == 2 {
            return Err(err);
        }
        thread::sleep(Duration::from_millis(35));
    }
    Err(0)
}

/// Sets a VCP code with short retries for transient I2C bus errors.
pub fn set_vcp_with_retry(handle: HANDLE, code: u8, value: u32) -> Result<(), u32> {
    for attempt in 0..3 {
        let ok = unsafe { SetVCPFeature(handle, code, value) };
        if ok != 0 {
            return Ok(());
        }
        let err = unsafe { GetLastError().0 };
        if !is_transient_ddc_error(err) || attempt == 2 {
            return Err(err);
        }
        thread::sleep(Duration::from_millis(35));
    }
    Err(0)
}

pub fn get_high_level_brightness(handle: HANDLE) -> Option<(u32, u32, u32)> {
    let mut min: u32 = 0;
    let mut cur: u32 = 0;
    let mut max: u32 = 0;
    let ok = unsafe { GetMonitorBrightness(handle, &mut min, &mut cur, &mut max) };
    if ok != 0 && max > min {
        Some((min, cur, max))
    } else {
        None
    }
}

pub fn set_high_level_brightness(handle: HANDLE, value: u32) -> bool {
    unsafe { SetMonitorBrightness(handle, value) != 0 }
}

/// Probes the best brightness VCP code for a physical monitor following Twinkle Tray's order.
pub fn probe_brightness_vcp(
    handle: HANDLE,
    model_code: &str,
    user_override: Option<u8>,
) -> Option<(u8, u32, u32)> {
    if let Some(code) = user_override.or_else(|| known_brightness_vcp_override(model_code))
        && let Ok((cur, max)) = get_vcp_with_retry(handle, code) {
            return Some((code, cur, max));
        }
    for code in [VCP_LUMINANCE, VCP_BACKLIGHT, VCP_BACKLIGHT_WHITE] {
        if let Ok((cur, max)) = get_vcp_with_retry(handle, code) {
            return Some((code, cur, max));
        }
    }
    None
}

/// Turns off all displays cleanly via standard Windows SC_MONITORPOWER (safe & wakes on any mouse/key move).
pub fn turn_off_displays() {
    unsafe {
        let _ = SendNotifyMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            windows::Win32::Foundation::WPARAM(SC_MONITORPOWER as usize),
            LPARAM(2),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dxva2_zero_handle_is_treated_as_valid() {
        assert!(is_valid_physical_monitor_handle(HANDLE(std::ptr::null_mut())));
        assert!(is_valid_physical_monitor_handle(HANDLE(std::ptr::dangling_mut())));
        assert!(!is_valid_physical_monitor_handle(INVALID_HANDLE_VALUE));
    }

    #[test]
    fn input_source_labels_have_no_spaces() {
        for &(code, expected) in COMMON_INPUTS {
            let label = input_source_label(code);
            assert_eq!(label, expected);
            assert!(!label.contains(' '), "unexpected space in {label:?}");
        }
        assert_eq!(input_source_label(0x0F), "DP1");
        assert_eq!(input_source_label(0x10), "DP2");
        assert_eq!(input_source_label(0x11), "HDMI1");
        assert_eq!(input_source_label(0x12), "HDMI2");
        assert!(!input_source_label(0x99).contains(' '));
    }
}
