//! Shared Direct2D surface chrome and cached `SegoeIcons.ttf` glyph primitives.
//!
//! Eliminates duplicated WinUI 3 elevation gradients, `InnerBorderEdge`/`OuterBorderEdge`
//! border-ring painting, focus-ring styling, and TrueType glyph caches across components.

pub mod segoe_glyphs;
pub mod surface;

pub use segoe_glyphs::{
    ANIMATED_CHEVRON_BOX_SIZE, ANIMATED_CHEVRON_CENTER, ANIMATED_CHEVRON_DY,
    ANIMATED_CHEVRON_SCALE, ANIMATED_CHEVRON_STROKE_WIDTH, ANIMATED_CHEVRON_X, SegoeGlyph,
    animated_chevron_up_down, paint_animated_chevron_up_down, paint_segoe_glyph,
};
pub use surface::{
    accent_elevation_gradient, control_elevation_gradient, focus_ring, inner_border_edge_frame,
    inner_border_edge_outline, paint_border_ring, paint_control_border_ring, paint_corner_chrome,
    paint_inner_border_edge_chrome, paint_inner_border_edge_fill, paint_outer_border_edge_ring,
    paint_text_control_elevation_border, paint_text_control_inner_fill, pick_theme,
    pressed_foreground_opacity, text_control_elevation_gradient,
};
