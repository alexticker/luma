use super::anim::{SettingsAnim, action_key};
use super::controls::{draw_stepper, draw_toggle_card};
use super::{Action, HitBox};
use crate::config::AppConfig;
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_BRIGHTNESS, ICON_CLOCK, ICON_DELETE, WEIGHT_MEDIUM, WEIGHT_NORMAL,
    WEIGHT_SEMIBOLD, draw_fluent_button, draw_fluent_card, draw_fluent_icon,
    draw_fluent_toggle_animated, draw_text, fill_rounded_rect, rect_f,
};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::DirectWrite::IDWriteFactory;

#[allow(clippy::too_many_arguments)]
pub fn render_schedule(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    cx: f32,
    mut y: f32,
    cw: f32,
    cfg: &AppConfig,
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
        "定时调光",
        rect_f(cx, y, cw - 110.0, 38.0),
        28.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    let add_r = rect_f(cx + cw - 92.0, y + 3.0, 92.0, 32.0);
    let (add_hov, m) = anim.hover_alpha("ScheduleAdd", hover.as_ref() == Some(&Action::ScheduleAdd));
    moving |= m;
    draw_fluent_button(
        rt,
        dwrite,
        add_r,
        "+ 添加",
        true,
        add_hov,
        pressed.as_ref() == Some(&Action::ScheduleAdd),
        pal,
    );
    hit_boxes.push(HitBox {
        rect: add_r,
        action: Action::ScheduleAdd,
    });
    y += 54.0;

    let (ch, m) = draw_toggle_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_CLOCK,
        "启动时应用当前时段亮度",
        None,
        cfg.apply_schedule_on_startup,
        Action::ToggleApplySchedStartup,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    moving |= m;
    y += ch + 20.0;

    draw_text(
        rt,
        dwrite,
        "时段列表",
        rect_f(cx, y, cw, 22.0),
        14.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 28.0;

    for (i, rule) in cfg.schedules.iter().enumerate() {
        let card_h = 104.0;
        let cr = rect_f(cx, y, cw, card_h);
        draw_fluent_card(rt, cr, 0.0, false, pal);

        let title_col = if rule.enabled {
            pal.text_primary
        } else {
            pal.text_muted
        };
        draw_fluent_icon(
            rt,
            dwrite,
            ICON_BRIGHTNESS,
            rect_f(cx + 16.0, y + 14.0, 22.0, 24.0),
            16.0,
            if rule.enabled {
                pal.accent
            } else {
                pal.text_muted
            },
        );
        draw_text(
            rt,
            dwrite,
            &format!("{:02}:{:02}  →  {}%", rule.hour, rule.minute, rule.brightness),
            rect_f(cx + 46.0, y + 12.0, 180.0, 28.0),
            15.0,
            WEIGHT_MEDIUM,
            title_col,
            ALIGN_LEFT,
        );

        let sm_act = Action::ScheduleToggleSmooth(i);
        let sm_r = rect_f(cr.right - 220.0, y + 12.0, 74.0, 28.0);
        let (sm_hov, m) = anim.hover_alpha(&action_key(&sm_act), hover.as_ref() == Some(&sm_act));
        moving |= m;
        draw_fluent_button(
            rt,
            dwrite,
            sm_r,
            if rule.smooth_transition { "平滑渐变" } else { "即时切换" },
            rule.smooth_transition,
            sm_hov,
            pressed.as_ref() == Some(&sm_act),
            pal,
        );
        hit_boxes.push(HitBox {
            rect: sm_r,
            action: sm_act,
        });

        let tog_act = Action::ScheduleToggle(i);
        let (ta, m) = anim.toggle_state(
            &format!("sched_{}", rule.id),
            rule.enabled,
            hover.as_ref() == Some(&tog_act),
            pressed.as_ref() == Some(&tog_act),
        );
        moving |= m;
        let tog_r = rect_f(cr.right - 96.0, y + 16.0, 40.0, 20.0);
        draw_fluent_toggle_animated(
            rt, dwrite, tog_r, rule.enabled, ta.pos, ta.hover, ta.press, pal,
        );
        hit_boxes.push(HitBox {
            rect: rect_f(cr.right - 134.0, y + 10.0, 82.0, 32.0),
            action: tog_act,
        });

        let del_act = Action::ScheduleDelete(i);
        let del_r = rect_f(cr.right - 44.0, y + 12.0, 28.0, 28.0);
        let del_hov = hover.as_ref() == Some(&del_act);
        let (dh, m) = anim.hover_alpha(&action_key(&del_act), del_hov);
        moving |= m;
        if dh > 0.01 {
            let mut bg = pal.danger_hover_bg;
            bg.a *= dh;
            fill_rounded_rect(rt, del_r, 4.0, bg);
        }
        draw_fluent_icon(
            rt,
            dwrite,
            ICON_DELETE,
            del_r,
            13.5,
            if del_hov {
                pal.danger_text
            } else {
                pal.text_secondary
            },
        );
        hit_boxes.push(HitBox {
            rect: del_r,
            action: del_act,
        });

        let ry = y + 58.0;
        draw_text(
            rt,
            dwrite,
            "时",
            rect_f(cx + 18.0, ry, 24.0, 30.0),
            12.5,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
        moving |= draw_stepper(
            rt,
            dwrite,
            cx + 42.0,
            ry,
            &format!("{:02}", rule.hour),
            Action::ScheduleHourDelta(i, -1),
            Action::ScheduleHourDelta(i, 1),
            hover,
            pressed,
            anim,
            pal,
            hit_boxes,
        );

        draw_text(
            rt,
            dwrite,
            "分",
            rect_f(cx + 162.0, ry, 24.0, 30.0),
            12.5,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
        moving |= draw_stepper(
            rt,
            dwrite,
            cx + 186.0,
            ry,
            &format!("{:02}", rule.minute),
            Action::ScheduleMinDelta(i, -15),
            Action::ScheduleMinDelta(i, 15),
            hover,
            pressed,
            anim,
            pal,
            hit_boxes,
        );

        draw_text(
            rt,
            dwrite,
            "亮度",
            rect_f(cx + 308.0, ry, 34.0, 30.0),
            12.5,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
        moving |= draw_stepper(
            rt,
            dwrite,
            cx + 346.0,
            ry,
            &format!("{}%", rule.brightness),
            Action::ScheduleBrightDelta(i, -5),
            Action::ScheduleBrightDelta(i, 5),
            hover,
            pressed,
            anim,
            pal,
            hit_boxes,
        );

        y += card_h + 6.0;
    }

    (y, moving)
}
