//! Official Microsoft WinUI 3 `InfoBar` (`InfoBar.xaml`, `InfoBar_themeresources.xaml`,
//! `InfoBarPanel.cpp`, `Common_themeresources_any.xaml`):
//! - Outer `1px` `CardStrokeColorDefault` border (`ControlCornerRadius = 4px`) using WinUI 3's
//!   default `BackgroundSizing="InnerBorderEdge"` (border composites over the parent surface,
//!   severity fill sits inside the `1px` border with concentric `3px` radius).
//! - Inner `48px` minimum height (`InfoBarMinHeight = 48`), `16px` left/right padding
//!   (`InfoBarContentRootPadding = 16,0,0,0`, `InfoBarPanelMargin = 0,0,16,0`), top-aligned icon
//!   with `InfoBarIconMargin = 0,16,14,16`, and single-item `InfoBarPanel` vertical padding
//!   `InfoBarPanelVerticalOrientationPadding = 0,14,0,18`.
//! - Exact Windows 11 `Segoe Fluent Icons` `16px` status badge geometry (`U+F136` `15×15` circle
//!   at `(0, 1)` + `U+F13F`/`U+F13E`/`U+F13C`/`U+F13D` glyphs) from
//!   [`crate::primitives::segoe_glyphs`], `SystemFillColorAttentionBrush` from
//!   [`crate::tokens::accent`], and `TextFillColorInverseBrush` (`#FFFFFF` Light / `#E4000000` Dark).

use crate::{
    primitives::{segoe_glyphs::SegoeGlyph, surface::inner_border_edge_outline},
    tokens::{
        CONTROL_CORNER_RADIUS, FluentColors, LINE_HEIGHT_BODY_NATURAL, TYPE_BODY,
        accent::system_attention_accent, expander_reveal,
    },
};
use nsh_core::{
    canvas::FillRule,
    element::{FontWeight, Painter, canvas, color as resolve_color},
    geometry::px,
    prelude::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoSeverity {
    Informational,
    Success,
    Warning,
    Error,
}

const fn severity_glyph(severity: InfoSeverity) -> SegoeGlyph {
    match severity {
        InfoSeverity::Informational => SegoeGlyph::StatusInfo,
        InfoSeverity::Success => SegoeGlyph::StatusSuccess,
        InfoSeverity::Warning => SegoeGlyph::StatusWarning,
        InfoSeverity::Error => SegoeGlyph::StatusError,
    }
}

fn severity_badge(severity: InfoSeverity) -> impl IntoElement {
    let badge_fg = FluentColors::text_inverse();
    let glyph = severity_glyph(severity);
    canvas(move || {
        let badge_bg = match severity {
            InfoSeverity::Informational => system_attention_accent(),
            InfoSeverity::Success => FluentColors::success(),
            InfoSeverity::Warning => FluentColors::caution(),
            InfoSeverity::Error => FluentColors::critical(),
        };
        let bg = resolve_color(badge_bg);
        let fg = resolve_color(badge_fg);
        Painter::new()
            .fill_color(bg)
            .fill_path(SegoeGlyph::StatusCircle.path(), FillRule::NonZero)
            .fill_color(fg)
            .fill_path(glyph.path(), FillRule::NonZero)
    })
    .size(px(16.0))
    .flex_shrink(0.0)
    .mt(px(16.0))
    .mr(px(14.0))
    .mb(px(16.0))
    .pointer_events(PointerEvents::None)
}

pub fn info_bar(
    severity: InfoSeverity,
    message: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    let reveal = motion().entering(expander_reveal());
    let bg = match severity {
        InfoSeverity::Informational => FluentColors::info_bg(),
        InfoSeverity::Success => FluentColors::success_bg(),
        InfoSeverity::Warning => FluentColors::caution_bg(),
        InfoSeverity::Error => FluentColors::critical_bg(),
    };

    // Reserve 1px outer layout inset for the 1px `CardStrokeColorDefault` outline (`offset = 0`).
    // Drawing the border as a flush solid outline on the filled inner box guarantees exact WinUI 3
    // `BackgroundSizing="InnerBorderEdge"` compositing over the parent surface with zero subpixel
    // seam between fill and border at fractional DPI scales (e.g. 125%, 150%, 175%, 225%).
    // `18.6667px` (`14 * 4/3`) matches WinUI 3 `Segoe UI Variable` 14px natural line height so
    // `14 + 18.6667 + 18 = 50.6667dip` interior + 1px top/bottom border = uniform `52.44dip` (`118px` at 225%).
    view().bind_motion(&reveal).w_full().p(px(1.0)).child(
        inner_border_edge_outline(
            view()
                .w_full()
                .flex_row()
                .items_start()
                .min_h(px(48.0))
                .pl(px(16.0))
                .pr(px(16.0))
                .bg(bg),
            CONTROL_CORNER_RADIUS,
            FluentColors::card_stroke(),
        )
        .child(severity_badge(severity))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .pt(px(14.0))
                .pb(px(18.0))
                .child(
                    text(message)
                        .text_size(px(TYPE_BODY))
                        .line_height(px(LINE_HEIGHT_BODY_NATURAL))
                        .font_weight(FontWeight::NORMAL)
                        .whitespace_normal()
                        .text_color(FluentColors::text_primary()),
                ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::color::rgba;

    #[test]
    fn all_segoe_infobar_glyphs_parse_cleanly() {
        let _ = SegoeGlyph::StatusCircle.path();
        for severity in [
            InfoSeverity::Informational,
            InfoSeverity::Success,
            InfoSeverity::Warning,
            InfoSeverity::Error,
        ] {
            let _ = severity_glyph(severity).path();
        }
    }

    #[test]
    fn inverse_icon_foreground_matches_winui3_tokens() {
        let inverse = FluentColors::text_inverse();
        assert_eq!(inverse.light, rgba(0xFFFFFFFF).into());
        assert_eq!(inverse.dark, rgba(0x000000E4).into());
    }

    #[test]
    fn infobar_vertical_metrics_match_winui3_height() {
        let total_dip = 1.0 + 14.0 + LINE_HEIGHT_BODY_NATURAL + 18.0 + 1.0;
        assert!((total_dip - 52.6667).abs() < 0.01);
    }

    #[cfg(windows)]
    #[test]
    fn windows_attention_accent_slots_are_opaque() {
        use crate::tokens::accent::{AccentSlot, read_windows_accent_palette};
        if let Some(palette) = read_windows_accent_palette() {
            let accent = palette.adaptive(AccentSlot::Base, AccentSlot::Light2);
            assert!((accent.light.a - 1.0).abs() < f32::EPSILON);
            assert!((accent.dark.a - 1.0).abs() < f32::EPSILON);
        }
    }
}
