//! Complete Fluent 2 (`DESIGN.md`) & WinUI 3 (`TextBlock_themeresources.xaml`)
//! Segoe UI Variable Type Ramp: font sizes, line heights, and Windows 11 font stacks.

// ── Type Ramp (WinUI 3 + Fluent 2 `DESIGN.md`) ───────────────────────────────
/// `DisplayTextBlockFontSize` / Fluent 2 `display` (`68px / 92px`, Semibold 600).
pub const TYPE_DISPLAY: f32 = 68.0;
pub const LINE_HEIGHT_DISPLAY: f32 = 92.0;

/// `TitleLargeTextBlockFontSize` / Fluent 2 `largeTitle` (`40px / 52px`, Semibold 600).
pub const TYPE_TITLE_LARGE: f32 = 40.0;
pub const LINE_HEIGHT_TITLE_LARGE: f32 = 52.0;

/// Fluent 2 `title1` (`32px / 40px`, Semibold 600).
pub const TYPE_TITLE_1: f32 = 32.0;
pub const LINE_HEIGHT_TITLE_1: f32 = 40.0;

/// WinUI 3 `TitleTextBlockFontSize` / Fluent 2 `title2` (`28px / 36px`, Semibold 600).
pub const TYPE_TITLE: f32 = 28.0;
pub const LINE_HEIGHT_TITLE: f32 = 36.0;
/// Alias for [`TYPE_TITLE`] matching Fluent 2 `title2`.
pub const TYPE_TITLE_2: f32 = TYPE_TITLE;
/// Alias for [`LINE_HEIGHT_TITLE`] matching Fluent 2 `title2`.
pub const LINE_HEIGHT_TITLE_2: f32 = LINE_HEIGHT_TITLE;

/// Fluent 2 `title3` (`24px / 32px`, Semibold 600).
pub const TYPE_TITLE_3: f32 = 24.0;
pub const LINE_HEIGHT_TITLE_3: f32 = 32.0;

/// WinUI 3 `SubtitleTextBlockFontSize` / Fluent 2 `subtitle1` (`20px / 28px`, Semibold 600).
pub const TYPE_SUBTITLE: f32 = 20.0;
pub const LINE_HEIGHT_SUBTITLE: f32 = 28.0;
/// Alias for [`TYPE_SUBTITLE`] matching Fluent 2 `subtitle1`.
pub const TYPE_SUBTITLE_1: f32 = TYPE_SUBTITLE;
/// Alias for [`LINE_HEIGHT_SUBTITLE`] matching Fluent 2 `subtitle1`.
pub const LINE_HEIGHT_SUBTITLE_1: f32 = LINE_HEIGHT_SUBTITLE;

/// WinUI 3 `BodyLargeTextBlockFontSize` (`18px / 24px`).
pub const TYPE_BODY_LARGE: f32 = 18.0;
pub const LINE_HEIGHT_BODY_LARGE: f32 = 24.0;

/// Fluent 2 `subtitle2` / `body2` (`16px / 22px`).
pub const TYPE_SUBTITLE_2: f32 = 16.0;
pub const LINE_HEIGHT_SUBTITLE_2: f32 = 22.0;
/// Alias for [`TYPE_SUBTITLE_2`] matching Fluent 2 `body2`.
pub const TYPE_BODY_2: f32 = TYPE_SUBTITLE_2;
/// Alias for [`LINE_HEIGHT_SUBTITLE_2`] matching Fluent 2 `body2`.
pub const LINE_HEIGHT_BODY_2: f32 = LINE_HEIGHT_SUBTITLE_2;

/// WinUI 3 `BodyStrong` / `Body` / Fluent 2 `body1` (`14px / 20px`).
pub const TYPE_BODY_STRONG: f32 = 14.0;
pub const TYPE_BODY: f32 = 14.0;
pub const LINE_HEIGHT_BODY: f32 = 20.0;
/// Natural `Segoe UI Variable` `14px` desktop line height (`14 * 4/3 = 18.6667dip`)
/// used by WinUI 3 `InfoBar` single-line vertical padding math.
pub const LINE_HEIGHT_BODY_NATURAL: f32 = 18.6667;

/// WinUI 3 `CaptionTextBlockFontSize` / Fluent 2 `caption1` (`12px / 16px`).
pub const TYPE_CAPTION: f32 = 12.0;
pub const LINE_HEIGHT_CAPTION: f32 = 16.0;

/// Compact desktop badge/keycap caption (`11px`).
pub const TYPE_SMALL_CAPTION: f32 = 11.0;

/// Fluent 2 `caption2` (`10px / 14px`).
pub const TYPE_CAPTION_2: f32 = 10.0;
pub const LINE_HEIGHT_CAPTION_2: f32 = 14.0;

// ── Font Families ────────────────────────────────────────────────────────────
/// Official Windows 11 UI font family stack.
pub const FONT_UI: &str = "Segoe UI Variable";
/// Official Windows 11 monospace font family (`DESIGN.md` / Windows Terminal standard).
pub const FONT_MONO: &str = "Cascadia Code";
/// Official Windows 11 icon font family.
pub const FONT_ICONS: &str = "Segoe Fluent Icons";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_ramp_is_strictly_monotonic() {
        let sizes = [
            TYPE_CAPTION_2,
            TYPE_SMALL_CAPTION,
            TYPE_CAPTION,
            TYPE_BODY,
            TYPE_SUBTITLE_2,
            TYPE_BODY_LARGE,
            TYPE_SUBTITLE,
            TYPE_TITLE_3,
            TYPE_TITLE,
            TYPE_TITLE_1,
            TYPE_TITLE_LARGE,
            TYPE_DISPLAY,
        ];
        assert!(sizes.windows(2).all(|w| w[0] < w[1]));

        let line_heights = [
            LINE_HEIGHT_CAPTION_2,
            LINE_HEIGHT_CAPTION,
            LINE_HEIGHT_BODY,
            LINE_HEIGHT_SUBTITLE_2,
            LINE_HEIGHT_BODY_LARGE,
            LINE_HEIGHT_SUBTITLE,
            LINE_HEIGHT_TITLE_3,
            LINE_HEIGHT_TITLE,
            LINE_HEIGHT_TITLE_1,
            LINE_HEIGHT_TITLE_LARGE,
            LINE_HEIGHT_DISPLAY,
        ];
        assert!(line_heights.windows(2).all(|w| w[0] < w[1]));
    }
}
