//! App-owned standalone `.svg` icons for Luma, rendered through [`fluent_ui::IconSource`].

use fluent_ui::IconSource;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LumaIcon {
    Clock,
    Color,
    Contrast,
    Delete,
    Download,
    Flash,
    Globe,
    Hdr,
    HdrOff,
    Info,
    Input,
    Keyboard,
    Link,
    Monitor,
    MonitorOff,
    Moon,
    Mouse,
    Power,
    Settings,
    Sliders,
    Star,
    Theme,
}

impl LumaIcon {
    #[inline]
    pub const fn svg(self) -> &'static str {
        match self {
            Self::Clock => include_str!("../../assets/icons/clock.svg"),
            Self::Color => include_str!("../../assets/icons/color.svg"),
            Self::Contrast => include_str!("../../assets/icons/contrast.svg"),
            Self::Delete => include_str!("../../assets/icons/delete.svg"),
            Self::Download => include_str!("../../assets/icons/download.svg"),
            Self::Flash => include_str!("../../assets/icons/flash.svg"),
            Self::Globe => include_str!("../../assets/icons/globe.svg"),
            Self::Hdr => include_str!("../../assets/icons/hdr.svg"),
            Self::HdrOff => include_str!("../../assets/icons/hdr-off.svg"),
            Self::Info => include_str!("../../assets/icons/info.svg"),
            Self::Input => include_str!("../../assets/icons/input.svg"),
            Self::Keyboard => include_str!("../../assets/icons/keyboard.svg"),
            Self::Link => include_str!("../../assets/icons/link.svg"),
            Self::Monitor => include_str!("../../assets/icons/monitor.svg"),
            Self::MonitorOff => include_str!("../../assets/icons/monitor-off.svg"),
            Self::Moon => include_str!("../../assets/icons/moon.svg"),
            Self::Mouse => include_str!("../../assets/icons/mouse.svg"),
            Self::Power => include_str!("../../assets/icons/power.svg"),
            Self::Settings => include_str!("../../assets/icons/settings.svg"),
            Self::Sliders => include_str!("../../assets/icons/sliders.svg"),
            Self::Star => include_str!("../../assets/icons/star.svg"),
            Self::Theme => include_str!("../../assets/icons/theme.svg"),
        }
    }
}

impl From<LumaIcon> for IconSource {
    #[inline]
    fn from(icon: LumaIcon) -> Self {
        Self::svg(icon.svg())
    }
}

#[cfg(test)]
mod tests {
    use super::LumaIcon;
    use fluent_ui::IconSource;

    const ALL_ICONS: [LumaIcon; 22] = [
        LumaIcon::Clock,
        LumaIcon::Color,
        LumaIcon::Contrast,
        LumaIcon::Delete,
        LumaIcon::Download,
        LumaIcon::Flash,
        LumaIcon::Globe,
        LumaIcon::Hdr,
        LumaIcon::HdrOff,
        LumaIcon::Info,
        LumaIcon::Input,
        LumaIcon::Keyboard,
        LumaIcon::Link,
        LumaIcon::Monitor,
        LumaIcon::MonitorOff,
        LumaIcon::Moon,
        LumaIcon::Mouse,
        LumaIcon::Power,
        LumaIcon::Settings,
        LumaIcon::Sliders,
        LumaIcon::Star,
        LumaIcon::Theme,
    ];

    #[test]
    fn all_luma_icons_parse_and_have_expected_viewboxes() {
        for icon in ALL_ICONS {
            assert!(
                !icon.svg().trim().is_empty(),
                "SVG markup must be non-empty for {icon:?}"
            );

            let source: IconSource = icon.into();
            let expected_viewbox = match icon {
                LumaIcon::Hdr | LumaIcon::HdrOff => (30.0, 20.0),
                _ => (20.0, 20.0),
            };
            assert_eq!(
                source.viewbox_size(),
                expected_viewbox,
                "unexpected viewBox for {icon:?}"
            );

            let _ = fluent_ui::paint_icon(icon, 18.0, Default::default());
        }
    }
}
