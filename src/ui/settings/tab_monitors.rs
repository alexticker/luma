use super::anim::{SettingsAnim, action_key};
use super::controls::draw_stepper;
use super::{Action, HitBox};
use crate::config::AppConfig;
use crate::i18n::Strings;
use crate::monitor::{HdrState, MonitorSnapshot};
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_MONITOR, WEIGHT_MEDIUM, WEIGHT_NORMAL, WEIGHT_SEMIBOLD, draw_fluent_button,
    draw_fluent_card, draw_fluent_icon, draw_fluent_toggle_animated, draw_text, fill_rounded_rect,
    rect_f,
};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_ALIGNMENT_CENTER, IDWriteFactory};

#[allow(clippy::too_many_arguments)]
pub fn render_monitors(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    cx: f32,
    mut y: f32,
    cw: f32,
    cfg: &AppConfig,
    s: &Strings,
    monitors: &[MonitorSnapshot],
    hover: &Option<Action>,
    pressed: &Option<Action>,
    anim: &mut SettingsAnim,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) -> (f32, bool) {
    let mut moving = false;

    draw_text(
        rt,
        dwrite,
        s.tab_displays,
        rect_f(cx, y, cw - 110.0, 38.0),
        28.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    let ref_r = rect_f(cx + cw - 92.0, y + 3.0, 92.0, 32.0);
    let (ref_hov, m) =
        anim.hover_alpha("RefreshMonitors", hover.as_ref() == Some(&Action::RefreshMonitors));
    moving |= m;
    draw_fluent_button(
        rt,
        dwrite,
        ref_r,
        s.rescan,
        false,
        ref_hov,
        pressed.as_ref() == Some(&Action::RefreshMonitors),
        pal,
    );
    hit_boxes.push(HitBox {
        rect: ref_r,
        action: Action::RefreshMonitors,
    });
    y += 54.0;

    if monitors.is_empty() {
        let er = rect_f(cx, y, cw, 68.0);
        draw_fluent_card(rt, er, 0.0, false, pal);
        draw_text(
            rt,
            dwrite,
            s.no_displays,
            er,
            13.5,
            WEIGHT_NORMAL,
            pal.text_secondary,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        );
        return (y + 76.0, moving);
    }

    for mon in monitors {
        let ov = cfg.override_for(&mon.key);
        let card_h = 160.0;
        let cr = rect_f(cx, y, cw, card_h);
        draw_fluent_card(rt, cr, 0.0, false, pal);

        draw_fluent_icon(
            rt,
            dwrite,
            ICON_MONITOR,
            rect_f(cx + 16.0, y + 18.0, 24.0, 24.0),
            18.0,
            pal.text_primary,
        );
        let name_line = if mon.is_primary {
            format!("{} · {}", mon.display_name, s.primary_display)
        } else {
            mon.display_name.clone()
        };
        draw_text(
            rt,
            dwrite,
            &name_line,
            rect_f(cx + 52.0, y + 14.0, cw - 130.0, 22.0),
            14.5,
            WEIGHT_SEMIBOLD,
            pal.text_primary,
            ALIGN_LEFT,
        );
        let hdr_label = match mon.hdr_state {
            HdrState::Active => s.hdr_active,
            HdrState::Supported => s.hdr_ready,
            HdrState::Unsupported => "SDR",
        };
        draw_text(
            rt,
            dwrite,
            &format!("{} · {}", mon.backend_badge_i18n(s), hdr_label),
            rect_f(cx + 52.0, y + 36.0, cw - 130.0, 18.0),
            12.0,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );

        let pct_r = rect_f(cr.right - 72.0, y + 18.0, 56.0, 26.0);
        fill_rounded_rect(rt, pct_r, 4.0, pal.control_recessed);
        draw_text(
            rt,
            dwrite,
            &format!("{}%", mon.brightness),
            pct_r,
            13.0,
            WEIGHT_MEDIUM,
            pal.text_primary,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        );

        let r2_y = y + 72.0;
        draw_text(
            rt,
            dwrite,
            s.min_brightness,
            rect_f(cx + 20.0, r2_y, 72.0, 30.0),
            13.0,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
        moving |= draw_stepper(
            rt,
            dwrite,
            cx + 96.0,
            r2_y,
            &format!("{}%", ov.min_brightness),
            Action::MonitorMinDelta(mon.key.clone(), -5),
            Action::MonitorMinDelta(mon.key.clone(), 5),
            hover,
            pressed,
            anim,
            pal,
            hit_boxes,
        );

        draw_text(
            rt,
            dwrite,
            s.max_brightness,
            rect_f(cx + 224.0, r2_y, 72.0, 30.0),
            13.0,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
        moving |= draw_stepper(
            rt,
            dwrite,
            cx + 300.0,
            r2_y,
            &format!("{}%", ov.max_brightness),
            Action::MonitorMaxDelta(mon.key.clone(), -5),
            Action::MonitorMaxDelta(mon.key.clone(), 5),
            hover,
            pressed,
            anim,
            pal,
            hit_boxes,
        );

        let r3_y = y + 118.0;
        draw_text(
            rt,
            dwrite,
            s.sdr_when_hdr,
            rect_f(cx + 20.0, r3_y, 168.0, 24.0),
            13.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );
        let sdr_act = Action::MonitorToggleSdr(mon.key.clone());
        let (sdr_ta, m) = anim.toggle_state(
            &action_key(&sdr_act),
            ov.use_sdr_when_hdr,
            hover.as_ref() == Some(&sdr_act),
            pressed.as_ref() == Some(&sdr_act),
        );
        moving |= m;
        let sdr_tr = rect_f(cx + 232.0, r3_y + 2.0, 40.0, 20.0);
        draw_fluent_toggle_animated(
            rt,
            dwrite,
            sdr_tr,
            if ov.use_sdr_when_hdr { s.on } else { s.off },
            sdr_ta.pos,
            sdr_ta.hover,
            sdr_ta.press,
            pal,
        );
        hit_boxes.push(HitBox {
            rect: rect_f(cx + 190.0, r3_y - 4.0, 88.0, 32.0),
            action: sdr_act,
        });

        draw_text(
            rt,
            dwrite,
            s.hide_display,
            rect_f(cr.right - 202.0, r3_y, 102.0, 24.0),
            13.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );
        let hid_act = Action::MonitorToggleHidden(mon.key.clone());
        let (hid_ta, m) = anim.toggle_state(
            &action_key(&hid_act),
            ov.hidden,
            hover.as_ref() == Some(&hid_act),
            pressed.as_ref() == Some(&hid_act),
        );
        moving |= m;
        let hid_tr = rect_f(cr.right - 56.0, r3_y + 2.0, 40.0, 20.0);
        draw_fluent_toggle_animated(
            rt,
            dwrite,
            hid_tr,
            if ov.hidden { s.on } else { s.off },
            hid_ta.pos,
            hid_ta.hover,
            hid_ta.press,
            pal,
        );
        hit_boxes.push(HitBox {
            rect: rect_f(cr.right - 98.0, r3_y - 4.0, 88.0, 32.0),
            action: hid_act,
        });

        y += card_h + 8.0;
    }

    (y, moving)
}
