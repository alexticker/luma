//! Fluent UI 2 & WinUI 3 Design Token Layer.
//!
//! Organized strictly per the Fluent UI 2 taxonomy:
//! - [`accent`]: Single unified Windows `AccentPalette` registry reader (all 7 slots) & reactive signal.
//! - [`color`]: WinUI 3 Light & Dark semantic `FluentColors` + pixel-buffer `FluentPalette`.
//! - [`typography`]: Segoe UI Variable Type Ramp (sizes, line heights, font stacks).
//! - [`shape`]: Corner radius scale, stroke width scale, and WinUI 3 control geometry constants.
//! - [`spacing`]: Fluent 2 `2px`–`32px` spacing ladder and semantic padding tokens.
//! - [`elevation`]: Fluent 2 `shadow2`–`shadow64` overlay elevation ladder.
//! - [`motion`]: Fluent 2 + WinUI 3 durations, curves, springs, and entrance/exit presets.

pub mod accent;
pub mod color;
pub mod elevation;
pub mod motion;
pub mod shape;
pub mod spacing;
pub mod typography;

pub use accent::{
    AccentSlot, WindowsAccentPalette, accent_fill_default, accent_slots_or, reactive_accent_color,
    read_windows_accent_palette, system_attention_accent,
};
pub use color::{FluentColors, FluentPalette, with_alpha};
pub use elevation::{
    ELEVATION_2, ELEVATION_4, ELEVATION_8, ELEVATION_16, ELEVATION_28, ELEVATION_64,
    FluentElevation,
};
pub use motion::{
    CURVE_ACCELERATE_MAX, CURVE_ACCELERATE_MID, CURVE_ACCELERATE_MIN, CURVE_CHEVRON_FLIP,
    CURVE_DECELERATE_MAX, CURVE_DECELERATE_MID, CURVE_DECELERATE_MIN, CURVE_EASY_EASE,
    CURVE_EASY_EASE_MAX, CURVE_EXPANDER_COLLAPSE, CURVE_LINEAR, DURATION_EXPAND_MS,
    DURATION_FAST_MS, DURATION_FASTER_MS, DURATION_NORMAL_MS, DURATION_SLOW_MS, DURATION_SLOWER_MS,
    DURATION_ULTRA_FAST_MS, DURATION_ULTRA_SLOW_MS, FAST_OUT_SLOW_IN, SLOW_OUT_FAST_IN,
    bezier_easing, dialog_enter, dialog_entrance, dialog_exit, expander_reveal,
    nav_indicator_spring, page_entrance, scrim_fade, scrim_fade_in, scrim_fade_out,
    segmented_spring, slider_thumb_spring, switch_spring,
};
pub use shape::{
    CONTROL_CORNER_RADIUS, CONTROL_HEIGHT, NAV_INDICATOR_HEIGHT, NAV_INDICATOR_RADIUS,
    NAV_INDICATOR_WIDTH, NAV_ITEM_GAP, NAV_ITEM_HEIGHT, NAV_ITEM_STRIDE, NAV_PANE_WIDTH,
    OVERLAY_CORNER_RADIUS, RADIUS_2XLARGE, RADIUS_3XLARGE, RADIUS_4XLARGE, RADIUS_5XLARGE,
    RADIUS_6XLARGE, RADIUS_CIRCULAR, RADIUS_LARGE, RADIUS_MEDIUM, RADIUS_NONE, RADIUS_SMALL,
    RADIUS_XLARGE, SETTINGS_CARD_MIN_HEIGHT, SETTINGS_SUB_ROW_INDENT, SETTINGS_SUB_ROW_MIN_HEIGHT,
    SLIDER_THUMB_INNER, SLIDER_THUMB_OUTER, SLIDER_TRACK_HEIGHT, SLIDER_TRACK_RADIUS, STROKE_THICK,
    STROKE_THICKER, STROKE_THICKEST, STROKE_THIN, SWITCH_THUMB_SIZE, SWITCH_THUMB_TRAVEL,
    SWITCH_TRACK_HEIGHT, SWITCH_TRACK_WIDTH, TITLE_BAR_HEIGHT,
};
pub use spacing::{
    CONTROL_PAD_X, DIALOG_PAD, SETTINGS_CARD_PAD_X, SPACE_L, SPACE_M, SPACE_M_NUDGE, SPACE_NONE,
    SPACE_S, SPACE_S_NUDGE, SPACE_XL, SPACE_XS, SPACE_XXL, SPACE_XXS, SPACE_XXXL,
};
pub use typography::{
    FONT_ICONS, FONT_MONO, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_BODY_2, LINE_HEIGHT_BODY_LARGE,
    LINE_HEIGHT_BODY_NATURAL, LINE_HEIGHT_CAPTION, LINE_HEIGHT_CAPTION_2, LINE_HEIGHT_DISPLAY,
    LINE_HEIGHT_SUBTITLE, LINE_HEIGHT_SUBTITLE_1, LINE_HEIGHT_SUBTITLE_2, LINE_HEIGHT_TITLE,
    LINE_HEIGHT_TITLE_1, LINE_HEIGHT_TITLE_2, LINE_HEIGHT_TITLE_3, LINE_HEIGHT_TITLE_LARGE,
    TYPE_BODY, TYPE_BODY_2, TYPE_BODY_LARGE, TYPE_BODY_STRONG, TYPE_CAPTION, TYPE_CAPTION_2,
    TYPE_DISPLAY, TYPE_SMALL_CAPTION, TYPE_SUBTITLE, TYPE_SUBTITLE_1, TYPE_SUBTITLE_2, TYPE_TITLE,
    TYPE_TITLE_1, TYPE_TITLE_2, TYPE_TITLE_3, TYPE_TITLE_LARGE,
};

/// Minimal NSH base theme override JSON aligned to official WinUI 3 desktop tokens.
///
/// Controls inside `fluent-ui` style themselves purely through typed [`nsh_core::element::Style`]
/// and [`FluentColors`]; this JSON keeps NSH's host default text/caret/selection colors
/// synchronized with WinUI 3 (`#f3f3f3`/`#202020` base, `#1b1b1b`/`#ffffff` ink, `#005fb8`/
/// `#60cdff` fallback accent) while matching Fluent 2 (`DESIGN.md`) `4px` (`0.25rem`) control
/// radius and `#d1d1d1` Light input stroke.
pub const FLUENT_THEME_JSON: &str = r##"{
  "cssVars": {
    "theme": {
      "radius": "0.25rem"
    },
    "light": {
      "background": "#f3f3f3",
      "foreground": "#1b1b1b",
      "card": "#fbfbfb",
      "card-foreground": "#1b1b1b",
      "popover": "#f9f9f9",
      "popover-foreground": "#1b1b1b",
      "primary": "#005fb8",
      "primary-foreground": "#ffffff",
      "secondary": "#f6f6f6",
      "secondary-foreground": "#1b1b1b",
      "muted": "#eeeeee",
      "muted-foreground": "#616161",
      "accent": "#eaeaea",
      "accent-foreground": "#1b1b1b",
      "destructive": "#c42b1c",
      "destructive-foreground": "#ffffff",
      "border": "#e5e5e5",
      "input": "#d1d1d1",
      "ring": "#005fb8",
      "sidebar": "#f3f3f3",
      "sidebar-foreground": "#1b1b1b",
      "sidebar-primary": "#005fb8",
      "sidebar-primary-foreground": "#ffffff",
      "sidebar-accent": "#eaeaea",
      "sidebar-accent-foreground": "#1b1b1b",
      "sidebar-border": "#e5e5e5",
      "sidebar-ring": "#005fb8"
    },
    "dark": {
      "background": "#202020",
      "foreground": "#ffffff",
      "card": "#2b2b2b",
      "card-foreground": "#ffffff",
      "popover": "#2c2c2c",
      "popover-foreground": "#ffffff",
      "primary": "#60cdff",
      "primary-foreground": "#000000",
      "secondary": "#2d2d2d",
      "secondary-foreground": "#ffffff",
      "muted": "#292929",
      "muted-foreground": "#c5c5c5",
      "accent": "#323232",
      "accent-foreground": "#ffffff",
      "destructive": "#ff99a4",
      "destructive-foreground": "#000000",
      "border": "#383838",
      "input": "#464646",
      "ring": "#60cdff",
      "sidebar": "#202020",
      "sidebar-foreground": "#ffffff",
      "sidebar-primary": "#60cdff",
      "sidebar-primary-foreground": "#000000",
      "sidebar-accent": "#2d2d2d",
      "sidebar-accent-foreground": "#ffffff",
      "sidebar-border": "#383838",
      "sidebar-ring": "#60cdff"
    }
  }
}"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluent_theme_json_parses_cleanly() {
        let tokens = nsh_base::tokens_of(Some(FLUENT_THEME_JSON))
            .expect("FLUENT_THEME_JSON must parse cleanly");
        assert!(tokens.color("primary").is_some());
        assert!(tokens.color("background").is_some());
        assert!(tokens.color("foreground").is_some());
        assert!(tokens.color("card").is_some());
        assert!(tokens.color("border").is_some());
        assert!(tokens.color("input").is_some());
        assert!(tokens.color("ring").is_some());
        assert!(tokens.color("destructive").is_some());
    }
}
