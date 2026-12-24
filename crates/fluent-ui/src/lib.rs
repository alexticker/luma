//! Native Windows 11 Fluent Design 2 / WinUI 3 component library for Rust on NSH.
//!
//! Architecture:
//! - [`tokens`]: Fluent 2 & WinUI 3 design tokens (live Windows `AccentPalette`, semantic Light/Dark
//!   colors, Segoe UI Variable type ramp, shape/stroke/control geometry, spacing, elevation, motion,
//!   and [`FLUENT_THEME_JSON`]).
//! - [`primitives`]: Shared Direct2D chrome (`InnerBorderEdge`, elevation border brushes, focus ring)
//!   and cached `SegoeIcons.ttf` vector glyphs + animated chevron morph.
//! - [`icons`]: Decoupled, zero-dependency, cached standalone `.svg` & path [`IconSource`]
//!   renderer matching WinUI 3's `IconSource` / `PathIcon` design.
//! - [`components`]: Production typed-Rust WinUI 3 controls shared identically across Luma and CenterDot.

pub mod components;
pub mod icons;
pub mod primitives;
pub mod tokens;

pub use components::{
    ButtonVariant, ColorPickerLabels, ComboBoxOption, InfoSeverity, NavItemSpec, SubmitHandler,
    accent_button, color_picker_dialog, combo_box, combo_box_sized, content_dialog,
    content_dialog_host, content_surface, destructive_button, divider, fluent_button,
    fluent_button_stretch, fluent_icon_button, fluent_number_box, fluent_slider, fluent_text_box,
    fluent_toggle_button, fluent_tooltip, info_bar, keycap, navigation_pane, page_container,
    section_header, segmented, segmented_compact, segmented_reactive, settings_card,
    settings_card_standalone, settings_card_with_body, settings_expander, settings_expander_row,
    settings_group, settings_stack, settings_sub_row, shortcut_keys, subtle_button, title_bar,
    title_bar_with_icon, toggle_switch,
};
pub use icons::{IconSource, icon, icon_colored, icon_sized, paint_icon};
pub use tokens::{FLUENT_THEME_JSON, FluentColors, FluentPalette};
