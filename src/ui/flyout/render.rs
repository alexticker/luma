use super::{FOOTER_H, FlyoutState, HitRegion, LayoutBox, PAD_TOP, PAD_X};
use crate::monitor::HdrState;
use crate::monitor::ddcci::COMMON_INPUTS;
use crate::ui::d2d::{
    ALIGN_LEFT, ICON_BRIGHTNESS, ICON_CONTRAST, ICON_LINK, ICON_MOON, ICON_REFRESH, ICON_SETTINGS,
    WEIGHT_MEDIUM, WEIGHT_NORMAL, WEIGHT_SEMIBOLD, draw_fluent_icon, draw_fluent_slider, draw_text,
    fill_rect, fill_rounded_rect, rect_f, stroke_rounded_rect,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

pub fn paint_flyout(hwnd: HWND, st: &mut FlyoutState) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let px_w = (rc.right - rc.left).max(1);
    let px_h = (rc.bottom - rc.top).max(1);
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);

    let pal = st.palette;
    let s = crate::i18n::strings(st.language);
    let monitors = st.monitors.clone();
    let linked = st.linked;
    let show_contrast = st.show_contrast;
    let show_input = st.show_input_source;
    let show_sleep = st.show_sleep_button;
    let focus = st.focus.clone();
    let hover = st.hover_region.clone();
    let drag_info = st.drag.as_ref().map(|d| (d.monitor_idx, d.is_contrast));

    let mut hit_boxes = Vec::new();
    let mut slider_tracks = Vec::new();
    let mut row_rects = Vec::new();

    st.canvas.render(hdc, px_w, px_h, dpi, |rt, dwrite, _stroke, w, h| {
        let body_h = (h - FOOTER_H).max(1.0);

        fill_rect(rt, rect_f(0.0, body_h, w, FOOTER_H), pal.footer_bg);
        fill_rect(rt, rect_f(0.0, body_h, w, 1.0), pal.footer_edge);

        let inner_l = PAD_X;
        let inner_r = w - PAD_X;
        let mut y = PAD_TOP;

        if monitors.is_empty() {
            draw_text(
                rt,
                dwrite,
                s.no_displays,
                rect_f(inner_l, y, inner_r - inner_l, 56.0),
                13.5,
                WEIGHT_NORMAL,
                pal.text_secondary,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
        } else {
            for (idx, mon) in monitors.iter().enumerate() {
                let has_contrast = show_contrast && mon.contrast.is_some();
                let has_input = show_input && mon.input_source.is_some();
                let mut row_h = 66.0f32;
                if has_contrast {
                    row_h += 34.0;
                }
                if has_input {
                    row_h += 36.0;
                }
                row_rects.push((idx, rect_f(0.0, y, w, row_h)));

                let is_hdr = mon.hdr_state == HdrState::Active;
                draw_text(
                    rt,
                    dwrite,
                    &mon.display_name,
                    rect_f(
                        inner_l,
                        y,
                        inner_r - inner_l - if is_hdr { 72.0 } else { 0.0 },
                        22.0,
                    ),
                    14.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );

                if is_hdr {
                    let badge_text = if mon.using_sdr { "HDR · SDR" } else { "HDR" };
                    let badge_w = if mon.using_sdr { 66.0 } else { 42.0 };
                    let badge_r = rect_f(inner_r - badge_w, y + 1.0, badge_w, 20.0);
                    fill_rounded_rect(rt, badge_r, 4.0, pal.hdr_badge_bg);
                    if hover == Some(HitRegion::HdrBadge(idx)) {
                        stroke_rounded_rect(rt, badge_r, 4.0, 1.0, pal.hdr_badge_text);
                    }
                    draw_text(
                        rt,
                        dwrite,
                        badge_text,
                        badge_r,
                        10.5,
                        WEIGHT_MEDIUM,
                        pal.hdr_badge_text,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                    if mon.sdr_level.is_some() {
                        hit_boxes.push(LayoutBox {
                            rect: badge_r,
                            region: HitRegion::HdrBadge(idx),
                        });
                    }
                }

                let sl_y = y + 30.0;
                let sl_h = 32.0;
                draw_fluent_icon(
                    rt,
                    dwrite,
                    ICON_BRIGHTNESS,
                    rect_f(inner_l - 4.0, sl_y, 24.0, sl_h),
                    16.5,
                    if mon.using_sdr {
                        pal.hdr_badge_text
                    } else {
                        pal.text_primary
                    },
                );

                let track_l = inner_l + 30.0;
                let track_r = inner_r - 44.0;
                let track_rect = D2D_RECT_F {
                    left: track_l,
                    top: sl_y,
                    right: track_r,
                    bottom: sl_y + sl_h,
                };
                draw_fluent_slider(
                    rt,
                    track_rect,
                    mon.brightness,
                    hover == Some(HitRegion::BrightnessSlider(idx)),
                    drag_info == Some((idx, false)),
                    &pal,
                    if mon.using_sdr {
                        Some(pal.hdr_badge_text)
                    } else {
                        None
                    },
                );
                hit_boxes.push(LayoutBox {
                    rect: D2D_RECT_F {
                        left: track_l - 8.0,
                        top: sl_y,
                        right: track_r + 8.0,
                        bottom: sl_y + sl_h,
                    },
                    region: HitRegion::BrightnessSlider(idx),
                });
                slider_tracks.push((idx, false, track_l, track_r));

                draw_text(
                    rt,
                    dwrite,
                    &format!("{}%", mon.brightness),
                    rect_f(inner_r - 40.0, sl_y, 40.0, sl_h),
                    14.0,
                    WEIGHT_NORMAL,
                    pal.text_primary,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                );

                let mut extra_y = y + 66.0;
                if let Some(c_val) = mon.contrast.filter(|_| has_contrast) {
                    draw_fluent_icon(
                        rt,
                        dwrite,
                        ICON_CONTRAST,
                        rect_f(inner_l - 4.0, extra_y, 24.0, 28.0),
                        15.0,
                        pal.text_secondary,
                    );
                    let c_track = D2D_RECT_F {
                        left: track_l,
                        top: extra_y,
                        right: track_r,
                        bottom: extra_y + 28.0,
                    };
                    draw_fluent_slider(
                        rt,
                        c_track,
                        c_val,
                        hover == Some(HitRegion::ContrastSlider(idx)),
                        drag_info == Some((idx, true)),
                        &pal,
                        Some(pal.text_secondary),
                    );
                    hit_boxes.push(LayoutBox {
                        rect: D2D_RECT_F {
                            left: track_l - 8.0,
                            top: extra_y,
                            right: track_r + 8.0,
                            bottom: extra_y + 28.0,
                        },
                        region: HitRegion::ContrastSlider(idx),
                    });
                    slider_tracks.push((idx, true, track_l, track_r));
                    draw_text(
                        rt,
                        dwrite,
                        &format!("{}%", c_val),
                        rect_f(inner_r - 40.0, extra_y, 40.0, 28.0),
                        12.5,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        DWRITE_TEXT_ALIGNMENT_TRAILING,
                    );
                    extra_y += 34.0;
                }

                if let Some(cur_in) = mon.input_source.filter(|_| has_input) {
                    let pill_w = 56.0;
                    let gap = 6.0;
                    let mut px = inner_l;
                    for &(code, label) in COMMON_INPUTS.iter().take(5) {
                        if px + pill_w > inner_r + 1.0 {
                            break;
                        }
                        let pr = rect_f(px, extra_y + 4.0, pill_w, 24.0);
                        let active = cur_in == code;
                        let hov = hover == Some(HitRegion::InputPill(idx, code));
                        let bg = if active {
                            pal.accent
                        } else if hov {
                            pal.subtle_hover
                        } else {
                            pal.control_recessed
                        };
                        fill_rounded_rect(rt, pr, 4.0, bg);
                        draw_text(
                            rt,
                            dwrite,
                            label,
                            pr,
                            11.5,
                            if active { WEIGHT_MEDIUM } else { WEIGHT_NORMAL },
                            if active {
                                pal.accent_text
                            } else {
                                pal.text_secondary
                            },
                            DWRITE_TEXT_ALIGNMENT_CENTER,
                        );
                        hit_boxes.push(LayoutBox {
                            rect: pr,
                            region: HitRegion::InputPill(idx, code),
                        });
                        px += pill_w + gap;
                    }
                }

                y += row_h + 14.0;
            }
        }

        // Bottom footer action buttons
        let foot_cy = body_h + (FOOTER_H - 32.0) * 0.5;
        let btn_sz = 32.0;
        let btn_gap = 4.0;
        let mut bx = w - PAD_X - btn_sz;

        let set_r = rect_f(bx, foot_cy, btn_sz, btn_sz);
        if hover == Some(HitRegion::FooterSettings) {
            fill_rounded_rect(rt, set_r, 4.0, pal.subtle_hover);
        }
        draw_fluent_icon(rt, dwrite, ICON_SETTINGS, set_r, 15.0, pal.text_primary);
        hit_boxes.push(LayoutBox {
            rect: set_r,
            region: HitRegion::FooterSettings,
        });
        bx -= btn_sz + btn_gap;

        if show_sleep {
            let slp_r = rect_f(bx, foot_cy, btn_sz, btn_sz);
            if hover == Some(HitRegion::FooterSleep) {
                fill_rounded_rect(rt, slp_r, 4.0, pal.subtle_hover);
            }
            draw_fluent_icon(rt, dwrite, ICON_MOON, slp_r, 14.5, pal.text_primary);
            hit_boxes.push(LayoutBox {
                rect: slp_r,
                region: HitRegion::FooterSleep,
            });
            bx -= btn_sz + btn_gap;
        }

        let ref_r = rect_f(bx, foot_cy, btn_sz, btn_sz);
        if hover == Some(HitRegion::FooterRefresh) {
            fill_rounded_rect(rt, ref_r, 4.0, pal.subtle_hover);
        }
        draw_fluent_icon(rt, dwrite, ICON_REFRESH, ref_r, 14.5, pal.text_primary);
        hit_boxes.push(LayoutBox {
            rect: ref_r,
            region: HitRegion::FooterRefresh,
        });
        bx -= btn_sz + btn_gap;

        if monitors.len() > 1 {
            let link_r = rect_f(bx, foot_cy, btn_sz, btn_sz);
            let bg = if linked {
                Some(pal.accent)
            } else if hover == Some(HitRegion::FooterLink) {
                Some(pal.subtle_hover)
            } else {
                None
            };
            if let Some(c) = bg {
                fill_rounded_rect(rt, link_r, 4.0, c);
            }
            draw_fluent_icon(
                rt,
                dwrite,
                ICON_LINK,
                link_r,
                14.5,
                if linked {
                    pal.accent_text
                } else {
                    pal.text_primary
                },
            );
            hit_boxes.push(LayoutBox {
                rect: link_r,
                region: HitRegion::FooterLink,
            });
        }

        if let Some(hit) = hit_boxes.iter().find(|h| Some(&h.region) == focus.as_ref()) {
            stroke_rounded_rect(rt, hit.rect, 4., 1.5, pal.text_primary);
        }
        let status_label = match hover.or(focus.clone()) {
            Some(HitRegion::FooterSettings) => Some(s.menu_settings),
            Some(HitRegion::FooterSleep) => Some(s.menu_turn_off),
            Some(HitRegion::FooterRefresh) => Some(s.menu_refresh),
            Some(HitRegion::FooterLink) => {
                Some(if linked { s.menu_unlink_displays } else { s.menu_link_displays })
            }
            _ => None,
        };
        if let Some(label) = status_label {
            draw_text(
                rt,
                dwrite,
                label,
                rect_f(PAD_X, body_h, 184.0, FOOTER_H),
                12.0,
                WEIGHT_NORMAL,
                pal.text_secondary,
                ALIGN_LEFT,
            );
        }
    });

    st.hit_boxes = hit_boxes;
    super::accessibility::publish(hwnd, dpi, st);
    st.slider_tracks = slider_tracks;
    st.row_rects = row_rects;

    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}
