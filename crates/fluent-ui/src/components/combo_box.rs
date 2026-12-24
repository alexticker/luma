//! Official Microsoft WinUI 3 `ComboBox` (`ComboBox_themeresources.xaml`) built on `nsh_base::select`.
//!
//! Pixel-aligned with `ComboBox_themeresources.xaml`:
//! - Trigger: `32px` height (`ComboBoxMinHeight`), `12px` left padding (`ComboBoxPadding`),
//!   `4px` corner radius (`ControlCornerRadius`), `BackgroundSizing="InnerBorderEdge"` with exact
//!   `ControlElevationBorderBrush` (bottom bevel in Light mode, top specular highlight in Dark mode;
//!   flat `ControlStrokeColorDefault` on press), and `12px` `SegoeIcons.ttf` `U+E70D` chevron.
//! - Popup: `7px` radius (`ComboBoxHiglightBorderCornerRadius`), `4px` inner padding,
//!   `AcrylicInAppFillColorDefaultBrush` fill, `SurfaceStrokeColorFlyoutBrush` 1px border,
//!   `250ms` open / `167ms` close `ControlFastOutSlowIn` opacity & vertical slide entrance.
//! - Item row (`32px`, `3px` `ComboBoxItemCornerRadius`, `11px` `ComboBoxItemThemePadding`):
//!   - Single unified background layer (zero double-layered nested gray boxes!).
//!   - Official `ComboBoxItemPill`: `3px × 16px` (`1.5px` radius) flush on the left edge (`left: 0`),
//!     shrinking to `scale_y(0.625)` (`ComboBoxItemPillMinScale`) on press over `167ms`.

use crate::{
    primitives::{
        segoe_glyphs::{SegoeGlyph, paint_segoe_glyph},
        surface::{control_elevation_gradient, focus_ring, paint_inner_border_edge_chrome},
    },
    tokens::{
        CONTROL_CORNER_RADIUS, CONTROL_HEIGHT, CONTROL_PAD_X, DURATION_FAST_MS, DURATION_FASTER_MS,
        DURATION_NORMAL_MS, FAST_OUT_SLOW_IN, FluentColors, STROKE_THIN, TYPE_BODY, bezier_easing,
    },
};
use nsh_base::{SelectEntry, SelectItem, SelectValue, select};
use nsh_core::{
    MouseEvent,
    element::{AdaptiveColor, FontWeight, Painter, canvas, color as resolve_color, dark},
    geometry::{Bounds, Points, px},
    prelude::*,
};

const COMBO_ITEM_CORNER_RADIUS: f32 = 3.0;
const COMBO_POPUP_CORNER_RADIUS: f32 = 7.0;
const COMBO_PILL_WIDTH: f32 = 3.0;
const COMBO_PILL_HEIGHT: f32 = 16.0;
const COMBO_PILL_RADIUS: f32 = 1.5;

fn dropdown_chevron() -> impl IntoElement {
    canvas(move || {
        paint_segoe_glyph(
            SegoeGlyph::ChevronDown,
            12.0,
            resolve_color(FluentColors::text_secondary()),
        )
    })
    .size(px(12.0))
    .flex_shrink(0.0)
    .pointer_events(PointerEvents::None)
}

/// Option entry for [`combo_box`] and [`combo_box_sized`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComboBoxOption {
    pub value: SharedString,
    pub label: SharedString,
}

impl ComboBoxOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Official WinUI 3 dropdown `ComboBox` (`210px` default min width).
pub fn combo_box(
    options: impl Fn() -> Vec<ComboBoxOption> + Copy + 'static,
    current: impl Fn() -> SharedString + Copy + 'static,
    a11y_label: impl Fn() -> SharedString + 'static,
    on_open: impl Fn() + 'static,
    on_change: impl Fn(SharedString) + 'static,
) -> impl IntoElement {
    combo_box_sized(210.0, options, current, a11y_label, on_open, on_change)
}

/// Official WinUI 3 dropdown `ComboBox` with an explicit minimum trigger width.
pub fn combo_box_sized(
    min_width: f32,
    options: impl Fn() -> Vec<ComboBoxOption> + Copy + 'static,
    current: impl Fn() -> SharedString + Copy + 'static,
    a11y_label: impl Fn() -> SharedString + 'static,
    on_open: impl Fn() + 'static,
    on_change: impl Fn(SharedString) + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let hovered = signal(false);
    let pressed = signal(false);
    let box_size = signal((min_width, CONTROL_HEIGHT));

    let bg_anim = animated_value(1.0);
    let bg_paint = bg_anim.interpolate_colors(
        &[0.0, 1.0, 2.0],
        &[
            FluentColors::control_tertiary(),
            FluentColors::control_default(),
            FluentColors::control_secondary(),
        ],
    );
    let last_target = std::cell::Cell::new(1.0_f32);
    effect(move || {
        let target = if pressed.get() {
            0.0
        } else if hovered.get() {
            2.0
        } else {
            1.0
        };
        if (target - last_target.get()).abs() > 1e-3 {
            last_target.set(target);
            bg_anim.timing(target, DURATION_FASTER_MS, bezier_easing(FAST_OUT_SLOW_IN));
        }
    });

    let items = move || {
        options()
            .into_iter()
            .map(|o| SelectItem::new(o.value, o.label))
            .collect::<Vec<_>>()
    };

    let current_label = move || {
        let cur = current();
        let opts = options();
        opts.into_iter()
            .find(|o| o.value == cur)
            .map(|o| o.label)
            .unwrap_or(cur)
    };

    let trigger_chrome = canvas(move || {
        let (w, h) = box_size.get();
        if w <= 2.0 || h <= 2.0 {
            return Painter::new();
        }
        if pressed.get() {
            paint_inner_border_edge_chrome(
                Painter::new(),
                w,
                h,
                CONTROL_CORNER_RADIUS,
                &bg_paint,
                resolve_color(FluentColors::control_stroke_default()),
            )
        } else {
            paint_inner_border_edge_chrome(
                Painter::new(),
                w,
                h,
                CONTROL_CORNER_RADIUS,
                &bg_paint,
                control_elevation_gradient(h, dark()),
            )
        }
    })
    .absolute()
    .inset(px(0.0))
    .pointer_events(PointerEvents::None);

    let trigger = view()
        .relative()
        .group()
        .h(px(CONTROL_HEIGHT))
        .min_w(px(min_width))
        .pl(px(CONTROL_PAD_X))
        .pr(px(10.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(CONTROL_PAD_X))
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| {
            hovered.set(false);
            pressed.set(false);
        })
        .on_press_down(move |_: &()| pressed.set(true))
        .on_press_up(move |_: &()| pressed.set(false))
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0;
            let h = b.size.height.0;
            let (pw, ph) = box_size.get_untracked();
            if (pw - w).abs() > 0.01 || (ph - h).abs() > 0.01 {
                box_size.set((w, h));
            }
        })
        .focus_visible(focus_ring)
        .child(trigger_chrome)
        .child(
            text(current_label)
                .text_size(px(TYPE_BODY))
                .text_color(FluentColors::text_primary())
                .group_active(|s| s.text_color(FluentColors::text_secondary())),
        )
        // Official `ComboBox_themeresources.xaml`: `DropDownGlyph` stays pointing down (never flips).
        .child(dropdown_chevron());

    select()
        .items(items)
        .value(move || SelectValue::Controlled(Some(current())))
        .accessibility_label(move || Some(a11y_label()))
        .offset(px(4.0))
        .popup_style(|s| {
            s.bg(FluentColors::acrylic_in_app_default())
                .border(px(STROKE_THIN))
                .border_color(FluentColors::surface_stroke_flyout())
                .rounded(px(COMBO_POPUP_CORNER_RADIUS))
                .p(px(4.0))
                .shadow_md()
                .transition()
                .duration(DURATION_NORMAL_MS)
                .ease_bezier(x1, y1, x2, y2)
        })
        .popup_starting_style(|s| s.opacity(0.0).translate_y(px(-4.0)))
        .popup_ending_style(|s| {
            s.opacity(0.0)
                .translate_y(px(-2.0))
                .duration(DURATION_FAST_MS)
        })
        .list_style(|s| s.flex_col().gap(px(2.0)))
        // Keep `item_style` completely transparent so `render_item` owns ONE single 32px row
        // surface (eliminates double-layered nested gray boxes).
        .item_style(|s| s.bg(AdaptiveColor::TRANSPARENT).p(px(0.0)))
        .render_item(move |entry: &SelectEntry| {
            let val = entry.value.clone();
            let title = entry.title.clone();
            let is_selected = computed(move || current() == val);
            view()
                .relative()
                .group()
                .h(px(CONTROL_HEIGHT))
                .w_full()
                .pl(px(11.0))
                .pr(px(11.0))
                .rounded(px(COMBO_ITEM_CORNER_RADIUS))
                .flex_row()
                .items_center()
                .bg(move || {
                    if is_selected.get() {
                        FluentColors::subtle_secondary()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .transition_colors()
                .duration(DURATION_FASTER_MS)
                .ease_bezier(x1, y1, x2, y2)
                .hover(move |s| {
                    s.bg(move || {
                        if is_selected.get() {
                            FluentColors::subtle_tertiary()
                        } else {
                            FluentColors::subtle_secondary()
                        }
                    })
                })
                .active(move |s| {
                    s.bg(move || {
                        if is_selected.get() {
                            FluentColors::subtle_secondary()
                        } else {
                            FluentColors::subtle_tertiary()
                        }
                    })
                })
                // Official `ComboBoxItemPill`: 3×16px flush left edge, scales to 0.625 on press.
                .child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .top(px((CONTROL_HEIGHT - COMBO_PILL_HEIGHT) * 0.5))
                        .w(px(COMBO_PILL_WIDTH))
                        .h(px(COMBO_PILL_HEIGHT))
                        .rounded(px(COMBO_PILL_RADIUS))
                        .bg(FluentColors::accent_default)
                        .opacity(0.0)
                        .transition()
                        .duration(DURATION_FAST_MS)
                        .ease_bezier(x1, y1, x2, y2)
                        .style_when(move || is_selected.get(), |s| s.opacity(1.0))
                        .group_active(|s| s.scale_y(0.625)),
                )
                .child(
                    text(title)
                        .text_size(px(TYPE_BODY))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(FluentColors::text_primary())
                        .group_active(|s| s.text_color(FluentColors::text_secondary())),
                )
        })
        .trigger(trigger)
        .on_open(move |_: &()| on_open())
        .on_change(move |picked: &Option<SharedString>| {
            if let Some(val) = picked {
                on_change(val.clone());
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_box_option_and_chevron_glyph_are_valid() {
        let opt = ComboBoxOption::new("dark", "Dark");
        assert_eq!(opt.value.as_ref(), "dark");
        assert_eq!(opt.label.as_ref(), "Dark");
        assert_eq!(SegoeGlyph::ChevronDown.codepoint(), '\u{E70D}');
        assert!(!SegoeGlyph::ChevronDown.path().is_empty());
    }
}
