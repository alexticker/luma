//! Windows Community Toolkit WinUI 3 `Segmented` control with a GPU-animated sliding pill
//! indicator (`ControlCornerRadius = 4px`).
//!
//! Each segment's measured width is tracked via `on_layout` so variable-width labels slide
//! smoothly without distorting corner radii, snapping cleanly on first layout and gliding on a
//! zero-overshoot Fluent spring on every selection change.

use crate::{
    primitives::surface::focus_ring,
    tokens::{
        CONTROL_CORNER_RADIUS, CONTROL_PAD_X, DURATION_FASTER_MS, FAST_OUT_SLOW_IN, FluentColors,
        SPACE_S, SPACE_XXS, TYPE_BODY, TYPE_SMALL_CAPTION, segmented_spring,
    },
};
use nsh_base::button;
use nsh_core::{
    element::{AdaptiveColor, FontWeight},
    geometry::{Bounds, Points, px},
    prelude::*,
};

const TROUGH_PAD: f32 = SPACE_XXS; // 2px
const ITEM_GAP: f32 = SPACE_XXS; // 2px
const STANDARD_ITEM_HEIGHT: f32 = 28.0;
const COMPACT_ITEM_HEIGHT: f32 = 22.0;

fn segment_metrics(ws: &[f32], idx: usize) -> Option<(f32, f32)> {
    let w = *ws.get(idx)?;
    if w <= 0.5 || ws[..idx].iter().any(|&pw| pw <= 0.5) {
        return None;
    }
    let x = TROUGH_PAD + ws[..idx].iter().sum::<f32>() + idx as f32 * ITEM_GAP;
    Some((x, w))
}

fn segmented_inner<T: Copy + PartialEq + 'static>(
    items: Vec<(Box<dyn Fn() -> SharedString>, T)>,
    current: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Clone + 'static,
    item_height: f32,
    pad_x: f32,
    font_size: f32,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let count = items.len();
    let values: Vec<T> = items.iter().map(|(_, v)| *v).collect();
    let widths = signal(vec![0.0_f32; count]);
    let pill_x = animated_value(TROUGH_PAD);
    let initialized = stored(false);
    let last_target_x = stored(TROUGH_PAD);

    // Drive GPU sliding pill whenever selection or measured widths change.
    // Never snap-cancel an in-flight spring when reactive labels (e.g. "自动" <-> "Auto")
    // relayout on the next frame; instead retarget the running spring smoothly.
    {
        let values = values.clone();
        effect(move || {
            let active = current();
            let ws = widths.get();
            let Some(idx) = values.iter().position(|&v| v == active) else {
                return;
            };
            let Some((target_x, _)) = segment_metrics(&ws, idx) else {
                return;
            };
            if !initialized.get() || reduce_motion() {
                initialized.replace(true);
                last_target_x.replace(target_x);
                pill_x.set(target_x);
            } else if (last_target_x.get() - target_x).abs() > 0.25 {
                last_target_x.replace(target_x);
                let _ = pill_x.spring(target_x, segmented_spring());
            }
        });
    }

    let pill_width = computed(move || {
        let active = current();
        let ws = widths.get();
        let Some(idx) = values.iter().position(|&v| v == active) else {
            return 0.0_f32;
        };
        segment_metrics(&ws, idx).map(|(_, w)| w).unwrap_or(0.0)
    });

    let sliding_pill = view()
        .absolute()
        .left(px(0.0))
        .top(px(TROUGH_PAD))
        .h(px(item_height))
        .rounded(px(3.0))
        .bg(FluentColors::segmented_active())
        .border(px(1.0))
        .border_color(FluentColors::control_stroke_default())
        .border_b_color(FluentColors::control_stroke_secondary())
        .shadow_xs()
        .pointer_events(PointerEvents::None)
        .bind_translate_x(&pill_x)
        .style_with(move |s| {
            let w = pill_width.get();
            if w > 0.5 {
                s.w(px(w)).opacity(1.0)
            } else {
                s.w(px(0.0)).opacity(0.0)
            }
        });

    let mut row = view()
        .relative()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP));

    for (i, (label_fn, value)) in items.into_iter().enumerate() {
        let on_select = on_select.clone();
        let is_selected = move || current() == value;
        row = row.child(
            button()
                .group()
                .selected(is_selected)
                .h(px(item_height))
                .px(px(pad_x))
                .rounded(px(3.0))
                .items_center()
                .justify_center()
                .bg(AdaptiveColor::TRANSPARENT)
                .transition_colors()
                .duration(DURATION_FASTER_MS)
                .ease_bezier(x1, y1, x2, y2)
                .hover(move |s| {
                    s.bg(move || {
                        if is_selected() {
                            AdaptiveColor::TRANSPARENT
                        } else {
                            FluentColors::subtle_secondary()
                        }
                    })
                })
                .active(move |s| {
                    s.bg(move || {
                        if is_selected() {
                            AdaptiveColor::TRANSPARENT
                        } else {
                            FluentColors::subtle_tertiary()
                        }
                    })
                })
                .focus_visible(focus_ring)
                .on_layout(move |b: &Bounds<Points>| {
                    let w = b.size.width.0;
                    if w > 0.5 {
                        widths.update(|ws| {
                            if let Some(slot) = ws.get_mut(i)
                                && (*slot - w).abs() > 0.25
                            {
                                *slot = w;
                            }
                        });
                    }
                })
                .on_press(move |_: &()| on_select(value))
                .child(
                    text(label_fn)
                        .text_size(px(font_size))
                        .font_weight(FontWeight::NORMAL)
                        .style_when(is_selected, |s| s.font_weight(FontWeight::MEDIUM))
                        .text_color(move || {
                            if is_selected() {
                                FluentColors::text_primary()
                            } else {
                                FluentColors::text_secondary()
                            }
                        })
                        .group_active(|s| s.text_color(FluentColors::text_tertiary())),
                ),
        );
    }

    view()
        .relative()
        .bg(FluentColors::segmented_trough())
        .border(px(1.0))
        .border_color(FluentColors::control_stroke_default())
        .rounded(px(CONTROL_CORNER_RADIUS))
        .p(px(TROUGH_PAD))
        .child(sliding_pill)
        .child(row)
}

/// Standard `28px` WinUI 3 `Segmented` control with reactive labels and GPU sliding pill animation
/// (safe to keep mounted across live language/theme changes without killing the slide transition).
pub fn segmented_reactive<T: Copy + PartialEq + 'static>(
    items: Vec<(Box<dyn Fn() -> SharedString>, T)>,
    current: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Clone + 'static,
) -> impl IntoElement {
    segmented_inner(
        items,
        current,
        on_select,
        STANDARD_ITEM_HEIGHT,
        CONTROL_PAD_X,
        TYPE_BODY - 1.0,
    )
}

/// Standard `28px` WinUI 3 `Segmented` control with static labels and GPU sliding pill animation.
pub fn segmented<T: Copy + PartialEq + 'static>(
    items: Vec<(SharedString, T)>,
    current: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Clone + 'static,
) -> impl IntoElement {
    let wrapped: Vec<(Box<dyn Fn() -> SharedString>, T)> = items
        .into_iter()
        .map(|(lbl, val)| {
            let f: Box<dyn Fn() -> SharedString> = Box::new(move || lbl.clone());
            (f, val)
        })
        .collect();
    segmented_reactive(wrapped, current, on_select)
}

/// Compact `22px` `Segmented` control (used in preview toolbar) with the same GPU sliding pill.
pub fn segmented_compact<T: Copy + PartialEq + 'static>(
    items: Vec<(Box<dyn Fn() -> SharedString>, T)>,
    current: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Clone + 'static,
) -> impl IntoElement {
    segmented_inner(
        items,
        current,
        on_select,
        COMPACT_ITEM_HEIGHT,
        SPACE_S,
        TYPE_SMALL_CAPTION,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_metrics_computes_cumulative_pill_offsets() {
        let widths = [48.0, 62.0, 54.0];
        assert_eq!(segment_metrics(&widths, 0), Some((2.0, 48.0)));
        assert_eq!(segment_metrics(&widths, 1), Some((52.0, 62.0)));
        assert_eq!(segment_metrics(&widths, 2), Some((116.0, 54.0)));
        assert_eq!(segment_metrics(&widths, 3), None);
        assert_eq!(segment_metrics(&[0.0, 62.0], 1), None);
    }
}
