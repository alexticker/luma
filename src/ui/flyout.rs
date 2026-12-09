use crate::config::AppConfig;
use crate::monitor::ddcci::COMMON_INPUTS;
use crate::monitor::{HdrState, MonitorSnapshot};
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, D2dCanvas, ICON_BRIGHTNESS, ICON_CONTRAST, ICON_LINK, ICON_MONITOR, ICON_MOON,
    ICON_REFRESH, ICON_SETTINGS, WEIGHT_MEDIUM, WEIGHT_NORMAL, WEIGHT_SEMIBOLD,
    apply_win11_backdrop, draw_fluent_card, draw_fluent_icon, draw_fluent_slider, draw_text,
    fill_rect, fill_rounded_rect, hit_test, rect_f, stroke_rounded_rect,
};
use std::mem::size_of;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, HBRUSH, InvalidateRect, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromPoint, MonitorFromRect, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetCursorPos, GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, PostMessageW,
    RegisterClassExW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE,
    WM_ACTIVATE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::w;

pub const WM_FLYOUT_SET_BRIGHTNESS: u32 = 0x8000 + 20;
pub const WM_FLYOUT_SET_CONTRAST: u32 = 0x8000 + 21;
pub const WM_FLYOUT_SET_INPUT: u32 = 0x8000 + 22;
pub const WM_FLYOUT_TOGGLE_SDR: u32 = 0x8000 + 23;
pub const WM_FLYOUT_ACTION: u32 = 0x8000 + 24;

pub const FLYOUT_ACT_TOGGLE_LINK: usize = 1;
pub const FLYOUT_ACT_REFRESH: usize = 2;
pub const FLYOUT_ACT_SLEEP_DISPLAYS: usize = 3;
pub const FLYOUT_ACT_OPEN_SETTINGS: usize = 4;

const TIMER_SLIDE_ANIM: usize = 1;
const FLYOUT_WIDTH_DIP: f32 = 360.0;
const PAD: f32 = 14.0;
const FOOTER_H: f32 = 46.0;

#[derive(Debug, Clone, PartialEq)]
enum HitRegion {
    FooterLink,
    FooterRefresh,
    FooterSleep,
    FooterSettings,
    BrightnessSlider(usize),
    ContrastSlider(usize),
    HdrBadge(usize),
    InputPill(usize, u32),
}

struct LayoutBox {
    rect: D2D_RECT_F,
    region: HitRegion,
}

struct DragState {
    monitor_idx: usize,
    is_contrast: bool,
    track_left: f32,
    track_right: f32,
}

struct FlyoutState {
    owner_hwnd: HWND,
    canvas: D2dCanvas,
    palette: ThemePalette,
    monitors: Vec<MonitorSnapshot>,
    linked: bool,
    show_contrast: bool,
    show_input_source: bool,
    show_sleep_button: bool,
    scroll_step: i32,
    invert_scroll: bool,
    visible: bool,
    last_hidden_at: Instant,
    hover_region: Option<HitRegion>,
    drag: Option<DragState>,
    hit_boxes: Vec<LayoutBox>,
    slider_tracks: Vec<(usize, bool, f32, f32)>,
    card_rects: Vec<(usize, D2D_RECT_F)>,
    anim_step: u32,
    anim_x: i32,
    anim_target_y: i32,
    anim_start_y: i32,
    tracking_mouse: bool,
}

pub struct FlyoutWindow {
    hwnd: HWND,
    state: *mut FlyoutState,
}

impl FlyoutWindow {
    pub fn create(owner_hwnd: HWND, palette: ThemePalette, cfg: &AppConfig) -> Option<Self> {
        let hinst = unsafe { GetModuleHandleW(None).ok()? };
        let class_name = w!("LumaWin11FlyoutClass");

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(flyout_wnd_proc),
            hInstance: hinst.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            hbrBackground: HBRUSH::default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassExW(&wc);
        }

        let canvas = D2dCanvas::new().ok()?;
        let state = Box::into_raw(Box::new(FlyoutState {
            owner_hwnd,
            canvas,
            palette,
            monitors: Vec::new(),
            linked: cfg.linked_sliders,
            show_contrast: cfg.show_contrast,
            show_input_source: cfg.show_input_source,
            show_sleep_button: cfg.show_sleep_button,
            scroll_step: cfg.scroll_step,
            invert_scroll: cfg.invert_scroll,
            visible: false,
            last_hidden_at: Instant::now() - Duration::from_secs(5),
            hover_region: None,
            drag: None,
            hit_boxes: Vec::new(),
            slider_tracks: Vec::new(),
            card_rects: Vec::new(),
            anim_step: 0,
            anim_x: 0,
            anim_target_y: 0,
            anim_start_y: 0,
            tracking_mouse: false,
        }));

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class_name,
                w!("Luma"),
                WS_POPUP,
                0,
                0,
                360,
                160,
                Some(owner_hwnd),
                None,
                Some(hinst.into()),
                Some(state as *const _),
            )
            .ok()?
        };

        apply_win11_backdrop(hwnd, palette.is_dark, true);
        Some(Self { hwnd, state })
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).visible }
    }

    pub fn was_just_hidden(&self) -> bool {
        unsafe { (*self.state).last_hidden_at.elapsed() < Duration::from_millis(240) }
    }

    pub fn update_data(
        &mut self,
        monitors: Vec<MonitorSnapshot>,
        palette: ThemePalette,
        cfg: &AppConfig,
    ) {
        let st = unsafe { &mut *self.state };
        let theme_changed = st.palette.is_dark != palette.is_dark;
        st.monitors = monitors;
        st.palette = palette;
        st.linked = cfg.linked_sliders;
        st.show_contrast = cfg.show_contrast;
        st.show_input_source = cfg.show_input_source;
        st.show_sleep_button = cfg.show_sleep_button;
        st.scroll_step = cfg.scroll_step;
        st.invert_scroll = cfg.invert_scroll;

        if theme_changed {
            apply_win11_backdrop(self.hwnd, palette.is_dark, true);
        }
        if st.visible {
            self.reposition_only();
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn show_near(&mut self, anchor: Option<RECT>) {
        let st = unsafe { &mut *self.state };
        let (x, target_y, px_w, px_h, scale) = compute_flyout_placement(self.hwnd, st, anchor);
        let slide_offset = (14.0 * scale).round() as i32;

        st.visible = true;
        st.anim_x = x;
        st.anim_target_y = target_y;
        st.anim_start_y = target_y + slide_offset;
        st.anim_step = 0;

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                st.anim_start_y,
                px_w,
                px_h,
                SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
            SetTimer(Some(self.hwnd), TIMER_SLIDE_ANIM, 12, None);
        }
    }

    pub fn hide(&mut self) {
        let st = unsafe { &mut *self.state };
        if !st.visible {
            return;
        }
        st.visible = false;
        st.drag = None;
        st.hover_region = None;
        st.last_hidden_at = Instant::now();
        st.canvas.release_bitmap();
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_SLIDE_ANIM);
            let _ = ReleaseCapture();
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn reposition_only(&self) {
        let st = unsafe { &*self.state };
        let (x, target_y, px_w, px_h, _) = compute_flyout_placement(self.hwnd, st, None);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                x,
                target_y,
                px_w,
                px_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

impl Drop for FlyoutWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            if !self.state.is_null() {
                drop(Box::from_raw(self.state));
            }
        }
    }
}

fn compute_flyout_height_dip(st: &FlyoutState) -> f32 {
    let mut h = PAD; // top padding
    if st.monitors.is_empty() {
        h += 76.0 + PAD;
    } else {
        for (i, m) in st.monitors.iter().enumerate() {
            let mut card_h = 84.0;
            if st.show_contrast && m.contrast.is_some() {
                card_h += 36.0;
            }
            if st.show_input_source && m.input_source.is_some() {
                card_h += 38.0;
            }
            h += card_h;
            if i + 1 < st.monitors.len() {
                h += 8.0;
            }
        }
        h += PAD;
    }
    h += FOOTER_H;
    h.min(620.0)
}

fn compute_flyout_placement(
    hwnd: HWND,
    st: &FlyoutState,
    anchor: Option<RECT>,
) -> (i32, i32, i32, i32, f32) {
    let valid_anchor = anchor.filter(|r| (r.right - r.left) > 0 && (r.bottom - r.top) > 0);
    let hmon = unsafe {
        if let Some(rc) = valid_anchor {
            MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST)
        } else {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
        }
    };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetMonitorInfoW(hmon, &mut mi);
    }
    let work = mi.rcWork;

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let scale = dpi as f32 / 96.0;
    let dip_h = compute_flyout_height_dip(st);
    let px_w = (FLYOUT_WIDTH_DIP * scale).round() as i32;
    let px_h = (dip_h * scale).round() as i32;
    let margin = (12.0 * scale).round() as i32;

    // If the tray icon is pinned directly on the taskbar, center above the icon;
    // if it is inside the floating Windows 11 tray overflow popup, dock cleanly
    // to the bottom-right corner above the taskbar (identical to Quick Settings / Twinkle Tray).
    let overflow_threshold = (24.0 * scale).round() as i32;
    let desired_x = if let Some(rc) = valid_anchor {
        let in_overflow = rc.bottom < (work.bottom - overflow_threshold)
            && rc.top > (work.top + overflow_threshold);
        if in_overflow {
            work.right - px_w - margin
        } else {
            let center_x = (rc.left + rc.right) / 2;
            center_x - px_w / 2
        }
    } else {
        work.right - px_w - margin
    };
    let x = desired_x.clamp(work.left + margin, work.right - px_w - margin);
    let y = (work.bottom - px_h - margin).max(work.top + margin);
    (x, y, px_w, px_h, scale)
}

fn send_owner(st: &FlyoutState, msg: u32, wp: usize, lp: isize) {
    unsafe {
        let _ = PostMessageW(Some(st.owner_hwnd), msg, WPARAM(wp), LPARAM(lp));
    }
}

fn paint_flyout(hwnd: HWND, st: &mut FlyoutState) {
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
    let monitors = st.monitors.clone();
    let linked = st.linked;
    let show_contrast = st.show_contrast;
    let show_input = st.show_input_source;
    let show_sleep = st.show_sleep_button;
    let hover = st.hover_region.clone();
    let drag_info = st.drag.as_ref().map(|d| (d.monitor_idx, d.is_contrast));

    let mut hit_boxes = Vec::new();
    let mut slider_tracks = Vec::new();
    let mut card_rects = Vec::new();

    st.canvas.render(hdc, px_w, px_h, dpi, |rt, dwrite, _stroke, w, h| {
        // 1. Native Win11 Quick-Settings Acrylic surface + subtle bottom footer strip
        let body_h = (h - FOOTER_H).max(1.0);
        fill_rect(rt, rect_f(0.0, 0.0, w, body_h), pal.surface_tint);
        fill_rect(rt, rect_f(0.0, body_h, w, FOOTER_H), pal.footer_bg);
        fill_rect(rt, rect_f(0.0, body_h, w, 1.0), pal.divider);

        // 2. Monitor Cards (authentic Win11 Quick Settings slider card layout)
        let mut y = PAD;
        let card_w = w - PAD * 2.0;

        if monitors.is_empty() {
            let empty_r = rect_f(PAD, y, card_w, 72.0);
            draw_fluent_card(rt, empty_r, 8.0, false, &pal);
            draw_text(
                rt,
                dwrite,
                "未检测到可调节的显示器，点击右下角刷新",
                empty_r,
                13.0,
                WEIGHT_NORMAL,
                pal.text_secondary,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
        } else {
            for (idx, mon) in monitors.iter().enumerate() {
                let has_contrast = show_contrast && mon.contrast.is_some();
                let has_input = show_input && mon.input_source.is_some();
                let mut card_h = 84.0f32;
                if has_contrast {
                    card_h += 36.0;
                }
                if has_input {
                    card_h += 38.0;
                }

                let card_r = rect_f(PAD, y, card_w, card_h);
                card_rects.push((idx, card_r));
                draw_fluent_card(rt, card_r, 8.0, false, &pal);

                let inner_l = card_r.left + 14.0;
                let inner_r = card_r.right - 14.0;
                let row1_y = card_r.top + 10.0;

                // Monitor icon + real EDID model name
                draw_fluent_icon(
                    rt,
                    dwrite,
                    ICON_MONITOR,
                    rect_f(inner_l, row1_y + 1.0, 18.0, 20.0),
                    13.5,
                    pal.text_secondary,
                );
                let title_text = if mon.is_primary && monitors.len() > 1 {
                    format!("{} · 主屏", mon.display_name)
                } else {
                    mon.display_name.clone()
                };
                draw_text(
                    rt,
                    dwrite,
                    &title_text,
                    rect_f(inner_l + 24.0, row1_y, card_w - 120.0, 22.0),
                    13.5,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );

                // Right-aligned Fluent badge (clickable HDR·SDR mode toggle when HDR is active)
                let is_hdr = mon.hdr_state == HdrState::Active;
                let badge_text = mon.backend_badge();
                let badge_w = if is_hdr { 68.0 } else { 52.0 };
                let badge_r = rect_f(inner_r - badge_w, row1_y + 1.0, badge_w, 20.0);
                fill_rounded_rect(
                    rt,
                    badge_r,
                    4.0,
                    if is_hdr {
                        pal.hdr_badge_bg
                    } else {
                        pal.control_recessed
                    },
                );
                if is_hdr && hover == Some(HitRegion::HdrBadge(idx)) {
                    stroke_rounded_rect(rt, badge_r, 4.0, 1.0, pal.hdr_badge_text);
                }
                draw_text(
                    rt,
                    dwrite,
                    badge_text,
                    badge_r,
                    10.5,
                    WEIGHT_MEDIUM,
                    if is_hdr {
                        pal.hdr_badge_text
                    } else {
                        pal.text_muted
                    },
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                );
                if is_hdr && mon.sdr_level.is_some() {
                    hit_boxes.push(LayoutBox {
                        rect: badge_r,
                        region: HitRegion::HdrBadge(idx),
                    });
                }

                // Row 2: Brightness Segoe Fluent Icon + Win11 Slider + Tabular Percentage
                let sl_y = card_r.top + 42.0;
                let sl_h = 32.0;
                draw_fluent_icon(
                    rt,
                    dwrite,
                    ICON_BRIGHTNESS,
                    rect_f(inner_l - 2.0, sl_y, 24.0, sl_h),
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
                let is_hov = hover == Some(HitRegion::BrightnessSlider(idx));
                let is_drag = drag_info == Some((idx, false));
                draw_fluent_slider(
                    rt,
                    track_rect,
                    mon.brightness,
                    is_hov,
                    is_drag,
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
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                );

                // Optional Row 3: Contrast Slider
                let mut extra_y = card_r.top + 82.0;
                if let Some(c_val) = mon.contrast.filter(|_| has_contrast) {
                    fill_rect(rt, rect_f(inner_l, extra_y - 3.0, inner_r - inner_l, 1.0), pal.divider);
                    draw_fluent_icon(
                        rt,
                        dwrite,
                        ICON_CONTRAST,
                        rect_f(inner_l - 2.0, extra_y + 2.0, 24.0, 28.0),
                        15.0,
                        pal.text_secondary,
                    );
                    let c_track = D2D_RECT_F {
                        left: track_l,
                        top: extra_y + 2.0,
                        right: track_r,
                        bottom: extra_y + 30.0,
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
                            top: extra_y + 2.0,
                            right: track_r + 8.0,
                            bottom: extra_y + 30.0,
                        },
                        region: HitRegion::ContrastSlider(idx),
                    });
                    slider_tracks.push((idx, true, track_l, track_r));
                    draw_text(
                        rt,
                        dwrite,
                        &format!("{}%", c_val),
                        rect_f(inner_r - 40.0, extra_y + 2.0, 40.0, 28.0),
                        12.5,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        DWRITE_TEXT_ALIGNMENT_TRAILING,
                    );
                    extra_y += 36.0;
                }

                // Optional Row 4: Input Source Segmented Switcher
                if let Some(cur_in) = mon.input_source.filter(|_| has_input) {
                    fill_rect(rt, rect_f(inner_l, extra_y - 3.0, inner_r - inner_l, 1.0), pal.divider);
                    let seg_w = inner_r - inner_l;
                    let seg_r = rect_f(inner_l, extra_y + 4.0, seg_w, 26.0);
                    fill_rounded_rect(rt, seg_r, 5.0, pal.control_recessed);
                    let count = 5usize;
                    let pill_w = (seg_w - 6.0) / count as f32;
                    for (pi, &(code, label)) in COMMON_INPUTS.iter().take(count).enumerate() {
                        let pr = rect_f(inner_l + 3.0 + pi as f32 * pill_w, extra_y + 6.0, pill_w - 2.0, 22.0);
                        let active = (cur_in & 0xFF) == code;
                        let hov = hover == Some(HitRegion::InputPill(idx, code));
                        if active {
                            fill_rounded_rect(rt, pr, 4.0, pal.pill_active_bg);
                        } else if hov {
                            fill_rounded_rect(rt, pr, 4.0, pal.subtle_hover);
                        }
                        draw_text(
                            rt,
                            dwrite,
                            label,
                            pr,
                            11.0,
                            if active { WEIGHT_SEMIBOLD } else { WEIGHT_NORMAL },
                            if active { pal.pill_active_text } else { pal.text_secondary },
                            DWRITE_TEXT_ALIGNMENT_CENTER,
                        );
                        hit_boxes.push(LayoutBox {
                            rect: pr,
                            region: HitRegion::InputPill(idx, code),
                        });
                    }
                }

                y += card_h + 8.0;
            }
        }

        // 3. Win11 Quick Settings Signature Bottom Footer Strip
        let fy = body_h;
        let status_label = match hover {
            Some(HitRegion::FooterSettings) => "打开 Luma 设置".to_string(),
            Some(HitRegion::FooterSleep) => "关闭显示器屏幕".to_string(),
            Some(HitRegion::FooterRefresh) => "重新扫描显示器".to_string(),
            Some(HitRegion::FooterLink) => {
                if linked {
                    "取消多屏联动".to_string()
                } else {
                    "开启多屏亮度联动".to_string()
                }
            }
            Some(HitRegion::HdrBadge(_)) => "点击切换 HDR · SDR / DDC 模式".to_string(),
            _ => {
                if linked {
                    format!("Luma · 已联动 {} 台显示器", monitors.len())
                } else {
                    "Luma".to_string()
                }
            }
        };

        draw_fluent_icon(
            rt,
            dwrite,
            ICON_BRIGHTNESS,
            rect_f(PAD, fy, 20.0, FOOTER_H),
            14.0,
            pal.sun_glow,
        );
        draw_text(
            rt,
            dwrite,
            &status_label,
            rect_f(PAD + 24.0, fy, 175.0, FOOTER_H),
            12.0,
            WEIGHT_MEDIUM,
            pal.text_secondary,
            ALIGN_LEFT,
        );

        // Right-aligned Segoe Fluent Icon subtle buttons
        let bw = 34.0;
        let bh = 32.0;
        let by = fy + (FOOTER_H - bh) * 0.5;
        let mut bx = w - PAD - bw;

        // Settings
        let r_set = rect_f(bx, by, bw, bh);
        if hover == Some(HitRegion::FooterSettings) {
            fill_rounded_rect(rt, r_set, 5.0, pal.subtle_hover);
        }
        draw_fluent_icon(rt, dwrite, ICON_SETTINGS, r_set, 15.0, pal.text_primary);
        hit_boxes.push(LayoutBox {
            rect: r_set,
            region: HitRegion::FooterSettings,
        });
        bx -= bw + 4.0;

        // Sleep displays
        if show_sleep {
            let r_slp = rect_f(bx, by, bw, bh);
            if hover == Some(HitRegion::FooterSleep) {
                fill_rounded_rect(rt, r_slp, 5.0, pal.subtle_hover);
            }
            draw_fluent_icon(rt, dwrite, ICON_MOON, r_slp, 15.0, pal.text_primary);
            hit_boxes.push(LayoutBox {
                rect: r_slp,
                region: HitRegion::FooterSleep,
            });
            bx -= bw + 4.0;
        }

        // Refresh
        let r_ref = rect_f(bx, by, bw, bh);
        if hover == Some(HitRegion::FooterRefresh) {
            fill_rounded_rect(rt, r_ref, 5.0, pal.subtle_hover);
        }
        draw_fluent_icon(rt, dwrite, ICON_REFRESH, r_ref, 14.5, pal.text_primary);
        hit_boxes.push(LayoutBox {
            rect: r_ref,
            region: HitRegion::FooterRefresh,
        });
        bx -= bw + 4.0;

        // Link sliders toggle
        if monitors.len() >= 2 || linked {
            let r_lnk = rect_f(bx, by, bw, bh);
            if linked {
                fill_rounded_rect(rt, r_lnk, 5.0, pal.pill_active_bg);
            } else if hover == Some(HitRegion::FooterLink) {
                fill_rounded_rect(rt, r_lnk, 5.0, pal.subtle_hover);
            }
            draw_fluent_icon(
                rt,
                dwrite,
                ICON_LINK,
                r_lnk,
                14.5,
                if linked {
                    pal.pill_active_text
                } else {
                    pal.text_primary
                },
            );
            hit_boxes.push(LayoutBox {
                rect: r_lnk,
                region: HitRegion::FooterLink,
            });
        }
    });

    st.hit_boxes = hit_boxes;
    st.slider_tracks = slider_tracks;
    st.card_rects = card_rects;

    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}

fn mouse_dip(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let px_x = (lparam.0 & 0xFFFF) as i16 as f32;
    let px_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let scale = dpi / 96.0;
    (px_x / scale, px_y / scale)
}

fn slider_value_from_x(x: f32, left: f32, right: f32) -> u32 {
    let frac = ((x - left) / (right - left).max(1.0)).clamp(0.0, 1.0);
    (frac * 100.0).round() as u32
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = unsafe {
            &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
        };
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                cs.lpCreateParams as isize,
            );
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
    }

    let ptr = unsafe {
        GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA)
            as *mut FlyoutState
    };
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let st = unsafe { &mut *ptr };

    match msg {
        WM_PAINT => {
            paint_flyout(hwnd, st);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SLIDE_ANIM {
                st.anim_step += 1;
                let total = 8u32;
                let t = (st.anim_step as f32 / total as f32).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - t).powi(3);
                let cur_y = st.anim_start_y
                    + ((st.anim_target_y - st.anim_start_y) as f32 * ease).round() as i32;
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        st.anim_x,
                        cur_y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                if st.anim_step >= total {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_SLIDE_ANIM);
                    }
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let state_code = (wparam.0 & 0xFFFF) as u32;
            if state_code == WA_INACTIVE && st.visible {
                st.visible = false;
                st.drag = None;
                st.hover_region = None;
                st.last_hidden_at = Instant::now();
                st.canvas.release_bitmap();
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_SLIDE_ANIM);
                    let _ = ReleaseCapture();
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && st.visible {
                st.visible = false;
                st.last_hidden_at = Instant::now();
                st.canvas.release_bitmap();
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !st.tracking_mouse {
                st.tracking_mouse = true;
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            let (mx, my) = mouse_dip(hwnd, lparam);

            if let Some(ref drag) = st.drag {
                let val = slider_value_from_x(mx, drag.track_left, drag.track_right);
                let idx = drag.monitor_idx;
                let is_c = drag.is_contrast;
                if let Some(mon) = st.monitors.get_mut(idx) {
                    if is_c {
                        if mon.contrast != Some(val) {
                            mon.contrast = Some(val);
                            send_owner(st, WM_FLYOUT_SET_CONTRAST, idx, val as isize);
                            unsafe {
                                let _ = InvalidateRect(Some(hwnd), None, false);
                            }
                        }
                    } else if mon.brightness != val {
                        let delta = val as i32 - mon.brightness as i32;
                        mon.brightness = val;
                        if st.linked {
                            for (i, other) in st.monitors.iter_mut().enumerate() {
                                if i != idx && other.is_controllable() {
                                    other.brightness =
                                        (other.brightness as i32 + delta).clamp(0, 100) as u32;
                                }
                            }
                        }
                        send_owner(st, WM_FLYOUT_SET_BRIGHTNESS, idx, val as isize);
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                }
                return LRESULT(0);
            }

            let new_hover = st
                .hit_boxes
                .iter()
                .rev()
                .find(|b| hit_test(b.rect, mx, my))
                .map(|b| b.region.clone());
            if new_hover != st.hover_region {
                st.hover_region = new_hover;
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            st.tracking_mouse = false;
            if st.drag.is_none() && st.hover_region.is_some() {
                st.hover_region = None;
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (mx, my) = mouse_dip(hwnd, lparam);
            let clicked = st
                .hit_boxes
                .iter()
                .rev()
                .find(|b| hit_test(b.rect, mx, my))
                .map(|b| b.region.clone());

            match clicked {
                Some(HitRegion::BrightnessSlider(idx)) => {
                    if let Some(&(_, _, left, right)) =
                        st.slider_tracks.iter().find(|t| t.0 == idx && !t.1)
                    {
                        let val = slider_value_from_x(mx, left, right);
                        st.drag = Some(DragState {
                            monitor_idx: idx,
                            is_contrast: false,
                            track_left: left,
                            track_right: right,
                        });
                        unsafe {
                            SetCapture(hwnd);
                        }
                        if let Some(mon) = st.monitors.get_mut(idx) {
                            let delta = val as i32 - mon.brightness as i32;
                            mon.brightness = val;
                            if st.linked {
                                for (i, other) in st.monitors.iter_mut().enumerate() {
                                    if i != idx && other.is_controllable() {
                                        other.brightness =
                                            (other.brightness as i32 + delta).clamp(0, 100) as u32;
                                    }
                                }
                            }
                        }
                        send_owner(st, WM_FLYOUT_SET_BRIGHTNESS, idx, val as isize);
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                }
                Some(HitRegion::ContrastSlider(idx)) => {
                    if let Some(&(_, _, left, right)) =
                        st.slider_tracks.iter().find(|t| t.0 == idx && t.1)
                    {
                        let val = slider_value_from_x(mx, left, right);
                        st.drag = Some(DragState {
                            monitor_idx: idx,
                            is_contrast: true,
                            track_left: left,
                            track_right: right,
                        });
                        unsafe {
                            SetCapture(hwnd);
                        }
                        if let Some(mon) = st.monitors.get_mut(idx) {
                            mon.contrast = Some(val);
                        }
                        send_owner(st, WM_FLYOUT_SET_CONTRAST, idx, val as isize);
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                }
                Some(HitRegion::HdrBadge(idx)) => {
                    send_owner(st, WM_FLYOUT_TOGGLE_SDR, idx, 0);
                }
                Some(HitRegion::InputPill(idx, code)) => {
                    if let Some(mon) = st.monitors.get_mut(idx) {
                        mon.input_source = Some(code);
                    }
                    send_owner(st, WM_FLYOUT_SET_INPUT, idx, code as isize);
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                Some(HitRegion::FooterLink) => {
                    send_owner(st, WM_FLYOUT_ACTION, FLYOUT_ACT_TOGGLE_LINK, 0);
                }
                Some(HitRegion::FooterRefresh) => {
                    send_owner(st, WM_FLYOUT_ACTION, FLYOUT_ACT_REFRESH, 0);
                }
                Some(HitRegion::FooterSleep) => {
                    st.visible = false;
                    st.last_hidden_at = Instant::now();
                    st.canvas.release_bitmap();
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    send_owner(st, WM_FLYOUT_ACTION, FLYOUT_ACT_SLEEP_DISPLAYS, 0);
                }
                Some(HitRegion::FooterSettings) => {
                    // Keep flyout briefly in foreground while host opens & foregrounds Settings,
                    // then host hides flyout so Windows preserves our foreground lock!
                    send_owner(st, WM_FLYOUT_ACTION, FLYOUT_ACT_OPEN_SETTINGS, 0);
                }
                None => {}
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if st.drag.is_some() {
                st.drag = None;
                unsafe {
                    let _ = ReleaseCapture();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let wheel_delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            let notches = (wheel_delta as i32 / 120).clamp(-3, 3);
            if notches != 0 && !st.monitors.is_empty() {
                let dir = if st.invert_scroll { -notches } else { notches };
                let delta = dir * st.scroll_step.max(1);

                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                    let _ = ScreenToClient(hwnd, &mut pt);
                }
                let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
                let (mx, my) = (pt.x as f32 / (dpi / 96.0), pt.y as f32 / (dpi / 96.0));
                let target_idx = st
                    .card_rects
                    .iter()
                    .find(|(_, r)| hit_test(*r, mx, my))
                    .map(|(i, _)| *i)
                    .unwrap_or(0);

                if let Some(mon) = st.monitors.get_mut(target_idx) {
                    let next = (mon.brightness as i32 + delta).clamp(0, 100) as u32;
                    mon.brightness = next;
                    if st.linked {
                        for (i, other) in st.monitors.iter_mut().enumerate() {
                            if i != target_idx && other.is_controllable() {
                                other.brightness =
                                    (other.brightness as i32 + delta).clamp(0, 100) as u32;
                            }
                        }
                    }
                    send_owner(st, WM_FLYOUT_SET_BRIGHTNESS, target_idx, next as isize);
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
