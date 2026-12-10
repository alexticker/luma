mod anim;
mod render;

use anim::{
    AnimMode, CLOSE_DURATION_SECS, OPEN_DURATION_SECS, OPEN_FADE_SECS, VsyncDriver,
    WM_FLYOUT_VSYNC, cubic_bezier_ease_out,
};
use crate::config::{AppConfig, Language};
use crate::monitor::MonitorSnapshot;
use crate::theme::ThemePalette;
use crate::ui::d2d::{D2dCanvas, apply_win11_backdrop, hit_test, monitor_dpi};
use std::mem::size_of;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HBRUSH, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromRect, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos,
    GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA, LoadCursorW, PostMessageW,
    RegisterClassExW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WA_INACTIVE, WM_ACTIVATE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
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

const FLYOUT_WIDTH_DIP: f32 = 360.0;
pub(super) const PAD_X: f32 = 20.0;
pub(super) const PAD_TOP: f32 = 16.0;
pub(super) const FOOTER_H: f32 = 44.0;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum HitRegion {
    FooterLink,
    FooterRefresh,
    FooterSleep,
    FooterSettings,
    BrightnessSlider(usize),
    ContrastSlider(usize),
    HdrBadge(usize),
    InputPill(usize, u32),
}

pub(super) struct LayoutBox {
    pub rect: D2D_RECT_F,
    pub region: HitRegion,
}

pub(super) struct DragState {
    pub monitor_idx: usize,
    pub is_contrast: bool,
    pub track_left: f32,
    pub track_right: f32,
}

pub(super) struct FlyoutState {
    owner_hwnd: HWND,
    pub canvas: D2dCanvas,
    pub palette: ThemePalette,
    pub language: Language,
    pub monitors: Vec<MonitorSnapshot>,
    pub linked: bool,
    pub show_contrast: bool,
    pub show_input_source: bool,
    pub show_sleep_button: bool,
    scroll_step: i32,
    invert_scroll: bool,
    visible: bool,
    last_hidden_at: Instant,
    pub hover_region: Option<HitRegion>,
    pub drag: Option<DragState>,
    pub hit_boxes: Vec<LayoutBox>,
    pub slider_tracks: Vec<(usize, bool, f32, f32)>,
    pub row_rects: Vec<(usize, D2D_RECT_F)>,
    tracking_mouse: bool,
    vsync: Option<VsyncDriver>,
    anim_mode: AnimMode,
    anim_started: Instant,
    anim_x: i32,
    anim_from_y: f32,
    anim_to_y: f32,
    anim_cur_y: f32,
    anim_from_alpha: f32,
    anim_cur_alpha: f32,
    anim_scale: f32,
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
            language: cfg.language,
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
            row_rects: Vec::new(),
            tracking_mouse: false,
            vsync: None,
            anim_mode: AnimMode::Idle,
            anim_started: Instant::now(),
            anim_x: 0,
            anim_from_y: 0.0,
            anim_to_y: 0.0,
            anim_cur_y: 0.0,
            anim_from_alpha: 0.0,
            anim_cur_alpha: 0.0,
            anim_scale: 1.0,
        }));

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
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

        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            (*state).vsync = Some(VsyncDriver::spawn(hwnd, WM_FLYOUT_VSYNC, "luma-flyout-vsync"));
        }

        apply_win11_backdrop(hwnd, palette.is_dark, true);
        Some(Self { hwnd, state })
    }

    pub fn is_visible(&self) -> bool {
        let st = unsafe { &*self.state };
        st.visible && st.anim_mode != AnimMode::Closing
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
        st.language = cfg.language;
        st.linked = cfg.linked_sliders;
        st.show_contrast = cfg.show_contrast;
        st.show_input_source = cfg.show_input_source;
        st.show_sleep_button = cfg.show_sleep_button;
        st.scroll_step = cfg.scroll_step;
        st.invert_scroll = cfg.invert_scroll;

        if theme_changed {
            apply_win11_backdrop(self.hwnd, palette.is_dark, true);
        }
        if st.visible && st.anim_mode == AnimMode::Idle {
            self.reposition_only();
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn show_near(&mut self, anchor: Option<RECT>) {
        let st = unsafe { &mut *self.state };
        let (x, target_y, px_w, px_h, scale) = compute_flyout_placement(st, anchor);
        let slide_offset = (42.0 * scale).round();

        let (start_y, start_alpha) = if st.visible && st.anim_mode == AnimMode::Closing {
            (st.anim_cur_y, st.anim_cur_alpha)
        } else {
            (target_y as f32 + slide_offset, 0.0)
        };

        st.visible = true;
        st.anim_mode = AnimMode::Opening;
        st.anim_started = Instant::now();
        st.anim_x = x;
        st.anim_from_y = start_y;
        st.anim_to_y = target_y as f32;
        st.anim_cur_y = start_y;
        st.anim_from_alpha = start_alpha;
        st.anim_cur_alpha = start_alpha;
        st.anim_scale = scale;

        unsafe {
            let _ = SetLayeredWindowAttributes(
                self.hwnd,
                COLORREF(0),
                (start_alpha.round() as u8).max(1),
                LWA_ALPHA,
            );
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                start_y.round() as i32,
                px_w,
                px_h,
                SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        if let Some(ref vs) = st.vsync {
            vs.start();
        }
    }

    pub fn hide(&mut self) {
        let st = unsafe { &mut *self.state };
        hide_immediate(self.hwnd, st);
    }

    fn reposition_only(&self) {
        let st = unsafe { &mut *self.state };
        let (x, target_y, px_w, px_h, scale) = compute_flyout_placement(st, None);
        st.anim_x = x;
        st.anim_to_y = target_y as f32;
        st.anim_cur_y = target_y as f32;
        st.anim_scale = scale;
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
            if !self.state.is_null() {
                if let Some(ref vs) = (*self.state).vsync {
                    vs.stop();
                }
            }
            let _ = DestroyWindow(self.hwnd);
            if !self.state.is_null() {
                drop(Box::from_raw(self.state));
            }
        }
    }
}

fn begin_close_anim(st: &mut FlyoutState) {
    if !st.visible || st.anim_mode == AnimMode::Closing {
        return;
    }
    st.drag = None;
    st.hover_region = None;
    st.last_hidden_at = Instant::now();
    st.anim_mode = AnimMode::Closing;
    st.anim_started = Instant::now();
    st.anim_from_y = st.anim_cur_y;
    st.anim_to_y = st.anim_cur_y + (20.0 * st.anim_scale);
    st.anim_from_alpha = st.anim_cur_alpha.max(1.0);
    unsafe {
        let _ = ReleaseCapture();
    }
    if let Some(ref vs) = st.vsync {
        vs.start();
    }
}

fn hide_immediate(hwnd: HWND, st: &mut FlyoutState) {
    if !st.visible && st.anim_mode == AnimMode::Idle {
        return;
    }
    if let Some(ref vs) = st.vsync {
        vs.stop();
    }
    st.visible = false;
    st.anim_mode = AnimMode::Idle;
    st.drag = None;
    st.hover_region = None;
    st.last_hidden_at = Instant::now();
    st.canvas.release_bitmap();
    unsafe {
        let _ = ReleaseCapture();
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn step_vsync_animation(hwnd: HWND, st: &mut FlyoutState) {
    let elapsed = st.anim_started.elapsed().as_secs_f32();
    match st.anim_mode {
        AnimMode::Idle => {
            if let Some(ref vs) = st.vsync {
                vs.stop();
            }
        }
        AnimMode::Opening => {
            let t_pos = (elapsed / OPEN_DURATION_SECS).clamp(0.0, 1.0);
            let ease_pos = cubic_bezier_ease_out(t_pos);
            let cur_y = st.anim_from_y + (st.anim_to_y - st.anim_from_y) * ease_pos;

            let t_alpha = (elapsed / OPEN_FADE_SECS).clamp(0.0, 1.0);
            let ease_alpha = 1.0 - (1.0 - t_alpha) * (1.0 - t_alpha);
            let cur_alpha = st.anim_from_alpha + (255.0 - st.anim_from_alpha) * ease_alpha;

            st.anim_cur_y = cur_y;
            st.anim_cur_alpha = cur_alpha;

            unsafe {
                let _ = SetLayeredWindowAttributes(
                    hwnd,
                    COLORREF(0),
                    (cur_alpha.round() as u8).max(1),
                    LWA_ALPHA,
                );
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    st.anim_x,
                    cur_y.round() as i32,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }

            if t_pos >= 1.0 {
                st.anim_mode = AnimMode::Idle;
                st.anim_cur_y = st.anim_to_y;
                st.anim_cur_alpha = 255.0;
                if let Some(ref vs) = st.vsync {
                    vs.stop();
                }
            }
        }
        AnimMode::Closing => {
            let t = (elapsed / CLOSE_DURATION_SECS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            let cur_y = st.anim_from_y + (st.anim_to_y - st.anim_from_y) * ease;
            let cur_alpha = st.anim_from_alpha * (1.0 - ease);

            st.anim_cur_y = cur_y;
            st.anim_cur_alpha = cur_alpha;

            if t >= 1.0 || cur_alpha <= 1.0 {
                hide_immediate(hwnd, st);
            } else {
                unsafe {
                    let _ = SetLayeredWindowAttributes(
                        hwnd,
                        COLORREF(0),
                        cur_alpha.round() as u8,
                        LWA_ALPHA,
                    );
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        st.anim_x,
                        cur_y.round() as i32,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }
}

fn compute_flyout_height_dip(st: &FlyoutState) -> f32 {
    let mut h = PAD_TOP;
    if st.monitors.is_empty() {
        h += 64.0 + PAD_TOP;
    } else {
        for (i, m) in st.monitors.iter().enumerate() {
            let mut row_h = 66.0;
            if st.show_contrast && m.contrast.is_some() {
                row_h += 34.0;
            }
            if st.show_input_source && m.input_source.is_some() {
                row_h += 36.0;
            }
            h += row_h;
            if i + 1 < st.monitors.len() {
                h += 14.0;
            }
        }
        h += 14.0;
    }
    h += FOOTER_H;
    h.min(620.0)
}

fn compute_flyout_placement(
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

    let dpi = monitor_dpi(hmon);
    let scale = dpi as f32 / 96.0;
    let dip_h = compute_flyout_height_dip(st);
    let px_w = (FLYOUT_WIDTH_DIP * scale).round() as i32;
    let px_h = (dip_h * scale).round() as i32;
    let margin = (12.0 * scale).round() as i32;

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

fn mouse_dip(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let px_x = (lparam.0 & 0xFFFF) as i16 as f32;
    let px_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    (px_x / (dpi / 96.0), px_y / (dpi / 96.0))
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
            render::paint_flyout(hwnd, st);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_FLYOUT_VSYNC => {
            step_vsync_animation(hwnd, st);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let state_code = (wparam.0 & 0xFFFF) as u32;
            if state_code == WA_INACTIVE && st.visible && st.anim_mode != AnimMode::Closing {
                begin_close_anim(st);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && st.visible {
                begin_close_anim(st);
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
                    hide_immediate(hwnd, st);
                    send_owner(st, WM_FLYOUT_ACTION, FLYOUT_ACT_SLEEP_DISPLAYS, 0);
                }
                Some(HitRegion::FooterSettings) => {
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
                    .row_rects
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
