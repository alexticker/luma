//! Windows Community Toolkit WinUI 3 `SettingsCard`, `SettingsExpander`-style sub-rows with
//! Fluent Motion reveal animations, `SettingsGroup`, `SectionHeader`, and `Divider`.

use crate::{
    icons::{FluentIcon, icon_sized},
    theme::{
        FluentColors,
        geometry::{
            CONTROL_CORNER_RADIUS, SETTINGS_CARD_MIN_HEIGHT, SETTINGS_CARD_PAD_X, TYPE_BODY,
            TYPE_BODY_STRONG, TYPE_CAPTION,
        },
    },
};
use nsh_core::{element::FontWeight, geometry::px, prelude::*};

/// WinUI 3 Settings section header (`BodyStrong`: `14px semibold`).
pub fn section_header(label: impl IntoReactive<SharedString>) -> impl IntoElement {
    text(label)
        .text_size(px(TYPE_BODY_STRONG))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(FluentColors::text_primary())
        .pt(px(14.0))
        .pb(px(8.0))
}

/// Official `DividerStrokeColorDefault` 1px horizontal divider.
pub fn divider() -> impl IntoElement {
    view()
        .h(px(1.0))
        .w_full()
        .bg(FluentColors::divider_stroke())
}

/// Grouped container for `SettingsExpander`-style parent + indented sub-rows (`ControlCornerRadius = 4px`).
pub fn settings_group() -> View {
    view()
        .bg(FluentColors::card_default())
        .border(px(1.0))
        .border_color(FluentColors::card_stroke())
        .rounded(px(CONTROL_CORNER_RADIUS))
        .overflow_hidden()
}

/// Official Windows 11 Settings vertical stack of individual `SettingsCard`s (`4px` gap).
pub fn settings_stack() -> View {
    view().flex_col().gap(px(4.0))
}

/// Standalone official WinUI 3 `SettingsCard` (`4px` radius, `CardBackgroundFillColorDefault`,
/// `1px CardStrokeColorDefault`), matching Windows 11 Settings & WinUI Gallery.
pub fn settings_card_standalone(
    kind: FluentIcon,
    header: impl IntoReactive<SharedString>,
    description: Option<impl IntoReactive<SharedString>>,
    control: impl IntoElement,
) -> impl IntoElement {
    settings_group().child(settings_card(kind, header, description, control))
}

/// Standard WinUI 3 `SettingsCard` row (`min-h 56px`, `px 16px`, official 16px `Segoe Fluent Icons`).
pub fn settings_card(
    kind: FluentIcon,
    header: impl IntoReactive<SharedString>,
    description: Option<impl IntoReactive<SharedString>>,
    control: impl IntoElement,
) -> impl IntoElement {
    let mut text_col = view()
        .flex_1()
        .min_w(px(0.0))
        .justify_center()
        .pr(px(12.0))
        .child(
            text(header)
                .text_size(px(TYPE_BODY))
                .font_weight(FontWeight::NORMAL)
                .text_color(FluentColors::text_primary()),
        );
    if let Some(d) = description {
        text_col = text_col.child(
            text(d)
                .text_size(px(TYPE_CAPTION))
                .text_color(FluentColors::text_secondary())
                .mt(px(2.0)),
        );
    }
    view()
        .flex_row()
        .items_center()
        .min_h(px(SETTINGS_CARD_MIN_HEIGHT))
        .px(px(SETTINGS_CARD_PAD_X))
        .py(px(10.0))
        .gap(px(16.0))
        .child(icon_sized(kind, 20.0, FluentColors::text_primary()))
        .child(text_col)
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink(0.0)
                .child(control),
        )
}
