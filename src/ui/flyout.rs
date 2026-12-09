use crate::config::AppConfig;
use crate::monitor::ddcci::{COMMON_INPUTS, input_source_label};
use crate::monitor::{HdrState, MonitorSnapshot};
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, D2dCanvas, WEIGHT_MEDIUM, WEIGHT_NORMAL, WEIGHT_SEMIBOLD, apply_win11_backdrop,
    draw_contrast_icon, draw_fluent_slider, draw_link_icon, draw_power_icon, draw_refresh_icon,
    draw_settings_icon, draw_sun_icon, draw_text, fill_rounded_rect, hit_test, rect_f,
    stroke_rounded_rect,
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
    MONITORINFO, MonitorFromPoint, MonitorFromRect, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetCursorPos, GetWindowLongPtrW, IDC_ARROW, KillTimer, LoadCursorW, PostMessageW,
    RegisterClassExW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE,
    WM_ACTIVATE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows_core::w;

/// Custom messages sent from FlyoutWindow back to the main controller window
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
const FLYOUT_WIDTH_DIP: f32 = 368.0;
const PAD_X: f32 = 16.0;
const HEADER_H: f32 = 46.0;

#[derive(Debug, Clone, PartialEq)]
enum HitRegion {
    HeaderLink,
    HeaderRefresh,
    HeaderSleep,
    HeaderSettings,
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
    slider_tracks: Vec<(usize, bool, f32, f32)>, // (mon_idx, is_contrast, left, right)
    card_rects: Vec<(usize, D2D_RECT_F)>,
    // Slide-in animation state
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
                368,
                220,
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

    #[allow(dead_code)]
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).visible }
    }

    /// True if flyout just dismissed on focus loss within 220ms (prevents tray-click reopen bounce).
    pub fn was_just_hidden(&self) -> bool {
        unsafe { (*self.state).last_hidden_at.elapsed() < Duration::from_millis(220) }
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
        let slide_offset = (16.0 * scale).round() as i32;

        st.visible = true;
        st.anim_x = x;
        st.anim_target_y = target_y;
        st.anim_start_y = target_y + slide_offset;
        st.anim_step = 0;

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                x,
                st.anim_start_y,
                px_w,
                px_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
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
    let mut h = HEADER_H + 8.0; // header + top divider breathing
    if st.monitors.is_empty() {
        h += 88.0;
    } else {
        for m in &st.monitors {
            let mut card_h = 84.0; // title row + brightness slider row
            if st.show_contrast && m.contrast.is_some() {
                card_h += 34.0;
            }
            if st.show_input_source && m.input_source.is_some() {
                card_h += 36.0;
            }
            h += card_h + 10.0;
        }
    }
    h += 8.0; // bottom padding
    h.min(640.0)
}

fn compute_flyout_placement(
    hwnd: HWND,
    st: &FlyoutState,
    anchor: Option<RECT>,
) -> (i32, i32, i32, i32, f32) {
    // Ignore empty/off-screen overflow rects from Shell_NotifyIconGetRect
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

    let desired_x = if let Some(rc) = valid_anchor {
        let center_x = (rc.left + rc.right) / 2;
        center_x - px_w / 2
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

    st.hit_boxes.clear();
    st.slider_tracks.clear();
    st.card_rects.clear();

    // Clone lightweight snapshots & UI state before borrowing canvas mutably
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

    st.canvas.render(hdc, px_w, px_h, dpi, |rt, dwrite, stroke, w, h| {
        // 1. Translucent Win11 Acrylic surface tint + subtle 1px glass edge
        let full = rect_f(0.0, 0.0, w, h);
        fill_rounded_rect(rt, full, 0.0, pal.surface_tint);
        stroke_rounded_rect(rt, rect_f(0.5, 0.5, w - 1.0, h - 1.0), 8.0, 1.0, pal.window_border);

        // 2. Header Bar
        let primary_b = monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| monitors.first())
            .map(|m| m.brightness)
            .unwrap_or(75);
        draw_sun_icon(rt, stroke, PAD_X + 10.0, HEADER_H * 0.5, 8.5, primary_b, pal.sun_glow);
        draw_text(
            rt,
            dwrite,
            "Luma",
            rect_f(PAD_X + 26.0, 0.0, 80.0, HEADER_H),
            14.5,
            WEIGHT_SEMIBOLD,
            pal.text_primary,
            ALIGN_LEFT,
        );

        // Header action icon buttons (right-aligned)
        let btn_size = 30.0f32;
        let btn_y = (HEADER_H - btn_size) * 0.5;
        let mut bx = w - PAD_X - btn_size;

        // Settings button
        let r_set = rect_f(bx, btn_y, btn_size, btn_size);
        if hover == Some(HitRegion::HeaderSettings) {
            fill_rounded_rect(rt, r_set, 6.0, pal.pill_hover);
        }
        draw_settings_icon(rt, stroke, bx + btn_size * 0.5, btn_y + btn_size * 0.5, pal.text_secondary);
        hit_boxes.push(LayoutBox {
            rect: r_set,
            region: HitRegion::HeaderSettings,
        });
        bx -= btn_size + 4.0;

        // Sleep displays button
        if show_sleep {
            let r_slp = rect_f(bx, btn_y, btn_size, btn_size);
            if hover == Some(HitRegion::HeaderSleep) {
                fill_rounded_rect(rt, r_slp, 6.0, pal.pill_hover);
            }
            draw_power_icon(rt, stroke, bx + btn_size * 0.5, btn_y + btn_size * 0.5, pal.text_secondary);
            hit_boxes.push(LayoutBox {
                rect: r_slp,
                region: HitRegion::HeaderSleep,
            });
            bx -= btn_size + 4.0;
        }

        // Refresh button
        let r_ref = rect_f(bx, btn_y, btn_size, btn_size);
        if hover == Some(HitRegion::HeaderRefresh) {
            fill_rounded_rect(rt, r_ref, 6.0, pal.pill_hover);
        }
        draw_refresh_icon(rt, stroke, bx + btn_size * 0.5, btn_y + btn_size * 0.5, pal.text_secondary);
        hit_boxes.push(LayoutBox {
            rect: r_ref,
            region: HitRegion::HeaderRefresh,
        });
        bx -= btn_size + 4.0;

        // Link sliders toggle button (shown when >= 2 monitors, or active)
        if monitors.len() >= 2 || linked {
            let r_lnk = rect_f(bx, btn_y, btn_size, btn_size);
            if linked {
                fill_rounded_rect(rt, r_lnk, 6.0, pal.pill_active_bg);
            } else if hover == Some(HitRegion::HeaderLink) {
                fill_rounded_rect(rt, r_lnk, 6.0, pal.pill_hover);
            }
            let ic_col = if linked {
                pal.pill_active_text
            } else {
                pal.text_secondary
            };
            draw_link_icon(rt, stroke, bx + btn_size * 0.5, btn_y + btn_size * 0.5, ic_col);
            hit_boxes.push(LayoutBox {
                rect: r_lnk,
                region: HitRegion::HeaderLink,
            });
        }

        // Subtle header divider
        fill_rounded_rect(rt, rect_f(PAD_X, HEADER_H, w - PAD_X * 2.0, 1.0), 0.5, pal.divider);

        // 3. Monitor Cards
        let mut y = HEADER_H + 10.0;
        let card_w = w - PAD_X * 2.0;

        if monitors.is_empty() {
            let empty_r = rect_f(PAD_X, y, card_w, 72.0);
            fill_rounded_rect(rt, empty_r, 10.0, pal.card_bg);
            stroke_rounded_rect(rt, empty_r, 10.0, 1.0, pal.card_border);
            draw_text(
                rt,
                dwrite,
                "未检测到可调节的显示器，点击右上角刷新重试",
                empty_r,
                12.5,
                WEIGHT_NORMAL,
                pal.text_secondary,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
            return;
        }

        for (idx, mon) in monitors.iter().enumerate() {
            let has_contrast_row = show_contrast && mon.contrast.is_some();
            let has_input_row = show_input && mon.input_source.is_some();
            let mut card_h = 84.0f32;
            if has_contrast_row {
                card_h += 34.0;
            }
            if has_input_row {
                card_h += 36.0;
            }

            let card_r = rect_f(PAD_X, y, card_w, card_h);
            card_rects.push((idx, card_r));

            let card_hovered = matches!(
                hover,
                Some(HitRegion::BrightnessSlider(i))
                    | Some(HitRegion::ContrastSlider(i))
                    | Some(HitRegion::HdrBadge(i))
                    | Some(HitRegion::InputPill(i, _))
                    if i == idx
            );
            fill_rounded_rect(
                rt,
                card_r,
                10.0,
                if card_hovered { pal.card_bg_hover } else { pal.card_bg },
            );
            stroke_rounded_rect(rt, card_r, 10.0, 1.0, pal.card_border);

            // Title row inside card
            let inner_l = card_r.left + 14.0;
            let inner_r = card_r.right - 14.0;
            let title_y = card_r.top + 10.0;

            let title_text = if mon.is_primary && monitors.len() > 1 {
                format!("{} · 主屏", mon.display_name)
            } else {
                mon.display_name.clone()
            };
            draw_text(
                rt,
                dwrite,
                &title_text,
                rect_f(inner_l, title_y, card_w - 110.0, 22.0),
                13.0,
                WEIGHT_MEDIUM,
                pal.text_primary,
                ALIGN_LEFT,
            );

            // Backend / HDR clickable pill badge on top-right of card
            let badge_text = mon.backend_badge();
            let badge_w = if mon.hdr_state == HdrState::Active {
                68.0
            } else {
                54.0
            };
            let badge_r = rect_f(inner_r - badge_w, title_y + 1.0, badge_w, 20.0);
            let is_hdr = mon.hdr_state == HdrState::Active;
            let badge_bg = if is_hdr {
                pal.hdr_badge_bg
            } else {
                pal.pill_bg
            };
            let badge_fg = if is_hdr {
                pal.hdr_badge_text
            } else {
                pal.text_muted
            };
            fill_rounded_rect(rt, badge_r, 5.0, badge_bg);
            if is_hdr && hover == Some(HitRegion::HdrBadge(idx)) {
                stroke_rounded_rect(rt, badge_r, 5.0, 1.0, pal.hdr_badge_text);
            }
            draw_text(
                rt,
                dwrite,
                badge_text,
                badge_r,
                10.5,
                WEIGHT_SEMIBOLD,
                badge_fg,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
            if is_hdr && mon.sdr_level.is_some() {
                hit_boxes.push(LayoutBox {
                    rect: badge_r,
                    region: HitRegion::HdrBadge(idx),
                });
            }

            // Main Brightness Slider Row
            let sl_y = card_r.top + 42.0;
            let sl_h = 30.0;
            let sun_color = if mon.using_sdr {
                pal.hdr_badge_text
            } else {
                pal.sun_glow
            };
            draw_sun_icon(rt, stroke, inner_l + 9.0, sl_y + sl_h * 0.5, 8.2, mon.brightness, sun_color);

            let track_l = inner_l + 30.0;
            let track_r = inner_r - 42.0;
            let track_rect = D2D_RECT_F {
                left: track_l,
                top: sl_y,
                right: track_r,
                bottom: sl_y + sl_h,
            };
            let is_hov = hover == Some(HitRegion::BrightnessSlider(idx));
            let is_drag = drag_info == Some((idx, false));
            let fill_ov = if mon.using_sdr {
                Some(pal.hdr_badge_text)
            } else {
                None
            };
            draw_fluent_slider(rt, track_rect, mon.brightness, is_hov, is_drag, &pal, fill_ov);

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

            // Brightness numeric readout
            let pct_txt = format!("{}%", mon.brightness);
            draw_text(
                rt,
                dwrite,
                &pct_txt,
                rect_f(inner_r - 38.0, sl_y, 38.0, sl_h),
                13.5,
                WEIGHT_SEMIBOLD,
                pal.text_primary,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
            );

            // Optional Row 3: Contrast Slider
            let mut next_y = card_r.top + 80.0;
            if let Some(c_val) = mon.contrast.filter(|_| has_contrast_row) {
                draw_contrast_icon(rt, inner_l + 9.0, next_y + 13.0, 6.8, pal.text_secondary);
                let c_track = D2D_RECT_F {
                    left: track_l,
                    top: next_y,
                    right: track_r,
                    bottom: next_y + 26.0,
                };
                let c_hov = hover == Some(HitRegion::ContrastSlider(idx));
                let c_drag = drag_info == Some((idx, true));
                draw_fluent_slider(
                    rt,
                    c_track,
                    c_val,
                    c_hov,
                    c_drag,
                    &pal,
                    Some(pal.text_secondary),
                );
                hit_boxes.push(LayoutBox {
                    rect: D2D_RECT_F {
                        left: track_l - 8.0,
                        top: next_y,
                        right: track_r + 8.0,
                        bottom: next_y + 26.0,
                    },
                    region: HitRegion::ContrastSlider(idx),
                });
                slider_tracks.push((idx, true, track_l, track_r));
                draw_text(
                    rt,
                    dwrite,
                    &format!("{}%", c_val),
                    rect_f(inner_r - 38.0, next_y, 38.0, 26.0),
                    12.0,
                    WEIGHT_NORMAL,
                    pal.text_secondary,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                );
                next_y += 34.0;
            }

            // Optional Row 4: Quick Input Source Pills
            if let Some(cur_in) = mon.input_source.filter(|_| has_input_row) {
                let mut px = inner_l;
                for &(code, label) in COMMON_INPUTS.iter().take(5) {
                    let pw = 54.0f32;
                    let pr = rect_f(px, next_y + 2.0, pw, 22.0);
                    let active = (cur_in & 0xFF) == code;
                    let pill_hov = hover == Some(HitRegion::InputPill(idx, code));
                    let bg = if active {
                        pal.pill_active_bg
                    } else if pill_hov {
                        pal.pill_hover
                    } else {
                        pal.pill_bg
                    };
                    let fg = if active {
                        pal.pill_active_text
                    } else {
                        pal.text_secondary
                    };
                    fill_rounded_rect(rt, pr, 5.0, bg);
                    draw_text(
                        rt,
                        dwrite,
                        label,
                        pr,
                        10.5,
                        if active { WEIGHT_SEMIBOLD } else { WEIGHT_NORMAL },
                        fg,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                    hit_boxes.push(LayoutBox {
                        rect: pr,
                        region: HitRegion::InputPill(idx, code),
                    });
                    px += pw + 5.0;
                }
                let _ = input_source_label(cur_in);
            }

            y += card_h + 10.0;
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
        }
        return LRESULT(1);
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
                let total = 8u32; // ~96ms snappy Win11 ease-out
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
                Some(HitRegion::HeaderLink) => {
                    send_owner(st, WM_FLYOUT_ACTION, FLYOUT_ACT_TOGGLE_LINK, 0);
                }
                Some(HitRegion::HeaderRefresh) => {
                    send_owner(st, WM_FLYOUT_ACTION, FLYOUT_ACT_REFRESH, 0);
                }
                Some(HitRegion::HeaderSleep) => {
                    st.visible = false;
                    st.last_hidden_at = Instant::now();
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    send_owner(st, WM_FLYOUT_ACTION, FLYOUT_ACT_SLEEP_DISPLAYS, 0);
                }
                Some(HitRegion::HeaderSettings) => {
                    st.visible = false;
                    st.last_hidden_at = Instant::now();
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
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

                // Find which monitor card cursor is hovering over (default to index 0)
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                    let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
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
