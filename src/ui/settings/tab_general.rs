use super::anim::SettingsAnim;
use super::controls::{draw_segmented, draw_settings_card, draw_toggle_card};
use super::{Action, HitBox};
use crate::config::{AppConfig, Language, ThemeMode};
use crate::i18n::{Locale, Strings};
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_COLOR, ICON_CONTRAST, ICON_DOWNLOAD, ICON_GLOBE, ICON_INFO, ICON_INPUT,
    ICON_LIGHTNING, ICON_LINK, ICON_MOON, ICON_MOUSE, ICON_SLIDERS, ICON_SPARKLE, WEIGHT_SEMIBOLD,
    draw_fluent_button, draw_text, fill_rounded_rect, rect_f,
};
use crate::updater::{CURRENT_VERSION, UpdateErrorKind, UpdateState, target_arch_label};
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
    update_state: &UpdateState,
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

    y += 19.0;
    draw_text(
        rt,
        dwrite,
        s.sec_about,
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
        ICON_DOWNLOAD,
        s.auto_check_updates,
        Some(s.auto_check_updates_desc),
        cfg.auto_check_updates,
        Action::ToggleAutoUpdates,
        s,
        hover,
        pressed,
        anim,
        pal,
        hit_boxes,
    );
    moving |= m;
    y += ch + 3.0;

    let ver_title = format!("Luma v{} ({})", CURRENT_VERSION, target_arch_label());
    let desc_text = match update_state {
        UpdateState::Idle => s.update_idle_desc.to_string(),
        UpdateState::Checking => s.update_checking_desc.to_string(),
        UpdateState::UpToDate => s.update_up_to_date.to_string(),
        UpdateState::Available(r) => s.update_available_desc(&r.version),
        UpdateState::Downloading { progress, .. } => {
            s.update_downloading_desc((progress * 100.0).round() as u32)
        }
        UpdateState::Installing { .. } => s.update_installing_desc.to_string(),
        UpdateState::Error(kind) => match kind {
            UpdateErrorKind::Network => s.update_err_network,
            UpdateErrorKind::NoMatchingAsset => s.update_err_no_asset,
            UpdateErrorKind::WriteProtected => s.update_err_write,
            UpdateErrorKind::ChecksumMismatch => s.update_err_checksum,
            UpdateErrorKind::InstallFailed => s.update_err_install,
        }
        .to_string(),
    };
    let btn_w = if s.locale == Locale::EnUs { 128.0 } else { 96.0 };
    let (ur, ch) = draw_settings_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_INFO,
        &ver_title,
        Some(&desc_text),
        btn_w + 20.0,
        0.0,
        false,
        pal,
    );

    if let UpdateState::Downloading { progress, .. } = update_state {
        let bar_l = ur.left + 12.0;
        let bar_w = (ur.right - ur.left - 24.0).max(1.0);
        let bar_y = ur.bottom - 5.0;
        fill_rounded_rect(rt, rect_f(bar_l, bar_y, bar_w, 3.0), 1.5, pal.slider_track);
        let fill_w = (bar_w * progress.clamp(0.02, 1.0)).max(6.0);
        fill_rounded_rect(rt, rect_f(bar_l, bar_y, fill_w, 3.0), 1.5, pal.accent);
    }

    let btn_r = rect_f(ur.right - btn_w - 16.0, y + (ch - 32.0) * 0.5, btn_w, 32.0);
    let (btn_label, btn_accent, btn_action) = match update_state {
        UpdateState::Available(_) => (s.btn_update_now, true, Some(Action::InstallUpdate)),
        UpdateState::Checking => (s.btn_checking, false, None),
        UpdateState::Downloading { .. } => (s.btn_downloading, false, None),
        UpdateState::Installing { .. } => (s.btn_installing, false, None),
        UpdateState::Idle | UpdateState::UpToDate | UpdateState::Error(_) => {
            (s.btn_check_updates, false, Some(Action::CheckForUpdates))
        }
    };
    let (btn_hov, m) = if let Some(ref act) = btn_action {
        anim.hover_alpha("UpdateBtn", hover.as_ref() == Some(act))
    } else {
        (0.0, false)
    };
    moving |= m;
    let btn_pre = btn_action
        .as_ref()
        .is_some_and(|act| pressed.as_ref() == Some(act));
    draw_fluent_button(
        rt, dwrite, btn_r, btn_label, btn_accent, btn_hov, btn_pre, pal,
    );
    if let Some(act) = btn_action {
        hit_boxes.push(HitBox {
            rect: btn_r,
            action: act,
        });
    }
    y += ch + 3.0;

    (y, moving)
}
