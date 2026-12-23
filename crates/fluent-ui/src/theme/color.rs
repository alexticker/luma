//! Official Microsoft WinUI 3 Light & Dark color tokens (`Common_themeresources_any.xaml`)
//! with reactive Windows system accent color support via `nsh_core::element::accent_color()`.

use nsh_core::{
    color::{Hsla, rgb, rgba},
    element::{AdaptiveColor, accent_color},
};

/// Official Microsoft WinUI 3 semantic color tokens (`AdaptiveColor` Light/Dark pairs).
pub struct FluentColors;

fn with_alpha(c: AdaptiveColor, light_a: f32, dark_a: f32) -> AdaptiveColor {
    AdaptiveColor::new(
        Hsla {
            a: light_a,
            ..c.light
        },
        Hsla {
            a: dark_a,
            ..c.dark
        },
    )
}

impl FluentColors {
    // ── Text Fill Colors ─────────────────────────────────────────────────
    pub fn text_primary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x000000E4), rgba(0xFFFFFFFF))
    }

    pub fn text_secondary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000009E), rgba(0xFFFFFFC5))
    }

    pub fn text_tertiary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000072), rgba(0xFFFFFF8B))
    }

    pub fn text_disabled() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000005C), rgba(0xFFFFFF5D))
    }

    pub fn text_on_accent() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFFF), rgba(0x000000FF))
    }

    pub fn text_on_accent_secondary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFB3), rgba(0x00000080))
    }

    // ── Layer & Surface Fill Colors (WinUI 3 NavigationView two-layer Mica) ─
    /// `LayerFillColorDefault`: Win11 Settings content pane layered over Mica.
    pub fn layer_default() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFF80), rgba(0x3A3A3A4C))
    }

    /// `SolidBackgroundFillColorSecondary`: crisp preview/diagram surface.
    pub fn surface_preview() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xF3F3F3FF), rgba(0x1C1C1CFF))
    }

    /// `CardBackgroundFillColorDefault`: WinUI 3 `SettingsCard` surface.
    pub fn card_default() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFB3), rgba(0xFFFFFF0D))
    }

    /// `CardBackgroundFillColorSecondary`: indented `SettingsExpander` sub-row.
    pub fn card_secondary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xF6F6F680), rgba(0xFFFFFF08))
    }

    /// `CardStrokeColorDefault`: 1px border around cards and content layer.
    pub fn card_stroke() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000000F), rgba(0x00000019))
    }

    /// `SurfaceStrokeColorDefault` / `SurfaceStrokeColorFlyout`: dialog & flyout outer border.
    pub fn surface_stroke() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000001A), rgba(0x75757566))
    }

    /// `DividerStrokeColorDefault`: 1px horizontal divider inside card groups.
    pub fn divider_stroke() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000000F), rgba(0xFFFFFF15))
    }

    // ── Control Fill & Elevation Strokes ─────────────────────────────────
    pub fn control_default() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFB3), rgba(0xFFFFFF0F))
    }

    pub fn control_secondary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xF9F9F980), rgba(0xFFFFFF15))
    }

    pub fn control_tertiary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xF9F9F94D), rgba(0xFFFFFF08))
    }

    /// `ControlAltFillColorSecondary` (`ToggleSwitchFillOff` in `Common_themeresources_any.xaml`).
    pub fn control_alt_secondary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000006), rgba(0x00000019))
    }

    /// `ControlAltFillColorTertiary` (`ToggleSwitchFillOffPointerOver`).
    pub fn control_alt_tertiary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000000F), rgba(0xFFFFFF0B))
    }

    /// `ControlAltFillColorQuarternary` (`ToggleSwitchFillOffPressed`).
    pub fn control_alt_quarternary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000018), rgba(0xFFFFFF12))
    }

    pub fn control_input_active() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFFF), rgba(0x1E1E1EB3))
    }

    pub fn control_strong() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000072), rgba(0xFFFFFF8B))
    }

    pub fn control_strong_stroke() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000072), rgba(0xFFFFFF8B))
    }

    pub fn control_stroke_default() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000000F), rgba(0xFFFFFF12))
    }

    pub fn control_stroke_secondary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000029), rgba(0xFFFFFF18))
    }

    pub fn control_stroke_on_accent() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFF14), rgba(0xFFFFFF14))
    }

    pub fn control_stroke_on_accent_bottom() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000066), rgba(0x00000024))
    }

    // ── Keyboard Focus Visual Strokes (`Common_themeresources_any.xaml`) ──
    /// `FocusStrokeColorOuter`: high-contrast 2px outer keyboard focus stroke.
    pub fn focus_stroke_outer() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x000000E4), rgba(0xFFFFFFFF))
    }

    /// `FocusStrokeColorInner`: 1px contrasting inner focus stroke offset.
    pub fn focus_stroke_inner() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFB3), rgba(0x000000B3))
    }

    // ── Subtle Fill Colors (Nav items, Subtle buttons) ───────────────────
    pub fn subtle_secondary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000000A), rgba(0xFFFFFF0F))
    }

    pub fn subtle_tertiary() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000006), rgba(0xFFFFFF0A))
    }

    // ── Accent Fill Colors (Reactive Windows System Accent + Win11 Blue Fallback) ─
    /// Fallback Microsoft WinUI 3 blue accent (`#005FB8` Light / `#60CDFF` Dark).
    pub fn fallback_accent() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x005FB8FF), rgba(0x60CDFFFF))
    }

    /// `AccentFillColorDefault`: follows Windows system accent color with WinUI 3 contrast guard
    /// (ensures even dark/graphite Windows accents remain crisp and legible in Dark mode).
    pub fn accent_default() -> AdaptiveColor {
        let raw = accent_color().unwrap_or_else(Self::fallback_accent);
        AdaptiveColor::new(
            Hsla {
                l: raw.light.l.min(0.45),
                ..raw.light
            },
            Hsla {
                l: raw.dark.l.max(0.66),
                ..raw.dark
            },
        )
    }

    /// `AccentFillColorSecondary` (~90% opacity hover state).
    pub fn accent_secondary() -> AdaptiveColor {
        let base = Self::accent_default();
        with_alpha(base, 0.90, 0.90)
    }

    /// `AccentFillColorTertiary` (~80% opacity active/pressed state).
    pub fn accent_tertiary() -> AdaptiveColor {
        let base = Self::accent_default();
        with_alpha(base, 0.80, 0.80)
    }

    /// Subtle translucent accent wash for badges & recording state.
    pub fn accent_subtle() -> AdaptiveColor {
        let base = Self::accent_default();
        with_alpha(base, 0.11, 0.16)
    }

    // ── Control-Specific Surfaces ────────────────────────────────────────
    pub fn slider_thumb_outer() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFFF), rgba(0x454545FF))
    }

    pub fn segmented_trough() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x00000007), rgba(0x00000026))
    }

    pub fn segmented_active() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFFF), rgba(0xFFFFFF18))
    }

    pub fn dialog_surface() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFFF), rgba(0x2C2C2CFF))
    }

    pub fn dialog_footer() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xF3F3F3FF), rgba(0x202020FF))
    }

    pub fn smoke_scrim() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0x0000004D), rgba(0x00000066))
    }

    pub fn keycap_bg() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xFFFFFFCC), rgba(0xFFFFFF12))
    }

    // ── System Status Colors (InfoBar & Semantic Indicators) ─────────────
    pub fn success() -> AdaptiveColor {
        AdaptiveColor::new(rgb(0x0F7B0F), rgb(0x6CCB5F))
    }

    pub fn success_bg() -> AdaptiveColor {
        AdaptiveColor::new(rgb(0xDFF6DD), rgb(0x393D1B))
    }

    pub fn caution() -> AdaptiveColor {
        AdaptiveColor::new(rgb(0x9D5D00), rgb(0xFCE100))
    }

    pub fn caution_bg() -> AdaptiveColor {
        AdaptiveColor::new(rgb(0xFFF4CE), rgb(0x433519))
    }

    pub fn critical() -> AdaptiveColor {
        AdaptiveColor::new(rgb(0xC42B1C), rgb(0xFF99A4))
    }

    /// Hover fill for destructive action buttons.
    pub fn critical_secondary() -> AdaptiveColor {
        AdaptiveColor::new(rgb(0xB32619), rgb(0xFFAAB3))
    }

    /// Pressed fill for destructive action buttons.
    pub fn critical_tertiary() -> AdaptiveColor {
        AdaptiveColor::new(rgb(0x9E2115), rgb(0xE88893))
    }

    pub fn critical_bg() -> AdaptiveColor {
        AdaptiveColor::new(rgb(0xFDE7E9), rgb(0x442726))
    }

    pub fn critical_subtle() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xC42B1C14), rgba(0xFF99A41F))
    }

    pub fn info_bg() -> AdaptiveColor {
        AdaptiveColor::new(rgba(0xF4F4F4FF), rgba(0x272727FF))
    }
}

/// Raw `0xRRGGBB` semantic palette for pixel-buffer renderers (diagrams, thumbnails).
#[derive(Clone, Copy, Debug)]
pub struct FluentPalette {
    pub success: u32,
    pub caution: u32,
    pub critical: u32,
    pub text_secondary: u32,
}

impl FluentPalette {
    pub const LIGHT: Self = Self {
        success: 0x0F7B0F,
        caution: 0x9D5D00,
        critical: 0xC42B1C,
        text_secondary: 0x616161,
    };

    pub const DARK: Self = Self {
        success: 0x6CCB5F,
        caution: 0xFCE100,
        critical: 0xFF99A4,
        text_secondary: 0xC5C5C5,
    };

    pub fn for_dark(dark: bool) -> Self {
        if dark { Self::DARK } else { Self::LIGHT }
    }
}
