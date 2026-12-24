//! Official Microsoft WinUI 3 `Slider` (`Slider_themeresources.xaml`, `Common_themeresources_any.xaml`,
//! and `Slider_Partial.cpp`).
//!
//! - Container height: `32px` (`SliderHorizontalHeight`); track rail: `4px` height (`SliderTrackThemeHeight`),
//!   `2px` corner radius (`SliderTrackCornerRadius`), `ControlStrongFillColorDefault` across Rest/Hover/Pressed.
//! - Track padded horizontally by `SLIDER_THUMB_OUTER / 2` (`11px`) so the `22px × 22px` rendered thumb
//!   (`18px` thumb + `Margin="-2"`) aligns flush inside the slider's layout box at `0%` and `100%`
//!   without overlapping adjacent controls.
//! - Outer thumb: `22px × 22px` circle (`10px` inner / `11px` outer radius, `SliderThumbCornerRadius = 10`
//!   with `1px` border), `ControlSolidFillColorDefault` (`#FFFFFF` Light / `#454545` Dark) + authentic `1px`
//!   `ControlElevationBorderBrush` (bottom `ControlStrokeColorSecondary` in Light; top `ControlStrokeColorSecondary`
//!   in Dark; no drop shadow).
//! - Inner accent dot: `12px` base ellipse (`SLIDER_THUMB_INNER`, centered origin) scaled `0.86` at rest
//!   (`167ms`), `1.167` on thumb hover (`250ms`), and `0.71` on press/drag (`250ms`) with `ControlFastOutSlowIn`
//!   `(0, 0, 0, 1)`, tracking reactive Windows accent fills (`Default` / `Secondary` / `Tertiary`) across
//!   both track and thumb interactions.
//! - **Zero-stutter WinUI 3 drag physics (`Slider_Partial.cpp` `IntermediateValue` + native `AnimatedValue`)**:
//!   - Unlike `nsh_base::slider` (which snaps visual thumb coordinates to discrete `step` boundaries and mutates
//!     Taffy `left`/`right` layout props on every drag move), `fluent_slider` tracks a continuous unsnapped visual
//!     position during pointer drag and drives both the thumb (`bind_translate_x`) and filled range
//!     (`bind_transform(TransformKind::ScaleX)`) through native UI-thread [`AnimatedValue`]s.
//!   - Zero Taffy layout passes, zero style diffing, and zero integer layout rounding occur while dragging;
//!     `on_change` is snapped to `step` and strictly deduplicated so downstream callbacks (DDC/CI, config writes)
//!     only fire when crossing a step boundary, and on release the thumb settles smoothly onto the snapped step.

use crate::{
    primitives::surface::focus_ring,
    tokens::{
        CONTROL_HEIGHT, DURATION_FAST_MS, DURATION_FASTER_MS, DURATION_NORMAL_MS, FAST_OUT_SLOW_IN,
        FluentColors, SLIDER_THUMB_INNER, SLIDER_THUMB_OUTER, SLIDER_TRACK_HEIGHT,
        SLIDER_TRACK_RADIUS, STROKE_THIN, bezier_easing,
    },
};
use nsh_core::{
    AccessibilityActionDef, AccessibilityValue, TransformKind,
    element::{ClaimRequest, ResponderEvent, TouchClaim, layout_rtl},
    geometry::{Axis, Bounds, Points, px},
    keymap::When,
    prelude::*,
};
use std::rc::Rc;

/// Fraction of the range moved by `PageUp` / `PageDown` (WAI-ARIA slider pattern).
const PAGE_FRACTION: f64 = 0.1;
/// Fraction of the range moved by one arrow key when `step <= 0.0` (continuous slider).
const FREE_STEP_FRACTION: f64 = 0.01;
/// Minimum pixel delta on drag release before playing the `83ms` settle glide (smaller deltas snap).
const SETTLE_GLIDE_THRESHOLD_PX: f32 = 1.0;

/// Validated numeric range, step snapping, ratio mapping, and keyboard stepping rules for [`fluent_slider`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct SliderRange {
    min: f64,
    max: f64,
    step: f64,
}

impl SliderRange {
    fn new(min: f64, max: f64, step: f64) -> Self {
        let min = if min.is_finite() { min } else { 0.0 };
        let max = if max.is_finite() && max >= min {
            max
        } else {
            min
        };
        let step = if step.is_finite() && step > 0.0 {
            step
        } else {
            0.0
        };
        Self { min, max, step }
    }

    /// Clamps `v` into `[min, max]`; `NaN` becomes `min`.
    #[inline]
    fn clamp(self, v: f64) -> f64 {
        if v.is_nan() {
            self.min
        } else {
            v.clamp(self.min, self.max)
        }
    }

    /// Normalized position of `v` along `[min, max]` in `[0.0, 1.0]`.
    #[inline]
    fn fraction(self, v: f64) -> f64 {
        let v = self.clamp(v);
        let span = self.max - self.min;
        if span <= 0.0 {
            0.0
        } else {
            ((v - self.min) / span).clamp(0.0, 1.0)
        }
    }

    /// Continuous (unsnapped) value at normalized `fraction ∈ [0.0, 1.0]`.
    #[inline]
    fn value_at(self, fraction: f64) -> f64 {
        let f = if fraction.is_nan() {
            0.0
        } else {
            fraction.clamp(0.0, 1.0)
        };
        self.clamp(self.min + (self.max - self.min) * f)
    }

    /// One keyboard step: `step`, or 1% of the range when `step == 0.0`.
    #[inline]
    fn key_step(self) -> f64 {
        if self.step > 0.0 {
            self.step
        } else {
            (self.max - self.min) * FREE_STEP_FRACTION
        }
    }

    /// Decimal precision carried by `key_step`, `min`, and `max` (up to 10 digits).
    fn decimals(self) -> i32 {
        decimals(self.key_step())
            .max(decimals(self.min))
            .max(decimals(self.max))
    }

    /// Rounds `v` to `self.decimals()` to eliminate binary float artifacts (e.g. `0.1 + 0.2 -> 0.3`).
    fn round(self, v: f64) -> f64 {
        let scale = 10_f64.powi(self.decimals());
        let r = (v * scale).round() / scale;
        if r == 0.0 { 0.0 } else { r }
    }

    /// Nearest valid stepped value to `v` (counted from `min`, always allowing `max`).
    fn snap(self, v: f64) -> f64 {
        let v = self.clamp(v);
        if self.step == 0.0 {
            return if v == 0.0 { 0.0 } else { v };
        }
        let k = ((v - self.min) / self.step).floor();
        let lo = self.min + k * self.step;
        let hi = (lo + self.step).min(self.max);
        let nearest = if v - lo < hi - v { lo } else { hi };
        self.clamp(self.round(nearest))
    }

    /// Moves `v` by `steps` steps (positive up, negative down) and snaps to the grid.
    fn step_by(self, v: f64, steps: f64) -> f64 {
        let step = self.key_step();
        let from = self.clamp(v);
        if step <= 0.0 {
            return from;
        }
        let next = from + steps * step;
        if self.step > 0.0 {
            // Stepping down from an off-grid `max` lands on the last grid value below `max`.
            if steps < 0.0 && from >= self.max {
                let whole = ((self.max - self.min) / step + 1e-9).floor();
                let last = self.round(self.min + whole * step);
                if last < self.max {
                    return self.snap(last + (steps + 1.0) * step);
                }
            }
            let snapped = self.snap(next);
            let grid = self.snap(from);
            let off_grid = (grid - from).abs() > step * 1e-9;
            if off_grid && ((steps > 0.0 && grid > from) || (steps < 0.0 && grid < from)) {
                return grid;
            }
            snapped
        } else {
            self.clamp(next)
        }
    }

    /// Moves `v` by one page (10% of the range, at least one step).
    fn page(self, v: f64, direction: f64) -> f64 {
        let from = self.clamp(v);
        let next = self.snap(self.value_at(self.fraction(from) + direction * PAGE_FRACTION));
        if values_equal(next, self.snap(from)) {
            self.step_by(from, direction)
        } else {
            next
        }
    }

    /// Formats `v` cleanly for ARIA/UIA screen readers (no trailing zeros, no `-0`).
    fn format(self, v: f64) -> String {
        let d = self.decimals() as usize;
        let text = format!("{v:.d$}");
        let text = if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text
        };
        if text == "-0" { "0".to_owned() } else { text }
    }
}

/// Counts significant decimal places of `x` (capped at 10).
fn decimals(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let mut v = x.abs();
    let mut d = 0;
    while d < 10 && (v - v.round()).abs() > 1e-9 * v.max(1.0) {
        v *= 10.0;
        d += 1;
    }
    d
}

/// Epsilon-safe value equality used for `on_change` deduplication and settle detection.
#[inline]
fn values_equal(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12
}

/// Returns `true` if `next` differs from the previously emitted snapped value.
#[inline]
fn should_emit_change(prev: Option<f64>, next: f64) -> bool {
    prev.is_none_or(|p| !values_equal(p, next))
}

/// Converts a logical fraction `f ∈ [0, 1]` into visual thumb X translation in DIPs along `rail_w`.
#[inline]
fn thumb_offset_px(fraction: f64, rail_w: f32, mirrored: bool) -> f32 {
    let f = fraction.clamp(0.0, 1.0);
    let visual_f = if mirrored { 1.0 - f } else { f };
    (visual_f * f64::from(rail_w.max(0.0))) as f32
}

/// Active pointer drag state (mirrors WinUI 3 `Slider::m_DragValue` continuous tracking).
#[derive(Debug, Clone, Copy)]
struct DragSession {
    /// Unclamped starting position in DIPs from the `min` end of the rail.
    start_along_px: f64,
    /// Root surface X coordinate when the drag began (`ResponderEvent::page.x`).
    start_page_x: f64,
    /// Last snapped value emitted via `on_change` during this drag (deduplication).
    last_emitted: f64,
}

/// Keyboard / screen-reader navigation command on a focused slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliderKey {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

/// Official WinUI 3 horizontal `Slider` (`32px` height, `22px` outer thumb with no shadow,
/// `12px` animated accent inner dot, continuous sub-pixel GPU drag tracking matching WinUI 3
/// `IntermediateValue`, and snapped deduplicated `on_change` emission).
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
    let range = SliderRange::new(min, max, step);
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let thumb_pad = SLIDER_THUMB_OUTER * 0.5;
    let thumb_top = (CONTROL_HEIGHT - SLIDER_THUMB_OUTER) * 0.5;

    let value_fn: Rc<dyn Fn() -> f64> = Rc::new(value);
    let on_change: Rc<dyn Fn(f64)> = Rc::new(on_change);

    let track_ref = element_ref();
    let rtl_sig = track_ref.layout_rtl();
    let mirrored = computed(move || rtl_sig.get().unwrap_or_else(layout_rtl));

    let initial_rail_w = if width > 0.0 {
        (width - SLIDER_THUMB_OUTER).max(0.0)
    } else {
        0.0
    };
    let initial_val = range.clamp(untracked(|| value_fn()));
    let initial_f = range.fraction(initial_val);
    let initial_mirrored = untracked(|| mirrored.get());

    // Native UI-thread animated values: moving the thumb & filled range during drag NEVER
    // invalidates Taffy layout, NEVER triggers style diffing, and renders at sub-pixel precision.
    let thumb_x = animated_value(thumb_offset_px(initial_f, initial_rail_w, initial_mirrored));
    let fill_scale = animated_value(initial_f as f32);

    // Non-reactive drag/layout storage (zero signal churn per mousemove!).
    let rail_bounds = stored(Bounds::new(
        nsh_core::geometry::Point::new(px(thumb_pad), px(0.0)),
        nsh_core::geometry::Size::new(px(initial_rail_w), px(SLIDER_TRACK_HEIGHT)),
    ));
    let visual_fraction = stored(initial_f);
    let drag_session: Stored<Option<DragSession>> = stored(None);
    // Remembers the target value of an in-flight release settle glide so the controlled-value
    // `effect` does not cancel the 83ms glide when `dragging` flips back to `false`.
    let settled_target: Stored<Option<f64>> = stored(None);

    // Interactive state signals (only flip on enter/leave/down/up/focus — NEVER on mousemove!).
    let dragging = signal(false);
    let track_hovered = signal(false);
    let thumb_hovered = signal(false);
    let focused = signal(false);

    // Helper: immediately place thumb & fill at normalized logical fraction `f` (zero layout!).
    let set_visual_immediate = move |f: f64| {
        let f = f.clamp(0.0, 1.0);
        visual_fraction.replace(f);
        let rail_w = rail_bounds.get().size.width.0;
        let is_rtl = mirrored.get_untracked();
        thumb_x.set(thumb_offset_px(f, rail_w, is_rtl));
        fill_scale.set(f as f32);
    };

    // Helper: settle visual thumb & fill to `target_val` after drag release (83ms glide for
    // coarse step detents, instant snap for <= 1px deltas or reduced motion).
    let settle_visual_to = move |target_val: f64| {
        let target_f = range.fraction(target_val);
        let rail_w = rail_bounds.get().size.width.0;
        let is_rtl = mirrored.get_untracked();
        let cur_px = thumb_offset_px(visual_fraction.get(), rail_w, is_rtl);
        let dst_px = thumb_offset_px(target_f, rail_w, is_rtl);
        visual_fraction.replace(target_f);

        if (dst_px - cur_px).abs() > SETTLE_GLIDE_THRESHOLD_PX && !reduce_motion() {
            let ease = bezier_easing(FAST_OUT_SLOW_IN);
            thumb_x.timing(dst_px, DURATION_FASTER_MS, ease);
            fill_scale.timing(target_f as f32, DURATION_FASTER_MS, ease);
        } else {
            thumb_x.set(dst_px);
            fill_scale.set(target_f as f32);
        }
    };

    // Follow external value changes (e.g. linked NumberBox, keyboard, or RTL toggle) while idle.
    {
        let value_fn = Rc::clone(&value_fn);
        effect(move || {
            let ext = range.clamp(value_fn());
            let _rtl = mirrored.get();
            if dragging.get() {
                return;
            }
            if settled_target.get().is_some_and(|t| values_equal(t, ext)) {
                settled_target.replace(None);
                return;
            }
            settled_target.replace(None);
            set_visual_immediate(range.fraction(ext));
        });
    }

    // Core continuous drag update: tracks cursor at exact sub-pixel precision while snapping &
    // deduplicating `on_change` emission at step boundaries.
    let apply_drag_px = {
        let on_change = Rc::clone(&on_change);
        move |along_px: f64| {
            let rail_w = f64::from(rail_bounds.get().size.width.0);
            if rail_w <= 0.0 {
                return;
            }
            let raw_f = (along_px / rail_w).clamp(0.0, 1.0);
            set_visual_immediate(raw_f);

            let raw_val = range.value_at(raw_f);
            let snapped = range.snap(raw_val);
            if let Some(mut session) = drag_session.get()
                && should_emit_change(Some(session.last_emitted), snapped)
            {
                session.last_emitted = snapped;
                drag_session.replace(Some(session));
                on_change(snapped);
            }
        }
    };

    // Press directly on the track: jump thumb immediately to cursor & begin continuous drag.
    let on_track_grant = {
        let value_fn = Rc::clone(&value_fn);
        let apply_drag_px = apply_drag_px.clone();
        move |e: &ResponderEvent| {
            settled_target.replace(None);
            let bounds = rail_bounds.get();
            let rail_w = f64::from(bounds.size.width.0);
            let origin_x = f64::from(bounds.origin.x.0);
            let loc_x = f64::from(e.location.x.0);
            let start_along_px = if mirrored.get_untracked() {
                origin_x + rail_w - loc_x
            } else {
                loc_x - origin_x
            };
            let current_val = range.clamp(untracked(|| value_fn()));
            drag_session.replace(Some(DragSession {
                start_along_px,
                start_page_x: f64::from(e.page.x.0),
                last_emitted: current_val,
            }));
            dragging.set(true);
            apply_drag_px(start_along_px);
        }
    };

    // Press directly on the thumb: keep thumb anchored under cursor (no jump!) & drag by delta.
    let on_thumb_grant = {
        let value_fn = Rc::clone(&value_fn);
        move |e: &ResponderEvent| {
            settled_target.replace(None);
            let rail_w = f64::from(rail_bounds.get().size.width.0);
            let current_val = range.clamp(untracked(|| value_fn()));
            let start_f = visual_fraction.get();
            // Ensure visual starts cleanly at current visual position (cancelling any settle glide).
            set_visual_immediate(start_f);
            drag_session.replace(Some(DragSession {
                start_along_px: start_f * rail_w,
                start_page_x: f64::from(e.page.x.0),
                last_emitted: current_val,
            }));
            dragging.set(true);
        }
    };

    let on_drag_move = {
        let apply_drag_px = apply_drag_px.clone();
        move |e: &ResponderEvent| {
            let Some(session) = drag_session.get() else {
                return;
            };
            let raw_dx = f64::from(e.page.x.0) - session.start_page_x;
            let signed_dx = if mirrored.get_untracked() {
                -raw_dx
            } else {
                raw_dx
            };
            apply_drag_px(session.start_along_px + signed_dx);
        }
    };

    let on_drag_end = move |_: &ResponderEvent| {
        let ended = drag_session.replace(None);
        if let Some(session) = ended {
            settled_target.replace(Some(session.last_emitted));
            settle_visual_to(session.last_emitted);
        }
        dragging.set(false);
    };

    // Keyboard & screen-reader stepping helper.
    let step_key: Rc<dyn Fn(SliderKey)> = {
        let value_fn = Rc::clone(&value_fn);
        let on_change = Rc::clone(&on_change);
        Rc::new(move |key: SliderKey| {
            let cur = range.clamp(untracked(|| value_fn()));
            let next = match key {
                SliderKey::Up => range.step_by(cur, 1.0),
                SliderKey::Down => range.step_by(cur, -1.0),
                SliderKey::Left | SliderKey::Right => {
                    let raises = (key == SliderKey::Right) != mirrored.get_untracked();
                    range.step_by(cur, if raises { 1.0 } else { -1.0 })
                }
                SliderKey::PageUp => range.page(cur, 1.0),
                SliderKey::PageDown => range.page(cur, -1.0),
                SliderKey::Home => range.min,
                SliderKey::End => range.max,
            };
            if should_emit_change(Some(cur), next) {
                settled_target.replace(None);
                set_visual_immediate(range.fraction(next));
                on_change(next);
            }
        })
    };

    // Bind WAI-ARIA slider keys while the thumb holds keyboard focus.
    {
        let step_key = Rc::clone(&step_key);
        effect(move || {
            if !focused.get() {
                return;
            }
            let repeat_opts = KeyOptions {
                when: When::Always,
                repeat: true,
                for_focus: true,
                ..Default::default()
            };
            let single_opts = KeyOptions {
                when: When::Always,
                repeat: false,
                for_focus: true,
                ..Default::default()
            };
            for (name, key, opts) in [
                ("right", SliderKey::Right, repeat_opts),
                ("up", SliderKey::Up, repeat_opts),
                ("left", SliderKey::Left, repeat_opts),
                ("down", SliderKey::Down, repeat_opts),
                ("pageup", SliderKey::PageUp, repeat_opts),
                ("pagedown", SliderKey::PageDown, repeat_opts),
                ("home", SliderKey::Home, single_opts),
                ("end", SliderKey::End, single_opts),
            ] {
                let cb = Rc::clone(&step_key);
                on_key_with(name, opts, move |_| cb(key));
            }
        });
    }

    // Quiet ARIA value updates during pointer drag unless a screen reader is active.
    let quiet_a11y = computed(move || dragging.get() && !screen_reader());
    let cached_a11y: Stored<Option<AccessibilityValue>> = stored(None);

    let action = |name: &str| AccessibilityActionDef {
        name: name.into(),
        label: None,
    };

    // Filled accent bar inside the `4px` rounded clipped rail — driven purely by `ScaleX`.
    let range_fill = view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .pointer_events(PointerEvents::None)
        .style_with(move |s| {
            if mirrored.get() {
                s.origin_right()
            } else {
                s.origin_left()
            }
        })
        .bg(move || {
            if dragging.get() {
                FluentColors::accent_tertiary()
            } else if track_hovered.get() || thumb_hovered.get() {
                FluentColors::accent_secondary()
            } else {
                FluentColors::accent_default()
            }
        })
        .transition_colors()
        .duration(move || {
            if reduce_motion() {
                0.0
            } else {
                DURATION_FASTER_MS
            }
        })
        .ease_bezier(x1, y1, x2, y2)
        .bind_transform(TransformKind::ScaleX, &fill_scale);

    // 4px track rail (`SliderTrackThemeHeight = 4`, `SliderTrackCornerRadius = 2`).
    let rail = view()
        .relative()
        .w_full()
        .h(px(SLIDER_TRACK_HEIGHT))
        .rounded(px(SLIDER_TRACK_RADIUS))
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .bg(FluentColors::control_strong())
        .on_layout(move |frame: &Bounds<Points>| {
            let prev = rail_bounds.replace(*frame);
            if (prev.size.width.0 - frame.size.width.0).abs() > f32::EPSILON {
                let f = visual_fraction.get();
                thumb_x.set(thumb_offset_px(
                    f,
                    frame.size.width.0,
                    mirrored.get_untracked(),
                ));
            }
        })
        .child(range_fill);

    // 12px inner accent dot: scales 0.86 (rest, 167ms) / 1.167 (thumb hover, 250ms) / 0.71 (press, 250ms).
    let inner_dot = view()
        .size(px(SLIDER_THUMB_INNER))
        .rounded_full()
        .origin_center()
        .pointer_events(PointerEvents::None)
        .transition()
        .ease_bezier(x1, y1, x2, y2)
        .style_with(move |s| {
            let reduce = reduce_motion();
            let (scale, bg, dur) = if dragging.get() {
                (0.71, FluentColors::accent_tertiary(), DURATION_NORMAL_MS)
            } else if thumb_hovered.get() {
                (1.167, FluentColors::accent_secondary(), DURATION_NORMAL_MS)
            } else if track_hovered.get() {
                (0.86, FluentColors::accent_secondary(), DURATION_FAST_MS)
            } else {
                (0.86, FluentColors::accent_default(), DURATION_FAST_MS)
            };
            s.scale(scale)
                .bg(bg)
                .duration(if reduce { 0.0 } else { dur })
        });

    let on_thumb_move = on_drag_move.clone();
    let on_thumb_release = on_drag_end;
    let on_thumb_terminate = on_drag_end;
    let a11y_step = Rc::clone(&step_key);
    let a11y_value_fn = Rc::clone(&value_fn);

    // 22×22 outer thumb: anchored at (0, 5) inside the 32px track and translated strictly via
    // GPU `bind_translate_x` (`AnimChange::PureTranslation`, zero layout invalidation!).
    let thumb = view()
        .absolute()
        .left(px(0.0))
        .top(px(thumb_top))
        .size(px(SLIDER_THUMB_OUTER))
        .rounded_full()
        .items_center()
        .justify_center()
        .bg(FluentColors::slider_thumb_outer())
        .border(px(STROKE_THIN))
        .border_color(FluentColors::control_stroke_default())
        .border_t_color(FluentColors::elevation_border_top())
        .border_b_color(FluentColors::elevation_border_bottom())
        .bind_translate_x(&thumb_x)
        .focusable(true)
        .focus_visible(focus_ring)
        .accessible(true)
        .role(AccessibilityRole::Adjustable)
        .accessibility_orientation(Some(Axis::Horizontal))
        .label(a11y_label)
        .accessibility_value(move || {
            if quiet_a11y.get()
                && let Some(prev) = cached_a11y.get()
            {
                return prev;
            }
            let now = range.clamp(a11y_value_fn());
            let val = AccessibilityValue {
                min: Some(range.min as f32),
                max: Some(range.max as f32),
                now: Some(now as f32),
                text: Some(range.format(now).into()),
                ..Default::default()
            };
            cached_a11y.replace(Some(val.clone()));
            val
        })
        .accessibility_actions(vec![action("increment"), action("decrement")])
        .on_accessibility_action(move |name: &str| match name {
            "increment" => a11y_step(SliderKey::Up),
            "decrement" => a11y_step(SliderKey::Down),
            _ => {}
        })
        .on_focus(move || focused.set(true))
        .on_blur(move || focused.set(false))
        .on_mouse_enter(move |_: &MouseEvent| thumb_hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| thumb_hovered.set(false))
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| req.claim()))
        .keep_touches(true)
        .on_responder_grant(on_thumb_grant)
        .on_responder_move(on_thumb_move)
        .on_responder_release(on_thumb_release)
        .on_responder_terminate(on_thumb_terminate)
        .child(inner_dot);

    // 32px interactive track container.
    let track = view()
        .element_ref(&track_ref)
        .relative()
        .h(px(CONTROL_HEIGHT))
        .px(px(thumb_pad))
        .justify_center()
        .on_mouse_enter(move |_: &MouseEvent| track_hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| track_hovered.set(false))
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| req.claim()))
        .keep_touches(true)
        .on_responder_grant(on_track_grant)
        .on_responder_move(on_drag_move)
        .on_responder_release(on_drag_end)
        .on_responder_terminate(on_drag_end)
        .child(rail)
        .child(thumb);

    if width > 0.0 {
        track.w(px(width))
    } else {
        track.w_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_values_and_handles_degenerate_bounds() {
        let r = SliderRange::new(0.0, 100.0, 1.0);
        assert_eq!(r.clamp(-10.0), 0.0);
        assert_eq!(r.clamp(42.5), 42.5);
        assert_eq!(r.clamp(150.0), 100.0);
        assert_eq!(r.clamp(f64::NAN), 0.0);

        // Inverted or non-finite bounds collapse cleanly to `min`.
        let inverted = SliderRange::new(10.0, 5.0, 1.0);
        assert_eq!(inverted.min, 10.0);
        assert_eq!(inverted.max, 10.0);
        assert_eq!(inverted.clamp(7.0), 10.0);
        assert_eq!(inverted.fraction(10.0), 0.0);

        let nan_bounds = SliderRange::new(f64::NAN, f64::INFINITY, -2.0);
        assert_eq!(nan_bounds.min, 0.0);
        assert_eq!(nan_bounds.max, 0.0);
        assert_eq!(nan_bounds.step, 0.0);
    }

    #[test]
    fn snaps_steps_accurately_from_min_without_float_noise() {
        let r = SliderRange::new(0.0, 100.0, 5.0);
        assert_eq!(r.snap(50.0), 50.0);
        assert_eq!(r.snap(52.4), 50.0);
        assert_eq!(r.snap(52.5), 55.0);
        assert_eq!(r.snap(99.0), 100.0);
        assert_eq!(r.snap(-5.0), 0.0);

        // Offset grid counted from `min` (e.g. CenterDot `1..=10, step=1` or odd steps).
        let odd = SliderRange::new(1.0, 9.0, 2.0);
        assert_eq!(odd.snap(1.9), 1.0);
        assert_eq!(odd.snap(2.1), 3.0);
        assert_eq!(odd.snap(8.8), 9.0);

        // Fractional step avoids binary float noise (`0.1 + 0.2 == 0.3`).
        let tenths = SliderRange::new(0.0, 1.0, 0.1);
        assert_eq!(tenths.snap(0.1 + 0.2), 0.3);
        assert_eq!(tenths.snap(0.74), 0.7);

        // Off-grid `max` remains reachable.
        let short_last = SliderRange::new(0.0, 10.0, 3.0);
        assert_eq!(short_last.snap(8.0), 9.0);
        assert_eq!(short_last.snap(9.4), 9.0);
        assert_eq!(short_last.snap(9.6), 10.0);

        // Continuous slider (`step == 0`) passes continuous values through.
        let free = SliderRange::new(0.0, 1.0, 0.0);
        assert_eq!(free.snap(0.3725), 0.3725);
    }

    #[test]
    fn deduplicates_emitted_values_within_step() {
        assert!(should_emit_change(None, 50.0));
        assert!(!should_emit_change(Some(50.0), 50.0));
        assert!(!should_emit_change(Some(-0.0), 0.0));
        assert!(should_emit_change(Some(50.0), 55.0));

        // Simulate dragging smoothly across 50.0 -> 52.4 -> 52.6 -> 54.0 on `step = 5`:
        // visual fraction moves smoothly at every sample, while `on_change` fires ONLY once!
        let r = SliderRange::new(0.0, 100.0, 5.0);
        let mut last = Some(50.0);
        let mut emitted = Vec::new();
        for raw in [50.2, 51.0, 52.0, 52.4, 52.6, 53.5, 54.9, 55.1] {
            let s = r.snap(raw);
            if should_emit_change(last, s) {
                last = Some(s);
                emitted.push(s);
            }
        }
        assert_eq!(emitted, vec![55.0]);
    }

    #[test]
    fn computes_ratios_and_pixel_offsets_for_ltr_and_rtl() {
        let r = SliderRange::new(1.0, 10.0, 1.0);
        assert_eq!(r.fraction(1.0), 0.0);
        assert_eq!(r.fraction(5.5), 0.5);
        assert_eq!(r.fraction(10.0), 1.0);
        assert!((r.value_at(0.5) - 5.5).abs() < 1e-12);
        assert_eq!(r.value_at(f64::NAN), 1.0);

        // 240px slider -> 218px rail (`240 - 22`).
        let rail_w = 240.0 - SLIDER_THUMB_OUTER;
        assert!((thumb_offset_px(0.0, rail_w, false) - 0.0).abs() < 1e-6);
        assert!((thumb_offset_px(0.5, rail_w, false) - 109.0).abs() < 1e-6);
        assert!((thumb_offset_px(1.0, rail_w, false) - 218.0).abs() < 1e-6);
        // RTL mirrors `0% -> 218px`, `100% -> 0px`.
        assert!((thumb_offset_px(0.0, rail_w, true) - 218.0).abs() < 1e-6);
        assert!((thumb_offset_px(1.0, rail_w, true) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn keyboard_stepping_and_a11y_formatting() {
        let r = SliderRange::new(0.0, 100.0, 5.0);
        assert_eq!(r.step_by(50.0, 1.0), 55.0);
        assert_eq!(r.step_by(50.0, -1.0), 45.0);
        assert_eq!(r.step_by(0.0, -1.0), 0.0);
        assert_eq!(r.step_by(100.0, 1.0), 100.0);
        assert_eq!(r.page(40.0, 1.0), 50.0);
        assert_eq!(r.page(40.0, -1.0), 30.0);

        // Off-grid `max` steps down to last whole step.
        let off = SliderRange::new(0.0, 10.0, 3.0);
        assert_eq!(off.step_by(10.0, -1.0), 9.0);
        assert_eq!(off.step_by(9.0, 1.0), 10.0);

        assert_eq!(SliderRange::new(0.0, 10.0, 0.5).format(2.5), "2.5");
        assert_eq!(SliderRange::new(0.0, 10.0, 0.5).format(3.0), "3");
        assert_eq!(SliderRange::new(-1.0, 1.0, 1.0).format(-0.0), "0");
    }
}
