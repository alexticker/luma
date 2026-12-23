//! Official WinUI 3 `TitleBar`, `NavigationView` (with `mica`-exact leading/trailing edge
//! `SelectionIndicator` animation: leading edge `167ms`, trailing edge `333ms` on
//! `ControlFastOutSlowIn`, rendered as a crisp rounded pill via Direct2D canvas), and
//! `EntranceNavigationTransitionInfo` page container.

use crate::{
    icons::{FluentIcon, icon},
    motion::{DURATION_FAST_MS, DURATION_FASTER_MS, FAST_OUT_SLOW_IN, page_entrance},
    theme::{
        FluentColors,
        geometry::{
            CONTROL_CORNER_RADIUS, NAV_INDICATOR_HEIGHT, NAV_INDICATOR_WIDTH, NAV_ITEM_GAP,
            NAV_ITEM_HEIGHT, NAV_ITEM_STRIDE, NAV_PANE_WIDTH, OVERLAY_CORNER_RADIUS,
            TITLE_BAR_HEIGHT, TYPE_BODY, TYPE_CAPTION,
        },
    },
};
use nsh_base::button;
use nsh_core::{
    animation::Easing,
    canvas::LineCap,
    element::{
        AdaptiveColor, Animation, FontWeight, Painter, Timing, canvas, color as resolve_color,
    },
    geometry::px,
    prelude::*,
};

/// `mica-core` `SLOW` duration (`333ms` — trailing edge of `SelectionIndicator`).
const NAV_TRAILING_MS: f32 = 333.0;
/// `mica-core` `FAST` duration (`167ms` — leading edge of `SelectionIndicator`).
const NAV_LEADING_MS: f32 = DURATION_FAST_MS;

pub struct NavItemSpec<T: Copy + PartialEq + 'static> {
    pub value: T,
    pub test_id: &'static str,
    pub icon: FluentIcon,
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
/// `16×16` leading app icon matching `TitleBar_themeresources.xaml`.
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
                .mr(px(8.0))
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
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let nav_ease = Easing::Bezier(x1, y1, x2, y2);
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

        list_items = list_items.child(
            button()
                .relative()
                .group()
                .test_id(item.test_id)
                .selected(is_active)
                .h(px(NAV_ITEM_HEIGHT))
                .w_full()
                .pl(px(14.0))
                .pr(px(10.0))
                .rounded(px(CONTROL_CORNER_RADIUS))
                .flex_row()
                .items_center()
                .justify_between()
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
                .focus_visible(|s| {
                    s.ring(px(2.0))
                        .ring_color(FluentColors::focus_stroke_outer())
                        .ring_offset(px(1.0))
                        .ring_offset_color(FluentColors::focus_stroke_inner())
                })
                .on_press(move |_: &()| on_select(target))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(14.0))
                        .child(
                            view()
                                .transition_opacity()
                                .duration(DURATION_FASTER_MS)
                                .ease_bezier(x1, y1, x2, y2)
                                .group_active(|s| s.opacity(0.68))
                                .child(icon(item.icon)),
                        )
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
                        .size(px(6.0))
                        .rounded_full()
                        .bg(FluentColors::accent_default)
                        .mr(px(4.0))
                })),
        );
    }

    list_items = list_items.child(indicator_overlay);

    let nav_list = view()
        .relative()
        .flex_1()
        .px(px(8.0))
        .pt(px(4.0))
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
/// `LayerFillColorDefault` + `8px` top-left corner radius and subtle `CardStrokeColorDefault`.
pub fn content_surface() -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .flex_col()
        .bg(FluentColors::layer_default())
        .border_t(px(1.0))
        .border_l(px(1.0))
        .border_color(FluentColors::card_stroke())
        .rounded_tl(px(OVERLAY_CORNER_RADIUS))
        .overflow_hidden()
}

/// Wraps a page subtree with WinUI 3's `EntranceNavigationTransitionInfo` (14px upward glide +
/// opacity fade on mount, respecting Windows Reduce Motion).
pub fn page_container(content: impl IntoElement) -> impl IntoElement {
    let enter = motion().entering(page_entrance());
    view().bind_motion(&enter).child(content)
}
