//! Official Microsoft WinUI 3 `Slider` (`Slider_themeresources.xaml`).
//!
//! - Track padded horizontally by `SLIDER_THUMB_OUTER / 2` (`9px`) so the `18px` thumb stays
//!   cleanly inside the slider's layout box without crowding adjacent controls at `0%`/`100%`.
//! - Outer thumb: `18px × 18px` (`ControlSolidFillColorDefault` + `ControlElevationBorderBrush`)
//! - Inner accent dot: `12px` base ellipse scaled `0.86` at rest (`167ms`), `1.167` +
//!   `AccentSecondary` on hover (`250ms`), and `0.71` + `AccentTertiary` on press (`250ms`).

use crate::{
    motion::{DURATION_FAST_MS, DURATION_FASTER_MS, DURATION_NORMAL_MS, FAST_OUT_SLOW_IN},
    theme::{
        FluentColors,
        geometry::{SLIDER_THUMB_OUTER, SLIDER_TRACK_HEIGHT, SLIDER_TRACK_RADIUS},
    },
};
use nsh_base::{SliderValue, slider};
use nsh_core::{geometry::px, prelude::*};

const SLIDER_INNER_BASE: f32 = 12.0;

#[allow(clippy::too_many_arguments)]
pub fn fluent_slider(
    min: f64,
    max: f64,
    step: f64,
    width: f32,
    a11y_label: impl Fn() -> SharedString + 'static,
    value: impl Fn() -> f64 + 'static,
    on_change: impl Fn(f64) + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let thumb_pad = SLIDER_THUMB_OUTER * 0.5;

    let s = slider();
    let s = if width > 0.0 {
        s.w(px(width))
    } else {
        s.w_full()
    };

    s.min(min)
        .max(max)
        .step(step)
        .accessibility_label(move || Some(a11y_label()))
        .value(move || Some(SliderValue::Single(value())))
        .track_style(move |s| {
            s.group()
                .h(px(28.0))
                .w_full()
                .px(px(thumb_pad))
                .justify_center()
        })
        .indicator_style(|s| {
            s.h(px(SLIDER_TRACK_HEIGHT))
                .w_full()
                .rounded(px(SLIDER_TRACK_RADIUS))
                .bg(FluentColors::control_strong())
        })
        .range_style(move |s| {
            s.h_full()
                .rounded(px(SLIDER_TRACK_RADIUS))
                .bg(FluentColors::accent_default())
                .transition_colors()
                .duration(DURATION_FASTER_MS)
                .ease_bezier(x1, y1, x2, y2)
                .group_hover(|s| s.bg(FluentColors::accent_secondary()))
                .group_active(|s| s.bg(FluentColors::accent_tertiary()))
        })
        .thumb_style(|s| {
            s.size(px(SLIDER_THUMB_OUTER))
                .rounded_full()
                .items_center()
                .justify_center()
                .bg(FluentColors::slider_thumb_outer())
                .border(px(1.0))
                .border_color(FluentColors::control_stroke_default())
                .border_b_color(FluentColors::control_stroke_secondary())
                .shadow_sm()
        })
        .render_thumb(move |_| {
            view()
                .size_full()
                .rounded_full()
                .items_center()
                .justify_center()
                .group_focus_visible(|s| {
                    s.ring(px(2.0))
                        .ring_color(FluentColors::focus_stroke_outer())
                        .ring_offset(px(1.0))
                        .ring_offset_color(FluentColors::focus_stroke_inner())
                })
                .child(
                    view()
                        .size(px(SLIDER_INNER_BASE))
                        .rounded_full()
                        .bg(FluentColors::accent_default)
                        .scale(0.86)
                        .transition()
                        .duration(DURATION_FAST_MS)
                        .ease_bezier(x1, y1, x2, y2)
                        .group_hover(|s| {
                            s.scale(1.167)
                                .bg(FluentColors::accent_secondary())
                                .duration(DURATION_NORMAL_MS)
                        })
                        .group_active(|s| {
                            s.scale(0.71)
                                .bg(FluentColors::accent_tertiary())
                                .duration(DURATION_NORMAL_MS)
                        }),
                )
        })
        .on_change(move |v: &SliderValue| on_change(v.start()))
}
