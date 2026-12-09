use windows::Win32::Graphics::Gdi::{CreateDCW, DeleteDC};
use windows::Win32::UI::ColorSystem::{GetDeviceGammaRamp, SetDeviceGammaRamp};
use windows_core::PCWSTR;

pub const SOFTWARE_BRIGHTNESS_MIN: u32 = 20;

#[repr(C)]
struct GammaRamp {
    red: [u16; 256],
    green: [u16; 256],
    blue: [u16; 256],
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Reads approximate software gamma brightness (20..=100) from the display's gamma ramp.
pub fn get_gamma_brightness(gdi_name: &str) -> Option<u32> {
    if gdi_name.is_empty() {
        return None;
    }
    let wide = to_wide(gdi_name);
    unsafe {
        let hdc = CreateDCW(PCWSTR::null(), PCWSTR(wide.as_ptr()), PCWSTR::null(), None);
        if hdc.is_invalid() {
            return None;
        }
        let mut ramp = GammaRamp {
            red: [0; 256],
            green: [0; 256],
            blue: [0; 256],
        };
        let ok = GetDeviceGammaRamp(hdc, &mut ramp as *mut _ as *mut _).as_bool();
        let _ = DeleteDC(hdc);
        if !ok {
            return None;
        }
        let peak = ((ramp.red[255] as u32 + ramp.green[255] as u32 + ramp.blue[255] as u32) / 3)
            .max(1);
        let pct = ((peak as f32 / 65280.0) * 100.0).round() as u32;
        Some(pct.clamp(SOFTWARE_BRIGHTNESS_MIN, 100))
    }
}

/// Applies a linear software gamma brightness ramp (clamped 20..=100 so screen can never go pitch black).
pub fn set_gamma_brightness(gdi_name: &str, percent: u32) -> bool {
    if gdi_name.is_empty() {
        return false;
    }
    let pct = percent.clamp(SOFTWARE_BRIGHTNESS_MIN, 100);
    let scale = pct as f32 / 100.0;
    let mut ramp = GammaRamp {
        red: [0; 256],
        green: [0; 256],
        blue: [0; 256],
    };
    for i in 0..256 {
        let val = ((i as f32 * 256.0 * scale).round() as u32).min(65535) as u16;
        ramp.red[i] = val;
        ramp.green[i] = val;
        ramp.blue[i] = val;
    }
    let wide = to_wide(gdi_name);
    unsafe {
        let hdc = CreateDCW(PCWSTR::null(), PCWSTR(wide.as_ptr()), PCWSTR::null(), None);
        if hdc.is_invalid() {
            return false;
        }
        let ok = SetDeviceGammaRamp(hdc, &ramp as *const _ as *const _).as_bool();
        let _ = DeleteDC(hdc);
        ok
    }
}
