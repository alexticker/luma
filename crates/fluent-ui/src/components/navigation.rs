//! Official WinUI 3 `TitleBar`, `NavigationView` (with `mica`-exact leading/trailing edge
//! `SelectionIndicator` animation: leading edge `167ms`, trailing edge `333ms` on
//! `ControlFastOutSlowIn`, rendered as a crisp rounded pill via Direct2D canvas),
//! `InnerBorderEdge` `content_surface`, and `EntranceNavigationTransitionInfo` page container.

use crate::{
    icons::{IconSource, paint_icon},
    primitives::surface::{focus_ring, paint_corner_chrome},
    tokens::{
        CONTROL_CORNER_RADIUS, DURATION_EXPAND_MS, DURATION_FAST_MS, FAST_OUT_SLOW_IN,
        FluentColors, NAV_INDICATOR_HEIGHT, NAV_INDICATOR_WIDTH, NAV_ITEM_GAP, NAV_ITEM_HEIGHT,
        NAV_ITEM_STRIDE, NAV_PANE_WIDTH, OVERLAY_CORNER_RADIUS, TITLE_BAR_HEIGHT, TYPE_BODY,
        TYPE_CAPTION, bezier_easing, page_entrance,
    },
};
use nsh_base::button;
use nsh_core::{
    canvas::LineCap,
    element::{
        AdaptiveColor, Animation, FontWeight, Painter, Timing, canvas, color as resolve_color,
    },
    geometry::{Bounds, Corners, Points, px},
    prelude::*,
};

/// `mica-core` `SLOW` duration (`333ms` — trailing edge of `SelectionIndicator`).
const NAV_TRAILING_MS: f32 = DURATION_EXPAND_MS;
/// `mica-core` `FAST` duration (`167ms` — leading edge of `SelectionIndicator`).
const NAV_LEADING_MS: f32 = DURATION_FAST_MS;

/// Official WinUI 3 `NavigationViewItemButtonMargin = "4,2"` (`2px` bottom + `2px` top = `4px` gap,
/// `36 + 4 = 40px` stride) and `PaneContentGrid` top inset (`4px`) + first item top margin (`2px`) = `6px`.
const NAV_LIST_TOP_PADDING: f32 = 6.0;
const NAV_LIST_BOTTOM_PADDING: f32 = 2.0;

/// Official WinUI 3 `MUX_NavigationViewItemPresenterStyleWhenOnLeftPane` horizontal metrics:
/// `SmallerIconWidth = CompactPaneLength (48) - 8 = 40px` -> `16px` icon centered gives `12px`
/// left padding + `12px` right side + `4px` `NavigationViewItemContentPresenterMargin.Left` = `16px`
/// icon-to-text gap; `ContentGrid.Margin.Right = 14px`, `ContentPresenter.Margin.Right = 8px`.
const NAV_ITEM_ICON_SIZE: f32 = 16.0;
const NAV_ITEM_PAD_LEFT: f32 = 12.0;
const NAV_ITEM_ICON_TEXT_GAP: f32 = 16.0;
const NAV_ITEM_PAD_RIGHT: f32 = 14.0;
const NAV_ITEM_BADGE_GAP: f32 = 8.0;

/// Renders a `16px`-tall [`IconSource`] via [`paint_icon`] using exact `TextFillColorPrimary`
/// at rest/hover and `TextFillColorSecondary` when pressed (`NavigationViewItemForegroundPressed`
/// / `SelectedPressed`).
fn nav_item_icon(source: IconSource, pressed: Signal<bool>) -> impl IntoElement {
    let width = source.width_for_size(NAV_ITEM_ICON_SIZE);
    let painter = canvas(move || {
        let ink = resolve_color(if pressed.get() {
            FluentColors::text_secondary()
        } else {
            FluentColors::text_primary()
        });
        paint_icon(source, NAV_ITEM_ICON_SIZE, ink)
    })
    .w(px(width))
    .h(px(NAV_ITEM_ICON_SIZE))
    .pointer_events(PointerEvents::None);

    view()
        .w(px(width))
        .h(px(NAV_ITEM_ICON_SIZE))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .child(painter)
}

pub struct NavItemSpec<T: Copy + PartialEq + 'static> {
    pub value: T,
    pub test_id: &'static str,
    pub icon: IconSource,
    pub label: Box<dyn Fn() -> SharedString>,
    pub badge: Option<Box<dyn Fn() -> bool>>,
}

/// Clean Windows 11 integrated `TitleBar` (`32px` standard caption height, draggable, text-only title).
pub fn title_bar(app_title: &'static str) -> impl IntoElement {
    view()
        .h(px(TITLE_BAR_HEIGHT))
        .w_full()
        .px(px(16.0))
        .flex_row()
        .items_center()
        .flex_shrink(0.0)
        .bg(AdaptiveColor::TRANSPARENT)
        .window_drag(true)
        .child(
            text(app_title)
                .text_size(px(TYPE_CAPTION))
                .font_weight(FontWeight::NORMAL)
                .text_color(FluentColors::text_primary()),
        )
        .child(view().flex_1().h_full().window_drag(true))
}

/// Official Windows 11 integrated `TitleBar` (`32px` compact caption height, draggable) with a
/// `16×16` leading app icon and `TitleBarIconMargin = 0,0,16,0` matching `TitleBar_themeresources.xaml`.
pub fn title_bar_with_icon(
    app_icon: impl IntoElement,
    app_title: &'static str,
) -> impl IntoElement {
    view()
        .h(px(TITLE_BAR_HEIGHT))
        .w_full()
        .px(px(16.0))
        .flex_row()
        .items_center()
        .flex_shrink(0.0)
        .bg(AdaptiveColor::TRANSPARENT)
        .window_drag(true)
        .child(
            view()
                .size(px(16.0))
                .mr(px(16.0))
                .flex_shrink(0.0)
                .items_center()
                .justify_center()
                .pointer_events(PointerEvents::None)
                .child(app_icon),
        )
        .child(
            text(app_title)
                .text_size(px(TYPE_CAPTION))
                .font_weight(FontWeight::NORMAL)
                .text_color(FluentColors::text_primary()),
        )
        .child(view().flex_1().h_full().window_drag(true))
}

/// Official WinUI 3 `NavigationView` left pane with `mica`'s exact leading/trailing edge
/// pill animation (`Track::Top` / `Track::Bottom`, `167ms` leading / `333ms` trailing,
/// `ControlFastOutSlowIn` `(0, 0, 0, 1)`), rendered as a true rounded pill with crisp
/// `1.5px` semicircular caps at every frame.
pub fn navigation_pane<T: Copy + PartialEq + 'static>(
    items: Vec<NavItemSpec<T>>,
    current: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Clone + 'static,
    footer: impl IntoElement,
) -> impl IntoElement {
    let nav_ease = bezier_easing(FAST_OUT_SLOW_IN);
    let values: Vec<T> = items.iter().map(|i| i.value).collect();
    let item_count = values.len();
    let initial_idx = values.iter().position(|&v| v == current()).unwrap_or(0);

    let rest_offset = (NAV_ITEM_HEIGHT - NAV_INDICATOR_HEIGHT) * 0.5;
    let cap = NAV_INDICATOR_WIDTH * 0.5;
    let endpoints = move |idx: usize| -> (f32, f32) {
        let top_edge = idx as f32 * NAV_ITEM_STRIDE + rest_offset;
        (top_edge + cap, top_edge + NAV_INDICATOR_HEIGHT - cap)
    };

    let (init_top, init_bottom) = endpoints(initial_idx);
    let top_anim = animated_value(init_top);
    let bottom_anim = animated_value(init_bottom);
    let last_idx = stored(initial_idx);

    {
        let values = values.clone();
        effect(move || {
            let active = current();
            let Some(next_idx) = values.iter().position(|&v| v == active) else {
                return;
            };
            let prev_idx = last_idx.replace(next_idx);
            if prev_idx == next_idx {
                return;
            }
            let (target_top, target_bottom) = endpoints(next_idx);
            if reduce_motion() {
                top_anim.set(target_top);
                bottom_anim.set(target_bottom);
                return;
            }
            let moving_down = next_idx > prev_idx;
            let top_ms = if moving_down {
                NAV_TRAILING_MS
            } else {
                NAV_LEADING_MS
            };
            let bottom_ms = if moving_down {
                NAV_LEADING_MS
            } else {
                NAV_TRAILING_MS
            };
            let _ = Animation::parallel([
                Animation::timing(&top_anim, target_top, Timing::new(top_ms, nav_ease)),
                Animation::timing(
                    &bottom_anim,
                    target_bottom,
                    Timing::new(bottom_ms, nav_ease),
                ),
            ])
            .start();
        });
    }

    let list_height = if item_count == 0 {
        0.0
    } else {
        item_count as f32 * NAV_ITEM_HEIGHT + (item_count - 1) as f32 * NAV_ITEM_GAP
    };

    let indicator_overlay = canvas(move || {
        let accent = resolve_color(FluentColors::accent_default());
        Painter::new()
            .stroke_color(accent)
            .line_width(px(NAV_INDICATOR_WIDTH))
            .line_cap(LineCap::Round)
            .begin_path()
            .move_to(px(cap), &top_anim)
            .line_to(px(cap), &bottom_anim)
            .stroke()
    })
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .w(px(NAV_INDICATOR_WIDTH + 1.0))
    .h(px(list_height))
    .pointer_events(PointerEvents::None);

    let mut list_items = view().relative().flex_col().gap(px(NAV_ITEM_GAP));
    for item in items {
        let on_select = on_select.clone();
        let target = item.value;
        let is_active = move || current() == target;
        let badge_fn = item.badge;
        let has_badge = move || badge_fn.as_ref().is_some_and(|f| f());
        let pressed = signal(false);

        list_items = list_items.child(
            button()
                .relative()
                .group()
                .test_id(item.test_id)
                .selected(is_active)
                .h(px(NAV_ITEM_HEIGHT))
                .w_full()
                .pl(px(NAV_ITEM_PAD_LEFT))
                .pr(px(NAV_ITEM_PAD_RIGHT))
                .rounded(px(CONTROL_CORNER_RADIUS))
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(NAV_ITEM_BADGE_GAP))
                .bg(move || {
                    if is_active() {
                        FluentColors::subtle_secondary()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .hover(move |s| {
                    s.bg(move || {
                        if is_active() {
                            FluentColors::subtle_tertiary()
                        } else {
                            FluentColors::subtle_secondary()
                        }
                    })
                })
                .active(move |s| {
                    s.bg(move || {
                        if is_active() {
                            FluentColors::subtle_secondary()
                        } else {
                            FluentColors::subtle_tertiary()
                        }
                    })
                })
                .focus_visible(focus_ring)
                .on_press_down(move || pressed.set(true))
                .on_press_up(move || pressed.set(false))
                .on_press(move |_: &()| on_select(target))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(NAV_ITEM_ICON_TEXT_GAP))
                        .child(nav_item_icon(item.icon, pressed))
                        .child(
                            text(item.label)
                                .text_size(px(TYPE_BODY))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(FluentColors::text_primary())
                                .group_active(|s| s.text_color(FluentColors::text_secondary())),
                        ),
                )
                .child(when(has_badge, || {
                    view()
                        .size(px(4.0))
                        .flex_shrink(0.0)
                        .rounded_full()
                        .bg(FluentColors::accent_default)
                })),
        );
    }

    if item_count > 0 {
        list_items = list_items.child(indicator_overlay);
    }

    let nav_list = view()
        .relative()
        .flex_1()
        .px(px(4.0))
        .pt(px(NAV_LIST_TOP_PADDING))
        .pb(px(NAV_LIST_BOTTOM_PADDING))
        .child(list_items);

    view()
        .w(px(NAV_PANE_WIDTH))
        .flex_shrink(0.0)
        .flex_col()
        .bg(AdaptiveColor::TRANSPARENT)
        .child(nav_list)
        .child(footer)
}

/// Official WinUI 3 `NavigationView` right-hand content container layered over Mica using
/// `LayerFillColorDefault` + `8px` top-left corner radius and `1px` `CardStrokeColorDefault`
/// top/left border (`NavigationViewContentGridBorderThickness = 1,1,0,0`) with exact WinUI 3
/// `BackgroundSizing="InnerBorderEdge"` compositing.
pub fn content_surface() -> View {
    let box_size = signal((0.0_f32, 0.0_f32));

    let chrome = canvas(move || {
        let (w, h) = box_size.get();
        if w <= 1.0 || h <= 1.0 {
            return Painter::new();
        }
        let outer_radii = Corners {
            top_left: px(OVERLAY_CORNER_RADIUS),
            top_right: px(0.0),
            bottom_right: px(0.0),
            bottom_left: px(0.0),
        };
        let fill = resolve_color(FluentColors::layer_default());
        let stroke = resolve_color(FluentColors::card_stroke());

        paint_corner_chrome(
            Painter::new(),
            w,
            h,
            outer_radii,
            1.0,
            1.0,
            0.0,
            0.0,
            fill,
            stroke,
        )
    })
    .absolute()
    .inset(px(0.0))
    .pointer_events(PointerEvents::None);

    view()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .flex_col()
        .pt(px(1.0))
        .pl(px(1.0))
        .rounded_tl(px(OVERLAY_CORNER_RADIUS))
        .overflow_hidden()
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0;
            let h = b.size.height.0;
            let (pw, ph) = box_size.get_untracked();
            if (pw - w).abs() > 0.25 || (ph - h).abs() > 0.25 {
                box_size.set((w, h));
            }
        })
        .child(chrome)
}

/// Wraps a page subtree with WinUI 3's `EntranceNavigationTransitionInfo` (14px upward glide +
/// opacity fade on mount over `250ms` `ControlFastOutSlowIn`, respecting Windows Reduce Motion).
pub fn page_container(content: impl IntoElement) -> impl IntoElement {
    let container = view().child(content);
    if reduce_motion() {
        container
    } else {
        let enter = motion().entering(page_entrance());
        container.bind_motion(&enter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_item_geometry_matches_winui3_xaml() {
        assert_eq!(NAV_ITEM_HEIGHT, 36.0);
        assert_eq!(NAV_ITEM_GAP, 4.0);
        assert_eq!(NAV_ITEM_STRIDE, 40.0);
        assert_eq!(NAV_LIST_TOP_PADDING, 6.0);
        assert_eq!(NAV_ITEM_PAD_LEFT, 12.0);
        assert_eq!(NAV_ITEM_ICON_SIZE, 16.0);
        assert_eq!(NAV_ITEM_ICON_TEXT_GAP, 16.0);
        assert_eq!(
            NAV_ITEM_PAD_LEFT + NAV_ITEM_ICON_SIZE + NAV_ITEM_ICON_TEXT_GAP,
            44.0
        );
        assert_eq!(NAV_ITEM_PAD_RIGHT, 14.0);
        assert_eq!(NAV_INDICATOR_WIDTH, 3.0);
        assert_eq!(NAV_INDICATOR_HEIGHT, 16.0);
        assert_eq!(NAV_LEADING_MS, 167.0);
        assert_eq!(NAV_TRAILING_MS, 333.0);
    }
}
