use crate::config::AppConfig;
use crate::monitor::ddcci::COMMON_INPUTS;
use crate::monitor::{HdrState, MonitorSnapshot};
use crate::theme::ThemePalette;
use crate::ui::d2d::{
    ALIGN_LEFT, D2dCanvas, ICON_BRIGHTNESS, ICON_CONTRAST, ICON_LINK, ICON_MOON, ICON_REFRESH,
    ICON_SETTINGS, WEIGHT_MEDIUM, WEIGHT_NORMAL, WEIGHT_SEMIBOLD, apply_win11_backdrop,
    draw_fluent_icon, draw_fluent_slider, draw_text, fill_rect, fill_rounded_rect, hit_test,
    rect_f, stroke_rounded_rect,
};
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dwm::DwmFlush;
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
    GetCursorPos, GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA, LoadCursorW, PostMessageW,
    RegisterClassExW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WA_INACTIVE, WM_ACTIVATE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::w;

pub const WM_FLYOUT_SET_BRIGHTNESS: u32 = 0x8000 + 20;
pub const WM_FLYOUT_SET_CONTRAST: u32 = 0x8000 + 21;
pub const WM_FLYOUT_SET_INPUT: u32 = 0x8000 + 22;
pub const WM_FLYOUT_TOGGLE_SDR: u32 = 0x8000 + 23;
pub const WM_FLYOUT_ACTION: u32 = 0x8000 + 24;
const WM_FLYOUT_VSYNC: u32 = 0x8000 + 29;

pub const FLYOUT_ACT_TOGGLE_LINK: usize = 1;
pub const FLYOUT_ACT_REFRESH: usize = 2;
pub const FLYOUT_ACT_SLEEP_DISPLAYS: usize = 3;
pub const FLYOUT_ACT_OPEN_SETTINGS: usize = 4;

const FLYOUT_WIDTH_DIP: f32 = 360.0;
const PAD_X: f32 = 20.0;
const PAD_TOP: f32 = 16.0;
const FOOTER_H: f32 = 44.0;

const OPEN_DURATION_SECS: f32 = 0.29;
const OPEN_FADE_SECS: f32 = 0.11;
const CLOSE_DURATION_SECS: f32 = 0.135;

/// Solves Twinkle Tray's exact signature easing curve: `cubic-bezier(0.075, 0.82, 0.165, 1.0)`.
fn cubic_bezier_ease_out(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    const X1: f32 = 0.075;
    const Y1: f32 = 0.82;
    const X2: f32 = 0.165;
    const Y2: f32 = 1.0;

    let sample_x = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * X1 + 3.0 * inv * u * u * X2 + u * u * u
    };
    let sample_dx = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * X1 + 6.0 * inv * u * (X2 - X1) + 3.0 * u * u * (1.0 - X2)
    };
    let sample_y = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * Y1 + 3.0 * inv * u * u * Y2 + u * u * u
    };

    let mut u = x;
    for _ in 0..6 {
        let err = sample_x(u) - x;
        let dx = sample_dx(u);
        if dx.abs() < 1e-5 {
            break;
        }
        u = (u - err / dx).clamp(0.0, 1.0);
    }
    sample_y(u).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AnimMode {
    Idle,
    Opening,
    Closing,
}

/// Dedicated DWM VSync frame pacer locked 1:1 to the monitor's native refresh rate (e.g. 160 Hz).
/// Parks completely idle on a channel when no animation is active (0.00% idle CPU).
struct VsyncDriver {
    active: Arc<AtomicBool>,
    tx: mpsc::Sender<bool>,
}

impl VsyncDriver {
    fn spawn(hwnd: HWND) -> Self {
        let active = Arc::new(AtomicBool::new(false));
        let active_bg = Arc::clone(&active);
        let (tx, rx) = mpsc::channel::<bool>();
        let hwnd_raw = hwnd.0 as isize;

        let _ = thread::Builder::new()
            .name("luma-flyout-vsync".to_string())
            .spawn(move || {
                while let Ok(run) = rx.recv() {
                    if !run {
                        continue;
                    }
                    while active_bg.load(Ordering::Acquire) {
                        unsafe {
                            if DwmFlush().is_err() {
                                thread::sleep(Duration::from_millis(6));
                            }
                        }
                        if !active_bg.load(Ordering::Acquire) {
                            break;
                        }
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd_raw as *mut _)),
                                WM_FLYOUT_VSYNC,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
            });

        Self { active, tx }
    }

    fn start(&self) {
        if !self.active.swap(true, Ordering::AcqRel) {
            let _ = self.tx.send(true);
        }
    }

    fn stop(&self) {
        self.active.store(false, Ordering::Release);
    }
}

impl Drop for VsyncDriver {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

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
    row_rects: Vec<(usize, D2D_RECT_F)>,
    tracking_mouse: bool,
    // 160Hz VSync animation state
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
            (*state).vsync = Some(VsyncDriver::spawn(hwnd));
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
        let (x, target_y, px_w, px_h, scale) = compute_flyout_placement(self.hwnd, st, anchor);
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
        let (x, target_y, px_w, px_h, scale) = compute_flyout_placement(self.hwnd, st, None);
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

fn begin_close_anim(_hwnd: HWND, st: &mut FlyoutState) {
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
    let mut row_rects = Vec::new();

    st.canvas.render(hdc, px_w, px_h, dpi, |rt, dwrite, _stroke, w, h| {
        // Pure transparent Acrylic canvas — NO smothering gray box, NO nested borders!
        let body_h = (h - FOOTER_H).max(1.0);

        // Subtle Win11 Quick Settings bottom footer strip
        fill_rect(rt, rect_f(0.0, body_h, w, FOOTER_H), pal.footer_bg);
        fill_rect(rt, rect_f(0.0, body_h, w, 1.0), pal.footer_edge);

        let inner_l = PAD_X;
        let inner_r = w - PAD_X;
        let mut y = PAD_TOP;

        if monitors.is_empty() {
            draw_text(
                rt,
                dwrite,
                "未检测到显示器",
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
                let row_rect = rect_f(0.0, y, w, row_h);
                row_rects.push((idx, row_rect));

                // Header line: clean display name + clickable HDR badge ONLY when HDR is active
                let is_hdr = mon.hdr_state == HdrState::Active;
                draw_text(
                    rt,
                    dwrite,
                    &mon.display_name,
                    rect_f(inner_l, y, inner_r - inner_l - if is_hdr { 72.0 } else { 0.0 }, 22.0),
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

                // Slider row: Fluent Sun icon + WinUI 3 Slider + tabular percentage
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
                    WEIGHT_NORMAL,
                    pal.text_primary,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                );

                // Optional Contrast slider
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

                // Optional Input Source switcher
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

        // Bottom Footer Bar (quiet Win11 Quick Settings action strip)
        let foot_cy = body_h + (FOOTER_H - 32.0) * 0.5;
        let btn_sz = 32.0;
        let btn_gap = 4.0;
        let mut bx = w - PAD_X - btn_sz;

        // Settings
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

        // Sleep displays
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

        // Refresh displays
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

        // Multi-monitor link (only when >1 display)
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

        // Left side of footer: silent unless hovering a button (shows quiet action label)
        let status_label = match hover {
            Some(HitRegion::FooterSettings) => Some("设置"),
            Some(HitRegion::FooterSleep) => Some("关闭显示器"),
            Some(HitRegion::FooterRefresh) => Some("刷新显示器"),
            Some(HitRegion::FooterLink) => {
                Some(if linked { "取消多屏联动" } else { "多屏亮度联动" })
            }
            _ => None,
        };
        if let Some(label) = status_label {
            draw_text(
                rt,
                dwrite,
                label,
                rect_f(PAD_X, body_h, 160.0, FOOTER_H),
                12.0,
                WEIGHT_NORMAL,
                pal.text_secondary,
                ALIGN_LEFT,
            );
        }
    });

    st.hit_boxes = hit_boxes;
    st.slider_tracks = slider_tracks;
    st.row_rects = row_rects;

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
        WM_FLYOUT_VSYNC => {
            step_vsync_animation(hwnd, st);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let state_code = (wparam.0 & 0xFFFF) as u32;
            if state_code == WA_INACTIVE && st.visible && st.anim_mode != AnimMode::Closing {
                begin_close_anim(hwnd, st);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && st.visible {
                begin_close_anim(hwnd, st);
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
