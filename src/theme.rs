use crate::config::ThemeMode;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_core::w;

/// Authentic Windows 11 Fluent Design System 2 (WinUI 3) color tokens.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub taskbar_light: bool,
    /// Translucent Acrylic / Mica base tint
    pub surface_tint: D2D1_COLOR_F,
    /// Slightly deeper footer strip (Win11 Quick Settings bottom bar)
    pub footer_bg: D2D1_COLOR_F,
    /// SettingsCard / Flyout card surface (`CardBackgroundFillColorDefault`)
    pub card_bg: D2D1_COLOR_F,
    pub card_bg_hover: D2D1_COLOR_F,
    /// Recessed inner control well (segmented control track, secondary row)
    pub control_recessed: D2D1_COLOR_F,
    pub card_border: D2D1_COLOR_F,
    /// Subtle specular highlight border (top in dark mode, bottom bevel in light mode)
    pub control_elevation_edge: D2D1_COLOR_F,
    #[allow(dead_code)]
    pub window_border: D2D1_COLOR_F,
    pub divider: D2D1_COLOR_F,
    pub text_primary: D2D1_COLOR_F,
    pub text_secondary: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub accent_hover: D2D1_COLOR_F,
    pub accent_text: D2D1_COLOR_F,
    pub accent_soft: D2D1_COLOR_F,
    pub slider_track: D2D1_COLOR_F,
    pub thumb_outer: D2D1_COLOR_F,
    pub thumb_border: D2D1_COLOR_F,
    pub hdr_badge_bg: D2D1_COLOR_F,
    pub hdr_badge_text: D2D1_COLOR_F,
    pub info_bar_bg: D2D1_COLOR_F,
    pub info_bar_accent: D2D1_COLOR_F,
    pub pill_bg: D2D1_COLOR_F,
    pub pill_hover: D2D1_COLOR_F,
    pub pill_active_bg: D2D1_COLOR_F,
    pub pill_active_text: D2D1_COLOR_F,
    pub subtle_hover: D2D1_COLOR_F,
    pub nav_selected_bg: D2D1_COLOR_F,
    pub sun_glow: D2D1_COLOR_F,
    pub danger_hover_bg: D2D1_COLOR_F,
    pub danger_text: D2D1_COLOR_F,
    pub scrollbar: D2D1_COLOR_F,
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

fn system_accent_rgb() -> (u8, u8, u8) {
    if let Some(abgr) = read_hkcu_dword(w!(r"Software\Microsoft\Windows\DWM"), w!("AccentColor")) {
        let r = (abgr & 0xFF) as u8;
        let g = ((abgr >> 8) & 0xFF) as u8;
        let b = ((abgr >> 16) & 0xFF) as u8;
        return (r, g, b);
    }
    (0x00, 0x67, 0xC0) // Official Win11 Fluent Blue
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
        let accent_rgb = if luminance(base_accent) < 0.54 {
            lighten(base_accent, 0.40)
        } else {
            base_accent
        };
        let hover_rgb = lighten(accent_rgb, 0.12);

        ThemePalette {
            is_dark: true,
            taskbar_light,
            // Authentic Win11 Dark Acrylic / Mica tint
            surface_tint: rgba(32, 32, 32, 0.72),
            footer_bg: rgba(20, 20, 22, 0.55),
            card_bg: rgba(255, 255, 255, 0.052),
            card_bg_hover: rgba(255, 255, 255, 0.082),
            control_recessed: rgba(0, 0, 0, 0.22),
            card_border: rgba(0, 0, 0, 0.26),
            control_elevation_edge: rgba(255, 255, 255, 0.08),
            window_border: rgba(255, 255, 255, 0.11),
            divider: rgba(255, 255, 255, 0.085),
            text_primary: rgba(255, 255, 255, 1.0),
            text_secondary: rgba(255, 255, 255, 0.78),
            text_muted: rgba(255, 255, 255, 0.54),
            accent: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            accent_hover: rgba(hover_rgb.0, hover_rgb.1, hover_rgb.2, 1.0),
            accent_text: rgba(0, 0, 0, 1.0),
            accent_soft: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 0.16),
            slider_track: rgba(255, 255, 255, 0.28),
            thumb_outer: rgba(69, 69, 69, 1.0),
            thumb_border: rgba(255, 255, 255, 0.12),
            hdr_badge_bg: rgba(255, 185, 0, 0.18),
            hdr_badge_text: rgba(255, 210, 90, 1.0),
            info_bar_bg: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 0.12),
            info_bar_accent: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            pill_bg: rgba(255, 255, 255, 0.06),
            pill_hover: rgba(255, 255, 255, 0.10),
            pill_active_bg: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            pill_active_text: rgba(0, 0, 0, 1.0),
            subtle_hover: rgba(255, 255, 255, 0.065),
            nav_selected_bg: rgba(255, 255, 255, 0.065),
            sun_glow: rgba(255, 198, 72, 1.0),
            danger_hover_bg: rgba(232, 68, 58, 0.22),
            danger_text: rgba(255, 153, 164, 1.0),
            scrollbar: rgba(255, 255, 255, 0.34),
        }
    } else {
        let accent_rgb = if luminance(base_accent) > 0.56 {
            darken(base_accent, 0.28)
        } else {
            base_accent
        };
        let hover_rgb = darken(accent_rgb, 0.09);

        ThemePalette {
            is_dark: false,
            taskbar_light,
            // Authentic Win11 Light Acrylic / Mica tint (Settings & Quick Settings)
            surface_tint: rgba(243, 243, 243, 0.78),
            footer_bg: rgba(235, 238, 242, 0.68),
            card_bg: rgba(255, 255, 255, 0.72),
            card_bg_hover: rgba(255, 255, 255, 0.88),
            control_recessed: rgba(0, 0, 0, 0.038),
            card_border: rgba(0, 0, 0, 0.058),
            control_elevation_edge: rgba(0, 0, 0, 0.14),
            window_border: rgba(0, 0, 0, 0.09),
            divider: rgba(0, 0, 0, 0.065),
            text_primary: rgba(27, 27, 27, 1.0),
            text_secondary: rgba(92, 92, 92, 1.0),
            text_muted: rgba(134, 134, 134, 1.0),
            accent: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            accent_hover: rgba(hover_rgb.0, hover_rgb.1, hover_rgb.2, 1.0),
            accent_text: rgba(255, 255, 255, 1.0),
            accent_soft: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 0.12),
            slider_track: rgba(0, 0, 0, 0.22),
            thumb_outer: rgba(255, 255, 255, 1.0),
            thumb_border: rgba(0, 0, 0, 0.16),
            hdr_badge_bg: rgba(235, 138, 14, 0.13),
            hdr_badge_text: rgba(178, 92, 0, 1.0),
            info_bar_bg: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 0.09),
            info_bar_accent: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            pill_bg: rgba(255, 255, 255, 0.76),
            pill_hover: rgba(249, 249, 249, 0.96),
            pill_active_bg: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            pill_active_text: rgba(255, 255, 255, 1.0),
            subtle_hover: rgba(0, 0, 0, 0.045),
            nav_selected_bg: rgba(0, 0, 0, 0.045),
            sun_glow: rgba(226, 136, 12, 1.0),
            danger_hover_bg: rgba(196, 43, 28, 0.12),
            danger_text: rgba(196, 43, 28, 1.0),
            scrollbar: rgba(0, 0, 0, 0.28),
        }
    }
}
