//! Official Microsoft WinUI 3 / Fluent Design 2 component library for Luma on NSH.
//!
//! Architecture:
//! - [`theme`]: WinUI 3 Light & Dark `AdaptiveColor` tokens, reactive Windows system accent color,
//!   Segoe UI Variable Type Ramp, and control geometry constants.
//! - [`motion`]: Official Fluent Motion curves (`ControlFastOutSlowIn`, springs, entrance reveals).
//! - [`icons`]: Official Microsoft Fluent UI System Icons (`20px Regular`) rendered via Direct2D.
//! - [`controls`]: Pure typed Rust WinUI 3 controls tailored to Luma with zero unused bloat.

pub mod controls;
pub mod icons;
pub mod motion;
pub mod theme;

pub use controls::{
    ButtonVariant, InfoSeverity, NavItemSpec, accent_button, content_surface, divider,
    fluent_button, fluent_icon_button, fluent_number_box_sized, fluent_number_stepper,
    fluent_slider, info_bar, navigation_pane, page_container, section_header,
    segmented, segmented_reactive, settings_card_standalone, settings_group, settings_stack,
    title_bar, title_bar_with_icon, toggle_switch,
};
pub use icons::{FluentIcon, icon, icon_colored, icon_sized};
pub use theme::{FLUENT_THEME_JSON, FluentColors, FluentPalette};
