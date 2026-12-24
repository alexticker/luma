//! Official WinUI 3 `NumberBox` (`SpinButtonPlacementMode="Compact"`, `NumberBox.xaml` &
//! `NumberBox_themeresources.xaml`):
//! - Resting state: `32px` curved-elevation `TextControl` shell with right-aligned `12px`
//!   `ChevronUpDown` (`&#xEC8F;`, `Margin="0,0,8,0"`, `TextFillColorSecondaryBrush`).
//! - Focused / clicked state: opens WinUI 3 `UpDownPopup` (`Padding="6"`, `OverlayCornerRadius=8`,
//!   `SurfaceStrokeColorFlyoutBrush`, `NumberBoxPopupShadowDepth=16`) containing stacked `36×36`
//!   `PopupUpSpinButton` (`&#xE70E;`, `Margin="0,0,0,4"`) and `PopupDownSpinButton` (`&#xE70D;`).

use crate::{
    controls::text_box::text_control_shell_sized,
    motion::{DURATION_FAST_MS, DURATION_FASTER_MS, FAST_OUT_SLOW_IN},
    theme::{
        FluentColors,
        geometry::{CONTROL_CORNER_RADIUS, CONTROL_HEIGHT, TYPE_BODY, TYPE_CAPTION},
    },
};
use nsh_base::{OpenChangeReason, PopoverEvent, button, number_input, popover};
use nsh_core::{
    KeyEvent, WheelEvent,
    canvas::{FillRule, Path, svg_path},
    color::rgba,
    element::{AdaptiveColor, Painter, canvas, color as resolve_color},
    geometry::px,
    prelude::*,
};
use std::{rc::Rc, sync::OnceLock};

/// Crisp `10×6` WinUI 3 `ChevronUp` / `ChevronDown` outline paths (matching `&#xE70E;` / `&#xE70D;`).
fn chevron_path(up: bool) -> &'static Path {
    static UP: OnceLock<Path> = OnceLock::new();
    static DOWN: OnceLock<Path> = OnceLock::new();
    if up {
        UP.get_or_init(|| {
            svg_path(
                "M1.56 5.25C1.32 5.48 0.94 5.47 0.71 5.23C0.48 4.99 0.49 4.61 0.73 4.38L4.58 0.67C4.82 0.44 5.18 0.44 5.42 0.67L9.27 4.38C9.51 4.61 9.52 4.99 9.29 5.23C9.06 5.47 8.68 5.48 8.44 5.25L5 1.93L1.56 5.25Z",
            )
        })
    } else {
        DOWN.get_or_init(|| {
            svg_path(
                "M1.56 0.75C1.32 0.52 0.94 0.53 0.71 0.77C0.48 1.01 0.49 1.39 0.73 1.62L4.58 5.33C4.82 5.56 5.18 5.56 5.42 5.33L9.27 1.62C9.51 1.39 9.52 1.01 9.29 0.77C9.06 0.53 8.68 0.52 8.44 0.75L5 4.07L1.56 0.75Z",
            )
        })
    }
}

/// Official WinUI 3 `PopupIndicator` (`NumberBox.xaml:366`: `FontSize="12"`, `Margin="0,0,8,0"`,
/// `Text="&#xEC8F;"`, `TextFillColorSecondaryBrush`).
fn popup_indicator() -> impl IntoElement {
    let glyph = canvas(move || {
        let ink = resolve_color(FluentColors::text_secondary());
        // Two crisp stacked chevrons totaling 10×12 DIP (matching Segoe Fluent Icons `&#xEC8F;` @ 12px).
        Painter::new()
            .fill_color(ink)
            .save()
            .scale(0.95, 0.95)
            .fill_path(chevron_path(true), FillRule::NonZero)
            .restore()
            .save()
            .translate(0.0, 6.8)
            .scale(0.95, 0.95)
            .fill_path(chevron_path(false), FillRule::NonZero)
            .restore()
    })
    .w(px(9.5))
    .h(px(12.5))
    .pointer_events(PointerEvents::None);

    view()
        .mr(px(8.0))
        .ml(px(4.0))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .child(glyph)
}

/// Official WinUI 3 `NumberBoxPopupSpinButtonStyle` (`NumberBox.xaml:180-191`: `36×36`,
/// `CornerRadius=4`, `FontSize=16` chevron, `SubtleFill` hover/pressed).
fn popup_spin_button(up: bool, on_press: Rc<dyn Fn()>) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let glyph = canvas(move || {
        let ink = resolve_color(FluentColors::text_primary());
        Painter::new()
            .scale(1.25, 1.25)
            .fill_color(ink)
            .fill_path(chevron_path(up), FillRule::NonZero)
    })
    .w(px(12.5))
    .h(px(7.5))
    .pointer_events(PointerEvents::None);

    button()
        .size(px(36.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .items_center()
        .justify_center()
        .bg(AdaptiveColor::TRANSPARENT)
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .hover(|s| s.bg(FluentColors::subtle_secondary()))
        .active(|s| s.bg(FluentColors::subtle_tertiary()))
        .on_press(move || on_press())
        .child(glyph)
}

/// Official WinUI 3 `NumberBox` (`SpinButtonPlacementMode="Compact"`) with curved `2px` accent
/// focus underline, `&#xEC8F;` compact indicator, and floating `36×36` `UpDownPopup`.
#[allow(clippy::too_many_arguments)]
pub fn fluent_number_box(
    width: f32,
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
    let focused = signal(false);
    let popup_open = signal(false);
    let on_change = on_commit.clone();
    let on_submit = on_commit;
    let on_dec: Rc<dyn Fn()> = Rc::new(on_dec);
    let on_inc: Rc<dyn Fn()> = Rc::new(on_inc);
    let on_dec_wheel = Rc::clone(&on_dec);
    let on_inc_wheel = Rc::clone(&on_inc);

    let mut inner = number_input()
        .flex_row()
        .items_center()
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .pl(px(10.0))
        .pr(px(2.0))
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
                .text_size(px(TYPE_BODY))
                .text_color(FluentColors::text_primary())
                .bg(AdaptiveColor::TRANSPARENT)
                .p(px(0.0))
        })
        .on_focus(move |_: &()| {
            focused.set(true);
            popup_open.set(true);
        })
        .on_blur(move |_: &()| {
            focused.set(false);
        })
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
                .ml(px(2.0))
                .flex_shrink(0.0),
        );
    }

    let body = view()
        .size_full()
        .flex_row()
        .items_center()
        .on_key_down(move |ev: &KeyEvent| {
            if ev.key == "Tab" || ev.key == "Escape" {
                popup_open.set(false);
            }
        })
        .on_wheel(move |ev: &WheelEvent| {
            if !focused.get_untracked() && !popup_open.get_untracked() {
                return;
            }
            let (_, dy) = ev.delta.xy();
            if dy < 0.0 {
                on_inc_wheel();
            } else if dy > 0.0 {
                on_dec_wheel();
            }
        })
        .child(inner)
        .child(popup_indicator());

    let trigger = text_control_shell_sized(Some(width), CONTROL_HEIGHT, focused, body);
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;

    popover()
        .open(move || Some(popup_open.get()))
        .placement(Placement::Right)
        .align(Align::Center)
        .offset(px(-21.0))
        .margin(px(8.0))
        .close_on_escape(true)
        .close_on_press_outside(true)
        .popup_style(move |s| {
            s.p(px(6.0))
                .rounded(px(8.0))
                .bg(AdaptiveColor::new(rgba(0xFCFCFCFF), rgba(0x2C2C2CFF)))
                .border(px(1.0))
                .border_color(FluentColors::surface_stroke())
                .shadow_md()
                .opacity(1.0)
                .scale(1.0)
                .transition_all()
                .duration(DURATION_FAST_MS)
                .ease_bezier(x1, y1, x2, y2)
        })
        .popup_starting_style(|s| s.opacity(0.0).scale(0.95))
        .popup_ending_style(|s| s.opacity(0.0).scale(0.96))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, reason) = ev {
                if *reason == OpenChangeReason::TriggerPress {
                    popup_open.set(true);
                } else {
                    popup_open.set(*next);
                }
            }
        })
        .trigger(trigger)
        .child(
            view()
                .flex_col()
                .gap(px(4.0))
                .child(popup_spin_button(true, on_inc))
                .child(popup_spin_button(false, on_dec)),
        )
}
