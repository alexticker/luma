use crate::config::ThemeMode;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_core::w;

/// Authentic Microsoft WinUI 3 / Fluent Design System 2 color tokens.
/// Base Mica / Acrylic surfaces stay fully transparent (`alpha = 0`) so native DWM
/// compositing shines through untouched, matching Windows 11 Settings and Quick Settings.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub taskbar_light: bool,
    /// Subtle footer strip tint for Quick Settings Flyout
    pub footer_bg: D2D1_COLOR_F,
    /// Subtle footer top edge
    pub footer_edge: D2D1_COLOR_F,
    /// `CardBackgroundFillColorDefault`
    pub card_bg: D2D1_COLOR_F,
    /// `CardBackgroundFillColorSecondary`
    pub card_bg_hover: D2D1_COLOR_F,
    /// `CardStrokeColorDefault`
    pub card_border: D2D1_COLOR_F,
    /// `ControlFillColorDefault` / `ControlFillColorSecondary`
    pub control_bg: D2D1_COLOR_F,
    pub control_hover: D2D1_COLOR_F,
    /// Recessed track background for segmented selectors & steppers
    pub control_recessed: D2D1_COLOR_F,
    /// `ControlStrokeColorDefault`
    pub control_border: D2D1_COLOR_F,
    /// `ControlStrokeColorSecondary` (bottom bevel in light, top specular in dark)
    pub control_elevation_edge: D2D1_COLOR_F,
    /// `ControlStrongStrokeColorDefault` (ToggleSwitch off border)
    pub control_strong_border: D2D1_COLOR_F,
    /// `TextFillColorPrimary`
    pub text_primary: D2D1_COLOR_F,
    /// `TextFillColorSecondary`
    pub text_secondary: D2D1_COLOR_F,
    /// `TextFillColorTertiary`
    pub text_muted: D2D1_COLOR_F,
    /// `AccentFillColorDefault`
    pub accent: D2D1_COLOR_F,
    /// `AccentFillColorSecondary`
    pub accent_hover: D2D1_COLOR_F,
    /// `TextOnAccentFillColorPrimary`
    pub accent_text: D2D1_COLOR_F,
    /// `ControlStrongFillColorDefault` (Slider rail)
    pub slider_track: D2D1_COLOR_F,
    /// Slider outer thumb fill & border
    pub thumb_outer: D2D1_COLOR_F,
    pub thumb_border: D2D1_COLOR_F,
    /// HDR indicator pill
    pub hdr_badge_bg: D2D1_COLOR_F,
    pub hdr_badge_text: D2D1_COLOR_F,
    /// `SubtleFillColorSecondary`
    pub subtle_hover: D2D1_COLOR_F,
    /// `NavigationViewItemBackgroundSelected`
    pub nav_selected_bg: D2D1_COLOR_F,
    /// Win11 caption close button hover (`#C42B1C`)
    pub close_hover_bg: D2D1_COLOR_F,
    pub close_hover_fg: D2D1_COLOR_F,
    /// Danger action hover (schedule delete)
    pub danger_hover_bg: D2D1_COLOR_F,
    pub danger_text: D2D1_COLOR_F,
    /// Subtle Fluent scrollbar thumb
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
    (0x00, 0x67, 0xC0)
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
        let hover_rgb = lighten(accent_rgb, 0.10);

        ThemePalette {
            is_dark: true,
            taskbar_light,
            footer_bg: rgba(0, 0, 0, 0.22),
            footer_edge: rgba(255, 255, 255, 0.055),
            card_bg: rgba(255, 255, 255, 0.051),
            card_bg_hover: rgba(255, 255, 255, 0.082),
            card_border: rgba(0, 0, 0, 0.18),
            control_bg: rgba(255, 255, 255, 0.060),
            control_hover: rgba(255, 255, 255, 0.084),
            control_recessed: rgba(0, 0, 0, 0.20),
            control_border: rgba(255, 255, 255, 0.070),
            control_elevation_edge: rgba(255, 255, 255, 0.095),
            control_strong_border: rgba(255, 255, 255, 0.545),
            text_primary: rgba(255, 255, 255, 1.0),
            text_secondary: rgba(255, 255, 255, 0.786),
            text_muted: rgba(255, 255, 255, 0.544),
            accent: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            accent_hover: rgba(hover_rgb.0, hover_rgb.1, hover_rgb.2, 1.0),
            accent_text: rgba(0, 0, 0, 1.0),
            slider_track: rgba(255, 255, 255, 0.34),
            thumb_outer: rgba(69, 69, 69, 1.0),
            thumb_border: rgba(255, 255, 255, 0.12),
            hdr_badge_bg: rgba(255, 185, 0, 0.16),
            hdr_badge_text: rgba(255, 210, 96, 1.0),
            subtle_hover: rgba(255, 255, 255, 0.060),
            nav_selected_bg: rgba(255, 255, 255, 0.060),
            close_hover_bg: rgba(196, 43, 28, 1.0),
            close_hover_fg: rgba(255, 255, 255, 1.0),
            danger_hover_bg: rgba(232, 68, 58, 0.20),
            danger_text: rgba(255, 153, 164, 1.0),
            scrollbar: rgba(255, 255, 255, 0.32),
        }
    } else {
        let accent_rgb = if luminance(base_accent) > 0.56 {
            darken(base_accent, 0.28)
        } else {
            base_accent
        };
        let hover_rgb = darken(accent_rgb, 0.08);

        ThemePalette {
            is_dark: false,
            taskbar_light,
            footer_bg: rgba(0, 0, 0, 0.032),
            footer_edge: rgba(0, 0, 0, 0.052),
            card_bg: rgba(255, 255, 255, 0.70),
            card_bg_hover: rgba(249, 249, 249, 0.55),
            card_border: rgba(0, 0, 0, 0.058),
            control_bg: rgba(255, 255, 255, 0.70),
            control_hover: rgba(249, 249, 249, 0.85),
            control_recessed: rgba(0, 0, 0, 0.036),
            control_border: rgba(0, 0, 0, 0.058),
            control_elevation_edge: rgba(0, 0, 0, 0.16),
            control_strong_border: rgba(0, 0, 0, 0.446),
            text_primary: rgba(0, 0, 0, 0.896),
            text_secondary: rgba(0, 0, 0, 0.606),
            text_muted: rgba(0, 0, 0, 0.446),
            accent: rgba(accent_rgb.0, accent_rgb.1, accent_rgb.2, 1.0),
            accent_hover: rgba(hover_rgb.0, hover_rgb.1, hover_rgb.2, 1.0),
            accent_text: rgba(255, 255, 255, 1.0),
            slider_track: rgba(0, 0, 0, 0.28),
            thumb_outer: rgba(255, 255, 255, 1.0),
            thumb_border: rgba(0, 0, 0, 0.14),
            hdr_badge_bg: rgba(235, 138, 14, 0.12),
            hdr_badge_text: rgba(168, 86, 0, 1.0),
            subtle_hover: rgba(0, 0, 0, 0.037),
            nav_selected_bg: rgba(0, 0, 0, 0.037),
            close_hover_bg: rgba(196, 43, 28, 1.0),
            close_hover_fg: rgba(255, 255, 255, 1.0),
            danger_hover_bg: rgba(196, 43, 28, 0.10),
            danger_text: rgba(196, 43, 28, 1.0),
            scrollbar: rgba(0, 0, 0, 0.28),
        }
    }
}
