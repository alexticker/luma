//! Single cached registry of exact Windows 11 `SegoeIcons.ttf` (`Segoe Fluent Icons`)
//! TrueType SVG glyph outlines plus the symmetric `16×16` Direct2D rotating chevron renderer.
//!
//! Every outline is parsed at most once via [`OnceLock<Path>`] and rendered through Direct2D
//! with zero font-hinting drift or cross-DPI subpixel jitter.

use nsh_core::{
    canvas::{FillRule, LineCap, LineJoin, Path, svg_path},
    color::Hsla,
    element::{AdaptiveColor, AnimatedValue, Painter, canvas, color as resolve_color},
    geometry::px,
    prelude::*,
};
use std::sync::OnceLock;

/// Exact Windows 11 `SegoeIcons.ttf` (`upem = 2048`, `ascender = 2048`, `descender = 0`)
/// glyph outlines shared across WinUI 3 controls (`NumberBox`, `ComboBox`, `InfoBar`, etc.).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum SegoeGlyph {
    /// `U+EC8F` — `NumberBox` compact `PopupIndicator` (`12×12` em-box, `9×12` ink).
    PopupIndicator = 0,
    /// `U+E70E` — `ChevronUp` (`16×16` em-box, `12×6.5` ink).
    ChevronUp,
    /// `U+E70D` — `ChevronDown` (`16×16` em-box, `12×6.5` ink; `ComboBox` & `NumberBox`).
    ChevronDown,
    /// `U+E894` — `Cancel` / `TextBox` `DeleteButton` (`12×12` em-box, `8.25×8.25` ink).
    Delete,
    /// `U+F136` — `StatusCircleOuter` (`16×16` em-box, `15×15` circle at `(0, 1)`).
    StatusCircle,
    /// `U+F13C` — `StatusCircleExclamation` (`16×16` em-box, `InfoBar` Warning glyph).
    StatusWarning,
    /// `U+F13D` — `StatusCircleErrorX` (`16×16` em-box, `InfoBar` Error glyph).
    StatusError,
    /// `U+F13E` — `StatusCircleCheckmark` (`16×16` em-box, `InfoBar` Success glyph).
    StatusSuccess,
    /// `U+F13F` — `StatusCircleInfo` (`16×16` em-box, `InfoBar` Informational glyph).
    StatusInfo,
}

const GLYPH_COUNT: usize = 9;

const GLYPH_U_EC8F: &str = "M1.5 4.5C1.5 4.398 1.537 4.311 1.611 4.236L5.707 0.123C5.789 0.041 5.887 0 6 0C6.113 0 6.211 0.041 6.293 0.123L10.389 4.236C10.463 4.311 10.5 4.398 10.5 4.5C10.5 4.602 10.463 4.689 10.389 4.764C10.314 4.838 10.227 4.875 10.125 4.875C10.023 4.875 9.936 4.838 9.861 4.764L6 0.891L2.139 4.764C2.064 4.838 1.977 4.875 1.875 4.875C1.773 4.875 1.686 4.838 1.611 4.764C1.537 4.689 1.5 4.602 1.5 4.5ZM1.5 7.5C1.5 7.398 1.537 7.311 1.611 7.236C1.686 7.162 1.773 7.125 1.875 7.125C1.977 7.125 2.064 7.162 2.139 7.236L6 11.109L9.861 7.236C9.936 7.162 10.023 7.125 10.125 7.125C10.227 7.125 10.314 7.162 10.389 7.236C10.463 7.311 10.5 7.398 10.5 7.5C10.5 7.602 10.463 7.689 10.389 7.764L6.293 11.877C6.211 11.959 6.113 12 6 12C5.887 12 5.789 11.959 5.707 11.877L1.611 7.764C1.537 7.689 1.5 7.602 1.5 7.5Z";
const GLYPH_U_E70E: &str = "M2 10.5C2 10.365 2.049 10.247 2.148 10.148L7.648 4.648C7.747 4.549 7.865 4.5 8 4.5C8.135 4.5 8.253 4.549 8.352 4.648L13.852 10.148C13.951 10.247 14 10.365 14 10.5C14 10.635 13.951 10.753 13.852 10.852C13.753 10.951 13.635 11 13.5 11C13.365 11 13.247 10.951 13.148 10.852L8 5.711L2.852 10.852C2.753 10.951 2.635 11 2.5 11C2.365 11 2.247 10.951 2.148 10.852C2.049 10.753 2 10.635 2 10.5Z";
const GLYPH_U_E70D: &str = "M2 5.5C2 5.365 2.049 5.247 2.148 5.148C2.247 5.049 2.365 5 2.5 5C2.635 5 2.753 5.049 2.852 5.148L8 10.289L13.148 5.148C13.247 5.049 13.365 5 13.5 5C13.635 5 13.753 5.049 13.852 5.148C13.951 5.247 14 5.365 14 5.5C14 5.635 13.951 5.753 13.852 5.852L8.352 11.352C8.253 11.451 8.135 11.5 8 11.5C7.865 11.5 7.747 11.451 7.648 11.352L2.148 5.852C2.049 5.753 2 5.635 2 5.5Z";
const GLYPH_U_E894: &str = "M6.152 5.625L9.639 9.111C9.713 9.186 9.75 9.273 9.75 9.375C9.75 9.477 9.713 9.564 9.639 9.639C9.564 9.713 9.477 9.75 9.375 9.75C9.273 9.75 9.186 9.713 9.111 9.639L5.625 6.152L2.139 9.639C2.064 9.713 1.977 9.75 1.875 9.75C1.773 9.75 1.686 9.713 1.611 9.639C1.537 9.564 1.5 9.477 1.5 9.375C1.5 9.273 1.537 9.186 1.611 9.111L5.098 5.625L1.611 2.139C1.537 2.064 1.5 1.977 1.5 1.875C1.5 1.773 1.537 1.686 1.611 1.611C1.686 1.537 1.773 1.5 1.875 1.5C1.977 1.5 2.064 1.537 2.139 1.611L5.625 5.098L9.111 1.611C9.186 1.537 9.273 1.5 9.375 1.5C9.477 1.5 9.564 1.537 9.639 1.611C9.713 1.686 9.75 1.773 9.75 1.875C9.75 1.977 9.713 2.064 9.639 2.139Z";
const GLYPH_U_F136: &str = "M7.5 1A7.5 7.5 0 1 1 7.5 16A7.5 7.5 0 1 1 7.5 1Z";
const GLYPH_U_F13C: &str = "M7 8.5L7 6C7 5.865 7.049 5.747 7.148 5.648C7.247 5.549 7.365 5.5 7.5 5.5C7.635 5.5 7.753 5.549 7.852 5.648C7.951 5.747 8 5.865 8 6L8 8.5C8 8.635 7.951 8.753 7.852 8.852C7.753 8.951 7.635 9 7.5 9C7.365 9 7.247 8.951 7.148 8.852C7.049 8.753 7 8.635 7 8.5ZM6.75 11.25C6.75 11.042 6.823 10.865 6.969 10.719C7.115 10.573 7.292 10.5 7.5 10.5C7.708 10.5 7.885 10.573 8.031 10.719C8.177 10.865 8.25 11.042 8.25 11.25C8.25 11.458 8.177 11.635 8.031 11.781C7.885 11.927 7.708 12 7.5 12C7.292 12 7.115 11.927 6.969 11.781C6.823 11.635 6.75 11.458 6.75 11.25Z";
const GLYPH_U_F13D: &str = "M7.5 9.203L5.852 10.852C5.753 10.951 5.635 11 5.5 11C5.365 11 5.247 10.951 5.148 10.852C5.049 10.753 5 10.635 5 10.5C5 10.365 5.049 10.247 5.148 10.148L6.797 8.5L5.148 6.852C5.049 6.753 5 6.635 5 6.5C5 6.365 5.049 6.247 5.148 6.148C5.247 6.049 5.365 6 5.5 6C5.635 6 5.753 6.049 5.852 6.148L7.5 7.789L9.148 6.148C9.247 6.049 9.365 6 9.5 6C9.635 6 9.753 6.049 9.852 6.148C9.951 6.247 10 6.365 10 6.5C10 6.635 9.951 6.753 9.852 6.852L8.211 8.5L9.852 10.148C9.951 10.247 10 10.365 10 10.5C10 10.635 9.951 10.753 9.852 10.852C9.753 10.951 9.635 11 9.5 11C9.365 11 9.247 10.951 9.148 10.852Z";
const GLYPH_U_F13E: &str = "M4 8.5C4 8.365 4.049 8.247 4.148 8.148C4.247 8.049 4.365 8 4.5 8C4.635 8 4.753 8.049 4.852 8.148L6.5 9.789L10.148 6.148C10.247 6.049 10.365 6 10.5 6C10.635 6 10.753 6.049 10.852 6.148C10.951 6.247 11 6.365 11 6.5C11 6.635 10.951 6.753 10.852 6.852L6.852 10.852C6.753 10.951 6.635 11 6.5 11C6.365 11 6.247 10.951 6.148 10.852L4.148 8.852C4.049 8.753 4 8.635 4 8.5Z";
const GLYPH_U_F13F: &str = "M6.75 5.75C6.75 5.542 6.823 5.365 6.969 5.219C7.115 5.073 7.292 5 7.5 5C7.708 5 7.885 5.073 8.031 5.219C8.177 5.365 8.25 5.542 8.25 5.75C8.25 5.958 8.177 6.135 8.031 6.281C7.885 6.427 7.708 6.5 7.5 6.5C7.292 6.5 7.115 6.427 6.969 6.281C6.823 6.135 6.75 5.958 6.75 5.75ZM7 11L7 8.5C7 8.365 7.049 8.247 7.148 8.148C7.247 8.049 7.365 8 7.5 8C7.635 8 7.753 8.049 7.852 8.148C7.951 8.247 8 8.365 8 8.5L8 11C8 11.135 7.951 11.253 7.852 11.352C7.753 11.451 7.635 11.5 7.5 11.5C7.365 11.5 7.247 11.451 7.148 11.352C7.049 11.253 7 11.135 7 11Z";

impl SegoeGlyph {
    /// All registered `SegoeIcons.ttf` glyph variants.
    pub const ALL: [Self; GLYPH_COUNT] = [
        Self::PopupIndicator,
        Self::ChevronUp,
        Self::ChevronDown,
        Self::Delete,
        Self::StatusCircle,
        Self::StatusWarning,
        Self::StatusError,
        Self::StatusSuccess,
        Self::StatusInfo,
    ];

    /// Unicode PUA codepoint in `SegoeIcons.ttf`.
    pub const fn codepoint(self) -> char {
        match self {
            Self::PopupIndicator => '\u{EC8F}',
            Self::ChevronUp => '\u{E70E}',
            Self::ChevronDown => '\u{E70D}',
            Self::Delete => '\u{E894}',
            Self::StatusCircle => '\u{F136}',
            Self::StatusWarning => '\u{F13C}',
            Self::StatusError => '\u{F13D}',
            Self::StatusSuccess => '\u{F13E}',
            Self::StatusInfo => '\u{F13F}',
        }
    }

    /// Native em-box size in DIPs (`12.0` for `PopupIndicator`/`Delete`, `16.0` for others).
    pub const fn em_box(self) -> f32 {
        match self {
            Self::PopupIndicator | Self::Delete => 12.0,
            Self::ChevronUp
            | Self::ChevronDown
            | Self::StatusCircle
            | Self::StatusWarning
            | Self::StatusError
            | Self::StatusSuccess
            | Self::StatusInfo => 16.0,
        }
    }

    /// Raw SVG path string in `0..em_box()` coordinates.
    pub const fn svg_path_data(self) -> &'static str {
        match self {
            Self::PopupIndicator => GLYPH_U_EC8F,
            Self::ChevronUp => GLYPH_U_E70E,
            Self::ChevronDown => GLYPH_U_E70D,
            Self::Delete => GLYPH_U_E894,
            Self::StatusCircle => GLYPH_U_F136,
            Self::StatusWarning => GLYPH_U_F13C,
            Self::StatusError => GLYPH_U_F13D,
            Self::StatusSuccess => GLYPH_U_F13E,
            Self::StatusInfo => GLYPH_U_F13F,
        }
    }

    /// Returns the lazily parsed, process-wide cached Direct2D [`Path`] for this glyph.
    pub fn path(self) -> &'static Path {
        static CACHE: [OnceLock<Path>; GLYPH_COUNT] = [const { OnceLock::new() }; GLYPH_COUNT];
        CACHE[self as usize].get_or_init(|| svg_path(self.svg_path_data()))
    }
}

/// Paints a cached [`SegoeGlyph`] scaled cleanly from its native [`SegoeGlyph::em_box`] to
/// `size × size` DIPs in `ink`.
pub fn paint_segoe_glyph(glyph: SegoeGlyph, size: f32, ink: Hsla) -> Painter {
    let scale = size / glyph.em_box();
    let p = if (scale - 1.0).abs() > 1e-4 {
        Painter::new().scale(scale, scale)
    } else {
        Painter::new()
    };
    p.fill_color(ink).fill_path(glyph.path(), FillRule::NonZero)
}

// ── Symmetric `16×16` Rotating Chevron ───────────────────────────────────────

/// Symmetric centered `16×16` chevron matching WinUI 3's `10.67×6.00dip` visual mass and
/// `4/3` DIP (`1.333dip`) rounded stroke around the exact geometric center `(8.0, 8.0)`.
///
/// Symmetry (`±dx = 3.5 × 4/3`, `±dy = 1.75 × 4/3`) guarantees zero center drift or wobble
/// during `0° ↔ 180°` rotation, and its maximum vertex radius plus half-stroke (`5.88dip`)
/// stays comfortably inside the `8.0dip` half-box at every angle with zero clipping.
pub const ANIMATED_CHEVRON_BOX_SIZE: f32 = 16.0;
pub const ANIMATED_CHEVRON_SCALE: f32 = 4.0 / 3.0;
pub const ANIMATED_CHEVRON_CENTER: f32 = ANIMATED_CHEVRON_BOX_SIZE * 0.5;
pub const ANIMATED_CHEVRON_STROKE_WIDTH: f32 = 4.0 / 3.0;
pub const ANIMATED_CHEVRON_HALF_WIDTH: f32 = 3.5 * ANIMATED_CHEVRON_SCALE;
pub const ANIMATED_CHEVRON_HALF_HEIGHT: f32 = 1.75 * ANIMATED_CHEVRON_SCALE;
pub const ANIMATED_CHEVRON_X: [f32; 3] = [
    ANIMATED_CHEVRON_CENTER - ANIMATED_CHEVRON_HALF_WIDTH,
    ANIMATED_CHEVRON_CENTER,
    ANIMATED_CHEVRON_CENTER + ANIMATED_CHEVRON_HALF_WIDTH,
];
pub const ANIMATED_CHEVRON_DY: [f32; 3] = [
    -ANIMATED_CHEVRON_HALF_HEIGHT,
    ANIMATED_CHEVRON_HALF_HEIGHT,
    -ANIMATED_CHEVRON_HALF_HEIGHT,
];

/// Paints the symmetric `16×16` chevron rotated clockwise around `(8.0, 8.0)` by `angle_rad`
/// radians (`0.0` = collapsed pointing down `v`, `std::f32::consts::PI` = expanded pointing
/// up `^`). Direct2D transforms the vector polyline directly for crisp antialiasing at every
/// intermediate angle with zero raster blur or center wobble.
pub fn paint_animated_chevron_up_down(ink: Hsla, angle_rad: f32) -> Painter {
    Painter::new()
        .translate(px(ANIMATED_CHEVRON_CENTER), px(ANIMATED_CHEVRON_CENTER))
        .rotate(angle_rad)
        .stroke_color(ink)
        .line_width(px(ANIMATED_CHEVRON_STROKE_WIDTH))
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round)
        .begin_path()
        .move_to(px(-ANIMATED_CHEVRON_HALF_WIDTH), px(ANIMATED_CHEVRON_DY[0]))
        .line_to(px(0.0), px(ANIMATED_CHEVRON_DY[1]))
        .line_to(px(ANIMATED_CHEVRON_HALF_WIDTH), px(ANIMATED_CHEVRON_DY[2]))
        .stroke()
}

/// GPU-driven `16×16` canvas hosting the symmetric chevron rotating smoothly `0° ↔ 180°`
/// (`chevron_angle: 0.0 ↔ std::f32::consts::PI` radians) around its exact center `(8.0, 8.0)`.
pub fn animated_chevron_up_down(
    chevron_angle: AnimatedValue,
    color: AdaptiveColor,
) -> impl IntoElement {
    canvas(move || {
        let ink = resolve_color(color);
        Painter::new()
            .translate(px(ANIMATED_CHEVRON_CENTER), px(ANIMATED_CHEVRON_CENTER))
            .rotate(&chevron_angle)
            .stroke_color(ink)
            .line_width(px(ANIMATED_CHEVRON_STROKE_WIDTH))
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path()
            .move_to(px(-ANIMATED_CHEVRON_HALF_WIDTH), px(ANIMATED_CHEVRON_DY[0]))
            .line_to(px(0.0), px(ANIMATED_CHEVRON_DY[1]))
            .line_to(px(ANIMATED_CHEVRON_HALF_WIDTH), px(ANIMATED_CHEVRON_DY[2]))
            .stroke()
    })
    .w(px(ANIMATED_CHEVRON_BOX_SIZE))
    .h(px(ANIMATED_CHEVRON_BOX_SIZE))
    .pointer_events(PointerEvents::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_segoe_glyph_paths_parse_cleanly() {
        assert_eq!(SegoeGlyph::ALL.len(), GLYPH_COUNT);
        for glyph in SegoeGlyph::ALL {
            assert!(!glyph.svg_path_data().is_empty());
            assert!(glyph.em_box() > 0.0);
            let _ = glyph.path();
            let _ = paint_segoe_glyph(glyph, glyph.em_box(), Hsla::default());
        }
    }

    #[test]
    fn segoe_glyph_codepoints_match_winui3() {
        assert_eq!(SegoeGlyph::PopupIndicator.codepoint(), '\u{EC8F}');
        assert_eq!(SegoeGlyph::ChevronUp.codepoint(), '\u{E70E}');
        assert_eq!(SegoeGlyph::ChevronDown.codepoint(), '\u{E70D}');
        assert_eq!(SegoeGlyph::Delete.codepoint(), '\u{E894}');
        assert_eq!(SegoeGlyph::StatusCircle.codepoint(), '\u{F136}');
        assert_eq!(SegoeGlyph::StatusWarning.codepoint(), '\u{F13C}');
        assert_eq!(SegoeGlyph::StatusError.codepoint(), '\u{F13D}');
        assert_eq!(SegoeGlyph::StatusSuccess.codepoint(), '\u{F13E}');
        assert_eq!(SegoeGlyph::StatusInfo.codepoint(), '\u{F13F}');
    }

    #[test]
    fn animated_chevron_geometry_is_symmetric_and_rotation_safe() {
        let w = (ANIMATED_CHEVRON_X[2] - ANIMATED_CHEVRON_X[0]) + ANIMATED_CHEVRON_STROKE_WIDTH;
        let h = (ANIMATED_CHEVRON_DY[1] - ANIMATED_CHEVRON_DY[0]) + ANIMATED_CHEVRON_STROKE_WIDTH;
        assert!((w - 10.67).abs() < 0.02);
        assert!((h - 6.00).abs() < 1e-4);

        // Exact symmetry around `(8.0, 8.0)` guarantees zero center drift when rotating 0° <-> 180°.
        assert_eq!(ANIMATED_CHEVRON_X[1], ANIMATED_CHEVRON_CENTER);
        assert!(
            ((ANIMATED_CHEVRON_X[0] + ANIMATED_CHEVRON_X[2]) * 0.5 - ANIMATED_CHEVRON_CENTER).abs()
                < 1e-6
        );
        assert_eq!(ANIMATED_CHEVRON_DY[0], ANIMATED_CHEVRON_DY[2]);
        assert_eq!(ANIMATED_CHEVRON_DY[0], -ANIMATED_CHEVRON_DY[1]);
        const { assert!(ANIMATED_CHEVRON_DY[1] > 0.0) };

        // Swept radius including round caps stays strictly inside the `16×16` box at every angle.
        let max_radius = ANIMATED_CHEVRON_HALF_WIDTH.hypot(ANIMATED_CHEVRON_HALF_HEIGHT)
            + ANIMATED_CHEVRON_STROKE_WIDTH * 0.5;
        assert!(max_radius < ANIMATED_CHEVRON_CENTER);

        let _ = paint_animated_chevron_up_down(Hsla::default(), 0.0);
        let _ = paint_animated_chevron_up_down(Hsla::default(), std::f32::consts::FRAC_PI_2);
        let _ = paint_animated_chevron_up_down(Hsla::default(), std::f32::consts::PI);
    }
}
