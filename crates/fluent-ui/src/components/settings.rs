//! Windows Community Toolkit WinUI 3 `SettingsCard`, `SettingsExpander` (matching official
//! `SettingsExpander.xaml` / `SettingsCard.xaml` / `Expander.xaml` layout, full-header toggle
//! trigger with interactive child shielding, zero chevron hover box per CommunityToolkit
//! `SettingsExpanderHeaderDownStyle`, smooth `0° ↔ 180°` rotating chevron, and `333ms`/`167ms`
//! lockstep height-clip + slide animation), `SettingsGroup`, `SectionHeader`, and `Divider`.

use crate::{
    icons::{IconSource, icon_sized},
    primitives::{
        segoe_glyphs::animated_chevron_up_down,
        surface::{focus_ring, inner_border_edge_frame, inner_border_edge_outline},
    },
    tokens::{
        CONTROL_CORNER_RADIUS, CURVE_EXPANDER_COLLAPSE, DURATION_EXPAND_MS, DURATION_FAST_MS,
        DURATION_FASTER_MS, DURATION_NORMAL_MS, FAST_OUT_SLOW_IN, FluentColors,
        SETTINGS_CARD_MIN_HEIGHT, SETTINGS_CARD_PAD_X, SETTINGS_SUB_ROW_INDENT,
        SETTINGS_SUB_ROW_MIN_HEIGHT, TYPE_BODY, TYPE_BODY_STRONG, TYPE_CAPTION, bezier_easing,
        expander_reveal,
    },
};
use nsh_base::button;
use nsh_core::{
    LayoutCurve, LayoutTransition,
    animation::Easing,
    element::{AnimatedValue, FontWeight},
    geometry::{Bounds, Points, px},
    prelude::*,
};
use std::time::Duration;

/// Official `SettingsCardHeaderIconMargin` (`2,0,20,0`) + `20px` icon + `16px` left pad = `58px`.
const HEADER_ICON_MARGIN_LEFT: f32 = 2.0;
const HEADER_ICON_MARGIN_RIGHT: f32 = 20.0;
const HEADER_BODY_MARGIN_RIGHT: f32 = 24.0;

/// Official `SettingsExpander.xaml` (`DefaultSettingsExpanderItemStyle` & `SettingsExpanderItemPadding`).
const EXPANDER_ITEM_MIN_HEIGHT: f32 = SETTINGS_SUB_ROW_MIN_HEIGHT; // 52px
const EXPANDER_ITEM_PAD_LEFT: f32 = SETTINGS_SUB_ROW_INDENT; // 58px
const EXPANDER_ITEM_PAD_RIGHT: f32 = 44.0;
const EXPANDER_ITEM_PAD_Y: f32 = 8.0;

/// Official `SettingsExpander.xaml` (`SettingsExpanderHeaderDownStyle`) chevron metrics:
/// `32×32` `ExpandCollapseChevronBorder` (`Margin="0,0,8,0"`), `4px` `SettingsExpanderHeaderPadding.Right`,
/// and `16×16` `ExpandCollapseChevron` hosting the symmetric `0° ↔ 180°` rotating chevron.
const EXPANDER_CHEVRON_BOX_SIZE: f32 = 32.0;
const EXPANDER_CHEVRON_MARGIN_RIGHT: f32 = 8.0;
const EXPANDER_HEADER_CONTROL_MARGIN_RIGHT: f32 = 4.0;

/// Official WinUI 3 `Expander.xaml` (`ExpandDown` / `CollapseUp`) and chevron rotation timings & curves.
const EXPAND_DURATION_MS: f32 = DURATION_EXPAND_MS; // 333ms
const COLLAPSE_DURATION_MS: f32 = DURATION_FAST_MS; // 167ms
const COLLAPSE_UNMOUNT_DELAY_MS: u64 = COLLAPSE_DURATION_MS as u64 + 16;
const EXPAND_EASE: Easing = bezier_easing(FAST_OUT_SLOW_IN);
const COLLAPSE_EASE: Easing = bezier_easing(CURVE_EXPANDER_COLLAPSE);
const EXPAND_LAYOUT_CURVE: LayoutCurve = LayoutCurve::Bezier([
    FAST_OUT_SLOW_IN.0,
    FAST_OUT_SLOW_IN.1,
    FAST_OUT_SLOW_IN.2,
    FAST_OUT_SLOW_IN.3,
]);
const COLLAPSE_LAYOUT_CURVE: LayoutCurve = LayoutCurve::Bezier([
    CURVE_EXPANDER_COLLAPSE.0,
    CURVE_EXPANDER_COLLAPSE.1,
    CURVE_EXPANDER_COLLAPSE.2,
    CURVE_EXPANDER_COLLAPSE.3,
]);
const CHEVRON_ROTATE_EXPAND_MS: f32 = DURATION_NORMAL_MS; // 250ms
const CHEVRON_ROTATE_COLLAPSE_MS: f32 = DURATION_FAST_MS; // 167ms
const CHEVRON_ROTATE_EASE: Easing = bezier_easing(FAST_OUT_SLOW_IN);
const CHEVRON_EXPANDED_ANGLE: f32 = std::f32::consts::PI;

/// WinUI 3 Settings section header (`BodyStrong`: `14px`, medium weight so CJK matches
/// WinUI 3's crisp `Microsoft YaHei UI` SemiBold rendering without heavy 700 Bold snapping).
pub fn section_header(label: impl IntoReactive<SharedString>) -> impl IntoElement {
    text(label)
        .text_size(px(TYPE_BODY_STRONG))
        .font_weight(FontWeight::MEDIUM)
        .text_color(FluentColors::text_primary())
        .pt(px(14.0))
        .pb(px(8.0))
}

/// Official `CardStrokeColorDefault` 1px horizontal divider between grouped card / expander rows
/// (`SettingsExpanderItemBorderThickness = 0,1,0,0` using `SettingsCardBorderBrush`).
pub fn divider() -> impl IntoElement {
    view().h(px(1.0)).w_full().bg(FluentColors::card_stroke())
}

/// Grouped container for `SettingsCard` stacks (`ControlCornerRadius = 4px`,
/// `BackgroundSizing="InnerBorderEdge"` via flush pixel-snapped `1px` `CardStrokeColorDefault`
/// outline around a `3px`-rounded interior with zero fractional-DPI seam).
pub fn settings_group() -> View {
    inner_border_edge_frame(
        CONTROL_CORNER_RADIUS,
        FluentColors::card_default(),
        FluentColors::card_stroke(),
    )
    .m(px(1.0))
    .overflow_hidden()
}

/// Official Windows 11 Settings vertical stack of individual `SettingsCard`s (`4px` gap).
pub fn settings_stack() -> View {
    view().flex_col().gap(px(4.0))
}

/// Standalone official WinUI 3 `SettingsCard` (`MinHeight=68`, `4px` outer radius,
/// `BackgroundSizing="InnerBorderEdge"` `CardBackgroundFillColorDefault` + pixel-snapped
/// `1px CardStrokeColorDefault` outline with zero fractional-DPI seam).
pub fn settings_card_standalone(
    icon: impl Into<IconSource>,
    header: impl IntoReactive<SharedString>,
    description: Option<impl IntoReactive<SharedString>>,
    control: impl IntoElement,
) -> impl IntoElement {
    view().w_full().p(px(1.0)).child(inner_border_edge_outline(
        settings_card_inner(
            icon.into(),
            header,
            description,
            control,
            SETTINGS_CARD_MIN_HEIGHT - 2.0,
        )
        .w_full()
        .bg(FluentColors::card_default()),
        CONTROL_CORNER_RADIUS,
        FluentColors::card_stroke(),
    ))
}

/// Standard WinUI 3 `SettingsCard` row (`SettingsCard.xaml`: `MinHeight=68`, `Padding=16`,
/// `HeaderIconMargin=2,0,20,0`, `20px` icon -> text aligned at `58px`).
pub fn settings_card(
    icon: impl Into<IconSource>,
    header: impl IntoReactive<SharedString>,
    description: Option<impl IntoReactive<SharedString>>,
    control: impl IntoElement,
) -> impl IntoElement {
    settings_card_inner(
        icon.into(),
        header,
        description,
        control,
        SETTINGS_CARD_MIN_HEIGHT,
    )
}

fn settings_card_inner(
    icon: IconSource,
    header: impl IntoReactive<SharedString>,
    description: Option<impl IntoReactive<SharedString>>,
    control: impl IntoElement,
    min_height: f32,
) -> View {
    let mut text_col = view()
        .flex_1()
        .min_w(px(0.0))
        .justify_center()
        .pr(px(HEADER_BODY_MARGIN_RIGHT))
        .child(
            text(header)
                .text_size(px(TYPE_BODY))
                .font_weight(FontWeight::NORMAL)
                .text_color(FluentColors::text_primary()),
        );
    if let Some(d) = description {
        text_col = text_col.child(
            text(d)
                .text_size(px(TYPE_CAPTION))
                .text_color(FluentColors::text_secondary()),
        );
    }
    view()
        .flex_row()
        .items_center()
        .min_h(px(min_height))
        .px(px(SETTINGS_CARD_PAD_X))
        .py(px(SETTINGS_CARD_PAD_X))
        .child(
            view()
                .ml(px(HEADER_ICON_MARGIN_LEFT))
                .mr(px(HEADER_ICON_MARGIN_RIGHT))
                .flex_shrink(0.0)
                .child(icon_sized(icon, 20.0, FluentColors::text_primary())),
        )
        .child(text_col)
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink(0.0)
                .child(control),
        )
}

/// WinUI 3 `SettingsExpander`-style indented sub-row aligned cleanly at `58px` (matching the
/// header title column), entering with Fluent Motion `expander_reveal()`.
pub fn settings_sub_row(
    header: impl IntoReactive<SharedString>,
    description: Option<impl IntoReactive<SharedString>>,
    control: impl IntoElement,
) -> impl IntoElement {
    let reveal = motion().entering(expander_reveal());
    let mut text_col = view()
        .flex_1()
        .min_w(px(0.0))
        .justify_center()
        .pr(px(HEADER_BODY_MARGIN_RIGHT))
        .child(
            text(header)
                .text_size(px(TYPE_BODY))
                .font_weight(FontWeight::NORMAL)
                .text_color(FluentColors::text_primary()),
        );
    if let Some(d) = description {
        text_col = text_col.child(
            text(d)
                .text_size(px(TYPE_CAPTION))
                .text_color(FluentColors::text_secondary()),
        );
    }
    view()
        .bind_motion(&reveal)
        .flex_row()
        .items_center()
        .min_h(px(EXPANDER_ITEM_MIN_HEIGHT))
        .pl(px(EXPANDER_ITEM_PAD_LEFT))
        .pr(px(SETTINGS_CARD_PAD_X))
        .py(px(EXPANDER_ITEM_PAD_Y))
        .bg(FluentColors::card_secondary())
        .child(text_col)
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink(0.0)
                .child(control),
        )
}

/// WinUI 3 `SettingsCard` whose visual content sits beneath the header row, indented to `58px`.
pub fn settings_card_with_body(
    icon: impl Into<IconSource>,
    header: impl IntoReactive<SharedString>,
    description: Option<impl IntoReactive<SharedString>>,
    trailing: Option<impl IntoElement>,
    body: impl IntoElement,
) -> impl IntoElement {
    let mut text_col = view()
        .flex_1()
        .min_w(px(0.0))
        .justify_center()
        .pr(px(HEADER_BODY_MARGIN_RIGHT))
        .child(
            text(header)
                .text_size(px(TYPE_BODY))
                .font_weight(FontWeight::NORMAL)
                .text_color(FluentColors::text_primary()),
        );
    if let Some(d) = description {
        text_col = text_col.child(
            text(d)
                .text_size(px(TYPE_CAPTION))
                .text_color(FluentColors::text_secondary()),
        );
    }
    let mut top = view()
        .flex_row()
        .items_center()
        .px(px(SETTINGS_CARD_PAD_X))
        .pt(px(14.0))
        .pb(px(10.0))
        .child(
            view()
                .ml(px(HEADER_ICON_MARGIN_LEFT))
                .mr(px(HEADER_ICON_MARGIN_RIGHT))
                .flex_shrink(0.0)
                .child(icon_sized(icon, 20.0, FluentColors::text_primary())),
        )
        .child(text_col);
    if let Some(t) = trailing {
        top = top.child(view().flex_shrink(0.0).child(t));
    }
    view().child(top).child(
        view()
            .pl(px(EXPANDER_ITEM_PAD_LEFT))
            .pr(px(SETTINGS_CARD_PAD_X))
            .pb(px(14.0))
            .child(body),
    )
}

/// Official CommunityToolkit `SettingsExpander` chevron indicator (`32×32` transparent
/// `ExpandCollapseChevronBorder` — per `SettingsExpanderHeaderDownStyle` in
/// `CommunityToolkit.WinUI.Controls.SettingsControls`, there is NO gray hover/press box around the
/// chevron; the whole header card takes `SettingsCardBackgroundPointerOver` / `Pressed` instead).
/// Hosts a symmetric `16×16` Direct2D chevron rotating smoothly `0° ↔ 180°`
/// (`chevron_angle: 0.0 ↔ PI` radians) around `(8.0, 8.0)` with constant `4/3` DIP stroke width.
fn expander_chevron(chevron_angle: AnimatedValue) -> impl IntoElement {
    view()
        .w(px(EXPANDER_CHEVRON_BOX_SIZE))
        .h(px(EXPANDER_CHEVRON_BOX_SIZE))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::None)
        .child(animated_chevron_up_down(
            chevron_angle,
            FluentColors::text_primary(),
        ))
}

/// Official Windows Community Toolkit `SettingsExpander` (`SettingsExpander.xaml` + WinUI 3
/// `Expander.xaml`):
/// - Full-width header `ToggleButton` (`MinHeight=68`, `SettingsExpanderHeaderPadding=16,16,4,16`,
///   `ExpandCollapseChevronBorder` `32×32` `Margin=0,0,8,0` with transparent background in all
///   states, `InnerBorderEdge` `CardBackgroundFillColorDefault` -> `ControlFillColorSecondary`
///   hover -> `ControlFillColorTertiary` press across the card header, pixel-snapped `1px`
///   `CardStrokeColorDefault`, dynamic `4,4,0,0` ↔ `4,4,4,4` outer corner radius).
/// - Clicking anywhere on the header card (icon, title, badges, spacer, or chevron) toggles expansion,
///   while interactive controls inside `header_control` (such as `NumberBox`) are press-shielded.
/// - Scoped `LayoutTransition` animates `ExpanderContentClip` height (`0 ↔ content_height + 1px`)
///   and all sibling cards below in lockstep with the flush bottom-anchored content slide using
///   official WinUI 3 `Expander` timings (`ExpandDown` `333ms` `Bezier(0,0,0,1)`, `CollapseUp`
///   `167ms` `Bezier(1,1,0,1)`) paired with a smooth `0° ↔ 180°` rotating chevron, with seamless
///   mid-flight reversal and zero blank gap or layout snap.
pub fn settings_expander(
    icon: impl Into<IconSource>,
    header_body: impl IntoElement,
    header_control: impl IntoElement,
    initial_expanded: bool,
    items_builder: impl Fn() -> AnyElement + 'static,
) -> impl IntoElement {
    let icon = icon.into();
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let clip_ref = element_ref();
    let expanded = signal(initial_expanded);
    let panel_mounted = signal(initial_expanded);
    let header_pressed = signal(false);
    let control_hovered = signal(false);
    let content_height = stored(0.0_f32);
    let generation = stored(0_u64);
    let translate_y = animated_value(0.0_f32);
    let chevron_angle = animated_value(if initial_expanded {
        CHEVRON_EXPANDED_ANGLE
    } else {
        0.0_f32
    });

    let toggle = move || {
        let next = !expanded.get_untracked();
        let cur_gen = generation.get().wrapping_add(1);
        generation.replace(cur_gen);

        if reduce_motion() {
            chevron_angle.set(if next { CHEVRON_EXPANDED_ANGLE } else { 0.0 });
            translate_y.set(0.0);
            expanded.set(next);
            panel_mounted.set(next);
            return;
        }

        if next {
            let already_mounted = panel_mounted.get_untracked();
            let measured = content_height.get();
            clip_ref.animate_layout(LayoutTransition::new(
                EXPAND_LAYOUT_CURVE,
                EXPAND_DURATION_MS,
            ));
            let _ = chevron_angle.timing(
                CHEVRON_EXPANDED_ANGLE,
                CHEVRON_ROTATE_EXPAND_MS,
                CHEVRON_ROTATE_EASE,
            );
            if already_mounted {
                // Mid-collapse reversal: `content_panel` layout y + `translate_y` already track
                // the live clip height; returning both to 0 keeps the bottom border flush.
                let _ = translate_y.timing(0.0, EXPAND_DURATION_MS, EXPAND_EASE);
            } else if measured > 1.0 {
                // Fresh expand with known height: start flush above clip and glide down in
                // lockstep with `content_clip` growing `0 -> measured + 1`.
                translate_y.set(-(measured + 1.0));
                let _ = translate_y.timing(0.0, EXPAND_DURATION_MS, EXPAND_EASE);
            } else {
                translate_y.set(0.0);
            }
            panel_mounted.set(true);
            expanded.set(true);
        } else {
            let _ = chevron_angle.timing(0.0, CHEVRON_ROTATE_COLLAPSE_MS, CHEVRON_ROTATE_EASE);
            if !panel_mounted.get_untracked() {
                expanded.set(false);
                translate_y.set(0.0);
                return;
            }
            // Scoped layout transition shrinks `content_clip` (`H -> 0`) while `justify_end`
            // slides `content_panel` (`0 -> -h`) and moves sibling cards below on the same clock.
            // Returning any mid-expand `translate_y` to 0 on the identical curve preserves the exact
            // `y_layout + translate_y + h == clip_height` flush-bottom invariant.
            clip_ref.animate_layout(LayoutTransition::new(
                COLLAPSE_LAYOUT_CURVE,
                COLLAPSE_DURATION_MS,
            ));
            let _ = translate_y.timing(0.0, COLLAPSE_DURATION_MS, COLLAPSE_EASE);
            expanded.set(false);
            set_timeout(
                Duration::from_millis(COLLAPSE_UNMOUNT_DELAY_MS),
                move || {
                    if generation.get() == cur_gen && !expanded.get_untracked() {
                        panel_mounted.set(false);
                    }
                },
            );
        }
    };

    let header_inner = button()
        .w_full()
        .min_h(px(SETTINGS_CARD_MIN_HEIGHT - 2.0))
        .pl(px(SETTINGS_CARD_PAD_X))
        .pr(px(EXPANDER_CHEVRON_MARGIN_RIGHT))
        .py(px(SETTINGS_CARD_PAD_X))
        .flex_row()
        .items_center()
        .expanded(move || Some(expanded.get()))
        .bg(move || {
            if header_pressed.get() && !control_hovered.get() {
                FluentColors::control_tertiary()
            } else {
                FluentColors::card_default()
            }
        })
        .hover(move |s| {
            s.bg(move || {
                if control_hovered.get() {
                    FluentColors::card_default()
                } else if header_pressed.get() {
                    FluentColors::control_tertiary()
                } else {
                    FluentColors::control_secondary()
                }
            })
        })
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .outline(px(1.0))
        .outline_color(FluentColors::card_stroke())
        .outline_offset(px(0.0))
        .focus_visible(focus_ring)
        .rounded_tl(px(CONTROL_CORNER_RADIUS - 1.0))
        .rounded_tr(px(CONTROL_CORNER_RADIUS - 1.0))
        .style_with(move |s| {
            let bottom_r = if panel_mounted.get() {
                0.0
            } else {
                CONTROL_CORNER_RADIUS - 1.0
            };
            s.rounded_bl(px(bottom_r)).rounded_br(px(bottom_r))
        })
        .on_press_down(move || {
            if !control_hovered.get_untracked() {
                header_pressed.set(true);
            }
        })
        .on_press_up(move || header_pressed.set(false))
        .on_press(toggle)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .child(
                    view()
                        .ml(px(HEADER_ICON_MARGIN_LEFT))
                        .mr(px(HEADER_ICON_MARGIN_RIGHT))
                        .flex_shrink(0.0)
                        .child(icon_sized(icon, 20.0, FluentColors::text_primary())),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .pr(px(HEADER_BODY_MARGIN_RIGHT))
                        .child(header_body),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink(0.0)
                .mr(px(EXPANDER_HEADER_CONTROL_MARGIN_RIGHT))
                .on_mouse_enter(move |_: &nsh_core::MouseEvent| control_hovered.set(true))
                .on_mouse_leave(move |_: &nsh_core::MouseEvent| control_hovered.set(false))
                .on_press(|| {})
                .child(header_control),
        )
        .child(expander_chevron(chevron_angle));

    let header = view().w_full().p(px(1.0)).child(header_inner);

    // `ExpanderContentClip` stays in the tree at `h(0)` while collapsed so its frame transitions
    // smoothly (`0 ↔ content_height + 1px`) under `clip_ref.animate_layout`, moving all sibling
    // cards below in lockstep with zero snap. `justify_end` + `flex_shrink(0)` anchors the panel's
    // bottom edge flush with the clip during collapse, while `px(1) + pb(1)` (no `pt(1)`) clips
    // its top 1px outline cleanly at `y = -1px` for exact `BorderThickness="1,0,1,1"`.
    let content_clip = view()
        .element_ref(&clip_ref)
        .w_full()
        .flex_col()
        .justify_end()
        .px(px(1.0))
        .overflow_hidden()
        .accessibility_elements_hidden(move || !expanded.get())
        .style_with(move |s| {
            if expanded.get() {
                s.pb(px(1.0))
            } else {
                s.h(px(0.0)).pb(px(0.0)).pointer_events(PointerEvents::None)
            }
        })
        .child(when(
            move || panel_mounted.get(),
            move || {
                view()
                    .w_full()
                    .flex_col()
                    .flex_shrink(0.0)
                    .bind_translate_y(&translate_y)
                    .rounded_bl(px(CONTROL_CORNER_RADIUS - 1.0))
                    .rounded_br(px(CONTROL_CORNER_RADIUS - 1.0))
                    .outline(px(1.0))
                    .outline_color(FluentColors::card_stroke())
                    .outline_offset(px(0.0))
                    .overflow_hidden()
                    .on_layout(move |b: &Bounds<Points>| {
                        let h = b.size.height.0;
                        if h > 1.0 {
                            content_height.replace(h);
                        }
                    })
                    .child(items_builder())
            },
        ));

    view().w_full().flex_col().child(header).child(content_clip)
}

/// Official `SettingsExpander` sub-row (`DefaultSettingsExpanderItemStyle`: `MinHeight=52`,
/// `Padding=58,8,44,8`, single-layer `CardBackgroundFillColorDefault` so rows and `divider()`
/// composite directly over the page surface without double-alpha stacking).
pub fn settings_expander_row(
    label: impl IntoReactive<SharedString>,
    control: impl IntoElement,
) -> impl IntoElement {
    view()
        .w_full()
        .min_h(px(EXPANDER_ITEM_MIN_HEIGHT))
        .pl(px(EXPANDER_ITEM_PAD_LEFT))
        .pr(px(EXPANDER_ITEM_PAD_RIGHT))
        .py(px(EXPANDER_ITEM_PAD_Y))
        .bg(FluentColors::card_default())
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            text(label)
                .text_size(px(TYPE_BODY))
                .text_color(FluentColors::text_primary()),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink(0.0)
                .child(control),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::segoe_glyphs::{
        ANIMATED_CHEVRON_CENTER, ANIMATED_CHEVRON_DY, ANIMATED_CHEVRON_STROKE_WIDTH,
        ANIMATED_CHEVRON_X, paint_animated_chevron_up_down,
    };
    use nsh_core::color::Hsla;

    #[test]
    fn animated_chevron_geometry_rotates_symmetrically_around_center() {
        let w = (ANIMATED_CHEVRON_X[2] - ANIMATED_CHEVRON_X[0]) + ANIMATED_CHEVRON_STROKE_WIDTH;
        let h = (ANIMATED_CHEVRON_DY[1] - ANIMATED_CHEVRON_DY[0]) + ANIMATED_CHEVRON_STROKE_WIDTH;
        assert!((w - 10.67).abs() < 0.02);
        assert!((h - 6.00).abs() < 1e-4);

        // Exact symmetry around `(8.0, 8.0)` keeps the chevron centered with zero wobble during
        // `0° <-> 180°` rotation.
        assert_eq!(ANIMATED_CHEVRON_X[1], ANIMATED_CHEVRON_CENTER);
        assert!(
            ((ANIMATED_CHEVRON_X[0] + ANIMATED_CHEVRON_X[2]) * 0.5 - ANIMATED_CHEVRON_CENTER).abs()
                < 1e-6
        );
        assert_eq!(ANIMATED_CHEVRON_DY[0], ANIMATED_CHEVRON_DY[2]);
        assert_eq!(ANIMATED_CHEVRON_DY[0], -ANIMATED_CHEVRON_DY[1]);
        const { assert!(ANIMATED_CHEVRON_DY[1] > 0.0) };

        let _ = paint_animated_chevron_up_down(Hsla::default(), 0.0);
        let _ = paint_animated_chevron_up_down(Hsla::default(), CHEVRON_EXPANDED_ANGLE);
    }

    #[test]
    fn settings_expander_timings_match_winui3_spec() {
        assert_eq!(EXPAND_DURATION_MS, 333.0);
        assert_eq!(COLLAPSE_DURATION_MS, 167.0);
        assert_eq!(CHEVRON_ROTATE_EXPAND_MS, 250.0);
        assert_eq!(CHEVRON_ROTATE_COLLAPSE_MS, 167.0);
        assert_eq!(CHEVRON_EXPANDED_ANGLE, std::f32::consts::PI);
        assert_eq!(
            EXPAND_LAYOUT_CURVE,
            LayoutCurve::Bezier([0.0, 0.0, 0.0, 1.0])
        );
        assert_eq!(
            COLLAPSE_LAYOUT_CURVE,
            LayoutCurve::Bezier([1.0, 1.0, 0.0, 1.0])
        );
        assert!(COLLAPSE_UNMOUNT_DELAY_MS >= COLLAPSE_DURATION_MS as u64);
    }

    #[test]
    fn settings_expander_alignment_matches_wct_spec() {
        // Header left text inset inside 1px border: 16 (pad) + 2 (icon ml) + 20 (icon) + 20 (icon mr) = 58px.
        let header_text_inset =
            SETTINGS_CARD_PAD_X + HEADER_ICON_MARGIN_LEFT + 20.0 + HEADER_ICON_MARGIN_RIGHT;
        assert_eq!(header_text_inset, EXPANDER_ITEM_PAD_LEFT);

        // Header control right inset inside 1px border: 8 (chevron mr) + 32 (chevron box) + 4 (control mr) = 44px.
        let header_control_inset = EXPANDER_CHEVRON_MARGIN_RIGHT
            + EXPANDER_CHEVRON_BOX_SIZE
            + EXPANDER_HEADER_CONTROL_MARGIN_RIGHT;
        assert_eq!(header_control_inset, EXPANDER_ITEM_PAD_RIGHT);
    }
}
