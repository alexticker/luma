mod controls;
mod tab_general;
mod tab_hotkeys;
mod tab_monitors;
mod tab_schedule;

use crate::autostart;
use crate::config::{AppConfig, ScheduleRule, ThemeMode};
use crate::monitor::MonitorSnapshot;
use crate::theme::{ThemePalette, current_palette};
use crate::ui::d2d::{
    ALIGN_LEFT, D2dCanvas, ICON_CLOCK, ICON_KEYBOARD, ICON_MONITOR, ICON_SETTINGS, WEIGHT_MEDIUM,
    WEIGHT_NORMAL, apply_win11_backdrop, draw_app_icon, draw_fluent_icon, draw_text,
    fill_rounded_rect, hit_test, rect_f,
};
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Dwm::DwmDefWindowProc;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, HBRUSH, InvalidateRect, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_MENU,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GWL_STYLE, GetClientRect, GetWindowLongPtrW, HTCAPTION, HTCLIENT, HTTOP, HWND_TOP, IDC_ARROW,
    LoadCursorW, LoadIconW, MINMAXINFO, NCCALCSIZE_PARAMS, PostMessageW, RegisterClassExW,
    SM_CXPADDEDBORDER, SM_CYFRAME, SW_HIDE, SW_RESTORE, SW_SHOW, SWP_FRAMECHANGED, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WM_CLOSE, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCCREATE, WM_NCHITTEST, WM_PAINT, WM_SIZE, WM_SYSKEYDOWN,
    WNDCLASSEXW, WS_CAPTION, WS_EX_APPWINDOW, WS_MAXIMIZE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
};
use windows_core::{PCWSTR, w};

pub const WM_SETTINGS_CONFIG_CHANGED: u32 = 0x8000 + 30;
pub const WM_SETTINGS_REFRESH_MONITORS: u32 = 0x8000 + 31;

const WIN_W_DIP: f32 = 880.0;
const WIN_H_DIP: f32 = 620.0;
const TITLEBAR_H: f32 = 38.0;
const NAV_W: f32 = 232.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    General,
    Monitors,
    Schedule,
    Hotkeys,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Action {
    SelectTab(Tab),
    ToggleAutostart,
    SetTheme(ThemeMode),
    ToggleLinked,
    SetScrollStep(i32),
    ToggleInvertScroll,
    ToggleHdrSdr,
    ToggleSoftwareGamma,
    ToggleShowContrast,
    ToggleShowInput,
    ToggleShowSleep,
    RefreshMonitors,
    MonitorToggleHidden(String),
    MonitorToggleSdr(String),
    MonitorMinDelta(String, i32),
    MonitorMaxDelta(String, i32),
    ToggleApplySchedStartup,
    ScheduleAdd,
    ScheduleDelete(usize),
    ScheduleToggle(usize),
    ScheduleToggleSmooth(usize),
    ScheduleHourDelta(usize, i32),
    ScheduleMinDelta(usize, i32),
    ScheduleBrightDelta(usize, i32),
    SetHotkeyStep(i32),
    HotkeyToggle(usize),
    HotkeyRecord(usize),
}

pub(super) struct HitBox {
    pub rect: D2D_RECT_F,
    pub action: Action,
}

struct SettingsState {
    owner_hwnd: HWND,
    canvas: D2dCanvas,
    cfg: AppConfig,
    monitors: Vec<MonitorSnapshot>,
    palette: ThemePalette,
    tab: Tab,
    scroll_y: f32,
    max_scroll: f32,
    hover: Option<Action>,
    recording_hotkey: Option<usize>,
    hit_boxes: Vec<HitBox>,
    tracking_mouse: bool,
    visible: bool,
}

pub struct SettingsWindow {
    hwnd: HWND,
    state: *mut SettingsState,
}

fn is_window_maximized(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 };
    (style & WS_MAXIMIZE.0) != 0
}

impl SettingsWindow {
    pub fn create(
        owner_hwnd: HWND,
        cfg: AppConfig,
        monitors: Vec<MonitorSnapshot>,
        palette: ThemePalette,
    ) -> Option<Self> {
        let hinst = unsafe { GetModuleHandleW(None).ok()? };
        let class_name = w!("LumaWin11SettingsClass");
        let app_icon = unsafe { LoadIconW(Some(hinst.into()), PCWSTR(1 as *const u16)).ok() };

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinst.into(),
            hIcon: app_icon.unwrap_or_default(),
            hIconSm: app_icon.unwrap_or_default(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            hbrBackground: HBRUSH::default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassExW(&wc);
        }

        let canvas = D2dCanvas::new().ok()?;
        let state = Box::into_raw(Box::new(SettingsState {
            owner_hwnd,
            canvas,
            cfg,
            monitors,
            palette,
            tab: Tab::General,
            scroll_y: 0.0,
            max_scroll: 0.0,
            hover: None,
            recording_hotkey: None,
            hit_boxes: Vec::new(),
            tracking_mouse: false,
            visible: false,
        }));

        let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let _ = GetMonitorInfoW(hmon, &mut mi);
        }
        let work = mi.rcWork;
        let dpi = unsafe { GetDpiForWindow(owner_hwnd) }.max(96) as f32;
        let scale = dpi / 96.0;
        let px_w = (WIN_W_DIP * scale).round() as i32;
        let px_h = (WIN_H_DIP * scale).round() as i32;
        let x = work.left + ((work.right - work.left) - px_w) / 2;
        let y = work.top + ((work.bottom - work.top) - px_h) / 2;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                class_name,
                w!("Luma"),
                WS_OVERLAPPED
                    | WS_CAPTION
                    | WS_SYSMENU
                    | WS_MINIMIZEBOX
                    | WS_MAXIMIZEBOX
                    | WS_THICKFRAME,
                x,
                y,
                px_w,
                px_h,
                None,
                None,
                Some(hinst.into()),
                Some(state as *const _),
            )
            .ok()?
        };

        apply_win11_backdrop(hwnd, palette.is_dark, false);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
            );
        }
        Some(Self { hwnd, state })
    }

    pub fn show(&mut self, cfg: AppConfig, monitors: Vec<MonitorSnapshot>, palette: ThemePalette) {
        let st = unsafe { &mut *self.state };
        let theme_changed = st.palette.is_dark != palette.is_dark;
        st.cfg = cfg;
        st.cfg.open_at_login = autostart::is_enabled();
        st.monitors = monitors;
        st.palette = palette;
        st.recording_hotkey = None;
        st.visible = true;
        if theme_changed {
            apply_win11_backdrop(self.hwnd, palette.is_dark, false);
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            if !is_window_maximized(self.hwnd) {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = BringWindowToTop(self.hwnd);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn update_data(&mut self, monitors: Vec<MonitorSnapshot>, palette: ThemePalette) {
        let st = unsafe { &mut *self.state };
        let theme_changed = st.palette.is_dark != palette.is_dark;
        st.monitors = monitors;
        st.palette = palette;
        if theme_changed {
            apply_win11_backdrop(self.hwnd, palette.is_dark, false);
        }
        if st.visible {
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn take_config(&self) -> AppConfig {
        unsafe { (*self.state).cfg.clone() }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            if !self.state.is_null() {
                drop(Box::from_raw(self.state));
            }
        }
    }
}

fn notify_config_changed(hwnd: HWND, st: &mut SettingsState) {
    st.cfg.save();
    let new_pal = current_palette(st.cfg.theme_mode);
    if new_pal.is_dark != st.palette.is_dark {
        apply_win11_backdrop(hwnd, new_pal.is_dark, false);
    }
    st.palette = new_pal;
    unsafe {
        let _ = PostMessageW(
            Some(st.owner_hwnd),
            WM_SETTINGS_CONFIG_CHANGED,
            WPARAM(0),
            LPARAM(0),
        );
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn paint_settings(hwnd: HWND, st: &mut SettingsState) {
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
    let cfg = st.cfg.clone();
    let monitors = st.monitors.clone();
    let tab = st.tab;
    let hover = st.hover.clone();
    let rec_hk = st.recording_hotkey;
    let scroll_y = st.scroll_y;
    let mut hit_boxes: Vec<HitBox> = Vec::new();
    let mut content_end_y = 0.0f32;
    let mut viewport_h = 540.0f32;

    st.canvas.render(hdc, px_w, px_h, dpi, |rt, dwrite, _stroke, w, h| {
        viewport_h = h - TITLEBAR_H;

        // 1. Seamless Mica titlebar (left identity only; top-right caption buttons are
        //    rendered & handled 100% natively by DWM via DwmDefWindowProc with Snap Layouts!)
        draw_app_icon(rt, rect_f(16.0, 10.0, 18.0, 18.0));
        draw_text(
            rt,
            dwrite,
            "Luma",
            rect_f(42.0, 8.0, 120.0, 22.0),
            12.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );

        // 2. Seamless Left NavigationView rail (zero vertical divider line)
        let nav_pad = 12.0;
        let nav_items = [
            (Tab::General, ICON_SETTINGS, "常规"),
            (Tab::Monitors, ICON_MONITOR, "显示器"),
            (Tab::Schedule, ICON_CLOCK, "定时调光"),
            (Tab::Hotkeys, ICON_KEYBOARD, "快捷键"),
        ];
        let mut ny = TITLEBAR_H + 18.0;
        for (t, glyph, label) in nav_items {
            let nr = rect_f(nav_pad, ny, NAV_W - nav_pad * 2.0, 36.0);
            let active = tab == t;
            let hov = hover == Some(Action::SelectTab(t));
            if active {
                fill_rounded_rect(rt, nr, 4.0, pal.nav_selected_bg);
                fill_rounded_rect(
                    rt,
                    rect_f(nav_pad + 1.0, ny + 10.0, 3.0, 16.0),
                    1.5,
                    pal.accent,
                );
            } else if hov {
                fill_rounded_rect(rt, nr, 4.0, pal.subtle_hover);
            }
            draw_fluent_icon(
                rt,
                dwrite,
                glyph,
                rect_f(nav_pad + 12.0, ny, 22.0, 36.0),
                15.0,
                pal.text_primary,
            );
            draw_text(
                rt,
                dwrite,
                label,
                rect_f(nav_pad + 44.0, ny, NAV_W - 64.0, 36.0),
                14.0,
                if active { WEIGHT_MEDIUM } else { WEIGHT_NORMAL },
                pal.text_primary,
                ALIGN_LEFT,
            );
            hit_boxes.push(HitBox {
                rect: nr,
                action: Action::SelectTab(t),
            });
            ny += 40.0;
        }

        // 3. Right Content Pane (clipped cleanly below titlebar)
        let cx = NAV_W + 24.0;
        let cw = (w - cx - 32.0).clamp(320.0, 820.0);
        let clip_r = D2D_RECT_F {
            left: NAV_W,
            top: TITLEBAR_H,
            right: w,
            bottom: h,
        };
        unsafe {
            rt.PushAxisAlignedClip(
                &clip_r,
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }

        let start_y = TITLEBAR_H + 14.0 - scroll_y;
        let end_y = match tab {
            Tab::General => {
                tab_general::render_general(rt, dwrite, cx, start_y, cw, &cfg, &hover, &pal, &mut hit_boxes)
            }
            Tab::Monitors => tab_monitors::render_monitors(
                rt, dwrite, cx, start_y, cw, &cfg, &monitors, &hover, &pal, &mut hit_boxes,
            ),
            Tab::Schedule => {
                tab_schedule::render_schedule(rt, dwrite, cx, start_y, cw, &cfg, &hover, &pal, &mut hit_boxes)
            }
            Tab::Hotkeys => tab_hotkeys::render_hotkeys(
                rt, dwrite, cx, start_y, cw, &cfg, rec_hk, &hover, &pal, &mut hit_boxes,
            ),
        };

        content_end_y = end_y + scroll_y + 24.0;

        let total_content = (content_end_y - TITLEBAR_H).max(1.0);
        if total_content > viewport_h {
            let track_h = (viewport_h - 16.0).max(40.0);
            let thumb_h = ((viewport_h / total_content) * track_h).clamp(28.0, track_h);
            let max_sc = (total_content - viewport_h).max(1.0);
            let frac = (scroll_y / max_sc).clamp(0.0, 1.0);
            let thumb_y = TITLEBAR_H + 8.0 + frac * (track_h - thumb_h);
            fill_rounded_rect(rt, rect_f(w - 7.0, thumb_y, 3.0, thumb_h), 1.5, pal.scrollbar);
        }

        unsafe {
            rt.PopAxisAlignedClip();
        }
    });

    st.max_scroll = ((content_end_y - TITLEBAR_H) - viewport_h).max(0.0);
    st.scroll_y = st.scroll_y.clamp(0.0, st.max_scroll);
    st.hit_boxes = hit_boxes;

    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}

fn mouse_dip(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let px_x = (lparam.0 & 0xFFFF) as i16 as f32;
    let px_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    (px_x / (dpi / 96.0), px_y / (dpi / 96.0))
}

fn handle_action(hwnd: HWND, st: &mut SettingsState, act: Action) {
    match act {
        Action::SelectTab(t) => {
            st.tab = t;
            st.scroll_y = 0.0;
            st.recording_hotkey = None;
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return;
        }
        Action::ToggleAutostart => {
            let next = !st.cfg.open_at_login;
            if autostart::set_enabled(next) {
                st.cfg.open_at_login = next;
            }
        }
        Action::SetTheme(mode) => st.cfg.theme_mode = mode,
        Action::ToggleLinked => st.cfg.linked_sliders = !st.cfg.linked_sliders,
        Action::SetScrollStep(step) => st.cfg.scroll_step = step,
        Action::ToggleInvertScroll => st.cfg.invert_scroll = !st.cfg.invert_scroll,
        Action::ToggleHdrSdr => st.cfg.hdr_sdr_control = !st.cfg.hdr_sdr_control,
        Action::ToggleSoftwareGamma => {
            st.cfg.software_gamma_fallback = !st.cfg.software_gamma_fallback;
        }
        Action::ToggleShowContrast => st.cfg.show_contrast = !st.cfg.show_contrast,
        Action::ToggleShowInput => st.cfg.show_input_source = !st.cfg.show_input_source,
        Action::ToggleShowSleep => st.cfg.show_sleep_button = !st.cfg.show_sleep_button,
        Action::RefreshMonitors => {
            unsafe {
                let _ = PostMessageW(
                    Some(st.owner_hwnd),
                    WM_SETTINGS_REFRESH_MONITORS,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            return;
        }
        Action::MonitorToggleHidden(key) => {
            let ov = st.cfg.override_mut(&key);
            ov.hidden = !ov.hidden;
        }
        Action::MonitorToggleSdr(key) => {
            let ov = st.cfg.override_mut(&key);
            ov.use_sdr_when_hdr = !ov.use_sdr_when_hdr;
        }
        Action::MonitorMinDelta(key, delta) => {
            let ov = st.cfg.override_mut(&key);
            let next = (ov.min_brightness as i32 + delta).clamp(0, 90) as u32;
            ov.min_brightness = next.min(ov.max_brightness.saturating_sub(5));
        }
        Action::MonitorMaxDelta(key, delta) => {
            let ov = st.cfg.override_mut(&key);
            let next = (ov.max_brightness as i32 + delta).clamp(10, 100) as u32;
            ov.max_brightness = next.max((ov.min_brightness + 5).min(100));
        }
        Action::ToggleApplySchedStartup => {
            st.cfg.apply_schedule_on_startup = !st.cfg.apply_schedule_on_startup;
        }
        Action::ScheduleAdd => {
            let next_id = st.cfg.schedules.iter().map(|s| s.id).max().unwrap_or(0) + 1;
            st.cfg.schedules.push(ScheduleRule {
                id: next_id,
                enabled: true,
                hour: 12,
                minute: 0,
                brightness: 70,
                smooth_transition: true,
                label: String::new(),
            });
        }
        Action::ScheduleDelete(i) => {
            if i < st.cfg.schedules.len() {
                st.cfg.schedules.remove(i);
            }
        }
        Action::ScheduleToggle(i) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.enabled = !r.enabled;
            }
        }
        Action::ScheduleToggleSmooth(i) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.smooth_transition = !r.smooth_transition;
            }
        }
        Action::ScheduleHourDelta(i, delta) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.hour = ((r.hour as i32 + delta).rem_euclid(24)) as u8;
            }
        }
        Action::ScheduleMinDelta(i, delta) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.minute = ((r.minute as i32 + delta).rem_euclid(60)) as u8;
            }
        }
        Action::ScheduleBrightDelta(i, delta) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.brightness = (r.brightness as i32 + delta).clamp(0, 100) as u32;
            }
        }
        Action::SetHotkeyStep(step) => st.cfg.hotkey_step = step,
        Action::HotkeyToggle(i) => {
            if let Some(hk) = st.cfg.hotkeys.get_mut(i) {
                hk.enabled = !hk.enabled;
            }
        }
        Action::HotkeyRecord(i) => {
            st.recording_hotkey = Some(i);
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return;
        }
    }
    notify_config_changed(hwnd, st);
}

unsafe extern "system" fn settings_wnd_proc(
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

    // Let Windows 11 DWM handle native Minimize / Maximize (with Snap Layouts) / Close buttons!
    let mut dwm_res = LRESULT(0);
    if unsafe { DwmDefWindowProc(hwnd, msg, wparam, lparam, &mut dwm_res) }.as_bool() {
        return dwm_res;
    }

    let ptr = unsafe {
        GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA)
            as *mut SettingsState
    };
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let st = unsafe { &mut *ptr };

    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
                let orig_top = params.rgrc[0].top;
                let res = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
                if is_window_maximized(hwnd) {
                    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                    let pad = unsafe {
                        GetSystemMetricsForDpi(SM_CYFRAME, dpi)
                            + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
                    };
                    params.rgrc[0].top = orig_top + pad;
                } else {
                    params.rgrc[0].top = orig_top;
                }
                return res;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_NCHITTEST => {
            let def_hit = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            if def_hit.0 != HTCLIENT as isize {
                return def_hit;
            }
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
            let dip_y = pt.y as f32 / (dpi / 96.0);

            if !is_window_maximized(hwnd) && dip_y < 5.0 {
                return LRESULT(HTTOP as isize);
            }
            if dip_y < TITLEBAR_H {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_GETMINMAXINFO => {
            let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
            let scale = dpi / 96.0;
            mmi.ptMinTrackSize.x = (720.0 * scale).round() as i32;
            mmi.ptMinTrackSize.y = (480.0 * scale).round() as i32;
            LRESULT(0)
        }
        WM_SIZE => {
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint_settings(hwnd, st);
            LRESULT(0)
        }
        WM_CLOSE => {
            st.visible = false;
            st.recording_hotkey = None;
            st.hover = None;
            st.canvas.release_bitmap();
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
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
            let next_hov = st
                .hit_boxes
                .iter()
                .rev()
                .find(|b| hit_test(b.rect, mx, my))
                .map(|b| b.action.clone());
            if next_hov != st.hover {
                st.hover = next_hov;
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            st.tracking_mouse = false;
            if st.hover.is_some() {
                st.hover = None;
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (mx, my) = mouse_dip(hwnd, lparam);
            if let Some(act) = st
                .hit_boxes
                .iter()
                .rev()
                .find(|b| hit_test(b.rect, mx, my))
                .map(|b| b.action.clone())
            {
                handle_action(hwnd, st, act);
            } else if st.recording_hotkey.is_some() {
                st.recording_hotkey = None;
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            st.scroll_y = (st.scroll_y - (delta as f32 / 120.0) * 48.0).clamp(0.0, st.max_scroll);
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if let Some(rec_idx) = st.recording_hotkey {
                let vk = wparam.0 as u32;
                if vk == VK_ESCAPE.0 as u32 {
                    st.recording_hotkey = None;
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    return LRESULT(0);
                }
                if matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
                    return LRESULT(0);
                }
                let mut mods = 0u32;
                unsafe {
                    if (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= 0x0002;
                    }
                    if (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= 0x0001;
                    }
                    if (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= 0x0004;
                    }
                }
                if mods != 0 {
                    if let Some(hk) = st.cfg.hotkeys.get_mut(rec_idx) {
                        hk.modifiers = mods;
                        hk.vk = vk;
                        hk.enabled = true;
                    }
                    st.recording_hotkey = None;
                    notify_config_changed(hwnd, st);
                    return LRESULT(0);
                }
                LRESULT(0)
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
