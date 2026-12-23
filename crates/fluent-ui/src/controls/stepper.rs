//! Compact WinUI 3 numeric stepper (`− value +`), editable `NumberBox`, and editable numeric
//! stepper (`− [editable NumberBox] +`) with curved elevation borders and Fluent hover motion.

use crate::{
    controls::text_box::text_control_shell_sized,
    motion::{DURATION_FASTER_MS, FAST_OUT_SLOW_IN},
    theme::{
        FluentColors,
        geometry::{CONTROL_CORNER_RADIUS, TYPE_BODY, TYPE_CAPTION},
    },
};
use nsh_base::{button, number_input};
use nsh_core::{
    element::{AdaptiveColor, FontWeight},
    geometry::px,
    prelude::*,
};

fn step_button(size: f32, glyph: &'static str, handler: Box<dyn Fn()>) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    button()
        .size(px(size))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .items_center()
        .justify_center()
        .bg(FluentColors::control_default())
        .border(px(1.0))
        .border_color(FluentColors::control_stroke_default())
        .border_b_color(FluentColors::control_stroke_secondary())
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .hover(|s| s.bg(FluentColors::control_secondary()))
        .active(|s| s.bg(FluentColors::control_tertiary()))
        .on_press(handler)
        .child(
            text(glyph)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(FluentColors::text_primary()),
        )
}

/// Official WinUI 3 editable `NumberBox` with explicit dimensions, unit suffix, and curved accent
/// focus border.
#[allow(clippy::too_many_arguments)]
pub fn fluent_number_box_sized(
    width: f32,
    height: f32,
    min: f64,
    max: f64,
    step: f64,
    unit: &'static str,
    a11y_label: impl Fn() -> SharedString + 'static,
    value: impl Fn() -> f64 + 'static,
    on_commit: impl Fn(f64) + Clone + 'static,
) -> impl IntoElement {
    let focused = signal(false);
    let on_change = on_commit.clone();
    let on_submit = on_commit;

    let mut inner = number_input()
        .flex_row()
        .items_center()
        .size_full()
        .px(px(8.0))
        .bg(AdaptiveColor::TRANSPARENT)
        .border(px(0.0))
        .min(Some(min))
        .max(Some(max))
        .step(step)
        .accessibility_label(move || Some(a11y_label()))
        .value(move || Some(value()))
        .decrement_button_style(|s| s.hidden())
        .increment_button_style(|s| s.hidden())
        .input_style(|s| {
            s.flex_1()
                .min_w(px(0.0))
                .text_left()
                .text_size(px(TYPE_BODY - 0.5))
                .text_color(FluentColors::text_primary())
                .bg(AdaptiveColor::TRANSPARENT)
                .p(px(0.0))
        })
        .on_focus(move |_: &()| focused.set(true))
        .on_blur(move |_: &()| focused.set(false))
        .on_change(move |v: &Option<f64>| {
            if let Some(n) = v {
                on_change(*n);
            }
        })
        .on_submit(move |v: &Option<f64>| {
            if let Some(n) = v {
                on_submit(*n);
            }
        });

    if !unit.is_empty() {
        inner = inner.suffix(
            text(unit)
                .text_size(px(TYPE_CAPTION))
                .text_color(FluentColors::text_secondary())
                .ml(px(4.0))
                .flex_shrink(0.0),
        );
    }

    text_control_shell_sized(Some(width), height, focused, inner)
}

/// Editable WinUI 3 numeric stepper (`− [editable NumberBox] +`) supporting both direct keyboard
/// typing and `−` / `+` button stepping.
#[allow(clippy::too_many_arguments)]
pub fn fluent_number_stepper(
    min: f64,
    max: f64,
    step: f64,
    unit: &'static str,
    a11y_label: impl Fn() -> SharedString + 'static,
    value: impl Fn() -> f64 + 'static,
    on_commit: impl Fn(f64) + Clone + 'static,
    on_dec: impl Fn() + 'static,
    on_inc: impl Fn() + 'static,
) -> impl IntoElement {
    let box_w = if unit.is_empty() { 52.0 } else { 64.0 };
    view()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .child(step_button(28.0, "−", Box::new(on_dec)))
        .child(fluent_number_box_sized(
            box_w, 28.0, min, max, step, unit, a11y_label, value, on_commit,
        ))
        .child(step_button(28.0, "+", Box::new(on_inc)))
}
