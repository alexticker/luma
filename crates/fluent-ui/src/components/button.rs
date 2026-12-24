//! Official Microsoft WinUI 3 `Button` (`DefaultButtonStyle`, `AccentButtonStyle`, `Subtle`,
//! `Destructive`), `ToggleButton` (`DefaultToggleButtonStyle`), subtle/accent icon button, and
//! `ToolTip` (`Button_themeresources.xaml`, `ToggleButton_themeresources.xaml`,
//! `ToolTip_themeresources.xaml`, `Common_themeresources_any.xaml`).
//!
//! Fidelity guarantees:
//! - Exact WinUI 3 `BackgroundSizing`: `InnerBorderEdge` for Standard `Button`, Unchecked
//!   `ToggleButton`, and `ToolTip` (interior fill sits strictly inside the `1px` border so the
//!   border composites over the parent surface with zero fractional-DPI seam); `OuterBorderEdge`
//!   for Accent / Destructive `Button` and Checked `ToggleButton`.
//! - Exact Direct2D `EvenOdd` linear-gradient `ControlElevationBorderBrush` (bottom bevel in
//!   Light mode, top specular highlight in Dark mode per `Common_themeresources_any.xaml`) and
//!   `AccentControlElevationBorderBrush` (`#66000000` Light / `#23000000` Dark bottom bevel),
//!   delegated to [`crate::primitives::surface`].
//! - Exact `ButtonPadding = 11,5,11,6`, `32px` min-height, `4px` `ControlCornerRadius`, `14px`
//!   body text, `83ms` `ControlFastOutSlowIn` background transitions, pressed foreground dimming,
//!   official disabled tokens (`ControlFillColorDisabled` / `AccentFillColorDisabled` /
//!   `TextFillColorDisabled` / `TextOnAccentFillColorDisabled`), reactive Windows system accent
//!   color across all states, and `FocusVisualMargin = -3`.
//! - Exact `ToolTip` chrome (`ToolTipBorderPadding = 9,6,9,8`, `ToolTipMaxWidth = 320`,
//!   `SurfaceStrokeColorFlyoutBrush`, `InnerBorderEdge`, `16dp` elevation shadow, fade motion).

use crate::{
    primitives::surface::{
        accent_elevation_gradient, control_elevation_gradient, focus_ring, inner_border_edge_frame,
        paint_inner_border_edge_chrome, paint_outer_border_edge_ring, pressed_foreground_opacity,
    },
    tokens::{
        CONTROL_CORNER_RADIUS, CONTROL_HEIGHT, CONTROL_PAD_X, DURATION_FASTER_MS, FAST_OUT_SLOW_IN,
        FluentColors, STROKE_THIN, TYPE_BODY, TYPE_CAPTION, bezier_easing,
    },
};
use nsh_base::{button, tooltip};
use nsh_core::{
    AccessibilityState, Checked, MouseEvent,
    element::{AdaptiveColor, FontWeight, IntoProp, Painter, canvas, color as resolve_color, dark},
    geometry::{Bounds, Points, px},
    prelude::*,
};

/// Official WinUI 3 `ToolTip` (`ToolTip_themeresources.xaml` & `ToolTip_Partial.cpp`):
/// - `BackgroundSizing="InnerBorderEdge"` (`1px` outer layout inset + flush `1px` `outline`
///   with `SurfaceStrokeColorFlyoutBrush` so the translucent border composites cleanly over the
///   parent surface with zero fractional-DPI seam).
/// - `ToolTipBorderPadding = 9,6,9,8`, `ToolTipMaxWidth = 320`, `ControlCornerRadius = 4px`,
///   `ToolTipContentThemeFontSize = 12px`, `16dp` elevation shadow, `400ms` Windows default hover
///   delay, and `83ms` fade-in/fade-out (`FadeInThemeAnimation` / `FadeOutThemeAnimation`).
pub fn fluent_tooltip(
    placement: Placement,
    tip_label: impl Fn() -> SharedString + 'static,
) -> impl IntoTooltip {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    tooltip()
        .placement(placement)
        .align(Align::Center)
        .offset(px(6.0))
        .margin(px(6.0))
        .delay(400.0)
        .p(px(STROKE_THIN))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .shadow_md()
        .shadow_color(FluentColors::tooltip_shadow())
        .starting_style(|s| s.opacity(0.0))
        .ending_style(|s| s.opacity(0.0))
        .transition_opacity()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .child(
            inner_border_edge_frame(
                CONTROL_CORNER_RADIUS,
                FluentColors::acrylic_in_app_default(),
                FluentColors::surface_stroke_flyout(),
            )
            .max_w(px(320.0))
            .pl(px(9.0))
            .pt(px(6.0))
            .pr(px(9.0))
            .pb(px(8.0))
            .child(
                text(tip_label)
                    .text_size(px(TYPE_CAPTION))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(FluentColors::text_primary()),
            ),
        )
}

/// Visual emphasis variants for [`fluent_button`] and [`fluent_button_stretch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Standard,
    Accent,
    Subtle,
    Destructive,
}

/// Official WinUI 3 `Button` (`DefaultButtonStyle`, `AccentButtonStyle`, `Subtle`, `Destructive`).
pub fn fluent_button<M>(
    variant: ButtonVariant,
    label: impl IntoReactive<SharedString>,
    disabled: impl IntoProp<bool, M>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    fluent_button_inner(variant, label, disabled, false, on_press)
}

/// Full-width stretched WinUI 3 `Button` (used in `ContentDialog` equal-width `CommandSpace`).
pub fn fluent_button_stretch<M>(
    variant: ButtonVariant,
    label: impl IntoReactive<SharedString>,
    disabled: impl IntoProp<bool, M>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    fluent_button_inner(variant, label, disabled, true, on_press)
}

fn fluent_button_inner<M>(
    variant: ButtonVariant,
    label: impl IntoReactive<SharedString>,
    disabled: impl IntoProp<bool, M>,
    stretch: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let disabled_prop = disabled.into_prop();
    let is_disabled = computed(move || disabled_prop.get());
    let hovered = signal(false);
    let pressed = signal(false);
    let box_size = signal((0.0_f32, 0.0_f32));

    effect(move || {
        if is_disabled.get() {
            hovered.set(false);
            pressed.set(false);
        }
    });

    let (label_color, pressed_label_color, disabled_label_color) = match variant {
        ButtonVariant::Accent | ButtonVariant::Destructive => (
            FluentColors::text_on_accent(),
            FluentColors::text_on_accent_secondary(),
            FluentColors::text_on_accent_disabled(),
        ),
        ButtonVariant::Standard | ButtonVariant::Subtle => (
            FluentColors::text_primary(),
            FluentColors::text_secondary(),
            FluentColors::text_disabled(),
        ),
    };

    let pad_x = if variant == ButtonVariant::Subtle {
        10.0
    } else {
        CONTROL_PAD_X
    };

    // WinUI 3 `DefaultButtonStyle` / `AccentButtonStyle`:
    // `BorderThickness = 1` + `ButtonPadding = 11,5,11,6` -> `12,6,12,7` from outer edge,
    // `MinHeight = 32px`, `ControlCornerRadius = 4px`, `FocusVisualMargin = -3`.
    let mut base = button()
        .relative()
        .disabled(move || is_disabled.get())
        .min_h(px(CONTROL_HEIGHT))
        .pl(px(pad_x))
        .pr(px(pad_x))
        .pt(px(6.0))
        .pb(px(7.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .focus_visible(focus_ring)
        .on_mouse_enter(move |_: &MouseEvent| {
            if !is_disabled.get_untracked() {
                hovered.set(true);
            }
        })
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_press_down(move |_: &()| {
            if !is_disabled.get_untracked() {
                pressed.set(true);
            }
        })
        .on_press_up(move |_: &()| pressed.set(false))
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0;
            let h = b.size.height.0;
            let (pw, ph) = box_size.get_untracked();
            if (pw - w).abs() > 0.01 || (ph - h).abs() > 0.01 {
                box_size.set((w, h));
            }
        })
        .on_press(move |_: &()| on_press());
    if stretch {
        base = base.w_full();
    }

    let content = text(label)
        .text_size(px(TYPE_BODY))
        .line_height(px(19.0))
        .font_weight(FontWeight::NORMAL)
        .text_color(move || {
            if is_disabled.get() {
                disabled_label_color
            } else if pressed.get() {
                pressed_label_color
            } else {
                label_color
            }
        });

    match variant {
        ButtonVariant::Standard => {
            // `BackgroundSizing="InnerBorderEdge"`: paint interior fill strictly inside the 1px
            // border AND the 1px `EvenOdd` `ControlElevationBorderBrush` ring in the same Direct2D
            // canvas so fill never bleeds under the translucent border and fractional DPI produces
            // zero seam. `0.0 = Pressed`, `1.0 = Normal`, `2.0 = PointerOver` (83ms FastOutSlowIn).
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
                if is_disabled.get() {
                    if (last_target.get() - 1.0).abs() > 1e-3 {
                        last_target.set(1.0);
                        bg_anim.set(1.0);
                    }
                    return;
                }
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

            let chrome = canvas(move || {
                let (w, h) = box_size.get();
                if w <= 2.0 || h <= 2.0 {
                    return Painter::new();
                }
                let disabled_now = is_disabled.get();
                let pressed_now = pressed.get();
                let is_dark = dark();
                if disabled_now {
                    paint_inner_border_edge_chrome(
                        Painter::new(),
                        w,
                        h,
                        CONTROL_CORNER_RADIUS,
                        resolve_color(FluentColors::control_disabled()),
                        resolve_color(FluentColors::control_stroke_default()),
                    )
                } else if pressed_now {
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
                        control_elevation_gradient(h, is_dark),
                    )
                }
            })
            .absolute()
            .inset(px(0.0))
            .pointer_events(PointerEvents::None);

            base.child(chrome).child(content).into_element()
        }
        ButtonVariant::Accent => {
            // `BackgroundSizing="OuterBorderEdge"`: button background fills the full 4px rounded
            // box with smooth 83ms reactive accent transitions; `AccentControlElevationBorderBrush`
            // 1px ring composites on top in Normal/PointerOver and disappears in Pressed/Disabled.
            let border_overlay = canvas(move || {
                let (w, h) = box_size.get();
                if w <= 2.0 || h <= 2.0 || is_disabled.get() || pressed.get() {
                    return Painter::new();
                }
                paint_outer_border_edge_ring(
                    Painter::new(),
                    w,
                    h,
                    CONTROL_CORNER_RADIUS,
                    accent_elevation_gradient(h, dark()),
                )
            })
            .absolute()
            .inset(px(0.0))
            .pointer_events(PointerEvents::None);

            base.bg(move || {
                if is_disabled.get() {
                    FluentColors::accent_disabled()
                } else if pressed.get() {
                    FluentColors::accent_tertiary()
                } else if hovered.get() {
                    FluentColors::accent_secondary()
                } else {
                    FluentColors::accent_default()
                }
            })
            .transition_colors()
            .duration(DURATION_FASTER_MS)
            .ease_bezier(x1, y1, x2, y2)
            .child(content)
            .child(border_overlay)
            .into_element()
        }
        ButtonVariant::Subtle => base
            .bg(move || {
                if is_disabled.get() {
                    AdaptiveColor::TRANSPARENT
                } else if pressed.get() {
                    FluentColors::subtle_tertiary()
                } else if hovered.get() {
                    FluentColors::subtle_secondary()
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            })
            .transition_colors()
            .duration(DURATION_FASTER_MS)
            .ease_bezier(x1, y1, x2, y2)
            .child(content)
            .into_element(),
        ButtonVariant::Destructive => {
            let border_overlay = canvas(move || {
                let (w, h) = box_size.get();
                if w <= 2.0 || h <= 2.0 || is_disabled.get() || pressed.get() {
                    return Painter::new();
                }
                paint_outer_border_edge_ring(
                    Painter::new(),
                    w,
                    h,
                    CONTROL_CORNER_RADIUS,
                    accent_elevation_gradient(h, dark()),
                )
            })
            .absolute()
            .inset(px(0.0))
            .pointer_events(PointerEvents::None);

            base.bg(move || {
                if is_disabled.get() {
                    FluentColors::accent_disabled()
                } else if pressed.get() {
                    FluentColors::critical_tertiary()
                } else if hovered.get() {
                    FluentColors::critical_secondary()
                } else {
                    FluentColors::critical()
                }
            })
            .transition_colors()
            .duration(DURATION_FASTER_MS)
            .ease_bezier(x1, y1, x2, y2)
            .child(content)
            .child(border_overlay)
            .into_element()
        }
    }
}

/// Convenience constructor for [`ButtonVariant::Accent`].
pub fn accent_button<M>(
    label: impl IntoReactive<SharedString>,
    disabled: impl IntoProp<bool, M>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    fluent_button(ButtonVariant::Accent, label, disabled, on_press)
}

/// Convenience constructor for [`ButtonVariant::Subtle`].
pub fn subtle_button<M>(
    label: impl IntoReactive<SharedString>,
    disabled: impl IntoProp<bool, M>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    fluent_button(ButtonVariant::Subtle, label, disabled, on_press)
}

/// Convenience constructor for [`ButtonVariant::Destructive`].
pub fn destructive_button(
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    fluent_button(ButtonVariant::Destructive, label, false, on_press)
}

/// 26×26 subtle/accent WinUI 3 compact icon button (`SubtleButtonStyle` / Accent active) with
/// keyboard focus visual, pressed foreground dimming, and native WinUI 3 hover tooltip.
pub fn fluent_icon_button(
    accent_active: impl Fn() -> bool + 'static,
    label: impl Fn() -> SharedString + Clone + 'static,
    icon_view: impl Fn() -> AnyElement + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let tip_label = label.clone();
    let is_accent = computed(accent_active);
    let hovered = signal(false);
    let pressed = signal(false);
    let box_size = signal((26.0_f32, 26.0_f32));

    let border_overlay = canvas(move || {
        let (w, h) = box_size.get();
        if w <= 2.0 || h <= 2.0 || !is_accent.get() || pressed.get() {
            return Painter::new();
        }
        paint_outer_border_edge_ring(
            Painter::new(),
            w,
            h,
            CONTROL_CORNER_RADIUS,
            accent_elevation_gradient(h, dark()),
        )
    })
    .absolute()
    .inset(px(0.0))
    .pointer_events(PointerEvents::None);

    button()
        .relative()
        .min_w(px(26.0))
        .h(px(26.0))
        .px(px(4.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .items_center()
        .justify_center()
        .bg(move || {
            let accent = is_accent.get();
            if pressed.get() {
                if accent {
                    FluentColors::accent_tertiary()
                } else {
                    FluentColors::subtle_tertiary()
                }
            } else if hovered.get() {
                if accent {
                    FluentColors::accent_secondary()
                } else {
                    FluentColors::subtle_secondary()
                }
            } else if accent {
                FluentColors::accent_default()
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .focus_visible(focus_ring)
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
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
        .accessibility_label(move || Some(label()))
        .tooltip(fluent_tooltip(Placement::Left, tip_label))
        .on_press(on_press)
        .child(
            view()
                .items_center()
                .justify_center()
                .opacity(move || {
                    if pressed.get() {
                        pressed_foreground_opacity(is_accent.get(), dark())
                    } else {
                        1.0
                    }
                })
                .child(dynamic(icon_view)),
        )
        .child(border_overlay)
}

/// Official WinUI 3 `ToggleButton` (`ToggleButton_themeresources.xaml`):
/// - Unchecked (`BackgroundSizing="InnerBorderEdge"`): `ControlFillColorDefault` / `Secondary` /
///   `Tertiary` inside `1px` `ControlElevationBorderBrush` (bottom bevel Light / top highlight Dark;
///   uniform `ControlStrokeColorDefault` on Press).
/// - Checked (`BackgroundSizing="OuterBorderEdge"`): reactive `AccentFillColorDefault` / `Secondary` /
///   `Tertiary` under `1px` `AccentControlElevationBorderBrush` (`Transparent` on Press).
pub fn fluent_toggle_button(
    checked: impl Fn() -> bool + 'static,
    size: f32,
    label: impl Fn() -> SharedString + Clone + 'static,
    content: impl Fn() -> AnyElement + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let tip_label = label.clone();
    let is_checked = computed(checked);
    let hovered = signal(false);
    let pressed = signal(false);

    // Smooth 83ms `ControlFastOutSlowIn` background transition for Unchecked `InnerBorderEdge` fill.
    let unchecked_anim = animated_value(1.0);
    let unchecked_paint = unchecked_anim.interpolate_colors(
        &[0.0, 1.0, 2.0],
        &[
            FluentColors::control_tertiary(),
            FluentColors::control_default(),
            FluentColors::control_secondary(),
        ],
    );
    let last_target = std::cell::Cell::new(1.0_f32);
    effect(move || {
        let target = if is_checked.get() {
            1.0
        } else if pressed.get() {
            0.0
        } else if hovered.get() {
            2.0
        } else {
            1.0
        };
        if (target - last_target.get()).abs() > 1e-3 {
            last_target.set(target);
            unchecked_anim.timing(target, DURATION_FASTER_MS, bezier_easing(FAST_OUT_SLOW_IN));
        }
    });

    let chrome = canvas(move || {
        if size <= 2.0 {
            return Painter::new();
        }
        let checked_now = is_checked.get();
        let pressed_now = pressed.get();
        let is_dark = dark();
        if checked_now {
            // Checked (`OuterBorderEdge`): background is painted by the outer button; draw only
            // the 1px `AccentControlElevationBorderBrush` ring when not pressed.
            if pressed_now {
                Painter::new()
            } else {
                paint_outer_border_edge_ring(
                    Painter::new(),
                    size,
                    size,
                    CONTROL_CORNER_RADIUS,
                    accent_elevation_gradient(size, is_dark),
                )
            }
        } else if pressed_now {
            // Unchecked (`InnerBorderEdge`): paint interior fill strictly inside the 1px border
            // with flat `ControlStrokeColorDefault` ring on press.
            paint_inner_border_edge_chrome(
                Painter::new(),
                size,
                size,
                CONTROL_CORNER_RADIUS,
                &unchecked_paint,
                resolve_color(FluentColors::control_stroke_default()),
            )
        } else {
            // Unchecked (`InnerBorderEdge`): paint interior fill strictly inside the 1px border
            // with `ControlElevationBorderBrush` bevel ring.
            paint_inner_border_edge_chrome(
                Painter::new(),
                size,
                size,
                CONTROL_CORNER_RADIUS,
                &unchecked_paint,
                control_elevation_gradient(size, is_dark),
            )
        }
    })
    .absolute()
    .inset(px(0.0))
    .pointer_events(PointerEvents::None);

    button()
        .relative()
        .w(px(size))
        .h(px(size))
        .p(px(0.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .items_center()
        .justify_center()
        .bg(move || {
            if !is_checked.get() {
                AdaptiveColor::TRANSPARENT
            } else if pressed.get() {
                FluentColors::accent_tertiary()
            } else if hovered.get() {
                FluentColors::accent_secondary()
            } else {
                FluentColors::accent_default()
            }
        })
        .transition_colors()
        .duration(DURATION_FASTER_MS)
        .ease_bezier(x1, y1, x2, y2)
        .focus_visible(focus_ring)
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_press_down(move |_: &()| pressed.set(true))
        .on_press_up(move |_: &()| pressed.set(false))
        .accessibility_label(move || Some(label()))
        .accessibility_state(move || AccessibilityState {
            pressed: Some(if is_checked.get() {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        })
        .tooltip(fluent_tooltip(Placement::Top, tip_label))
        .on_press(on_press)
        .child(chrome)
        .child(
            view()
                .items_center()
                .justify_center()
                .opacity(move || {
                    if pressed.get() {
                        pressed_foreground_opacity(is_checked.get(), dark())
                    } else {
                        1.0
                    }
                })
                .child(dynamic(content)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{canvas::GradientShape, geometry::Point};

    #[test]
    fn winui3_elevation_gradient_orientations() {
        // Light Standard: flipped (bottom bevel from y=h to y=h-3)
        let light_grad = control_elevation_gradient(32.0, false);
        assert_eq!(
            light_grad.shape,
            GradientShape::Linear {
                start: Point::new(px(0.0), px(32.0)),
                end: Point::new(px(0.0), px(29.0)),
            }
        );
        // Dark Standard: unflipped (top specular highlight from y=0 to y=3)
        let dark_grad = control_elevation_gradient(32.0, true);
        assert_eq!(
            dark_grad.shape,
            GradientShape::Linear {
                start: Point::new(px(0.0), px(0.0)),
                end: Point::new(px(0.0), px(3.0)),
            }
        );
        // Accent: flipped in both Light & Dark (bottom bevel from y=h to y=h-3)
        let accent_grad = accent_elevation_gradient(32.0, false);
        assert_eq!(
            accent_grad.shape,
            GradientShape::Linear {
                start: Point::new(px(0.0), px(32.0)),
                end: Point::new(px(0.0), px(29.0)),
            }
        );
        let accent_dark = accent_elevation_gradient(32.0, true);
        assert_eq!(accent_dark.shape, accent_grad.shape);
    }

    #[test]
    fn winui3_exact_tokens_and_pressed_ratios() {
        assert!(
            (pressed_foreground_opacity(false, false) - (0x9E as f32 / 0xE4 as f32)).abs() < 1e-6
        );
        assert!(
            (pressed_foreground_opacity(false, true) - (0xC5 as f32 / 0xFF as f32)).abs() < 1e-6
        );
        assert!(
            (pressed_foreground_opacity(true, false) - (0xB3 as f32 / 0xFF as f32)).abs() < 1e-6
        );
        assert!(
            (pressed_foreground_opacity(true, true) - (0x80 as f32 / 0xFF as f32)).abs() < 1e-6
        );

        let flyout = FluentColors::surface_stroke_flyout();
        assert!((flyout.light.a - (0x0F as f32 / 255.0)).abs() < 1e-3);
        assert!((flyout.dark.a - (0x33 as f32 / 255.0)).abs() < 1e-3);

        let on_accent_sec = FluentColors::control_stroke_on_accent_secondary();
        assert!((on_accent_sec.light.a - (0x66 as f32 / 255.0)).abs() < 1e-3);
        assert!((on_accent_sec.dark.a - (0x23 as f32 / 255.0)).abs() < 1e-3);
    }
}
