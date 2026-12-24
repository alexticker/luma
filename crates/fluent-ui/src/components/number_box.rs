//! Official WinUI 3 `NumberBox` (`SpinButtonPlacementMode="Compact"`, `NumberBox.xaml`,
//! `NumberBox_themeresources.xaml`, and `NumberBox.cpp`):
//! - **Resting state**: `32px` curved-elevation `TextControl` shell (`TextControlBackground`,
//!   `TextControlThemePadding` `10px` left inset inside `1px` border) with right-aligned `12px`-scale
//!   hairline `PopupIndicator` (`&#xEC8F;`, `Margin="0,0,8,0"`, `TextFillColorSecondaryBrush`).
//! - **Hover (`PointerOver`)**: `TextControlBackgroundPointerOver`, border unchanged.
//! - **Focused state** (clicking ANYWHERE on the input, padding, or `⇕` indicator):
//!   focuses the `Input`, selects all text (`SelectAll`), shows `2px` bottom accent curved bevel +
//!   `TextControlBackgroundFocused`, reveals `DeleteButton` (`×`, `&#xE894;`) whenever text is
//!   non-empty, and opens the floating `UpDownPopup` (`Padding="6"`, `OverlayCornerRadius=8`,
//!   `HorizontalOffset=-21`, `SurfaceStrokeColorFlyoutBrush` `1px` border, `16px` elevation shadow)
//!   with two stacked `36×36` `PopupUpSpinButton` (`&#xE70E;`) / `PopupDownSpinButton` (`&#xE70D;`)
//!   controls (`4px` gap, `TextControlButtonForeground`, disabled at `max`/`min` or when cleared).
//! - **Non-focus-stealing chrome**: `DeleteButton`, `PopupContentRoot`, and both popup spin buttons
//!   are `focusable(false)` (`IsTabStop="False"`), so clearing or stepping never blurs the input or
//!   flashes the focus underline.
//! - **Keyboard & wheel**: `Enter` validates/commits while keeping focus; `Escape` reverts
//!   uncommitted text and closes the popup; `Tab`/blur commits and closes; `Up`/`Down`/`PageUp`/
//!   `PageDown` step and move the caret to the end; mouse wheel steps ONLY while focused.

use crate::{
    components::text_box::text_control_shell_sized,
    primitives::segoe_glyphs::{SegoeGlyph, paint_segoe_glyph},
    tokens::{
        CONTROL_CORNER_RADIUS, CONTROL_HEIGHT, DURATION_FASTER_MS, FAST_OUT_SLOW_IN, FluentColors,
        OVERLAY_CORNER_RADIUS, STROKE_THIN, TYPE_BODY,
    },
};
#[cfg(windows)]
use nsh_core::element::run_on_main_thread;
use nsh_core::{
    AccessibilityActionDef, AccessibilityValue, PressEvent, WheelEvent,
    element::{AdaptiveColor, canvas, color as resolve_color, input, overlay},
    geometry::{Point, Points, px},
    keymap::When,
    prelude::*,
};
use std::rc::Rc;
#[cfg(windows)]
use std::time::Duration;

/// Queries `(focus_hwnd, is_current_process)` on the Win32 UI thread.
///
/// When embedded as a `WS_CHILD` HWND inside another process (e.g. `WinUI3OfficialCompare`),
/// Win32 attaches the input queues so `GetFocus()` returns the host's sibling HWND
/// (`pid != GetCurrentProcessId()`). Checking both `hwnd != 0` and `pid == current_pid`
/// reliably detects focus leaving to another app, another window, or a sibling host pane.
#[cfg(windows)]
fn ui_thread_focus_info() -> (isize, bool) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetFocus() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    unsafe {
        let hwnd = GetFocus();
        if hwnd == 0 {
            return (0, false);
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (hwnd, pid == GetCurrentProcessId())
    }
}

/// Normalizes full-width digits, signs, and decimal separators to ASCII while editing.
fn normalize_number_text(text: &str) -> String {
    let ascii: String = text
        .chars()
        .map(|c| match c {
            '\u{FF10}'..='\u{FF19}' => char::from_u32(c as u32 - 0xFF10 + '0' as u32).unwrap_or(c),
            '\u{FF0B}' => '+',
            '\u{FF0D}' | '\u{2212}' => '-',
            '\u{FF0E}' | '\u{3002}' => '.',
            '\u{FF0C}' => ',',
            c => c,
        })
        .collect();
    if !ascii.contains('.') && ascii.matches(',').count() == 1 {
        ascii.replacen(',', ".", 1)
    } else {
        ascii
    }
}

/// Whether `text` is a valid number or an in-progress numeric edit (`""`, `"-"`, `"."`, `"1."`).
fn is_number_text(text: &str) -> bool {
    let mut parts = text.split('.');
    let int = parts.next().unwrap_or("");
    let fraction = parts.next();
    if parts.next().is_some() {
        return false;
    }
    let digits = int.strip_prefix(['+', '-']).unwrap_or(int);
    digits.chars().all(|c| c.is_ascii_digit())
        && fraction.is_none_or(|f| f.chars().all(|c| c.is_ascii_digit()))
}

/// Parses a trimmed numeric string into a finite `f64`.
fn parse_number(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() || !is_number_text(trimmed) {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Formats `v` matching WinUI 3 `NumberBox::UpdateTextToValue` (no `-0`, rounds floating noise).
fn format_number(v: f64) -> String {
    if !v.is_finite() || v == 0.0 {
        return "0".to_owned();
    }
    // Round to 10 significant digits / avoid binary float artifacts like 0.30000000000000004.
    let rounded = (v * 1e9).round() / 1e9;
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        format!("{rounded}")
    }
}

/// Official `PopupIndicator` (`NumberBox.xaml:366`: `FontSize="12"`, `Margin="0,0,8,0"`,
/// `Text="&#xEC8F;"`, `TextFillColorSecondaryBrush`) using the cached `SegoeIcons.ttf` outline.
fn popup_indicator() -> impl IntoElement {
    let glyph = canvas(move || {
        paint_segoe_glyph(
            SegoeGlyph::PopupIndicator,
            12.0,
            resolve_color(FluentColors::text_secondary()),
        )
    })
    .size(px(12.0))
    .pointer_events(PointerEvents::None);

    // Inside `text_control_shell_sized`'s 1px border inset, `mr(7)` on the `12×12` em-box
    // reproduces exact `NumberBoxPopupIndicatorMargin = 0,0,8,0` (ink at `[W - 18.5, W - 9.5]`).
    view()
        .mr(px(7.0))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .child(glyph)
}

/// Official WinUI 3 `DeleteButton` (`×` clear glyph `&#xE894;`, `FontSize="12"`,
/// `TextBoxInnerButtonMargin="0,4,4,4"`, `26×24` inner pill, `IsTabStop="False"`).
/// Uses `.focusable(false)` so clicking it clears the text while keeping focus in the input.
fn clear_button(on_clear: impl Fn() + 'static) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let pressed = signal(false);

    let cross = canvas(move || {
        let ink = resolve_color(if pressed.get() {
            FluentColors::text_tertiary()
        } else {
            FluentColors::text_secondary()
        });
        paint_segoe_glyph(SegoeGlyph::Delete, 12.0, ink)
    })
    .size(px(12.0))
    .pointer_events(PointerEvents::None);

    view()
        .focusable(false)
        .role(AccessibilityRole::Button)
        .label("Clear")
        .w(px(26.0))
        .h(px(24.0))
        .mr(px(4.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .bg(AdaptiveColor::TRANSPARENT)
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .hover(|s| s.bg(FluentColors::subtle_secondary()))
        .active(|s| s.bg(FluentColors::subtle_tertiary()))
        .on_press_down(move |_: &PressEvent| pressed.set(true))
        .on_press_up(move |_: &PressEvent| pressed.set(false))
        .on_press(move || {
            pressed.set(false);
            on_clear();
        })
        .child(cross)
}

/// Official WinUI 3 `NumberBoxPopupSpinButtonStyle` (`NumberBox.xaml:180-191`: `36×36`,
/// `CornerRadius=4`, `IsTabStop="False"`, exact `SegoeIcons.ttf` `16px` `&#xE70E;` / `&#xE70D;`
/// chevron, `TextControlButtonForeground` = `TextFillColorSecondary` / `TextFillColorTertiary`
/// pressed / `TextFillColorDisabled` disabled, `SubtleFill` hover/pressed).
fn popup_spin_button(
    up: bool,
    enabled: impl Fn() -> bool + Copy + 'static,
    on_press: Rc<dyn Fn()>,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let pressed = signal(false);

    let glyph = canvas(move || {
        let ink = resolve_color(if !enabled() {
            FluentColors::text_disabled()
        } else if pressed.get() {
            FluentColors::text_tertiary()
        } else {
            FluentColors::text_secondary()
        });
        let kind = if up {
            SegoeGlyph::ChevronUp
        } else {
            SegoeGlyph::ChevronDown
        };
        paint_segoe_glyph(kind, 16.0, ink)
    })
    .size(px(16.0))
    .pointer_events(PointerEvents::None);

    view()
        .focusable(false)
        .accessibility_elements_hidden(true)
        .disabled(move || !enabled())
        .w(px(36.0))
        .h(px(36.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .items_center()
        .justify_center()
        .bg(AdaptiveColor::TRANSPARENT)
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .hover(|s| s.bg(FluentColors::subtle_secondary()))
        .active(|s| s.bg(FluentColors::subtle_tertiary()))
        .disabled_style(|s| s.bg(AdaptiveColor::TRANSPARENT))
        .on_press_down(move |_: &PressEvent| {
            if untracked(enabled) {
                pressed.set(true);
            }
        })
        .on_press_up(move |_: &PressEvent| pressed.set(false))
        .on_press(move || {
            pressed.set(false);
            if untracked(enabled) {
                on_press();
            }
        })
        .child(glyph)
}

/// Official WinUI 3 `NumberBox` (`SpinButtonPlacementMode="Compact"`) with curved `2px` accent
/// focus underline, `×` clear button while focused and non-empty, `&#xEC8F;` compact indicator,
/// and non-focus-stealing floating `36×36` `UpDownPopup`.
#[allow(clippy::too_many_arguments)]
pub fn fluent_number_box(
    width: f32,
    min: f64,
    max: f64,
    step: f64,
    a11y_label: impl Fn() -> SharedString + 'static,
    value: impl Fn() -> f64 + 'static,
    on_commit: impl Fn(f64) + Clone + 'static,
    on_dec: impl Fn() + 'static,
    on_inc: impl Fn() + 'static,
) -> impl IntoElement {
    let min = if min.is_finite() { min } else { 0.0 };
    let max = if max.is_finite() && max >= min {
        max
    } else {
        min
    };
    let eff_step = if step.is_finite() && step > 0.0 {
        step
    } else {
        1.0
    };

    let value_fn: Rc<dyn Fn() -> f64> = Rc::new(value);
    let initial = {
        let v = untracked(|| value_fn());
        if v.is_finite() { v } else { min }
    };

    let focused = signal(false);
    let popup_open = signal(false);
    let initial_text = format_number(initial);
    let draft_text = signal(initial_text.clone());
    let last_valid_text = stored(initial_text);
    let editing_dirty = stored(false);
    let last_committed = stored(initial);
    let focused_by_shell = stored(false);
    let select_on_first_press = stored(false);
    let correction: Stored<Option<Spawned<()>>> = stored(None);

    let input_ref = element_ref();
    let shell_ref = element_ref();

    // When Win32 keyboard focus leaves this window/process (including clicking another
    // app, another window, or a sibling host pane when embedded as a child HWND),
    // cleanly blur the input and dismiss `UpDownPopup` to match WinUI 3 `OnNumberBoxLostFocus`.
    // Must query on the Win32 UI thread (`run_on_main_thread`), since `effect`/`spawn` run
    // on NSH's engine thread.
    #[cfg(windows)]
    effect(move || {
        if !focused.get() {
            return;
        }
        let task = spawn(async move {
            let mut owner_hwnd: isize = 0;
            loop {
                let Ok((cur, ours)) = run_on_main_thread(ui_thread_focus_info).await else {
                    break;
                };
                if !focused.get_untracked() {
                    break;
                }
                if owner_hwnd == 0 {
                    if cur != 0 && ours {
                        owner_hwnd = cur;
                    }
                } else if cur == 0 || !ours || cur != owner_hwnd {
                    popup_open.set(false);
                    input_ref.blur();
                    break;
                }
                timer(Duration::from_millis(40)).await;
            }
        });
        cleanup(move || task.cancel());
    });

    // Follow external value changes (e.g. linked slider or parent state updates).
    {
        let value_fn = Rc::clone(&value_fn);
        effect(move || {
            let ext = value_fn();
            if ext.is_finite() && ext != last_committed.get() {
                last_committed.replace(ext);
                editing_dirty.replace(false);
                let formatted = format_number(ext);
                last_valid_text.replace(formatted.clone());
                draft_text.set(formatted);
            }
        });
    }

    let sync_from_value: Rc<dyn Fn()> = {
        let value_fn = Rc::clone(&value_fn);
        Rc::new(move || {
            if let Some(task) = correction.replace(None) {
                task.cancel();
            }
            let actual = untracked(|| value_fn());
            let actual = if actual.is_finite() {
                actual
            } else {
                last_committed.get()
            };
            last_committed.replace(actual);
            editing_dirty.replace(false);
            let formatted = format_number(actual);
            last_valid_text.replace(formatted.clone());
            draft_text.set(formatted);
        })
    };

    let validate_and_commit: Rc<dyn Fn()> = {
        let on_commit = on_commit.clone();
        let sync_from_value = Rc::clone(&sync_from_value);
        Rc::new(move || {
            if let Some(task) = correction.replace(None) {
                task.cancel();
            }
            let raw = draft_text.get_untracked();
            if let Some(parsed) = parse_number(&raw) {
                let clamped = parsed.clamp(min, max);
                on_commit(clamped);
            }
            sync_from_value();
        })
    };

    let move_caret_to_end = move || {
        let end = draft_text.with_untracked(|s| s.encode_utf16().count() as u32);
        input_ref.set_selection(end, end);
    };

    let select_all_text = move || {
        let end = draft_text.with_untracked(|s| s.encode_utf16().count() as u32);
        if end > 0 {
            input_ref.set_selection(0, end);
        }
    };

    let on_inc_cb: Rc<dyn Fn()> = Rc::new(on_inc);
    let on_dec_cb: Rc<dyn Fn()> = Rc::new(on_dec);

    let step_once: Rc<dyn Fn(bool)> = {
        let validate_and_commit = Rc::clone(&validate_and_commit);
        let sync_from_value = Rc::clone(&sync_from_value);
        let value_fn = Rc::clone(&value_fn);
        let on_inc_cb = Rc::clone(&on_inc_cb);
        let on_dec_cb = Rc::clone(&on_dec_cb);
        Rc::new(move |up: bool| {
            // Per WinUI 3 `NumberBox::StepValue`: empty/NaN does not step.
            let raw = draft_text.get_untracked();
            if parse_number(&raw).is_none() {
                return;
            }
            if editing_dirty.get() {
                validate_and_commit();
            }
            let cur = untracked(|| value_fn());
            if !cur.is_finite() {
                return;
            }
            if up && cur >= max - 1e-9 {
                return;
            }
            if !up && cur <= min + 1e-9 {
                return;
            }
            if up {
                on_inc_cb();
            } else {
                on_dec_cb();
            }
            sync_from_value();
            move_caret_to_end();
        })
    };

    let step_page: Rc<dyn Fn(bool)> = {
        let validate_and_commit = Rc::clone(&validate_and_commit);
        let sync_from_value = Rc::clone(&sync_from_value);
        let value_fn = Rc::clone(&value_fn);
        let on_commit = on_commit.clone();
        Rc::new(move |up: bool| {
            let raw = draft_text.get_untracked();
            if parse_number(&raw).is_none() {
                return;
            }
            if editing_dirty.get() {
                validate_and_commit();
            }
            let cur = untracked(|| value_fn());
            if !cur.is_finite() {
                return;
            }
            let delta = if up {
                10.0 * eff_step
            } else {
                -10.0 * eff_step
            };
            let next = (cur + delta).clamp(min, max);
            on_commit(next);
            sync_from_value();
            move_caret_to_end();
        })
    };

    // Bind Up / Down / PageUp / PageDown while focused (per WinUI 3 `OnNumberBoxKeyDown`).
    {
        let step_once = Rc::clone(&step_once);
        let step_page = Rc::clone(&step_page);
        effect(move || {
            if !focused.get() {
                return;
            }
            let opts = KeyOptions {
                when: When::Always,
                repeat: true,
                for_focus: true,
                ..Default::default()
            };
            let s_up = Rc::clone(&step_once);
            on_key_with("up", opts, move |_| s_up(true));
            let s_down = Rc::clone(&step_once);
            on_key_with("down", opts, move |_| s_down(false));
            let p_up = Rc::clone(&step_page);
            on_key_with("pageup", opts, move |_| p_up(true));
            let p_down = Rc::clone(&step_page);
            on_key_with("pagedown", opts, move |_| p_down(false));
        });
    }

    let can_inc = move || draft_text.with(|t| parse_number(t).is_some_and(|v| v < max - 1e-9));
    let can_dec = move || draft_text.with(|t| parse_number(t).is_some_and(|v| v > min + 1e-9));

    let step_up_popup: Rc<dyn Fn()> = {
        let step_once = Rc::clone(&step_once);
        Rc::new(move || step_once(true))
    };
    let step_down_popup: Rc<dyn Fn()> = {
        let step_once = Rc::clone(&step_once);
        Rc::new(move || step_once(false))
    };
    let step_wheel_body = Rc::clone(&step_once);
    let step_wheel_popup = Rc::clone(&step_once);
    let step_a11y = Rc::clone(&step_once);

    let on_blur_commit = Rc::clone(&validate_and_commit);
    let on_submit_commit = Rc::clone(&validate_and_commit);
    let on_escape_revert_input = Rc::clone(&sync_from_value);
    let on_escape_revert_overlay = Rc::clone(&sync_from_value);

    let keyboard_type = if min >= 0.0 {
        KeyboardType::Decimal
    } else {
        KeyboardType::NumbersAndPunctuation
    };

    let action = |name: &str| AccessibilityActionDef {
        name: name.into(),
        label: None,
    };

    let text_field = input()
        .element_ref(&input_ref)
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .pl(px(10.0))
        .pr(px(2.0))
        .py(px(0.0))
        .text_left()
        .text_size(px(TYPE_BODY))
        .text_color(FluentColors::text_primary())
        .selection_color(move || resolve_color(FluentColors::accent_default()))
        .bg(AdaptiveColor::TRANSPARENT)
        .border(px(0.0))
        .value(move || draft_text.get())
        .keyboard_type(keyboard_type)
        .auto_correct(false)
        .select_text_on_focus(true)
        .submit_behavior(SubmitBehavior::Submit)
        .role(AccessibilityRole::Spinbutton)
        .label(a11y_label)
        .accessibility_value(move || {
            let text = draft_text.get();
            AccessibilityValue {
                min: Some(min as f32),
                max: Some(max as f32),
                now: parse_number(&text).map(|v| v as f32),
                text: (!text.is_empty()).then(|| text.into()),
                ..Default::default()
            }
        })
        .accessibility_actions(vec![action("increment"), action("decrement")])
        .on_accessibility_action(move |name: &str| match name {
            "increment" => step_a11y(true),
            "decrement" => step_a11y(false),
            _ => {}
        })
        .on_focus(move || {
            let from_shell = focused_by_shell.replace(false);
            focused.set(true);
            popup_open.set(true);
            select_on_first_press.replace(!from_shell);
            select_all_text();
        })
        .on_blur(move || {
            focused_by_shell.replace(false);
            select_on_first_press.replace(false);
            focused.set(false);
            popup_open.set(false);
            on_blur_commit();
        })
        .on_press(move || {
            if focused.get_untracked() {
                popup_open.set(true);
                if select_on_first_press.replace(false) {
                    select_all_text();
                }
            }
        })
        .on_change(move |typed: &str| {
            select_on_first_press.replace(false);
            if let Some(task) = correction.replace(None) {
                task.cancel();
            }
            let normalized = normalize_number_text(typed);
            if !is_number_text(&normalized) {
                // Reject non-numeric characters while keeping caret/text synchronized.
                let revert = last_valid_text.get();
                if revert != typed {
                    draft_text.set(typed.to_owned());
                    let task = spawn(async move { draft_text.set(revert) });
                    correction.replace(Some(task));
                }
                return;
            }
            editing_dirty.replace(true);
            last_valid_text.replace(normalized.clone());
            draft_text.set(normalized);
        })
        .on_submit(move |_: &str| {
            on_submit_commit();
        })
        .on_key_press(move |key: &str| {
            if key == "Escape" {
                on_escape_revert_input();
                popup_open.set(false);
            }
        });

    let body = view()
        .focusable(false)
        .size_full()
        .flex_row()
        .items_center()
        .on_press_down(move |_: &PressEvent| {
            if !focused.get_untracked() {
                focused_by_shell.replace(true);
                input_ref.focus();
                select_all_text();
            } else {
                popup_open.set(true);
            }
        })
        .on_press(|| {})
        .on_wheel(move |ev: &WheelEvent| {
            // Per WinUI 3 `NumberBox::OnNumberBoxScroll`: only step while focused.
            if !focused.get_untracked() {
                return;
            }
            let (_, dy) = ev.delta.xy();
            if dy < 0.0 {
                step_wheel_body(true);
            } else if dy > 0.0 {
                step_wheel_body(false);
            }
        })
        .child(text_field)
        .child(when(
            move || focused.get() && !draft_text.with(String::is_empty),
            move || {
                clear_button(move || {
                    if let Some(task) = correction.replace(None) {
                        task.cancel();
                    }
                    editing_dirty.replace(true);
                    input_ref.commit_composition();
                    last_valid_text.replace(String::new());
                    draft_text.set(String::new());
                    if !focused.get_untracked() {
                        input_ref.focus();
                    }
                })
            },
        ))
        .child(popup_indicator());

    let shell = text_control_shell_sized(Some(width), CONTROL_HEIGHT, focused, body)
        .element_ref(&shell_ref);

    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;

    view().child(shell).child(when(
        move || popup_open.get(),
        move || {
            let entered = signal(reduce_motion());
            if !entered.get_untracked() {
                request_animation_frame(move |_| entered.set(true));
            }
            let step_up = Rc::clone(&step_up_popup);
            let step_down = Rc::clone(&step_down_popup);
            let on_escape = Rc::clone(&on_escape_revert_overlay);
            let step_wheel = Rc::clone(&step_wheel_popup);

            overlay()
                .anchor(&shell_ref)
                .placement(Placement::Right)
                .align(Align::Center)
                .offset(px(-21.0))
                .margin(px(8.0))
                .focusable(false)
                .p(px(6.0))
                .rounded(px(OVERLAY_CORNER_RADIUS))
                .bg(FluentColors::acrylic_in_app_default())
                .border(px(STROKE_THIN))
                .border_color(FluentColors::surface_stroke_flyout())
                .shadow_lg()
                .shadow_color(FluentColors::flyout_shadow())
                .transition_all()
                .duration(DURATION_FASTER_MS)
                .ease_bezier(x1, y1, x2, y2)
                .style_with(move |s| {
                    if entered.get() {
                        s.opacity(1.0).scale(1.0)
                    } else {
                        s.opacity(0.0).scale(0.96)
                    }
                })
                .on_press_outside(move |_: &Point<Points>| {
                    popup_open.set(false);
                    input_ref.blur();
                })
                .on_cancel(move || {
                    on_escape();
                    popup_open.set(false);
                })
                .on_wheel(move |ev: &WheelEvent| {
                    if !focused.get_untracked() {
                        return;
                    }
                    let (_, dy) = ev.delta.xy();
                    if dy < 0.0 {
                        step_wheel(true);
                    } else if dy > 0.0 {
                        step_wheel(false);
                    }
                })
                .child(
                    view()
                        .focusable(false)
                        .flex_col()
                        .gap(px(4.0))
                        .child(popup_spin_button(true, can_inc, step_up))
                        .child(popup_spin_button(false, can_dec, step_down)),
                )
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_fullwidth_and_decimal_comma() {
        assert_eq!(normalize_number_text("０１２３４５６７８９"), "0123456789");
        assert_eq!(normalize_number_text("−12．5"), "-12.5");
        assert_eq!(normalize_number_text("3,25"), "3.25");
        assert_eq!(normalize_number_text("12。5"), "12.5");
    }

    #[test]
    fn validates_in_progress_number_edits() {
        for ok in ["", "-", "+", ".", "-.", "0", "70", "1.", ".5", "-12.34"] {
            assert!(is_number_text(ok), "expected valid: {ok:?}");
        }
        for bad in ["abc", "70a", "1.2.3", "1-2", "1 2", "+-1"] {
            assert!(!is_number_text(bad), "expected invalid: {bad:?}");
        }
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("-"), None);
        assert_eq!(parse_number("70"), Some(70.0));
        assert_eq!(parse_number("1."), Some(1.0));
        assert_eq!(parse_number("-0.5"), Some(-0.5));
    }

    #[test]
    fn formats_numbers_without_negative_zero_or_float_noise() {
        assert_eq!(format_number(0.0), "0");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(70.0), "70");
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(format_number(100.0), "100");
        assert_eq!(format_number(-12.5), "-12.5");
    }

    #[test]
    fn all_segoe_numberbox_glyphs_parse_cleanly() {
        assert!(!SegoeGlyph::PopupIndicator.path().is_empty());
        assert!(!SegoeGlyph::ChevronUp.path().is_empty());
        assert!(!SegoeGlyph::ChevronDown.path().is_empty());
        assert!(!SegoeGlyph::Delete.path().is_empty());
    }
}
