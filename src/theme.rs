use crate::config::ThemeMode;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW,
};
use windows_core::w;

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub taskbar_light: bool,
    pub surface_tint: D2D1_COLOR_F,
    pub card_bg: D2D1_COLOR_F,
    pub card_bg_hover: D2D1_COLOR_F,
    pub card_border: D2D1_COLOR_F,
    pub window_border: D2D1_COLOR_F,
    pub divider: D2D1_COLOR_F,
    pub text_primary: D2D1_COLOR_F,
    pub text_secondary: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub accent_hover: D2D1_COLOR_F,
    #[allow(dead_code)]
    pub accent_soft: D2D1_COLOR_F,
    pub slider_track: D2D1_COLOR_F,
    pub thumb_outer: D2D1_COLOR_F,
    #[allow(dead_code)]
    pub thumb_inner: D2D1_COLOR_F,
    pub hdr_badge_bg: D2D1_COLOR_F,
    pub hdr_badge_text: D2D1_COLOR_F,
    pub pill_bg: D2D1_COLOR_F,
    pub pill_hover: D2D1_COLOR_F,
    pub pill_active_bg: D2D1_COLOR_F,
    pub pill_active_text: D2D1_COLOR_F,
    pub sun_glow: D2D1_COLOR_F,
}

#[inline]
pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

fn read_hkcu_dword(subkey: windows_core::PCWSTR, value: windows_core::PCWSTR) -> Option<u32> {
    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    if status.is_ok() { Some(data) } else { None }
}

pub fn system_apps_light_theme() -> bool {
    read_hkcu_dword(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
        w!("AppsUseLightTheme"),
    )
    .map(|v| v != 0)
    .unwrap_or(false)
}

pub fn system_taskbar_light_theme() -> bool {
    read_hkcu_dword(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
        w!("SystemUsesLightTheme"),
    )
    .map(|v| v != 0)
    .unwrap_or(false)
}

/// Reads Windows 11 AccentColor (stored as ABGR DWORD in HKCU\Software\Microsoft\Windows\DWM)
fn system_accent_rgb() -> (u8, u8, u8) {
    if let Some(abgr) = read_hkcu_dword(
        w!(r"Software\Microsoft\Windows\DWM"),
        w!("AccentColor"),
    ) {
        let r = (abgr & 0xFF) as u8;
        let g = ((abgr >> 8) & 0xFF) as u8;
        let b = ((abgr >> 16) & 0xFF) as u8;
        return (r, g, b);
    }
    // Fallback Win11 warm luminous amber-blue / Fluent blue
    (0x4C, 0xC2, 0xFF)
}

fn lighten((r, g, b): (u8, u8, u8), factor: f32) -> (u8, u8, u8) {
    let f = factor.clamp(0.0, 1.0);
    (
        (r as f32 + (255.0 - r as f32) * f).round() as u8,
        (g as f32 + (255.0 - g as f32) * f).round() as u8,
        (b as f32 + (255.0 - b as f32) * f).round() as u8,
    )
}

fn darken((r, g, b): (u8, u8, u8), factor: f32) -> (u8, u8, u8) {
    let f = (1.0 - factor).clamp(0.0, 1.0);
    (
        (r as f32 * f).round() as u8,
        (g as f32 * f).round() as u8,
        (b as f32 * f).round() as u8,
    )
}

fn luminance((r, g, b): (u8, u8, u8)) -> f32 {
    0.299 * (r as f32 / 255.0) + 0.587 * (g as f32 / 255.0) + 0.114 * (b as f32 / 255.0)
}

pub fn current_palette(mode: ThemeMode) -> ThemePalette {
    let is_dark = match mode {
        ThemeMode::System => !system_apps_light_theme(),
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
    };
    let taskbar_light = system_taskbar_light_theme();
    let base_accent = system_accent_rgb();

    if is_dark {
        // Ensure accent pops cleanly on dark Acrylic
        let accent_rgb = if luminance(base_accent) < 0.52 {
            lighten(base_accent, 0.36)
        } else {
            base_accent
        };
        let hover_rgb = lighten(accent_rgb, 0.14);

        ThemePalette {
            is_dark: true,
            taskbar_light,
            // Translucent smoked dark glass over DWM Acrylic
            surface_tint: rgba(26, 28, 34, 0.72),
            card_bg: rgba(255, 255, 255, 0.055),
            card_bg_hover: rgba(255, 255, 255, 0.085),
            card_border: rgba(255, 255, 255, 0.08),
            window_border: rgba(255, 255, 255, 0.12),
            divider: rgba(255, 255, 255, 0.08),
            text_primary: rgba(246, 247, 250, 1.0),
            text_secondary: rgba(182, 188, 200, 1.0),
            text_muted: rgba(132, 138, 150, 1.0),
            accent: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            accent_hover: rgba(hover_rgb.0, hover_rgb.1, hover_rgb.2, 1.0),
            accent_soft: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 0.18),
            slider_track: rgba(255, 255, 255, 0.18),
            thumb_outer: rgba(58, 62, 72, 1.0),
            thumb_inner: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            hdr_badge_bg: rgba(255, 184, 48, 0.18),
            hdr_badge_text: rgba(255, 204, 92, 1.0),
            pill_bg: rgba(255, 255, 255, 0.065),
            pill_hover: rgba(255, 255, 255, 0.115),
            pill_active_bg: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            pill_active_text: rgba(16, 18, 22, 1.0),
            sun_glow: rgba(255, 194, 71, 1.0),
        }
    } else {
        // Ensure accent has crisp contrast on light Acrylic
        let accent_rgb = if luminance(base_accent) > 0.56 {
            darken(base_accent, 0.28)
        } else {
            base_accent
        };
        let hover_rgb = darken(accent_rgb, 0.10);

        ThemePalette {
            is_dark: false,
            taskbar_light,
            surface_tint: rgba(245, 247, 251, 0.78),
            card_bg: rgba(255, 255, 255, 0.74),
            card_bg_hover: rgba(255, 255, 255, 0.90),
            card_border: rgba(0, 0, 0, 0.065),
            window_border: rgba(0, 0, 0, 0.10),
            divider: rgba(0, 0, 0, 0.07),
            text_primary: rgba(22, 24, 28, 1.0),
            text_secondary: rgba(88, 94, 106, 1.0),
            text_muted: rgba(132, 138, 150, 1.0),
            accent: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            accent_hover: rgba(hover_rgb.0, hover_rgb.1, hover_rgb.2, 1.0),
            accent_soft: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 0.14),
            slider_track: rgba(0, 0, 0, 0.14),
            thumb_outer: rgba(255, 255, 255, 1.0),
            thumb_inner: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            hdr_badge_bg: rgba(235, 138, 14, 0.14),
            hdr_badge_text: rgba(186, 98, 0, 1.0),
            pill_bg: rgba(0, 0, 0, 0.045),
            pill_hover: rgba(0, 0, 0, 0.085),
            pill_active_bg: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            pill_active_text: rgba(255, 255, 255, 1.0),
            sun_glow: rgba(235, 145, 18, 1.0),
        }
    }
}
