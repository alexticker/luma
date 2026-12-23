//! Official Microsoft WinUI 3 `TextBox` (`TextBox_themeresources_perf2026.xaml`) shared shell
//! with Direct2D `EvenOdd` elevation border (`1px` bottom strong bevel at rest, `2px` bottom
//! accent stroke curving seamlessly around the corners on focus, with `0.00px` vertical text jump).

use crate::{
    motion::{DURATION_FASTER_MS, FAST_OUT_SLOW_IN},
    theme::{
        FluentColors,
        geometry::{CONTROL_CORNER_RADIUS, CONTROL_HEIGHT},
    },
};
use nsh_core::{
    canvas::FillRule,
    element::{Painter, canvas, color as resolve_color},
    geometry::{Bounds, Point, Points, Size, px},
    prelude::*,
};

/// Shared WinUI 3 `TextControl` rounded shell with explicit height and Direct2D `EvenOdd`
/// elevation focus border.
pub(crate) fn text_control_shell_sized(
    width: Option<f32>,
    height: f32,
    focused: Signal<bool>,
    content: impl IntoElement,
) -> View {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let box_size = signal((width.unwrap_or(120.0), height));

    let border_overlay = canvas(move || {
        let (w, h) = box_size.get();
        let is_focused = focused.get();
        let bottom_h = if is_focused { 2.0_f32 } else { 1.0_f32 };
        let top_col = resolve_color(FluentColors::control_stroke_default());
        let bot_col = resolve_color(if is_focused {
            FluentColors::accent_default()
        } else {
            FluentColors::control_strong_stroke()
        });
        let r = CONTROL_CORNER_RADIUS;
        let inner_r = (r - 1.0).max(0.0);

        Painter::new()
            .begin_path()
            .round_rect(
                Bounds::new(Point::new(px(0.0), px(0.0)), Size::new(px(w), px(h))),
                px(r),
            )
            .round_rect(
                Bounds::new(
                    Point::new(px(1.0), px(1.0)),
                    Size::new(px((w - 2.0).max(0.0)), px((h - 1.0 - bottom_h).max(0.0))),
                ),
                px(inner_r),
            )
            .clip_with(FillRule::EvenOdd)
            .fill_color(top_col)
            .fill_rect(0.0, 0.0, w, (h - bottom_h).max(0.0))
            .fill_color(bot_col)
            .fill_rect(0.0, (h - bottom_h).max(0.0), w, bottom_h)
    })
    .absolute()
    .inset(px(0.0))
    .pointer_events(PointerEvents::None);

    let mut shell = view()
        .relative()
        .h(px(height))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .bg(FluentColors::control_default())
        .overflow_hidden()
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .hover(|s| s.bg(FluentColors::control_secondary()))
        .focus_within(|s| s.bg(FluentColors::control_input_active()))
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0.max(2.0);
            let h = b.size.height.0.max(2.0);
            let (pw, ph) = box_size.get_untracked();
            if (pw - w).abs() > 0.5 || (ph - h).abs() > 0.5 {
                box_size.set((w, h));
            }
        })
        .child(view().size_full().p(px(1.0)).child(content))
        .child(border_overlay);

    if let Some(w) = width {
        shell = shell.w(px(w));
    } else {
        shell = shell.w_full();
    }
    shell
}

#[allow(dead_code)]
pub(crate) fn text_control_shell(
    width: Option<f32>,
    focused: Signal<bool>,
    content: impl IntoElement,
) -> View {
    text_control_shell_sized(width, CONTROL_HEIGHT, focused, content)
}
