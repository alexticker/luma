//! Official Microsoft **Fluent UI System Icons** (`20px Regular`, `viewBox="0 0 20 20"`) rendered
//! natively via Direct2D cached SVG [`Path`]s.

mod paths;

use crate::theme::FluentColors;
use nsh_core::{
    canvas::{FillRule, Path, svg_path},
    element::{AdaptiveColor, Painter, canvas, color as resolve_color},
    geometry::px,
    prelude::*,
};
use std::sync::OnceLock;

const ICON_VIEWBOX: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum FluentIcon {
    Star = 0,
    Monitor,
    MonitorOff,
    Settings,
    Color,
    Contrast,
    Theme,
    Globe,
    Power,
    Keyboard,
    Info,
    Delete,
    Clock,
    Link,
    Moon,
    Mouse,
    Sliders,
    Input,
    Download,
    Flash,
    Hdr,
    HdrOff,
}

const ICON_COUNT: usize = 22;

impl FluentIcon {
    pub const fn svg_path_data(self) -> &'static str {
        match self {
            Self::Star => paths::STAR,
            Self::Monitor => paths::MONITOR,
            Self::MonitorOff => paths::MONITOR_OFF,
            Self::Settings => paths::SETTINGS,
            Self::Color => paths::COLOR,
            Self::Contrast => paths::CONTRAST,
            Self::Theme => paths::THEME,
            Self::Globe => paths::GLOBE,
            Self::Power => paths::POWER,
            Self::Keyboard => paths::KEYBOARD,
            Self::Info => paths::INFO,
            Self::Delete => paths::DELETE,
            Self::Clock => paths::CLOCK,
            Self::Link => paths::LINK,
            Self::Moon => paths::MOON,
            Self::Mouse => paths::MOUSE,
            Self::Sliders => paths::SLIDERS,
            Self::Input => paths::INPUT,
            Self::Download => paths::DOWNLOAD,
            Self::Flash => paths::FLASH,
            Self::Hdr => paths::HDR,
            Self::HdrOff => paths::HDR_OFF,
        }
    }

    pub const fn viewbox_width(self) -> f32 {
        match self {
            Self::Hdr | Self::HdrOff => 30.0,
            _ => ICON_VIEWBOX,
        }
    }

    fn cached_path(self) -> &'static Path {
        static CACHE: [OnceLock<Path>; ICON_COUNT] = [const { OnceLock::new() }; ICON_COUNT];
        CACHE[self as usize].get_or_init(|| svg_path(self.svg_path_data()))
    }
}

/// Renders an 18×18 WinUI 3 navigation/inline icon.
pub fn icon(kind: FluentIcon) -> impl IntoElement {
    icon_colored(kind, FluentColors::text_primary())
}

/// Renders an 18×18 WinUI 3 icon tinted with `color`.
pub fn icon_colored(kind: FluentIcon, color: AdaptiveColor) -> impl IntoElement {
    icon_sized(kind, 18.0, color)
}

/// Renders a WinUI 3 icon scaled from its `viewBox` height (`20px`) to `size` DIPs.
pub fn icon_sized(kind: FluentIcon, size: f32, color: AdaptiveColor) -> impl IntoElement {
    let scale = size / ICON_VIEWBOX;
    let width = size * (kind.viewbox_width() / ICON_VIEWBOX);

    let painter = canvas(move || {
        let ink = resolve_color(color);
        let path = kind.cached_path();
        Painter::new()
            .scale(scale, scale)
            .fill_color(ink)
            .fill_path(path, FillRule::NonZero)
    })
    .w(px(width))
    .h(px(size))
    .pointer_events(PointerEvents::None);

    view()
        .w(px(width))
        .h(px(size))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .child(painter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_fluent_svg_paths_parse_cleanly() {
        let all = [
            FluentIcon::Star,
            FluentIcon::Monitor,
            FluentIcon::MonitorOff,
            FluentIcon::Settings,
            FluentIcon::Color,
            FluentIcon::Contrast,
            FluentIcon::Theme,
            FluentIcon::Globe,
            FluentIcon::Power,
            FluentIcon::Keyboard,
            FluentIcon::Info,
            FluentIcon::Delete,
            FluentIcon::Clock,
            FluentIcon::Link,
            FluentIcon::Moon,
            FluentIcon::Mouse,
            FluentIcon::Sliders,
            FluentIcon::Input,
            FluentIcon::Download,
            FluentIcon::Flash,
            FluentIcon::Hdr,
            FluentIcon::HdrOff,
        ];
        assert_eq!(all.len(), ICON_COUNT);
        for k in all {
            assert!(!k.svg_path_data().is_empty());
            let _ = k.cached_path();
        }
    }
}
