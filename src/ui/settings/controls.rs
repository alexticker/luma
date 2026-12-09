use super::{Action, HitBox};
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_ADD, ICON_MINUS, WEIGHT_MEDIUM, WEIGHT_NORMAL, draw_fluent_card,
    draw_fluent_icon, draw_text, fill_rounded_rect, rect_f, stroke_rounded_rect,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_ALIGNMENT_CENTER, IDWriteFactory};

/// Official WinUI 3 `SettingsCard` (4px corner radius, 56 DIP single-line or 68 DIP two-line).
#[allow(clippy::too_many_arguments)]
pub fn draw_settings_card(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    x: f32,
    y: f32,
    w: f32,
    icon: &str,
    title: &str,
    description: Option<&str>,
    right_reserve: f32,
    hovered: bool,
    pal: &ThemePalette,
) -> (D2D_RECT_F, f32) {
    let h = if description.is_some() { 68.0 } else { 56.0 };
    let r = rect_f(x, y, w, h);
    draw_fluent_card(rt, r, hovered, pal);

    draw_fluent_icon(
        rt,
        dwrite,
        icon,
        rect_f(x + 16.0, y, 24.0, h),
        18.0,
        pal.text_primary,
    );

    let text_x = x + 54.0;
    let text_w = (w - 54.0 - right_reserve - 16.0).max(80.0);
    if let Some(desc) = description {
        draw_text(
            rt,
            dwrite,
            title,
            rect_f(text_x, y + 14.0, text_w, 20.0),
            14.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );
        draw_text(
            rt,
            dwrite,
            desc,
            rect_f(text_x, y + 36.0, text_w, 18.0),
            12.0,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
    } else {
        draw_text(
            rt,
            dwrite,
            title,
            rect_f(text_x, y, text_w, h),
            14.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );
    }
    (r, h)
}

/// Official Win11 recessed segmented selector control.
#[allow(clippy::too_many_arguments)]
pub fn draw_segmented<T: PartialEq + Clone>(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    right_x: f32,
    center_y: f32,
    item_w: f32,
    items: &[(T, &str, Action)],
    current: &T,
    hover: &Option<Action>,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) {
    let pad = 3.0;
    let total_w = item_w * items.len() as f32 + pad * 2.0;
    let h = 32.0;
    let x0 = right_x - total_w;
    let y0 = center_y - h * 0.5;
    let outer = rect_f(x0, y0, total_w, h);
    fill_rounded_rect(rt, outer, 4.0, pal.control_recessed);
    stroke_rounded_rect(rt, outer, 4.0, 1.0, pal.control_border);

    for (i, (val, label, act)) in items.iter().enumerate() {
        let ir = rect_f(x0 + pad + i as f32 * item_w, y0 + pad, item_w, h - pad * 2.0);
        let active = val == current;
        let hov = hover.as_ref() == Some(act);
        if active {
            fill_rounded_rect(rt, ir, 3.0, pal.accent);
        } else if hov {
            fill_rounded_rect(rt, ir, 3.0, pal.subtle_hover);
        }
        draw_text(
            rt,
            dwrite,
            label,
            ir,
            12.5,
            if active { WEIGHT_MEDIUM } else { WEIGHT_NORMAL },
            if active {
                pal.accent_text
            } else {
                pal.text_primary
            },
            DWRITE_TEXT_ALIGNMENT_CENTER,
        );
        hit_boxes.push(HitBox {
            rect: ir,
            action: act.clone(),
        });
    }
}

/// Compact WinUI 3 NumberBox-style stepper: `[-]` `value` `[+]`
#[allow(clippy::too_many_arguments)]
pub fn draw_stepper(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    x: f32,
    y: f32,
    value_text: &str,
    dec_act: Action,
    inc_act: Action,
    hover: &Option<Action>,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) {
    let w = 104.0;
    let h = 30.0;
    let r = rect_f(x, y, w, h);
    fill_rounded_rect(rt, r, 4.0, pal.control_bg);
    stroke_rounded_rect(rt, r, 4.0, 1.0, pal.control_border);

    let r_dec = rect_f(x + 2.0, y + 2.0, 26.0, h - 4.0);
    let r_inc = rect_f(x + w - 28.0, y + 2.0, 26.0, h - 4.0);

    if hover.as_ref() == Some(&dec_act) {
        fill_rounded_rect(rt, r_dec, 3.0, pal.subtle_hover);
    }
    if hover.as_ref() == Some(&inc_act) {
        fill_rounded_rect(rt, r_inc, 3.0, pal.subtle_hover);
    }

    draw_fluent_icon(rt, dwrite, ICON_MINUS, r_dec, 10.0, pal.text_primary);
    draw_fluent_icon(rt, dwrite, ICON_ADD, r_inc, 10.0, pal.text_primary);
    draw_text(
        rt,
        dwrite,
        value_text,
        rect_f(x + 28.0, y, w - 56.0, h),
        13.0,
        WEIGHT_NORMAL,
        pal.text_primary,
        DWRITE_TEXT_ALIGNMENT_CENTER,
    );

    hit_boxes.push(HitBox {
        rect: r_dec,
        action: dec_act,
    });
    hit_boxes.push(HitBox {
        rect: r_inc,
        action: inc_act,
    });
}
