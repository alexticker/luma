use super::anim::{SettingsAnim, action_key};
use super::controls::{draw_segmented, draw_settings_card};
use super::{Action, HitBox};
use crate::config::{AppConfig, HotkeyAction, format_hotkey};
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_BRIGHTNESS, ICON_POWER, ICON_SLIDERS, WEIGHT_SEMIBOLD, draw_fluent_button,
    draw_fluent_toggle_animated, draw_text, rect_f,
};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::DirectWrite::IDWriteFactory;

#[allow(clippy::too_many_arguments)]
pub fn render_hotkeys(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    cx: f32,
    mut y: f32,
    cw: f32,
    cfg: &AppConfig,
    rec_hk: Option<usize>,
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
        "快捷键",
        rect_f(cx, y, cw, 38.0),
        28.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 52.0;

    let (r, ch) = draw_settings_card(
        rt, dwrite, cx, y, cw, ICON_SLIDERS, "调节步进", None, 174.0, 0.0, false, pal,
    );
    moving |= draw_segmented(
        rt,
        dwrite,
        "hotkey_step",
        r.right - 16.0,
        y + ch * 0.5,
        48.0,
        &[
            (5, "5%", Action::SetHotkeyStep(5)),
            (10, "10%", Action::SetHotkeyStep(10)),
            (15, "15%", Action::SetHotkeyStep(15)),
        ],
        &cfg.hotkey_step,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    y += ch + 20.0;

    draw_text(
        rt,
        dwrite,
        "按键绑定",
        rect_f(cx, y, cw, 22.0),
        14.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 28.0;

    for (i, hk) in cfg.hotkeys.iter().enumerate() {
        let (icon, label) = match hk.action {
            HotkeyAction::BrightnessUp => (ICON_BRIGHTNESS, "提高亮度"),
            HotkeyAction::BrightnessDown => (ICON_BRIGHTNESS, "降低亮度"),
            HotkeyAction::ToggleFlyout => (ICON_SLIDERS, "显示 / 隐藏面板"),
            HotkeyAction::DisplaysOff => (ICON_POWER, "关闭显示器"),
        };
        let (r, ch) =
            draw_settings_card(rt, dwrite, cx, y, cw, icon, label, None, 250.0, 0.0, false, pal);

        let is_rec = rec_hk == Some(i);
        let key_text = if is_rec {
            "请按下组合键...".to_string()
        } else {
            format_hotkey(hk.modifiers, hk.vk)
        };
        let rec_act = Action::HotkeyRecord(i);
        let (rec_hov, m) = anim.hover_alpha(&action_key(&rec_act), hover.as_ref() == Some(&rec_act));
        moving |= m;
        let kr = rect_f(r.right - 252.0, y + (ch - 30.0) * 0.5, 148.0, 30.0);
        draw_fluent_button(
            rt,
            dwrite,
            kr,
            &key_text,
            is_rec,
            rec_hov,
            pressed.as_ref() == Some(&rec_act),
            pal,
        );
        hit_boxes.push(HitBox {
            rect: kr,
            action: rec_act,
        });

        let tog_act = Action::HotkeyToggle(i);
        let (ta, m) = anim.toggle_state(
            &format!("hk_{i}"),
            hk.enabled,
            hover.as_ref() == Some(&tog_act),
            pressed.as_ref() == Some(&tog_act),
        );
        moving |= m;
        let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
        draw_fluent_toggle_animated(
            rt, dwrite, tr, hk.enabled, ta.pos, ta.hover, ta.press, pal,
        );
        hit_boxes.push(HitBox {
            rect: rect_f(r.right - 92.0, y + 10.0, 82.0, 36.0),
            action: tog_act,
        });

        y += ch + 3.0;
    }

    (y, moving)
}
