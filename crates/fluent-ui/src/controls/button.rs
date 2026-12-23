//! Official WinUI 3 `Button` (`Standard`, `Accent`, `Subtle`, `Destructive`).
//!
//! Includes authentic WinUI 3 pressed text dimming (`TextFillColorSecondary` /
//! `TextOnAccentFillColorSecondary`) and reactive Windows system accent color.

use crate::{
    motion::{DURATION_FASTER_MS, FAST_OUT_SLOW_IN},
    theme::{
        FluentColors,
        geometry::{CONTROL_CORNER_RADIUS, CONTROL_HEIGHT, TYPE_BODY},
    },
};
use nsh_base::{button, tooltip};
use nsh_core::{
    color::rgba,
    element::{AdaptiveColor, FontWeight, IntoProp},
    geometry::px,
    prelude::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Standard,
    Accent,
}

pub fn fluent_button<M>(
    variant: ButtonVariant,
    label: impl IntoReactive<SharedString>,
    disabled: impl IntoProp<bool, M>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let (label_color, pressed_label_color) = match variant {
        ButtonVariant::Accent => (
            FluentColors::text_on_accent(),
            FluentColors::text_on_accent_secondary(),
        ),
        ButtonVariant::Standard => (FluentColors::text_primary(), FluentColors::text_secondary()),
    };

    let base = button()
        .group()
        .disabled(disabled)
        .h(px(CONTROL_HEIGHT))
        .px(px(12.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .disabled_style(|s| s.opacity(0.4))
        .focus_visible(|s| {
            s.ring(px(2.0))
                .ring_color(FluentColors::focus_stroke_outer())
                .ring_offset(px(1.0))
                .ring_offset_color(FluentColors::focus_stroke_inner())
        })
        .on_press(move |_: &()| on_press());

    let styled = match variant {
        ButtonVariant::Standard => base
            .bg(FluentColors::control_default())
            .border(px(1.0))
            .border_color(FluentColors::control_stroke_default())
            .border_b_color(FluentColors::control_stroke_secondary())
            .hover(|s| s.bg(FluentColors::control_secondary()))
            .active(|s| {
                s.bg(FluentColors::control_tertiary())
                    .border_b_color(FluentColors::control_stroke_default())
            }),
        ButtonVariant::Accent => base
            .bg(FluentColors::accent_default)
            .border(px(1.0))
            .border_color(FluentColors::control_stroke_on_accent())
            .border_b_color(FluentColors::control_stroke_on_accent_bottom())
            .hover(|s| s.bg(FluentColors::accent_secondary()))
            .active(|s| {
                s.bg(FluentColors::accent_tertiary())
                    .border_color(AdaptiveColor::TRANSPARENT)
                    .border_b_color(AdaptiveColor::TRANSPARENT)
            }),
    };

    styled.child(
        text(label)
            .text_size(px(TYPE_BODY - 0.5))
            .font_weight(FontWeight::NORMAL)
            .text_color(label_color)
            .group_active(move |s| s.text_color(pressed_label_color)),
    )
}

pub fn accent_button<M>(
    label: impl IntoReactive<SharedString>,
    disabled: impl IntoProp<bool, M>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    fluent_button(ButtonVariant::Accent, label, disabled, on_press)
}

/// 26×26 subtle/accent WinUI 3 compact icon button with a native WinUI 3 hover tooltip.
pub fn fluent_icon_button(
    accent_active: impl Fn() -> bool + 'static,
    label: impl Fn() -> SharedString + Clone + 'static,
    icon_view: impl Fn() -> AnyElement + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let tip_label = label.clone();
    let active_rest = std::rc::Rc::new(accent_active);
    let active_hover = std::rc::Rc::clone(&active_rest);
    let active_press = std::rc::Rc::clone(&active_rest);
    button()
        .min_w(px(26.0))
        .h(px(26.0))
        .px(px(4.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .items_center()
        .justify_center()
        .bg(move || {
            if active_rest() {
                FluentColors::accent_default()
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .hover(move |s| {
            let a = std::rc::Rc::clone(&active_hover);
            s.bg(move || {
                if a() {
                    FluentColors::accent_secondary()
                } else {
                    FluentColors::subtle_secondary()
                }
            })
        })
        .active(move |s| {
            let a = std::rc::Rc::clone(&active_press);
            s.bg(move || {
                if a() {
                    FluentColors::accent_tertiary()
                } else {
                    FluentColors::subtle_tertiary()
                }
            })
        })
        .accessibility_label(move || Some(label()))
        .tooltip(
            tooltip()
                .placement(Placement::Left)
                .align(Align::Center)
                .offset(px(6.0))
                .margin(px(6.0))
                .delay(350.0)
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(CONTROL_CORNER_RADIUS))
                .bg(AdaptiveColor::new(rgba(0xFCFCFCFF), rgba(0x2C2C2CFF)))
                .border(px(1.0))
                .border_color(FluentColors::surface_stroke())
                .shadow_sm()
                .child(
                    text(tip_label)
                        .text_size(px(12.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(FluentColors::text_primary()),
                ),
        )
        .on_press(on_press)
        .child(dynamic(icon_view))
}
