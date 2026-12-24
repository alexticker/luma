//! Official Microsoft WinUI 3 `TextBox` (`TextBox_themeresources_perf2026.xaml`) shared shell
//! with `BackgroundSizing="InnerBorderEdge"` compositing, exact `TextControlElevationBorderBrush`
//! (`2px` bottom-up gradient from `ControlStrongStrokeColorDefault` to `ControlStrokeColorDefault`)
//! at rest/hover, razor-sharp `2px` `TextControlElevationBorderFocusedBrush` accent bottom bevel
//! curving around the corners on focus (`0.00px` vertical text jump), and mutually exclusive
//! WinUI 3 `CommonStates` (`Normal` / `PointerOver` / `Focused`) interior fills.

use crate::{
    primitives::surface::{paint_text_control_elevation_border, paint_text_control_inner_fill},
    tokens::{CONTROL_CORNER_RADIUS, CONTROL_HEIGHT, FluentColors, STROKE_THIN, TYPE_BODY},
};
use nsh_base::input;
use nsh_core::{
    MouseEvent,
    element::{AdaptiveColor, Painter, canvas, color as resolve_color, dark},
    geometry::{Bounds, Points, px},
    prelude::*,
};

/// Submit callback for [`fluent_text_box`].
pub type SubmitHandler = Box<dyn Fn(&str)>;

/// Shared WinUI 3 `TextControl` rounded shell with explicit height, `BackgroundSizing="InnerBorderEdge"`
/// interior fill, and Direct2D `EvenOdd` elevation focus border.
///
/// Mirrors WinUI 3's mutually exclusive `CommonStates` (`Normal`, `PointerOver`, `Focused`):
/// - Unfocused rest: `TextControlBackground` (`ControlFillColorDefault`)
/// - Unfocused hover: `TextControlBackgroundPointerOver` (`ControlFillColorSecondary`)
/// - Focused (even while hovered): `TextControlBackgroundFocused` (`ControlFillColorInputActive`)
///
/// Because both the interior fill and the `EvenOdd` border ring share identical Direct2D `Bounds`
/// and concentric radii (`4px` outer / `3px` inner), the `1px`/`2px` elevation border composites
/// directly over the parent surface (`InnerBorderEdge`) with zero border/fill double-compositing
/// and zero fractional-DPI rounding seams.
pub(crate) fn text_control_shell_sized(
    width: Option<f32>,
    height: f32,
    focused: Signal<bool>,
    content: impl IntoElement,
) -> View {
    let hovered = signal(false);
    let box_size = signal((width.unwrap_or(120.0), height));

    let bg_fill = canvas(move || {
        let (w, h) = box_size.get();
        if w <= 2.0 || h <= 2.0 {
            return Painter::new();
        }
        let is_focused = focused.get();
        let fill = resolve_color(if is_focused {
            FluentColors::control_input_active()
        } else if hovered.get() {
            FluentColors::control_secondary()
        } else {
            FluentColors::control_default()
        });
        paint_text_control_inner_fill(
            Painter::new(),
            w,
            h,
            CONTROL_CORNER_RADIUS,
            is_focused,
            fill,
        )
    })
    .absolute()
    .inset(px(0.0))
    .pointer_events(PointerEvents::None);

    let border_overlay = canvas(move || {
        let (w, h) = box_size.get();
        if w <= 2.0 || h <= 2.0 {
            return Painter::new();
        }
        paint_text_control_elevation_border(
            Painter::new(),
            w,
            h,
            CONTROL_CORNER_RADIUS,
            focused.get(),
            dark(),
        )
    })
    .absolute()
    .inset(px(0.0))
    .pointer_events(PointerEvents::None);

    let mut shell = view()
        .relative()
        .h(px(height))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .overflow_hidden()
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0.max(2.0);
            let h = b.size.height.0.max(2.0);
            let (pw, ph) = box_size.get_untracked();
            if (pw - w).abs() > 0.5 || (ph - h).abs() > 0.5 {
                box_size.set((w, h));
            }
        })
        .child(bg_fill)
        .child(view().size_full().p(px(STROKE_THIN)).child(content))
        .child(border_overlay);

    if let Some(w) = width {
        shell = shell.w(px(w));
    } else {
        shell = shell.w_full();
    }
    shell
}

pub(crate) fn text_control_shell(
    width: Option<f32>,
    focused: Signal<bool>,
    content: impl IntoElement,
) -> View {
    text_control_shell_sized(width, CONTROL_HEIGHT, focused, content)
}

/// Official WinUI 3 single-line `TextBox` with `InnerBorderEdge`, curved elevation focus border,
/// reactive system accent text selection, and zero vertical text jump.
#[allow(clippy::too_many_arguments)]
pub fn fluent_text_box(
    width: Option<f32>,
    max_len: u32,
    auto_focus: bool,
    placeholder: Option<SharedString>,
    value: impl Fn() -> String + 'static,
    on_change: impl Fn(&str) + 'static,
    on_submit: Option<SubmitHandler>,
) -> impl IntoElement {
    let focused = signal(auto_focus);

    let mut field = input()
        .size_full()
        .px(px(10.0))
        .py(px(0.0))
        .bg(AdaptiveColor::TRANSPARENT)
        .border(px(0.0))
        .text_size(px(TYPE_BODY))
        .text_color(FluentColors::text_primary())
        .selection_color(move || resolve_color(FluentColors::accent_default()))
        .value(value)
        .max_length(max_len)
        .auto_focus(auto_focus)
        .on_focus(move || focused.set(true))
        .on_blur(move || focused.set(false))
        .on_change(on_change);

    if let Some(ph) = placeholder {
        field = field.placeholder(ph.to_string());
    }
    if let Some(submit_cb) = on_submit {
        field = field.on_submit(move |s: &str| submit_cb(s));
    }

    text_control_shell(width, focused, field)
}
