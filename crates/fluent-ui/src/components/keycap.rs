//! Windows 11 keyboard shortcut keycap pills (`Ctrl`, `Alt`, `F8`).
//!
//! Renders `BackgroundSizing="InnerBorderEdge"` keycaps with the exact WinUI 3
//! `ControlElevationBorderBrush` (`Dark` top specular highlight / `Light` bottom bevel)
//! via [`crate::primitives::surface`].

use crate::{
    primitives::surface::{control_elevation_gradient, paint_inner_border_edge_chrome, pick_theme},
    tokens::{CONTROL_CORNER_RADIUS, FluentColors, SPACE_XS, TYPE_CAPTION, TYPE_SMALL_CAPTION},
};
use nsh_core::{
    element::{FontWeight, Painter, canvas, dark},
    geometry::{Bounds, Points, px},
    prelude::*,
};

const KEYCAP_HEIGHT: f32 = 22.0;
/// `7px` inner horizontal padding + `1px` `InnerBorderEdge` border slot on each side.
const KEYCAP_PAD_X: f32 = 8.0;

fn parse_shortcut_parts(label: &str) -> Vec<&str> {
    label
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

/// Renders a single Windows 11 keyboard shortcut keycap pill (`22px` height, `4px` radius)
/// with `ControlElevationBorderBrush` (`Dark` top bevel / `Light` bottom bevel).
pub fn keycap(label: impl IntoReactive<SharedString>) -> impl IntoElement {
    let box_size = signal((0.0_f32, 0.0_f32));

    let chrome = canvas(move || {
        let (w, h) = box_size.get();
        if w <= 2.0 || h <= 2.0 {
            return Painter::new();
        }
        let is_dark = dark();
        paint_inner_border_edge_chrome(
            Painter::new(),
            w,
            h,
            CONTROL_CORNER_RADIUS,
            pick_theme(FluentColors::keycap_bg(), is_dark),
            control_elevation_gradient(h, is_dark),
        )
    })
    .absolute()
    .inset(px(0.0))
    .pointer_events(PointerEvents::None);

    view()
        .relative()
        .h(px(KEYCAP_HEIGHT))
        .px(px(KEYCAP_PAD_X))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .items_center()
        .justify_center()
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0;
            let h = b.size.height.0;
            let (pw, ph) = box_size.get_untracked();
            if (pw - w).abs() > 0.01 || (ph - h).abs() > 0.01 {
                box_size.set((w, h));
            }
        })
        .child(chrome)
        .child(
            text(label)
                .text_size(px(TYPE_CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(FluentColors::text_primary()),
        )
}

/// Renders a `+`-separated keyboard shortcut chord (`"Ctrl + Alt + F8"`) as a horizontal row
/// of [`keycap`] pills.
pub fn shortcut_keys(label: impl AsRef<str>) -> impl IntoElement {
    let mut row = view().flex_row().items_center().gap(px(SPACE_XS));
    for (i, part) in parse_shortcut_parts(label.as_ref()).into_iter().enumerate() {
        if i > 0 {
            row = row.child(
                text("+")
                    .text_size(px(TYPE_SMALL_CAPTION))
                    .text_color(FluentColors::text_tertiary()),
            );
        }
        row = row.child(keycap(SharedString::from(part.to_owned())));
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_chord_parsing_trims_and_skips_empty_parts() {
        assert_eq!(
            parse_shortcut_parts("Ctrl+Alt+F8"),
            vec!["Ctrl", "Alt", "F8"]
        );
        assert_eq!(
            parse_shortcut_parts("  Win + Shift + S "),
            vec!["Win", "Shift", "S"]
        );
        assert_eq!(parse_shortcut_parts("F8"), vec!["F8"]);
        assert!(parse_shortcut_parts(" + ").is_empty());
    }
}
