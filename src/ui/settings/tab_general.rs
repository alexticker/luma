use super::controls::{draw_segmented, draw_settings_card};
use super::{Action, HitBox};
use crate::config::{AppConfig, ThemeMode};
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_COLOR, ICON_CONTRAST, ICON_INPUT, ICON_LIGHTNING, ICON_LINK, ICON_MOON,
    ICON_MOUSE, ICON_SLIDERS, ICON_SPARKLE, WEIGHT_SEMIBOLD, draw_fluent_toggle_with_label,
    draw_text, rect_f,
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
    hover: &Option<Action>,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) -> f32 {
    draw_text(
        rt,
        dwrite,
        "常规",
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
        "外观与启动",
        rect_f(cx, y, cw, 22.0),
        14.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 28.0;

    let (r, ch) = draw_settings_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_LIGHTNING,
        "开机自动启动",
        None,
        90.0,
        hover.as_ref() == Some(&Action::ToggleAutostart),
        pal,
    );
    let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
    draw_fluent_toggle_with_label(
        rt,
        dwrite,
        tr,
        cfg.open_at_login,
        hover.as_ref() == Some(&Action::ToggleAutostart),
        pal,
    );
    hit_boxes.push(HitBox {
        rect: r,
        action: Action::ToggleAutostart,
    });
    y += ch + 3.0;

    let (r, ch) = draw_settings_card(
        rt, dwrite, cx, y, cw, ICON_COLOR, "应用主题", None, 216.0, false, pal,
    );
    draw_segmented(
        rt,
        dwrite,
        r.right - 16.0,
        y + ch * 0.5,
        64.0,
        &[
            (ThemeMode::System, "跟随系统", Action::SetTheme(ThemeMode::System)),
            (ThemeMode::Dark, "深色", Action::SetTheme(ThemeMode::Dark)),
            (ThemeMode::Light, "浅色", Action::SetTheme(ThemeMode::Light)),
        ],
        &cfg.theme_mode,
        hover,
        pal,
        hit_boxes,
    );
    y += ch + 22.0;

    draw_text(
        rt,
        dwrite,
        "亮度调节",
        rect_f(cx, y, cw, 22.0),
        14.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 28.0;

    let (r, ch) = draw_settings_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_LINK,
        "多屏亮度联动",
        Some("拖动任一滑块时同步调节全部显示器"),
        90.0,
        hover.as_ref() == Some(&Action::ToggleLinked),
        pal,
    );
    let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
    draw_fluent_toggle_with_label(
        rt,
        dwrite,
        tr,
        cfg.linked_sliders,
        hover.as_ref() == Some(&Action::ToggleLinked),
        pal,
    );
    hit_boxes.push(HitBox {
        rect: r,
        action: Action::ToggleLinked,
    });
    y += ch + 3.0;

    let (r, ch) = draw_settings_card(
        rt, dwrite, cx, y, cw, ICON_MOUSE, "滚轮步进", None, 174.0, false, pal,
    );
    draw_segmented(
        rt,
        dwrite,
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
        pal,
        hit_boxes,
    );
    y += ch + 3.0;

    let (r, ch) = draw_settings_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_MOUSE,
        "反转滚轮方向",
        None,
        90.0,
        hover.as_ref() == Some(&Action::ToggleInvertScroll),
        pal,
    );
    let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
    draw_fluent_toggle_with_label(
        rt,
        dwrite,
        tr,
        cfg.invert_scroll,
        hover.as_ref() == Some(&Action::ToggleInvertScroll),
        pal,
    );
    hit_boxes.push(HitBox {
        rect: r,
        action: Action::ToggleInvertScroll,
    });
    y += ch + 3.0;

    let (r, ch) = draw_settings_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_SPARKLE,
        "HDR 感知",
        Some("HDR 开启时调节 Windows SDR 内容亮度"),
        90.0,
        hover.as_ref() == Some(&Action::ToggleHdrSdr),
        pal,
    );
    let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
    draw_fluent_toggle_with_label(
        rt,
        dwrite,
        tr,
        cfg.hdr_sdr_control,
        hover.as_ref() == Some(&Action::ToggleHdrSdr),
        pal,
    );
    hit_boxes.push(HitBox {
        rect: r,
        action: Action::ToggleHdrSdr,
    });
    y += ch + 3.0;

    let (r, ch) = draw_settings_card(
        rt,
        dwrite,
        cx,
        y,
        cw,
        ICON_SLIDERS,
        "软件调光兜底",
        Some("仅对不支持 DDC/CI 的显示器生效"),
        90.0,
        hover.as_ref() == Some(&Action::ToggleSoftwareGamma),
        pal,
    );
    let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
    draw_fluent_toggle_with_label(
        rt,
        dwrite,
        tr,
        cfg.software_gamma_fallback,
        hover.as_ref() == Some(&Action::ToggleSoftwareGamma),
        pal,
    );
    hit_boxes.push(HitBox {
        rect: r,
        action: Action::ToggleSoftwareGamma,
    });
    y += ch + 22.0;

    draw_text(
        rt,
        dwrite,
        "悬浮面板",
        rect_f(cx, y, cw, 22.0),
        14.0,
        WEIGHT_SEMIBOLD,
        pal.text_primary,
        ALIGN_LEFT,
    );
    y += 28.0;

    let panel_toggles = [
        (ICON_CONTRAST, "显示对比度滑块", cfg.show_contrast, Action::ToggleShowContrast),
        (ICON_INPUT, "显示输入源切换", cfg.show_input_source, Action::ToggleShowInput),
        (ICON_MOON, "显示关闭显示器按钮", cfg.show_sleep_button, Action::ToggleShowSleep),
    ];
    for (icon, label, val, act) in panel_toggles {
        let hov = hover.as_ref() == Some(&act);
        let (r, ch) = draw_settings_card(rt, dwrite, cx, y, cw, icon, label, None, 90.0, hov, pal);
        let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
        draw_fluent_toggle_with_label(rt, dwrite, tr, val, hov, pal);
        hit_boxes.push(HitBox {
            rect: r,
            action: act,
        });
        y += ch + 3.0;
    }

    y
}
