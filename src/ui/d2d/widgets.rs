use crate::theme::ThemePalette;
use crate::ui::d2d::{
    WEIGHT_MEDIUM, WEIGHT_NORMAL, draw_text, fill_rounded_rect, rect_f, stroke_rounded_rect,
};
use crate::ui::vsync::{lerp, lerp_color};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{D2D1_ELLIPSE, ID2D1DCRenderTarget};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING, IDWriteFactory,
};
use windows_numerics::Vector2;

/// Official WinUI 3 `SettingsCard` surface (4px corner radius, smooth hover/press interpolation).
pub fn draw_fluent_card(
    rt: &ID2D1DCRenderTarget,
    rect: D2D_RECT_F,
    hover_t: f32,
    pressed: bool,
    pal: &ThemePalette,
) {
    let bg = if pressed {
        lerp_color(pal.card_bg, pal.control_recessed, 0.55)
    } else if hover_t > 0.005 {
        lerp_color(pal.card_bg, pal.card_bg_hover, hover_t)
    } else {
        pal.card_bg
    };
    fill_rounded_rect(rt, rect, 4.0, bg);
    stroke_rounded_rect(rt, rect, 4.0, 1.0, pal.card_border);
}

/// Official WinUI 3 standard / accent Button (4px radius, elevation hairline, tactile press state).
#[allow(clippy::too_many_arguments)]
pub fn draw_fluent_button(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    rect: D2D_RECT_F,
    label: &str,
    accent: bool,
    hover_t: f32,
    pressed: bool,
    pal: &ThemePalette,
) {
    let bg = if accent {
        if pressed {
            let mut c = pal.accent;
            c.a = 0.82;
            c
        } else {
            lerp_color(pal.accent, pal.accent_hover, hover_t)
        }
    } else if pressed {
        pal.control_recessed
    } else {
        lerp_color(pal.control_bg, pal.control_hover, hover_t)
    };
    let fg = if accent {
        if pressed {
            let mut c = pal.accent_text;
            c.a = 0.78;
            c
        } else {
            pal.accent_text
        }
    } else if pressed {
        pal.text_secondary
    } else {
        pal.text_primary
    };
    fill_rounded_rect(rt, rect, 4.0, bg);
    if !accent {
        stroke_rounded_rect(rt, rect, 4.0, 1.0, pal.control_border);
        if !pressed {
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
    }
    let text_rect = if pressed {
        D2D_RECT_F {
            left: rect.left,
            top: rect.top + 0.5,
            right: rect.right,
            bottom: rect.bottom + 0.5,
        }
    } else {
        rect
    };
    draw_text(
        rt,
        dwrite,
        label,
        text_rect,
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

/// Official WinUI 3 Animated ToggleSwitch (40x20 DIP):
/// - Smooth 160Hz slide `pos: 0.0..=1.0`
/// - Smooth accent fill & border crossfade
/// - Hover knob expansion `6.0 -> 7.0 DIP`
/// - Signature Win11 press squish: knob elongates horizontally into a pill while pressed!
#[allow(clippy::too_many_arguments)]
pub fn draw_fluent_toggle_animated(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    toggle_rect: D2D_RECT_F,
    on_label: bool,
    pos: f32,
    hover_t: f32,
    press_t: f32,
    pal: &ThemePalette,
) {
    draw_text(
        rt,
        dwrite,
        if on_label { "开" } else { "关" },
        rect_f(toggle_rect.left - 34.0, toggle_rect.top - 2.0, 24.0, 24.0),
        13.5,
        WEIGHT_NORMAL,
        pal.text_primary,
        DWRITE_TEXT_ALIGNMENT_TRAILING,
    );

    let p = pos.clamp(0.0, 1.0);
    let h = toggle_rect.bottom - toggle_rect.top;
    let r = h * 0.5;
    let cy = (toggle_rect.top + toggle_rect.bottom) * 0.5;

    // Track fill crossfades smoothly from Off (transparent / subtle hover) -> On (accent / accent_hover)
    let off_fill = D2D1_COLOR_F {
        a: pal.subtle_hover.a * hover_t,
        ..pal.subtle_hover
    };
    let on_fill = lerp_color(pal.accent, pal.accent_hover, hover_t);
    let track_bg = lerp_color(off_fill, on_fill, p);
    if track_bg.a > 0.005 {
        fill_rounded_rect(rt, toggle_rect, r, track_bg);
    }

    // Off-state border fades out cleanly as switch slides to On
    let border_alpha = (1.0 - p).clamp(0.0, 1.0);
    if border_alpha > 0.01 {
        let mut border_col = pal.control_strong_border;
        border_col.a *= border_alpha;
        stroke_rounded_rect(rt, toggle_rect, r, 1.0, border_col);
    }

    // Signature Win11 ToggleSwitch knob: circle expands on hover, elongates into a pill on press!
    let knob_r = lerp(6.0, 7.0, hover_t.max(press_t));
    let stretch = 4.6 * press_t; // horizontal capsule stretch while pressed
    let left_cx = toggle_rect.left + r;
    let right_cx = toggle_rect.right - r;
    let cx = lerp(left_cx, right_cx, p);

    // Anchor pill stretch inward toward the track center (exact WinUI 3 behavior)
    let (k_left, k_right) = if p < 0.5 {
        (cx - knob_r, cx + knob_r + stretch)
    } else {
        (cx - knob_r - stretch, cx + knob_r)
    };
    let knob_rect = D2D_RECT_F {
        left: k_left,
        top: cy - knob_r,
        right: k_right,
        bottom: cy + knob_r,
    };
    let knob_col = lerp_color(pal.control_strong_border, pal.accent_text, p);
    fill_rounded_rect(rt, knob_rect, knob_r, knob_col);
}
