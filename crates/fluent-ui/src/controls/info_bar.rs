//! Official Microsoft WinUI 3 `InfoBar` (`InfoBar_themeresources.xaml`) with `48px` minimum
//! height, semantic filled status badge, and Fluent entrance motion.

use crate::{
    motion::expander_reveal,
    theme::{
        FluentColors,
        geometry::{CONTROL_CORNER_RADIUS, TYPE_BODY},
    },
};
use nsh_core::{
    element::{AdaptiveColor, FontWeight},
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

pub fn info_bar(
    severity: InfoSeverity,
    message: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    let reveal = motion().entering(expander_reveal());
    let (bg, badge_bg, badge_fg, glyph): (
        AdaptiveColor,
        AdaptiveColor,
        AdaptiveColor,
        &'static str,
    ) = match severity {
        InfoSeverity::Informational => (
            FluentColors::info_bg(),
            FluentColors::accent_default(),
            FluentColors::text_on_accent(),
            "i",
        ),
        InfoSeverity::Success => (
            FluentColors::success_bg(),
            FluentColors::success(),
            FluentColors::text_on_accent(),
            "✓",
        ),
        InfoSeverity::Warning => (
            FluentColors::caution_bg(),
            FluentColors::caution(),
            FluentColors::text_on_accent(),
            "!",
        ),
        InfoSeverity::Error => (
            FluentColors::critical_bg(),
            FluentColors::critical(),
            FluentColors::text_on_accent(),
            "×",
        ),
    };

    let status_badge = view()
        .size(px(18.0))
        .rounded_full()
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .bg(badge_bg)
        .child(
            text(glyph)
                .text_size(px(11.0))
                .font_weight(FontWeight::BOLD)
                .text_color(badge_fg),
        );

    view()
        .bind_motion(&reveal)
        .flex_row()
        .items_center()
        .min_h(px(48.0))
        .gap(px(12.0))
        .px(px(14.0))
        .py(px(12.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .border(px(1.0))
        .border_color(FluentColors::card_stroke())
        .bg(bg)
        .child(status_badge)
        .child(
            text(message)
                .flex_1()
                .text_size(px(TYPE_BODY - 0.5))
                .text_color(FluentColors::text_primary()),
        )
}
