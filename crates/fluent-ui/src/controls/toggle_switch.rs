//! Official WinUI 3 `ToggleSwitch` (`ToggleSwitch_themeresources.xaml`).
//!
//! Matches native Windows 11 / WinUI 3 feel 1:1:
//! - Track: `40px × 20px` pill, `1px` border (`ControlStrongStrokeColorDefault` Off, reactive
//!   Windows system accent On) with `83ms` `ControlFastOutSlowIn` hover/pressed fills.
//! - Knob: true capsule pill (`12×12` rest → centered `14×14` hover → inward-stretching `17×14`
//!   pressed with perfect semicircular caps, zero sideways jump on hover, zero oval distortion).
//! - Motion: `83ms` `ControlFastOutSlowIn` hover/press + crisp `167ms` `RepositionThemeAnimation`
//!   slide (`0, 0, 0, 1`, zero sluggish spring wobble) + native 1:1 pointer dragging across the track.

use crate::{
    motion::{DURATION_FAST_MS, DURATION_FASTER_MS, FAST_OUT_SLOW_IN},
    theme::{
        FluentColors,
        geometry::{SWITCH_THUMB_TRAVEL, SWITCH_TRACK_HEIGHT, SWITCH_TRACK_WIDTH, TYPE_BODY},
    },
};
use nsh_core::{
    AccessibilityState, Checked,
    color::rgb,
    element::{AdaptiveColor, ClaimRequest, ResponderEvent, TouchClaim},
    geometry::px,
    prelude::*,
};

/// Opaque visual equivalents of `ToggleSwitchKnobFillOff` (`TextFillColorSecondary`) so the
/// multi-cap pill renders with zero overlap seam while preserving exact WinUI 3 contrast.
fn knob_off_color() -> AdaptiveColor {
    AdaptiveColor::new(rgb(0x5C5C5C), rgb(0xCDCDCD))
}

fn knob_on_color() -> AdaptiveColor {
    AdaptiveColor::new(rgb(0xFFFFFF), rgb(0x000000))
}

pub fn toggle_switch(
    checked: impl Fn() -> bool + Copy + 'static,
    a11y_label: impl Fn() -> SharedString + 'static,
    state_text: Option<impl Fn() -> SharedString + 'static>,
    on_change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let hovered = signal(false);
    let pressed = signal(false);
    let drag_x = signal(Option::<f32>::None);
    let drag_origin = stored(0.0_f32);
    let on_change = std::rc::Rc::new(on_change);

    // Visual checked state follows live drag midpoint while dragging, else controlled `checked()`.
    let visual_on = computed(move || match drag_x.get() {
        Some(x) => x >= SWITCH_THUMB_TRAVEL * 0.5,
        None => checked(),
    });

    // Knob carrier (`18×18` inside `38×18` inner track): slides `0px ↔ 20px` (or tracks pointer
    // 1:1 during drag).
    let knob_carrier = {
        let on_tap_color = move || {
            if visual_on.get() {
                knob_on_color()
            } else {
                knob_off_color()
            }
        };

        // Rest 12px = 14px * 0.8571; Hover/Pressed 14px = 14px * 1.0 (symmetrical from center).
        let cap_scale = move || {
            if pressed.get() || hovered.get() || drag_x.get().is_some() {
                1.0_f32
            } else {
                12.0 / 14.0
            }
        };

        // On press/drag, the inner cap slides 3px toward the track center, forming a true 17×14
        // WinUI 3 capsule pill (anchored on the outer edge without clipping outside the track).
        let stretch_offset = move || {
            if pressed.get() || drag_x.get().is_some() {
                if visual_on.get() { -3.0_f32 } else { 3.0_f32 }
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
            .bg(on_tap_color)
            .transition()
            .duration(DURATION_FASTER_MS)
            .ease_bezier(x1, y1, x2, y2)
            .style_with(move |s| s.scale(cap_scale()));

        let inner_cap = view()
            .absolute()
            .left(px(2.0))
            .top(px(2.0))
            .size(px(14.0))
            .rounded_full()
            .origin_center()
            .bg(on_tap_color)
            .transition()
            .duration(DURATION_FASTER_MS)
            .ease_bezier(x1, y1, x2, y2)
            .style_with(move |s| s.translate_x(px(stretch_offset())).scale(cap_scale()));

        let bridge = view()
            .absolute()
            .top(px(2.0))
            .w(px(3.5))
            .h(px(14.0))
            .bg(on_tap_color)
            .transition()
            .duration(DURATION_FASTER_MS)
            .ease_bezier(x1, y1, x2, y2)
            .style_with(move |s| {
                let stretched = pressed.get() || drag_x.get().is_some();
                let on = visual_on.get();
                let x = if on { 6.0 } else { 8.5 };
                s.left(px(x))
                    .scale_x(if stretched { 1.0 } else { 0.0 })
                    .opacity(if stretched { 1.0 } else { 0.0 })
            });

        view()
            .relative()
            .size(px(18.0))
            .pointer_events(PointerEvents::None)
            .transition_transform()
            .ease_bezier(x1, y1, x2, y2)
            .style_with(move |s| {
                if let Some(dx) = drag_x.get() {
                    // Instant 1:1 tracking while dragging, keeping the 17px pill inside track.
                    let clamped = dx.clamp(0.0, SWITCH_THUMB_TRAVEL);
                    s.duration(0.0).translate_x(px(clamped))
                } else {
                    let target = if checked() { SWITCH_THUMB_TRAVEL } else { 0.0 };
                    s.duration(DURATION_FAST_MS).translate_x(px(target))
                }
            })
            .child(bridge)
            .child(outer_cap)
            .child(inner_cap)
    };

    let on_press_cb = on_change.clone();
    let on_drag_end_cb = on_change.clone();

    let track = view()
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
        .w(px(SWITCH_TRACK_WIDTH))
        .h(px(SWITCH_TRACK_HEIGHT))
        .rounded_full()
        .border(px(1.0))
        .bg(move || {
            let on = visual_on.get();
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
            if visual_on.get() {
                AdaptiveColor::TRANSPARENT
            } else {
                FluentColors::control_strong_stroke()
            }
        })
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .focus_visible(|s| {
            s.ring(px(2.0))
                .ring_color(FluentColors::focus_stroke_outer())
                .ring_offset(px(1.0))
                .ring_offset_color(FluentColors::focus_stroke_inner())
        })
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_press_down(move |_: &()| pressed.set(true))
        .on_press_up(move |_: &()| pressed.set(false))
        .on_press(move |_: &()| {
            if drag_x.get_untracked().is_none() {
                on_press_cb(!checked());
            }
        })
        .claim_touches(TouchClaim::on_move().ask(|req: &ClaimRequest| {
            if req.event.gesture.delta.x.0.abs() > 3.0 {
                req.claim();
            }
        }))
        .keep_touches(true)
        .on_responder_grant(move |_: &ResponderEvent| {
            pressed.set(true);
            let start = if checked() { SWITCH_THUMB_TRAVEL } else { 0.0 };
            drag_origin.replace(start);
            drag_x.set(Some(start));
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let next = (drag_origin.get() + e.gesture.delta.x.0).clamp(0.0, SWITCH_THUMB_TRAVEL);
            drag_x.set(Some(next));
        })
        .on_responder_release(move |_: &ResponderEvent| {
            let final_x = drag_x.get_untracked();
            drag_x.set(None);
            pressed.set(false);
            if let Some(x) = final_x {
                let want = x >= SWITCH_THUMB_TRAVEL * 0.5;
                if want != checked() {
                    on_drag_end_cb(want);
                }
            }
        })
        .on_responder_terminate(move |_: &ResponderEvent| {
            drag_x.set(None);
            pressed.set(false);
        })
        .child(knob_carrier);

    let mut row = view().flex_row().items_center().gap(px(10.0));
    if let Some(txt) = state_text {
        row = row.child(
            text(txt)
                .text_size(px(TYPE_BODY - 0.5))
                .text_color(FluentColors::text_primary()),
        );
    }
    row.child(track)
}
