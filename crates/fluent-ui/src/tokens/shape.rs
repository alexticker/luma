//! Fluent 2 (`DESIGN.md`) corner-radius & stroke-width scales paired with official
//! Windows 11 WinUI 3 desktop control geometry constants.
//!
//! Desktop WinUI 3 dimensions (`32px` buttons & inputs, `22px` Slider thumb, `68px`
//! `SettingsCard`, `52px` `SettingsExpander` sub-row) take precedence where web Fluent 2
//! (`DESIGN.md`, e.g. `30px` input) differs.

// ── Corner Radius Scale (Fluent 2 `DESIGN.md` + WinUI 3) ─────────────────────
pub const RADIUS_NONE: f32 = 0.0;
/// `borderRadiusSmall` (`2px`): checkboxes, slider tracks, nav selection pill.
pub const RADIUS_SMALL: f32 = 2.0;
/// `borderRadiusMedium` (`4px`): matches WinUI 3 `ControlCornerRadius`.
pub const RADIUS_MEDIUM: f32 = 4.0;
/// `borderRadiusLarge` (`6px`): larger controls and cards.
pub const RADIUS_LARGE: f32 = 6.0;
/// `borderRadiusXLarge` (`8px`): matches WinUI 3 `OverlayCornerRadius`.
pub const RADIUS_XLARGE: f32 = 8.0;
/// `borderRadius2XLarge` (`12px`): large surfaces and cards.
pub const RADIUS_2XLARGE: f32 = 12.0;
/// `borderRadius3XLarge` (`16px`): hero / oversized surfaces.
pub const RADIUS_3XLARGE: f32 = 16.0;
/// `borderRadius4XLarge` (`24px`).
pub const RADIUS_4XLARGE: f32 = 24.0;
/// `borderRadius5XLarge` (`32px`).
pub const RADIUS_5XLARGE: f32 = 32.0;
/// `borderRadius6XLarge` (`40px`).
pub const RADIUS_6XLARGE: f32 = 40.0;
/// `borderRadiusCircular` (`10000px`): pills, toggles, badges, avatars.
pub const RADIUS_CIRCULAR: f32 = 10_000.0;

/// `ControlCornerRadius` (`4px`): buttons, text inputs, nav items, settings cards.
pub const CONTROL_CORNER_RADIUS: f32 = RADIUS_MEDIUM;
/// `OverlayCornerRadius` (`8px`): dialogs, flyouts, popovers, NavigationView content layer.
pub const OVERLAY_CORNER_RADIUS: f32 = RADIUS_XLARGE;

// ── Stroke Width Scale (Fluent 2 `DESIGN.md`) ────────────────────────────────
/// `strokeWidthThin` (`1px`): standard control, card, and divider borders.
pub const STROKE_THIN: f32 = 1.0;
/// `strokeWidthThick` (`2px`): outer keyboard focus ring & active text-input accent bar.
pub const STROKE_THICK: f32 = 2.0;
/// `strokeWidthThicker` (`3px`): navigation indicator pill thickness.
pub const STROKE_THICKER: f32 = 3.0;
/// `strokeWidthThickest` (`4px`): high-emphasis accent borders.
pub const STROKE_THICKEST: f32 = 4.0;

// ── Control Geometry (WinUI 3 Desktop Native Parity) ─────────────────────────
/// Standard interactive button / input height (`32px`).
pub const CONTROL_HEIGHT: f32 = 32.0;

/// `NavigationView` left pane & title bar metrics (`NavigationView_themeresources.xaml`).
pub const TITLE_BAR_HEIGHT: f32 = 32.0;
pub const NAV_PANE_WIDTH: f32 = 188.0;
pub const NAV_ITEM_HEIGHT: f32 = 36.0;
/// Official `NavigationViewItemButtonMargin = "4,2"` (`2px` bottom + `2px` top = `4px` gap).
pub const NAV_ITEM_GAP: f32 = 4.0;
pub const NAV_ITEM_STRIDE: f32 = NAV_ITEM_HEIGHT + NAV_ITEM_GAP;
pub const NAV_INDICATOR_WIDTH: f32 = 3.0;
pub const NAV_INDICATOR_HEIGHT: f32 = 16.0;
pub const NAV_INDICATOR_RADIUS: f32 = 2.0;

/// `ToggleSwitch` official geometry (`ToggleSwitch_themeresources.xaml`).
pub const SWITCH_TRACK_WIDTH: f32 = 40.0;
pub const SWITCH_TRACK_HEIGHT: f32 = 20.0;
pub const SWITCH_THUMB_SIZE: f32 = 12.0;
pub const SWITCH_THUMB_TRAVEL: f32 = 20.0;

/// `Slider` official geometry (`Slider_themeresources.xaml`: 18px thumb + `Margin="-2"` = 22px circle).
pub const SLIDER_TRACK_HEIGHT: f32 = 4.0;
pub const SLIDER_TRACK_RADIUS: f32 = 2.0;
pub const SLIDER_THUMB_OUTER: f32 = 22.0;
pub const SLIDER_THUMB_INNER: f32 = 12.0;

/// `SettingsCard` & `SettingsExpander` official geometry (`CommunityToolkit.WinUI.Controls`).
pub const SETTINGS_CARD_MIN_HEIGHT: f32 = 68.0;
/// Official `DefaultSettingsExpanderItemStyle` minimum height (`52px`).
pub const SETTINGS_SUB_ROW_MIN_HEIGHT: f32 = 52.0;
/// Official `SettingsExpanderItemPadding.Left` (`16 + 2 + 20 + 20 = 58px` aligned to header title).
pub const SETTINGS_SUB_ROW_INDENT: f32 = 58.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winui3_desktop_parity_dimensions_preserved() {
        assert_eq!(CONTROL_CORNER_RADIUS, 4.0);
        assert_eq!(CONTROL_CORNER_RADIUS, RADIUS_MEDIUM);
        assert_eq!(OVERLAY_CORNER_RADIUS, 8.0);
        assert_eq!(OVERLAY_CORNER_RADIUS, RADIUS_XLARGE);
        assert_eq!(CONTROL_HEIGHT, 32.0);
        assert_eq!(SWITCH_TRACK_WIDTH, 40.0);
        assert_eq!(SWITCH_TRACK_HEIGHT, 20.0);
        assert_eq!(SLIDER_THUMB_OUTER, 22.0);
        assert_eq!(SLIDER_THUMB_INNER, 12.0);
        assert_eq!(SETTINGS_CARD_MIN_HEIGHT, 68.0);
        assert_eq!(SETTINGS_SUB_ROW_MIN_HEIGHT, 52.0);
        assert_eq!(NAV_ITEM_STRIDE, 40.0);
    }

    #[test]
    fn radius_and_stroke_scales_are_strictly_monotonic() {
        let radii = [
            RADIUS_NONE,
            RADIUS_SMALL,
            RADIUS_MEDIUM,
            RADIUS_LARGE,
            RADIUS_XLARGE,
            RADIUS_2XLARGE,
            RADIUS_3XLARGE,
            RADIUS_4XLARGE,
            RADIUS_5XLARGE,
            RADIUS_6XLARGE,
            RADIUS_CIRCULAR,
        ];
        assert!(radii.windows(2).all(|w| w[0] < w[1]));

        let strokes = [STROKE_THIN, STROKE_THICK, STROKE_THICKER, STROKE_THICKEST];
        assert!(strokes.windows(2).all(|w| w[0] < w[1]));
    }
}
