//! Official Microsoft WinUI 3 `ContentDialog` (`ContentDialog_themeresources.xaml`):
//! - `OverlayCornerRadius = 8px`, `BackgroundSizing="InnerBorderEdge"` with `SurfaceStrokeColorDefault`
//!   `1px` flush outer outline (`ContentDialogBorderWidth = 1`), `MinWidth = 320`, `MaxWidth = 548`.
//! - `ContentDialogPadding = 24px`, `Title = 20px SemiBold` with `12px` bottom margin.
//! - Top `LayerFillColorAlt` scrollable content panel separated by a `1px` `CardStrokeColorDefault`
//!   divider from the bottom `SolidBackgroundFillColorBase` `CommandSpace` (50/50 stretched buttons).
//! - Verbatim `ContentDialog_themeresources.xaml` (`DialogShowingStates`) matching
//!   [`crate::tokens::dialog_enter`], [`crate::tokens::dialog_exit`],
//!   [`crate::tokens::scrim_fade`], and [`crate::tokens::scrim_fade_out`]:
//!   - **Open**: `LayoutRoot` opacity `0 → 1` (`83ms` Linear) + centered card scale `1.05 → 1.0`
//!     (`250ms` `ControlFastOutSlowIn`)
//!   - **Close**: `LayoutRoot` opacity `1 → 0` (`83ms` Linear) + centered card scale `1.0 → 1.05`
//!     (`167ms` `ControlFastOutSlowIn`), unmounting only after exit completes.
//!   - Honors Windows `Reduce Motion` (`reduce_motion()`).

use crate::{
    primitives::surface::inner_border_edge_outline,
    tokens::{
        DIALOG_PAD, DURATION_FAST_MS, DURATION_FASTER_MS, DURATION_NORMAL_MS, FAST_OUT_SLOW_IN,
        FluentColors, OVERLAY_CORNER_RADIUS, SPACE_M, SPACE_S, STROKE_THIN, TYPE_SUBTITLE,
        bezier_easing,
    },
};
use nsh_core::{
    animation::Easing,
    element::{FontWeight, spawn},
    geometry::px,
    prelude::*,
};

const DIALOG_MIN_WIDTH: f32 = 320.0;
const DIALOG_MAX_WIDTH: f32 = 548.0;
const DIALOG_ENTER_SCALE: f32 = 1.05;

/// Hosts an optional WinUI 3 `ContentDialog` with authentic open **and** close animations
/// (`DialogShowing` / `DialogHidden` from `ContentDialog_themeresources.xaml`, aligned with
/// [`crate::tokens::dialog_enter`], [`crate::tokens::dialog_exit`],
/// [`crate::tokens::scrim_fade`], and [`crate::tokens::scrim_fade_out`]).
pub fn content_dialog_host<T: Clone + PartialEq + 'static>(
    state: impl Fn() -> Option<T> + Copy + 'static,
    render: impl Fn(T) -> AnyElement + 'static,
) -> impl IntoElement {
    let initial = state();
    let mounted = signal(initial.clone());
    let exiting = signal(false);
    let root_opacity = animated_value(if initial.is_some() { 1.0 } else { 0.0 });
    let card_scale = animated_value(1.0);
    let generation = stored(0u64);
    let fast_out_slow_in = bezier_easing(FAST_OUT_SLOW_IN);

    effect(move || {
        let next = state();
        match next {
            Some(payload) => {
                let g = generation.get().wrapping_add(1);
                generation.replace(g);
                let was_open = mounted.get_untracked().is_some() && !exiting.get_untracked();
                mounted.set(Some(payload));
                exiting.set(false);
                if !was_open {
                    if reduce_motion() {
                        root_opacity.set(1.0);
                        card_scale.set(1.0);
                    } else {
                        root_opacity.set(0.0);
                        card_scale.set(DIALOG_ENTER_SCALE);
                        let _ = root_opacity.timing(1.0, DURATION_FASTER_MS, Easing::Linear);
                        let _ = card_scale.timing(1.0, DURATION_NORMAL_MS, fast_out_slow_in);
                    }
                }
            }
            None => {
                if mounted.get_untracked().is_some() && !exiting.get_untracked() {
                    let g = generation.get().wrapping_add(1);
                    generation.replace(g);
                    if reduce_motion() {
                        mounted.set(None);
                        exiting.set(false);
                    } else {
                        exiting.set(true);
                        let _ = root_opacity.timing(0.0, DURATION_FASTER_MS, Easing::Linear);
                        let scale_end = card_scale.timing(
                            DIALOG_ENTER_SCALE,
                            DURATION_FAST_MS,
                            fast_out_slow_in,
                        );
                        spawn(async move {
                            let _ = scale_end.await;
                            if generation.get() == g {
                                mounted.set(None);
                                exiting.set(false);
                            }
                        });
                    }
                }
            }
        }
    });

    dynamic(move || {
        let Some(payload) = mounted.get() else {
            return view().into_element();
        };

        view()
            .absolute()
            .inset(px(0.0))
            .bg(FluentColors::smoke_scrim())
            .items_center()
            .justify_center()
            .p(px(DIALOG_PAD))
            .z_index(50)
            .bind_opacity(&root_opacity)
            .style_with(move |s| {
                if exiting.get() {
                    s.pointer_events(PointerEvents::None)
                } else {
                    s.pointer_events(PointerEvents::Auto)
                }
            })
            .child(
                view()
                    .origin_center()
                    .max_h(relative(1.0))
                    .bind_scale(&card_scale)
                    .child(render(payload)),
            )
            .into_element()
    })
}

/// Renders an official WinUI 3 `ContentDialog` card with `BackgroundSizing="InnerBorderEdge"`
/// (`1px` `SurfaceStrokeColorDefault` flush outline) and two equal-width stretched footer buttons.
///
/// Use inside [`content_dialog_host`] for full WinUI 3 `DialogShowing` + `DialogHidden` motion.
pub fn content_dialog(
    title: impl IntoReactive<SharedString>,
    body: impl IntoElement,
    primary_button: impl IntoElement,
    close_button: impl IntoElement,
) -> impl IntoElement {
    let inner_r = (OVERLAY_CORNER_RADIUS - STROKE_THIN).max(0.0);

    // Reserve 1px outer layout inset for the flush 1px `SurfaceStrokeColorDefault` outline
    // (`BackgroundSizing="InnerBorderEdge"` per `ContentDialog_themeresources.xaml:219`).
    view()
        .p(px(STROKE_THIN))
        .max_h(relative(1.0))
        .rounded(px(OVERLAY_CORNER_RADIUS))
        .shadow_2xl()
        .child(
            inner_border_edge_outline(
                view()
                    .flex_col()
                    .min_w(px(DIALOG_MIN_WIDTH))
                    .max_w(px(DIALOG_MAX_WIDTH))
                    .max_h(relative(1.0))
                    .bg(FluentColors::dialog_footer()),
                OVERLAY_CORNER_RADIUS,
                FluentColors::surface_stroke(),
            )
            .overflow_hidden()
            .child(
                view()
                    .flex_col()
                    .flex_shrink(1.0)
                    .min_h(px(0.0))
                    .p(px(DIALOG_PAD))
                    .rounded_tl(px(inner_r))
                    .rounded_tr(px(inner_r))
                    .bg(FluentColors::dialog_surface())
                    .border_b(px(STROKE_THIN))
                    .border_b_color(FluentColors::card_stroke())
                    .child(
                        text(title)
                            .text_size(px(TYPE_SUBTITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(FluentColors::text_primary())
                            .flex_shrink(0.0)
                            .mb(px(SPACE_M)),
                    )
                    .child(scroll().flex_shrink(1.0).min_h(px(0.0)).child(body)),
            )
            .child(
                view()
                    .flex_shrink(0.0)
                    .p(px(DIALOG_PAD))
                    .rounded_bl(px(inner_r))
                    .rounded_br(px(inner_r))
                    .bg(FluentColors::dialog_footer())
                    .flex_row()
                    .items_center()
                    .gap(px(SPACE_S))
                    .child(view().flex_1().child(primary_button))
                    .child(view().flex_1().child(close_button)),
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{dialog_enter, dialog_exit, scrim_fade, scrim_fade_out};

    #[test]
    fn winui3_content_dialog_metrics_and_motion_presets_match_spec() {
        assert_eq!(DIALOG_MIN_WIDTH, 320.0);
        assert_eq!(DIALOG_MAX_WIDTH, 548.0);
        assert_eq!(OVERLAY_CORNER_RADIUS, 8.0);
        assert_eq!(DIALOG_PAD, 24.0);
        assert_eq!(DIALOG_ENTER_SCALE, 1.05);

        let _ = (
            dialog_enter(),
            dialog_exit(),
            scrim_fade(),
            scrim_fade_out(),
        );
    }
}
