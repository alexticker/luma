//! Direct2D surface chrome, elevation borders, `InnerBorderEdge`/`OuterBorderEdge` compositing,
//! and standard WinUI 3 keyboard focus visual helpers shared across all components.

use crate::tokens::{
    color::FluentColors,
    shape::{CONTROL_CORNER_RADIUS, STROKE_THICK, STROKE_THIN},
};
use nsh_core::{
    canvas::{CanvasGradient, FillRule},
    color::Hsla,
    element::{AdaptiveColor, CanvasPaint, Painter, color as resolve_color},
    geometry::{Bounds, Corners, Point, Points, Size, percentage, px},
    prelude::*,
};

/// Picks the Light or Dark `Hsla` branch of an [`AdaptiveColor`].
#[inline]
pub const fn pick_theme(color: AdaptiveColor, is_dark: bool) -> Hsla {
    if is_dark { color.dark } else { color.light }
}

/// Official WinUI 3 pressed foreground opacity multiplier for arbitrary icon/content children:
/// - Standard/Unchecked: `TextFillColorSecondary / TextFillColorPrimary`
///   (`0x9E / 0xE4 = 0.693` Light, `0xC5 / 0xFF = 0.773` Dark).
/// - Accent/Checked: `TextOnAccentFillColorSecondary / TextOnAccentFillColorPrimary`
///   (`0xB3 / 0xFF = 0.702` Light, `0x80 / 0xFF = 0.502` Dark).
#[inline]
pub fn pressed_foreground_opacity(is_accent: bool, is_dark: bool) -> f32 {
    match (is_accent, is_dark) {
        (false, false) => 0x9E as f32 / 0xE4 as f32,
        (false, true) => 0xC5 as f32 / 0xFF as f32,
        (true, false) => 0xB3 as f32 / 0xFF as f32,
        (true, true) => 0x80 as f32 / 0xFF as f32,
    }
}

// ── Elevation Border Brushes (`Common_themeresources_any.xaml`) ──────────────

/// Exact WinUI 3 `ControlElevationBorderBrush` (`Common_themeresources_any.xaml` lines 173 & 366):
/// - Light (`ScaleY="-1"`): bottom `1px` `ControlStrokeColorSecondary` (`#29000000`),
///   fading over `3px` from bottom into `ControlStrokeColorDefault` (`#0F000000`).
/// - Dark (unflipped): top `1px` `ControlStrokeColorSecondary` (`#18FFFFFF`),
///   fading over `3px` from top into `ControlStrokeColorDefault` (`#12FFFFFF`).
pub fn control_elevation_gradient(h: f32, is_dark: bool) -> CanvasGradient {
    let secondary = pick_theme(FluentColors::control_stroke_secondary(), is_dark);
    let default = pick_theme(FluentColors::control_stroke_default(), is_dark);
    let (start_y, end_y) = if is_dark {
        (0.0, 3.0_f32.min(h))
    } else {
        (h, (h - 3.0).max(0.0))
    };
    CanvasGradient::linear(
        Point::new(px(0.0), px(start_y)),
        Point::new(px(0.0), px(end_y)),
    )
    .add_color_stop(percentage(0.0), secondary)
    .add_color_stop(percentage(0.33), secondary)
    .add_color_stop(percentage(1.0), default)
}

/// Exact WinUI 3 `AccentControlElevationBorderBrush` (`Common_themeresources_any.xaml` lines 185 & 380):
/// Flipped (`ScaleY="-1"`) in BOTH Light & Dark modes: bottom `1px`
/// `ControlStrokeColorOnAccentSecondary` (`#66000000` Light / `#23000000` Dark),
/// fading over `3px` from bottom into `ControlStrokeColorOnAccentDefault` (`#14FFFFFF`).
pub fn accent_elevation_gradient(h: f32, is_dark: bool) -> CanvasGradient {
    let secondary = pick_theme(FluentColors::control_stroke_on_accent_secondary(), is_dark);
    let default = pick_theme(FluentColors::control_stroke_on_accent(), is_dark);
    CanvasGradient::linear(
        Point::new(px(0.0), px(h)),
        Point::new(px(0.0), px((h - 3.0).max(0.0))),
    )
    .add_color_stop(percentage(0.0), secondary)
    .add_color_stop(percentage(0.33), secondary)
    .add_color_stop(percentage(1.0), default)
}

/// Exact WinUI 3 resting `TextControlElevationBorderBrush` (`TextBox_themeresources.xaml`):
/// bottom-up `2px` linear gradient (`y = h` → `h - 2`) with `ControlStrongStrokeColorDefault`
/// at `0.0..=0.5` fading into `ControlStrokeColorDefault` at `1.0`.
pub fn text_control_elevation_gradient(h: f32, is_dark: bool) -> CanvasGradient {
    let bottom = pick_theme(FluentColors::control_strong_stroke(), is_dark);
    let top = pick_theme(FluentColors::control_stroke_default(), is_dark);
    CanvasGradient::linear(
        Point::new(px(0.0), px(h)),
        Point::new(px(0.0), px((h - 2.0).max(0.0))),
    )
    .add_color_stop(percentage(0.0), bottom)
    .add_color_stop(percentage(0.5), bottom)
    .add_color_stop(percentage(1.0), top)
}

// ── Direct2D Border Ring & Inner/Outer Border Edge Chrome ────────────────────

/// Paints a `1px` `EvenOdd` rounded border ring (`radius` outer, `radius - 1` inner) using the
/// supplied solid color or [`CanvasGradient`].
pub fn paint_border_ring(
    painter: Painter,
    w: f32,
    h: f32,
    radius: f32,
    paint: impl Into<CanvasPaint>,
) -> Painter {
    let outer = Bounds::new(Point::new(px(0.0), px(0.0)), Size::new(px(w), px(h)));
    let inner = Bounds::new(
        Point::new(px(1.0), px(1.0)),
        Size::new(px((w - 2.0).max(0.0)), px((h - 2.0).max(0.0))),
    );
    painter
        .begin_path()
        .round_rect(outer, px(radius))
        .round_rect(inner, px((radius - 1.0).max(0.0)))
        .fill_style(paint)
        .fill_with(FillRule::EvenOdd)
}

/// Paints a `1px` `EvenOdd` rounded border ring using `CONTROL_CORNER_RADIUS` (`4px`).
#[inline]
pub fn paint_control_border_ring(
    painter: Painter,
    w: f32,
    h: f32,
    paint: impl Into<CanvasPaint>,
) -> Painter {
    paint_border_ring(painter, w, h, CONTROL_CORNER_RADIUS, paint)
}

/// Paints WinUI 3 `BackgroundSizing="InnerBorderEdge"` interior fill strictly inside the `1px`
/// border (`[1..w-1, 1..h-1]`, concentric radius `radius - 1`) so translucent borders never
/// double-composite over the interior fill and fractional DPI produces zero seam.
pub fn paint_inner_border_edge_fill(
    painter: Painter,
    w: f32,
    h: f32,
    radius: f32,
    fill: impl Into<CanvasPaint>,
) -> Painter {
    let inner = Bounds::new(
        Point::new(px(1.0), px(1.0)),
        Size::new(px((w - 2.0).max(0.0)), px((h - 2.0).max(0.0))),
    );
    painter
        .begin_path()
        .round_rect(inner, px((radius - 1.0).max(0.0)))
        .fill_style(fill)
        .fill()
}

/// Paints a complete `BackgroundSizing="InnerBorderEdge"` control surface (interior fill +
/// `1px` `EvenOdd` border ring) in a single Direct2D canvas pass.
pub fn paint_inner_border_edge_chrome(
    painter: Painter,
    w: f32,
    h: f32,
    radius: f32,
    fill: impl Into<CanvasPaint>,
    border: impl Into<CanvasPaint>,
) -> Painter {
    let p = paint_inner_border_edge_fill(painter, w, h, radius, fill);
    paint_border_ring(p, w, h, radius, border)
}

/// Paints a `BackgroundSizing="OuterBorderEdge"` `1px` `EvenOdd` border ring composited over
/// a full-bleed control background (e.g. Accent / Destructive `Button`, Checked `ToggleButton`).
#[inline]
pub fn paint_outer_border_edge_ring(
    painter: Painter,
    w: f32,
    h: f32,
    radius: f32,
    border: impl Into<CanvasPaint>,
) -> Painter {
    paint_border_ring(painter, w, h, radius, border)
}

/// Paints `TextControl` (`TextBox` / `NumberBox`) `InnerBorderEdge` interior fill, reserving
/// `1px` bottom at rest or `2px` bottom when focused so the accent focus bar never overlaps fill.
pub fn paint_text_control_inner_fill(
    painter: Painter,
    w: f32,
    h: f32,
    radius: f32,
    focused: bool,
    fill: Hsla,
) -> Painter {
    let bottom_h = if focused { 2.0_f32 } else { 1.0_f32 };
    let inner_r = (radius - 1.0).max(0.0);
    painter
        .begin_path()
        .round_rect(
            Bounds::new(
                Point::new(px(1.0), px(1.0)),
                Size::new(px((w - 2.0).max(0.0)), px((h - 1.0 - bottom_h).max(0.0))),
            ),
            px(inner_r),
        )
        .fill_color(fill)
        .fill()
}

/// Paints the exact WinUI 3 `TextControlElevationBorderBrush` (unfocused `2px` bottom gradient)
/// or `TextControlElevationBorderFocusedBrush` (focused `2px` solid accent bottom bevel +
/// `1px` `ControlStrokeColorDefault` top/sides).
pub fn paint_text_control_elevation_border(
    painter: Painter,
    w: f32,
    h: f32,
    radius: f32,
    focused: bool,
    is_dark: bool,
) -> Painter {
    let bottom_h = if focused { 2.0_f32 } else { 1.0_f32 };
    let inner_r = (radius - 1.0).max(0.0);
    let p = painter
        .begin_path()
        .round_rect(
            Bounds::new(Point::new(px(0.0), px(0.0)), Size::new(px(w), px(h))),
            px(radius),
        )
        .round_rect(
            Bounds::new(
                Point::new(px(1.0), px(1.0)),
                Size::new(px((w - 2.0).max(0.0)), px((h - 1.0 - bottom_h).max(0.0))),
            ),
            px(inner_r),
        );

    if focused {
        let top_col = pick_theme(FluentColors::control_stroke_default(), is_dark);
        let bot_col = resolve_color(FluentColors::accent_default());
        p.clip_with(FillRule::EvenOdd)
            .fill_color(top_col)
            .fill_rect(0.0, 0.0, w, (h - bottom_h).max(0.0))
            .fill_color(bot_col)
            .fill_rect(0.0, (h - bottom_h).max(0.0), w, bottom_h)
    } else {
        p.fill_style(text_control_elevation_gradient(h, is_dark))
            .fill_with(FillRule::EvenOdd)
    }
}

/// Paints an asymmetric `BackgroundSizing="InnerBorderEdge"` surface (such as `NavigationView`
/// `content_surface` with `8px` top-left corner and `1,1,0,0` top/left border).
#[allow(clippy::too_many_arguments)]
pub fn paint_corner_chrome(
    painter: Painter,
    w: f32,
    h: f32,
    outer_radii: Corners<Points>,
    inset_top: f32,
    inset_left: f32,
    inset_right: f32,
    inset_bottom: f32,
    fill: Hsla,
    stroke: Hsla,
) -> Painter {
    let outer_rect = Bounds::new(Point::new(px(0.0), px(0.0)), Size::new(px(w), px(h)));
    let inner_rect = Bounds::new(
        Point::new(px(inset_left), px(inset_top)),
        Size::new(
            px((w - inset_left - inset_right).max(0.0)),
            px((h - inset_top - inset_bottom).max(0.0)),
        ),
    );
    let inner_radii = Corners {
        top_left: px((outer_radii.top_left.0 - inset_top.max(inset_left)).max(0.0)),
        top_right: px((outer_radii.top_right.0 - inset_top.max(inset_right)).max(0.0)),
        bottom_right: px((outer_radii.bottom_right.0 - inset_bottom.max(inset_right)).max(0.0)),
        bottom_left: px((outer_radii.bottom_left.0 - inset_bottom.max(inset_left)).max(0.0)),
    };

    painter
        .begin_path()
        .round_rect_corners(inner_rect, inner_radii)
        .fill_color(fill)
        .fill()
        .begin_path()
        .round_rect_corners(outer_rect, outer_radii)
        .round_rect_corners(inner_rect, inner_radii)
        .fill_color(stroke)
        .fill_with(FillRule::EvenOdd)
}

// ── Flush Pixel-Snapped `outline(1)` & Focus Ring Style Helpers ──────────────

/// Applies flush pixel-snapped `1px` `InnerBorderEdge` border styling (`rounded(radius - 1)` +
/// `outline(1)` with `outline_offset(0)`). Pair with a `1px` outer layout inset (`p(1)` / `m(1)`)
/// so translucent borders composite cleanly over the parent surface with zero DPI seam.
pub fn inner_border_edge_outline<S: Styled>(style: S, radius: f32, stroke: AdaptiveColor) -> S {
    style
        .rounded(px((radius - 1.0).max(0.0)))
        .outline(px(STROKE_THIN))
        .outline_color(stroke)
        .outline_offset(px(0.0))
}

/// Builds a [`View`] styled with `InnerBorderEdge` background fill and flush `1px` `outline(1)`.
/// Host inside a `p(px(1.0))` wrapper (or add `.m(px(1.0))`) to reserve the `1px` outer border slot.
pub fn inner_border_edge_frame(radius: f32, bg: AdaptiveColor, stroke: AdaptiveColor) -> View {
    inner_border_edge_outline(view().bg(bg), radius, stroke)
}

/// Standard WinUI 3 keyboard focus visual (`FocusStrokeColorOuter` `2px` +
/// `FocusStrokeColorInner` `1px` offset). Pass directly to `.focus_visible(focus_ring)` or
/// `.group_focus_visible(focus_ring)`.
pub fn focus_ring<S: Styled>(style: S) -> S {
    style
        .ring(px(STROKE_THICK))
        .ring_color(FluentColors::focus_stroke_outer())
        .ring_offset(px(STROKE_THIN))
        .ring_offset_color(FluentColors::focus_stroke_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::canvas::GradientShape;

    #[test]
    fn elevation_gradient_orientations_match_winui3_xaml() {
        // Light ControlElevationBorderBrush: bottom bevel (y = h -> h - 3)
        let light = control_elevation_gradient(32.0, false);
        assert_eq!(
            light.shape,
            GradientShape::Linear {
                start: Point::new(px(0.0), px(32.0)),
                end: Point::new(px(0.0), px(29.0)),
            }
        );

        // Dark ControlElevationBorderBrush: top specular highlight (y = 0 -> 3)
        let dark = control_elevation_gradient(32.0, true);
        assert_eq!(
            dark.shape,
            GradientShape::Linear {
                start: Point::new(px(0.0), px(0.0)),
                end: Point::new(px(0.0), px(3.0)),
            }
        );

        // AccentControlElevationBorderBrush: bottom bevel in BOTH Light & Dark
        let accent_light = accent_elevation_gradient(32.0, false);
        let accent_dark = accent_elevation_gradient(32.0, true);
        assert_eq!(accent_light.shape, light.shape);
        assert_eq!(accent_dark.shape, light.shape);

        // TextControlElevationBorderBrush: 2px bottom bevel (y = h -> h - 2)
        let text_grad = text_control_elevation_gradient(32.0, false);
        assert_eq!(
            text_grad.shape,
            GradientShape::Linear {
                start: Point::new(px(0.0), px(32.0)),
                end: Point::new(px(0.0), px(30.0)),
            }
        );
    }

    #[test]
    fn pressed_foreground_opacity_matches_winui3_ratios() {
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
    }

    #[test]
    fn focus_ring_and_inner_border_edge_helpers_compose_cleanly() {
        let _v = view()
            .focus_visible(focus_ring)
            .group_focus_visible(focus_ring);
        let _button_typecheck = || nsh_base::button().focus_visible(focus_ring);
        let _f = inner_border_edge_frame(
            CONTROL_CORNER_RADIUS,
            FluentColors::card_default(),
            FluentColors::card_stroke(),
        );
    }
}
