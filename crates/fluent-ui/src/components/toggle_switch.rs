//! Official WinUI 3 `ToggleSwitch` (`ToggleSwitch_themeresources.xaml` & `ToggleSwitch_Partial.cpp`).
//!
//! Matches native Windows 11 / WinUI 3 geometry, tokens, motion, and pointer/keyboard feel 1:1:
//! - Track: `40px × 20px` pill (`RadiusX/Y = 10`), `1px` `ControlStrongStrokeColorDefault` border
//!   Off (`ToggleSwitchOuterBorderStrokeThickness = 1`), `0px` border On
//!   (`ToggleSwitchOnStrokeThickness = 0`), with `83ms` `ControlFastOutSlowIn` `ToggleSwitchFillOff*`
//!   (`ControlAltFillColorSecondary`/`Tertiary`/`Quarternary`) & `ToggleSwitchFillOn*`
//!   (`AccentFillColorDefault`/`Secondary`/`Tertiary`) fills.
//! - Knob: true semicircular-cap pill (`12×12` rest → centered `14×14` hover → inward-stretching
//!   `17×14` pressed with `3px` outer/top/bottom margin, lockstep `scale_y` bridge, zero overlap
//!   seam, zero oval distortion, zero side-snap on release). Per `ToggleSwitch_themeresources.xaml`
//!   and WinUI 3's `ValidateUIElementTree` masters, `SwitchKnobOn` carries `BorderThickness="0"`.
//! - Motion: `83ms` (`ControlFasterAnimationDuration`) hover/press/color + `167ms`
//!   (`ControlFastAnimationDuration` / `RepositionThemeAnimation`) `20px` slide on
//!   `ControlFastOutSlowInKeySpline` (`0, 0, 0, 1`), honoring system `reduce_motion()`, plus 1:1
//!   horizontal pointer dragging across the full `[3, 37]` pill travel with WinUI 3 `Dragging` state
//!   semantics and double-toggle protection on release.
//! - Interaction & Focus: full control row (`OnContent`/`OffContent` + `12px` gap + track) with
//!   `10px` top/bottom `hit_slop` (`ToggleSwitchPreContentMargin`/`PostContentMargin = 10`) is
//!   interactive for hover, press, drag, click, keyboard activation, and `SwitchAreaGrid`-style
//!   keyboard focus ring (`FocusStrokeColorOuter` 2px + `FocusStrokeColorInner` 1px).

use crate::{
    primitives::surface::focus_ring,
    tokens::{
        CONTROL_CORNER_RADIUS, DURATION_FAST_MS, DURATION_FASTER_MS, FAST_OUT_SLOW_IN,
        FluentColors, SPACE_M, STROKE_THIN, SWITCH_THUMB_TRAVEL, SWITCH_TRACK_HEIGHT,
        SWITCH_TRACK_WIDTH, TYPE_BODY,
    },
};
use nsh_core::{
    AccessibilityState, Checked, EdgeInsets,
    element::{AdaptiveColor, ClaimRequest, FontWeight, ResponderEvent, TouchClaim},
    geometry::px,
    prelude::*,
};
use std::time::{Duration, Instant};

/// Inward horizontal stretch of the `14×14` knob to WinUI 3's `17×14` pressed pill (`3px`).
const KNOB_STRETCH_PX: f32 = 3.0;
/// `ToggleSwitchPreContentMargin` / `ToggleSwitchPostContentMargin` (`10px` vertical hit slop).
const SWITCH_HIT_SLOP_Y: f32 = 10.0;
/// Window during which the trailing mouse-up `on_press` after a responder drag release is ignored.
const DRAG_RELEASE_PRESS_SUPPRESS: Duration = Duration::from_millis(80);

/// Computes whether releasing a pointer drag at `final_x` crosses the WinUI 3 toggle midpoint
/// (`8.5px` across `[0, 17]` from Off; `11.5px` across `[3, 20]` from On).
#[inline]
fn should_toggle_on_drag_release(started_on: bool, final_x: f32) -> bool {
    if started_on {
        final_x <= (KNOB_STRETCH_PX + SWITCH_THUMB_TRAVEL) * 0.5
    } else {
        final_x >= (SWITCH_THUMB_TRAVEL - KNOB_STRETCH_PX) * 0.5
    }
}

/// Official WinUI 3 `ToggleSwitch` with optional `OnContent`/`OffContent` label, smooth 1:1 drag
/// physics, inward-stretching `17×14` pressed knob, `10px` vertical hit slop, and `reduce_motion`.
pub fn toggle_switch(
    checked: impl Fn() -> bool + Copy + 'static,
    a11y_label: impl Fn() -> SharedString + 'static,
    state_text: Option<impl Fn() -> SharedString + 'static>,
    on_change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let hovered = signal(false);
    let pressed = signal(false);
    // Latch stretch side on press/drag start so the bridge shrinks on the same side during release
    // even when `checked()` toggles on mouse-up.
    let stretch_left = signal(false);
    // Active carrier X translation during 1:1 pointer drag: `[0, 17]` from Off, `[3, 20]` from On.
    let drag_x = signal(Option::<f32>::None);
    let drag_origin = stored(0.0_f32);
    let drag_started_on = stored(false);
    let was_dragged = stored(false);
    let drag_released_at = stored(Option::<Instant>::None);
    let on_change = std::rc::Rc::new(on_change);

    let faster_ms = move || {
        if reduce_motion() {
            0.0
        } else {
            DURATION_FASTER_MS
        }
    };
    let fast_ms = move || {
        if reduce_motion() {
            0.0
        } else {
            DURATION_FAST_MS
        }
    };

    // Knob carrier (`18×18` inside `38×18` inner track): slides `0px ↔ 20px` (or tracks pointer
    // 1:1 across `[0, 17]` / `[3, 20]` during drag so the `17×14` pill always stays in `[3, 37]`).
    let knob_carrier = {
        let knob_color = move || {
            if checked() {
                FluentColors::text_on_accent()
            } else {
                FluentColors::toggle_knob_off()
            }
        };

        // Rest 12px = 14px * (12/14); Hover/Pressed/Dragging 14px = 14px * 1.0.
        let cap_scale = move || {
            if pressed.get() || hovered.get() || drag_x.get().is_some() {
                1.0_f32
            } else {
                12.0 / 14.0
            }
        };

        // On press/drag, the inner cap slides 3px toward the track center, forming a true 17×14
        // WinUI 3 capsule pill (anchored 3px from the outer edge with zero clipping).
        let stretch_offset = move || {
            if pressed.get() || drag_x.get().is_some() {
                if stretch_left.get() {
                    -KNOB_STRETCH_PX
                } else {
                    KNOB_STRETCH_PX
                }
            } else {
                0.0_f32
            }
        };

        let outer_cap = view()
            .absolute()
            .left(px(2.0))
            .top(px(2.0))
            .size(px(14.0))
            .rounded_full()
            .origin_center()
            .bg(knob_color)
            .transition()
            .duration(faster_ms)
            .ease_bezier(x1, y1, x2, y2)
            .style_with(move |s| s.scale(cap_scale()));

        let inner_cap = view()
            .absolute()
            .left(px(2.0))
            .top(px(2.0))
            .size(px(14.0))
            .rounded_full()
            .origin_center()
            .bg(knob_color)
            .transition()
            .duration(faster_ms)
            .ease_bezier(x1, y1, x2, y2)
            .style_with(move |s| s.translate_x(px(stretch_offset())).scale(cap_scale()));

        // Exact convex-hull bridge between `outer_cap` (center x=9) and `inner_cap` (center 9±3t).
        // Scales both X (from outer_cap's center edge) and Y (in lockstep with `cap_scale`) at
        // full opacity so there is zero translucent notch during press/release transitions.
        let bridge = view()
            .absolute()
            .top(px(2.0))
            .w(px(KNOB_STRETCH_PX))
            .h(px(14.0))
            .bg(knob_color)
            .transition()
            .duration(faster_ms)
            .ease_bezier(x1, y1, x2, y2)
            .style_with(move |s| {
                let stretched = pressed.get() || drag_x.get().is_some();
                let left_stretch = stretch_left.get();
                let s = if left_stretch {
                    s.left(px(9.0 - KNOB_STRETCH_PX)).origin_right()
                } else {
                    s.left(px(9.0)).origin_left()
                };
                s.scale_x(if stretched { 1.0 } else { 0.0 })
                    .scale_y(cap_scale())
            });

        view()
            .relative()
            .size(px(18.0))
            .pointer_events(PointerEvents::None)
            .transition_transform()
            .ease_bezier(x1, y1, x2, y2)
            .style_with(move |s| {
                if let Some(dx) = drag_x.get() {
                    s.duration(0.0).translate_x(px(dx))
                } else {
                    let target = if checked() { SWITCH_THUMB_TRAVEL } else { 0.0 };
                    s.duration(fast_ms()).translate_x(px(target))
                }
            })
            .child(bridge)
            .child(outer_cap)
            .child(inner_cap)
    };

    let track = view()
        .w(px(SWITCH_TRACK_WIDTH))
        .h(px(SWITCH_TRACK_HEIGHT))
        .rounded_full()
        .border(px(STROKE_THIN))
        .pointer_events(PointerEvents::None)
        .bg(move || {
            // Per `ToggleSwitch_Partial.cpp` & `ToggleSwitch_themeresources.xaml`, `Dragging`
            // holds the starting On/Off appearance with `Pressed` fills until release.
            let on = checked();
            let act = pressed.get() || drag_x.get().is_some();
            let hov = hovered.get();
            if on {
                if act {
                    FluentColors::accent_tertiary()
                } else if hov {
                    FluentColors::accent_secondary()
                } else {
                    FluentColors::accent_default()
                }
            } else if act {
                FluentColors::control_alt_quarternary()
            } else if hov {
                FluentColors::control_alt_tertiary()
            } else {
                FluentColors::control_alt_secondary()
            }
        })
        .border_color(move || {
            if checked() {
                AdaptiveColor::TRANSPARENT
            } else {
                FluentColors::control_strong_stroke()
            }
        })
        .transition_colors()
        .duration(faster_ms)
        .ease_bezier(x1, y1, x2, y2)
        .child(knob_carrier);

    let on_press_cb = on_change.clone();
    let on_drag_end_cb = on_change;
    let has_state_text = state_text.is_some();

    let mut row = view()
        .flex_row()
        .items_center()
        .gap(px(SPACE_M))
        .role(AccessibilityRole::Switch)
        .focusable(true)
        .label(a11y_label)
        .accessibility_state(move || AccessibilityState {
            checked: Some(if checked() {
                Checked::True
            } else {
                Checked::False
            }),
            ..AccessibilityState::default()
        })
        .hit_slop(EdgeInsets {
            top: px(SWITCH_HIT_SLOP_Y),
            bottom: px(SWITCH_HIT_SLOP_Y),
            left: px(0.0),
            right: px(0.0),
        })
        .focus_visible(focus_ring)
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_press_down(move |_: &()| {
            was_dragged.replace(false);
            stretch_left.set(checked());
            pressed.set(true);
        })
        .on_press_up(move |_: &()| {
            if drag_x.get_untracked().is_none() {
                pressed.set(false);
            }
        })
        .on_press(move |_: &()| {
            if was_dragged.replace(false)
                && let Some(t) = drag_released_at.replace(None)
                && t.elapsed() < DRAG_RELEASE_PRESS_SUPPRESS
            {
                return;
            }
            on_press_cb(!checked());
        })
        .claim_touches(TouchClaim::on_move().ask(|req: &ClaimRequest| {
            let dx = req.event.gesture.delta.x.0.abs();
            let dy = req.event.gesture.delta.y.0.abs();
            if dx > 3.0 && dx > dy {
                req.claim();
            }
        }))
        .keep_touches(true)
        .on_responder_grant(move |_: &ResponderEvent| {
            let is_on = checked();
            was_dragged.replace(true);
            drag_started_on.replace(is_on);
            stretch_left.set(is_on);
            pressed.set(true);
            let start = if is_on { SWITCH_THUMB_TRAVEL } else { 0.0 };
            drag_origin.replace(start);
            drag_x.set(Some(start));
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let (min_x, max_x) = if drag_started_on.get() {
                (KNOB_STRETCH_PX, SWITCH_THUMB_TRAVEL)
            } else {
                (0.0, SWITCH_THUMB_TRAVEL - KNOB_STRETCH_PX)
            };
            let next = (drag_origin.get() + e.gesture.delta.x.0).clamp(min_x, max_x);
            drag_x.set(Some(next));
        })
        .on_responder_release(move |_: &ResponderEvent| {
            let final_x = drag_x.get_untracked();
            let started_on = drag_started_on.get();
            drag_x.set(None);
            pressed.set(false);
            drag_released_at.replace(Some(Instant::now()));
            if let Some(x) = final_x
                && should_toggle_on_drag_release(started_on, x)
            {
                on_drag_end_cb(!started_on);
            }
        })
        .on_responder_terminate(move |_: &ResponderEvent| {
            drag_x.set(None);
            pressed.set(false);
            drag_released_at.replace(Some(Instant::now()));
        });

    row = if has_state_text {
        row.rounded(px(CONTROL_CORNER_RADIUS))
    } else {
        row.rounded_full()
    };

    if let Some(txt) = state_text {
        row = row.child(
            text(txt)
                .text_size(px(TYPE_BODY))
                .font_weight(FontWeight::NORMAL)
                .text_color(FluentColors::text_primary())
                .pointer_events(PointerEvents::None),
        );
    }
    row.child(track)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_toggle_thresholds_match_winui3_travel() {
        // From Off: `[0, 17]`, midpoint `8.5`
        assert!(!should_toggle_on_drag_release(false, 8.4));
        assert!(should_toggle_on_drag_release(false, 8.5));
        assert!(should_toggle_on_drag_release(false, 17.0));
        // From On: `[3, 20]`, midpoint `11.5`
        assert!(!should_toggle_on_drag_release(true, 11.6));
        assert!(should_toggle_on_drag_release(true, 11.5));
        assert!(should_toggle_on_drag_release(true, 3.0));
    }
}
