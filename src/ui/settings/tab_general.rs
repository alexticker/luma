use super::anim::SettingsAnim;
use super::controls::{draw_segmented, draw_settings_card, draw_toggle_card};
use super::{Action, HitBox};
use crate::config::{AppConfig, Language, ThemeMode};
use crate::i18n::Strings;
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_COLOR, ICON_CONTRAST, ICON_GLOBE, ICON_INPUT, ICON_LIGHTNING, ICON_LINK,
    ICON_MOON, ICON_MOUSE, ICON_SLIDERS, ICON_SPARKLE, WEIGHT_SEMIBOLD, draw_text, rect_f,
};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::DirectWrite::IDWriteFactory;

#[allow(clippy::too_many_arguments)]
pub fn render_general(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    cx: f32,
    mut y: f32,
    cw: f32,
    cfg: &AppConfig,
    s: &Strings,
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
        s.tab_general,
        rect_f(cx, y, cw, 38.0),
        28.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 52.0;

    draw_text(
        rt,
        dwrite,
        s.sec_appearance,
        rect_f(cx, y, cw, 22.0),
        14.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 28.0;

    let (ch, m) = draw_toggle_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_LIGHTNING,
        s.autostart,
        None,
        cfg.open_at_login,
        Action::ToggleAutostart,
        s,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    moving |= m;
    y += ch + 3.0;

    let (r, ch) = draw_settings_card(
        rt, dwrite, cx, y, cw, ICON_COLOR, s.app_theme, None, 216.0, 0.0, false, pal,
    );
    moving |= draw_segmented(
        rt,
        dwrite,
        "theme_mode",
        r.right - 16.0,
        y + ch * 0.5,
        64.0,
        &[
            (ThemeMode::System, s.theme_system, Action::SetTheme(ThemeMode::System)),
            (ThemeMode::Dark, s.theme_dark, Action::SetTheme(ThemeMode::Dark)),
            (ThemeMode::Light, s.theme_light, Action::SetTheme(ThemeMode::Light)),
        ],
        &cfg.theme_mode,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    y += ch + 3.0;

    let (r, ch) = draw_settings_card(
        rt, dwrite, cx, y, cw, ICON_GLOBE, s.language, None, 216.0, 0.0, false, pal,
    );
    moving |= draw_segmented(
        rt,
        dwrite,
        "language",
        r.right - 16.0,
        y + ch * 0.5,
        64.0,
        &[
            (Language::Auto, s.lang_auto, Action::SetLanguage(Language::Auto)),
            (Language::ZhCn, "中文", Action::SetLanguage(Language::ZhCn)),
            (Language::EnUs, "English", Action::SetLanguage(Language::EnUs)),
        ],
        &cfg.language,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    y += ch + 22.0;

    draw_text(
        rt,
        dwrite,
        s.sec_brightness,
        rect_f(cx, y, cw, 22.0),
        14.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 28.0;

    let (ch, m) = draw_toggle_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_LINK,
        s.link_sliders,
        Some(s.link_sliders_desc),
        cfg.linked_sliders,
        Action::ToggleLinked,
        s,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    moving |= m;
    y += ch + 3.0;

    let (r, ch) = draw_settings_card(
        rt, dwrite, cx, y, cw, ICON_MOUSE, s.scroll_step, None, 174.0, 0.0, false, pal,
    );
    moving |= draw_segmented(
        rt,
        dwrite,
        "scroll_step",
        r.right - 16.0,
        y + ch * 0.5,
        48.0,
        &[
            (2, "2%", Action::SetScrollStep(2)),
            (5, "5%", Action::SetScrollStep(5)),
            (10, "10%", Action::SetScrollStep(10)),
        ],
        &cfg.scroll_step,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    y += ch + 3.0;

    let (ch, m) = draw_toggle_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_MOUSE,
        s.invert_scroll,
        None,
        cfg.invert_scroll,
        Action::ToggleInvertScroll,
        s,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    moving |= m;
    y += ch + 3.0;

    let (ch, m) = draw_toggle_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_SPARKLE,
        s.hdr_awareness,
        Some(s.hdr_awareness_desc),
        cfg.hdr_sdr_control,
        Action::ToggleHdrSdr,
        s,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    moving |= m;
    y += ch + 3.0;

    let (ch, m) = draw_toggle_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_SLIDERS,
        s.software_gamma,
        Some(s.software_gamma_desc),
        cfg.software_gamma_fallback,
        Action::ToggleSoftwareGamma,
        s,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    moving |= m;
    y += ch + 22.0;

    draw_text(
        rt,
        dwrite,
        s.sec_flyout,
        rect_f(cx, y, cw, 22.0),
        14.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 28.0;

    let panel_toggles = [
        (ICON_CONTRAST, s.show_contrast, cfg.show_contrast, Action::ToggleShowContrast),
        (ICON_INPUT, s.show_input, cfg.show_input_source, Action::ToggleShowInput),
        (ICON_MOON, s.show_sleep, cfg.show_sleep_button, Action::ToggleShowSleep),
    ];
    for (icon, label, val, act) in panel_toggles {
        let (ch, m) = draw_toggle_card(
            rt, dwrite, cx, y, cw, icon, label, None, val, act, s, hover, pressed, anim, pal,
            hit_boxes,
        );
        moving |= m;
        y += ch + 3.0;
    }

    (y, moving)
}
