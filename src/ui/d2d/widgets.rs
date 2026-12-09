use crate::theme::ThemePalette;
use crate::ui::d2d::{
    WEIGHT_MEDIUM, WEIGHT_NORMAL, draw_text, fill_rounded_rect, rect_f, stroke_rounded_rect,
};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{D2D1_ELLIPSE, ID2D1DCRenderTarget};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING, IDWriteFactory,
};
use windows_numerics::Vector2;

/// Official WinUI 3 `SettingsCard` surface (4px corner radius, `CardBackgroundFillColorDefault`).
pub fn draw_fluent_card(
    rt: &ID2D1DCRenderTarget,
    rect: D2D_RECT_F,
    hovered: bool,
    pal: &ThemePalette,
) {
    fill_rounded_rect(
        rt,
        rect,
        4.0,
        if hovered { pal.card_bg_hover } else { pal.card_bg },
    );
    stroke_rounded_rect(rt, rect, 4.0, 1.0, pal.card_border);
}

/// Official WinUI 3 standard / accent Button (4px radius + elevation hairline).
#[allow(clippy::too_many_arguments)]
pub fn draw_fluent_button(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    rect: D2D_RECT_F,
    label: &str,
    accent: bool,
    hovered: bool,
    pal: &ThemePalette,
) {
    let bg = if accent {
        if hovered { pal.accent_hover } else { pal.accent }
    } else if hovered {
        pal.control_hover
    } else {
        pal.control_bg
    };
    let fg = if accent {
        pal.accent_text
    } else {
        pal.text_primary
    };
    fill_rounded_rect(rt, rect, 4.0, bg);
    if !accent {
        stroke_rounded_rect(rt, rect, 4.0, 1.0, pal.control_border);
        let edge_y = if pal.is_dark {
            rect.top + 0.5
        } else {
            rect.bottom - 0.5
        };
        unsafe {
            if let Ok(eb) = rt.CreateSolidColorBrush(&pal.control_elevation_edge, None) {
                rt.DrawLine(
                    Vector2 {
                        x: rect.left + 4.0,
                        y: edge_y,
                    },
                    Vector2 {
                        x: rect.right - 4.0,
                        y: edge_y,
                    },
                    &eb,
                    1.0,
                    None,
                );
            }
        }
    }
    draw_text(
        rt,
        dwrite,
        label,
        rect,
        13.0,
        if accent { WEIGHT_MEDIUM } else { WEIGHT_NORMAL },
        fg,
        DWRITE_TEXT_ALIGNMENT_CENTER,
    );
}

/// Authentic Windows 11 Quick-Settings / WinUI 3 Slider (4px track, 20px thumb, morphing inner disc).
#[allow(clippy::too_many_arguments)]
pub fn draw_fluent_slider(
    rt: &ID2D1DCRenderTarget,
    track_rect: D2D_RECT_F,
    value_0_100: u32,
    hovered: bool,
    dragging: bool,
    pal: &ThemePalette,
    fill_color_override: Option<D2D1_COLOR_F>,
) {
    let frac = (value_0_100.min(100) as f32) / 100.0;
    let cy = (track_rect.top + track_rect.bottom) * 0.5;
    let track_h = 4.0f32;
    let left = track_rect.left;
    let right = track_rect.right;
    let width = (right - left).max(1.0);
    let thumb_x = left + width * frac;
    let accent = fill_color_override.unwrap_or(pal.accent);

    // Unfilled rail
    fill_rounded_rect(
        rt,
        D2D_RECT_F {
            left,
            top: cy - track_h * 0.5,
            right,
            bottom: cy + track_h * 0.5,
        },
        track_h * 0.5,
        pal.slider_track,
    );

    // Active progress fill
    if thumb_x > left + 1.0 {
        fill_rounded_rect(
            rt,
            D2D_RECT_F {
                left,
                top: cy - track_h * 0.5,
                right: thumb_x,
                bottom: cy + track_h * 0.5,
            },
            track_h * 0.5,
            accent,
        );
    }

    // 20px outer circle, inner accent disc morphing 5.2 -> 6.8 (hover) -> 4.2 (pressed)
    let outer_r = 10.0f32;
    let inner_r = if dragging {
        4.2
    } else if hovered {
        6.8
    } else {
        5.2
    };

    unsafe {
        let shadow_col = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: if pal.is_dark { 0.36 } else { 0.12 },
        };
        if let Ok(sb) = rt.CreateSolidColorBrush(&shadow_col, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 {
                        x: thumb_x,
                        y: cy + 1.1,
                    },
                    radiusX: outer_r + 0.3,
                    radiusY: outer_r + 0.3,
                },
                &sb,
            );
        }
        if let Ok(ob) = rt.CreateSolidColorBrush(&pal.thumb_outer, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: thumb_x, y: cy },
                    radiusX: outer_r,
                    radiusY: outer_r,
                },
                &ob,
            );
        }
        if let Ok(bb) = rt.CreateSolidColorBrush(&pal.thumb_border, None) {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: thumb_x, y: cy },
                    radiusX: outer_r,
                    radiusY: outer_r,
                },
                &bb,
                1.0,
                None,
            );
        }
        if let Ok(ib) = rt.CreateSolidColorBrush(&accent, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: thumb_x, y: cy },
                    radiusX: inner_r,
                    radiusY: inner_r,
                },
                &ib,
            );
        }
    }
}

/// Official WinUI 3 ToggleSwitch (40x20 DIP) with "开" / "关" label to its left.
pub fn draw_fluent_toggle_with_label(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    toggle_rect: D2D_RECT_F,
    on: bool,
    hovered: bool,
    pal: &ThemePalette,
) {
    draw_text(
        rt,
        dwrite,
        if on { "开" } else { "关" },
        rect_f(toggle_rect.left - 34.0, toggle_rect.top - 2.0, 24.0, 24.0),
        13.5,
        WEIGHT_NORMAL,
        pal.text_primary,
        DWRITE_TEXT_ALIGNMENT_TRAILING,
    );
    draw_fluent_toggle(rt, toggle_rect, on, hovered, pal);
}

pub fn draw_fluent_toggle(
    rt: &ID2D1DCRenderTarget,
    rect: D2D_RECT_F,
    on: bool,
    hovered: bool,
    pal: &ThemePalette,
) {
    let h = rect.bottom - rect.top;
    let r = h * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    if on {
        let bg = if hovered { pal.accent_hover } else { pal.accent };
        fill_rounded_rect(rt, rect, r, bg);
    } else {
        if hovered {
            fill_rounded_rect(rt, rect, r, pal.subtle_hover);
        }
        stroke_rounded_rect(rt, rect, r, 1.0, pal.control_strong_border);
    }

    let knob_r = if hovered { 6.8 } else { 6.0 };
    let knob_x = if on {
        rect.right - r
    } else {
        rect.left + r
    };
    let knob_col = if on {
        pal.accent_text
    } else {
        pal.control_strong_border
    };
    unsafe {
        if let Ok(b) = rt.CreateSolidColorBrush(&knob_col, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: knob_x, y: cy },
                    radiusX: knob_r,
                    radiusY: knob_r,
                },
                &b,
            );
        }
    }
}
