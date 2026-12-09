use super::anim::{SettingsAnim, action_key};
use super::{Action, HitBox};
use crate::i18n::Strings;
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_ADD, ICON_MINUS, WEIGHT_MEDIUM, WEIGHT_NORMAL, draw_fluent_card,
    draw_fluent_icon, draw_fluent_toggle_animated, draw_text, fill_rounded_rect, rect_f,
    stroke_rounded_rect,
};
use crate::ui::vsync::lerp_color;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_ALIGNMENT_CENTER, IDWriteFactory};

/// Official WinUI 3 `SettingsCard` with smooth hover fade & press state.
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
    hover_t: f32,
    pressed: bool,
    pal: &ThemePalette,
) -> (D2D_RECT_F, f32) {
    let h = if description.is_some() { 68.0 } else { 56.0 };
    let r = rect_f(x, y, w, h);
    draw_fluent_card(rt, r, hover_t, pressed, pal);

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

/// Complete animated ToggleSwitch `SettingsCard` row.
#[allow(clippy::too_many_arguments)]
pub fn draw_toggle_card(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    cx: f32,
    y: f32,
    cw: f32,
    icon: &str,
    title: &str,
    description: Option<&str>,
    on: bool,
    act: Action,
    s: &Strings,
    hover: &Option<Action>,
    pressed: &Option<Action>,
    anim: &mut SettingsAnim,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) -> (f32, bool) {
    let key = action_key(&act);
    let is_hov = hover.as_ref() == Some(&act);
    let is_pre = pressed.as_ref() == Some(&act);
    let (ta, m1) = anim.toggle_state(&key, on, is_hov, is_pre);
    let (card_hov, m2) = anim.hover_alpha(&key, is_hov);

    let (r, ch) = draw_settings_card(
        rt, dwrite, cx, y, cw, icon, title, description, 96.0, card_hov, is_pre, pal,
    );
    let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
    let state_label = if on { s.on } else { s.off };
    draw_fluent_toggle_animated(rt, dwrite, tr, state_label, ta.pos, ta.hover, ta.press, pal);
    hit_boxes.push(HitBox {
        rect: r,
        action: act,
    });
    (ch, m1 || m2)
}

/// Official Win11 recessed segmented control with 160Hz sliding accent pill!
#[allow(clippy::too_many_arguments)]
pub fn draw_segmented<T: PartialEq + Clone>(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    group_id: &'static str,
    right_x: f32,
    center_y: f32,
    item_w: f32,
    items: &[(T, &str, Action)],
    current: &T,
    hover: &Option<Action>,
    pressed: &Option<Action>,
    anim: &mut SettingsAnim,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) -> bool {
    let pad = 3.0;
    let total_w = item_w * items.len() as f32 + pad * 2.0;
    let h = 32.0;
    let x0 = right_x - total_w;
    let y0 = center_y - h * 0.5;
    let outer = rect_f(x0, y0, total_w, h);
    fill_rounded_rect(rt, outer, 4.0, pal.control_recessed);
    stroke_rounded_rect(rt, outer, 4.0, 1.0, pal.control_border);

    let active_idx = items.iter().position(|(v, _, _)| v == current).unwrap_or(0);
    let (pill_pos, mut moving) = anim.segment_pos(group_id, active_idx);

    // Draw hover fills underneath sliding accent pill
    for (i, (_, _, act)) in items.iter().enumerate() {
        let ir = rect_f(x0 + pad + i as f32 * item_w, y0 + pad, item_w, h - pad * 2.0);
        let key = action_key(act);
        let is_hov = hover.as_ref() == Some(act);
        let (ha, m) = anim.hover_alpha(&key, is_hov && i != active_idx);
        moving |= m;
        if ha > 0.01 {
            let mut c = pal.subtle_hover;
            c.a *= ha;
            fill_rounded_rect(rt, ir, 3.0, c);
        }
    }

    // Draw smoothly gliding active accent capsule
    let pill_r = rect_f(x0 + pad + pill_pos * item_w, y0 + pad, item_w, h - pad * 2.0);
    let active_pressed = items
        .get(active_idx)
        .is_some_and(|(_, _, a)| pressed.as_ref() == Some(a));
    let mut pill_col = pal.accent;
    if active_pressed {
        pill_col.a = 0.84;
    }
    fill_rounded_rect(rt, pill_r, 3.0, pill_col);

    // Draw labels with smooth color transition as pill slides across them
    for (i, (_, label, act)) in items.iter().enumerate() {
        let ir = rect_f(x0 + pad + i as f32 * item_w, y0 + pad, item_w, h - pad * 2.0);
        let overlap = (1.0 - (pill_pos - i as f32).abs()).clamp(0.0, 1.0);
        let fg = lerp_color(pal.text_primary, pal.accent_text, overlap);
        draw_text(
            rt,
            dwrite,
            label,
            ir,
            12.5,
            if overlap > 0.5 { WEIGHT_MEDIUM } else { WEIGHT_NORMAL },
            fg,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        );
        hit_boxes.push(HitBox {
            rect: ir,
            action: act.clone(),
        });
    }

    moving
}

/// Compact WinUI 3 NumberBox-style stepper: `[-]` `value` `[+]` with tactile hover & press states.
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
    pressed: &Option<Action>,
    anim: &mut SettingsAnim,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) -> bool {
    let w = 104.0;
    let h = 30.0;
    let r = rect_f(x, y, w, h);
    fill_rounded_rect(rt, r, 4.0, pal.control_bg);
    stroke_rounded_rect(rt, r, 4.0, 1.0, pal.control_border);

    let r_dec = rect_f(x + 2.0, y + 2.0, 26.0, h - 4.0);
    let r_inc = rect_f(x + w - 28.0, y + 2.0, 26.0, h - 4.0);

    let dec_pre = pressed.as_ref() == Some(&dec_act);
    let inc_pre = pressed.as_ref() == Some(&inc_act);
    let (dec_hov, m1) = anim.hover_alpha(&action_key(&dec_act), hover.as_ref() == Some(&dec_act));
    let (inc_hov, m2) = anim.hover_alpha(&action_key(&inc_act), hover.as_ref() == Some(&inc_act));

    if dec_pre {
        fill_rounded_rect(rt, r_dec, 3.0, pal.control_recessed);
    } else if dec_hov > 0.01 {
        let mut c = pal.subtle_hover;
        c.a *= dec_hov;
        fill_rounded_rect(rt, r_dec, 3.0, c);
    }
    if inc_pre {
        fill_rounded_rect(rt, r_inc, 3.0, pal.control_recessed);
    } else if inc_hov > 0.01 {
        let mut c = pal.subtle_hover;
        c.a *= inc_hov;
        fill_rounded_rect(rt, r_inc, 3.0, c);
    }

    draw_fluent_icon(
        rt,
        dwrite,
        ICON_MINUS,
        r_dec,
        10.0,
        if dec_pre { pal.text_secondary } else { pal.text_primary },
    );
    draw_fluent_icon(
        rt,
        dwrite,
        ICON_ADD,
        r_inc,
        10.0,
        if inc_pre { pal.text_secondary } else { pal.text_primary },
    );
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
    m1 || m2
}
