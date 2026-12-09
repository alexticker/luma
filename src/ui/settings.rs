use crate::autostart;
use crate::config::{AppConfig, HotkeyAction, ScheduleRule, ThemeMode, format_hotkey};
use crate::monitor::{HdrState, MonitorSnapshot};
use crate::theme::{ThemePalette, current_palette};
use crate::ui::d2d::{
    ALIGN_LEFT, D2dCanvas, ICON_ADD, ICON_BRIGHTNESS, ICON_CHROME_CLOSE, ICON_CHROME_MAXIMIZE,
    ICON_CHROME_MINIMIZE, ICON_CHROME_RESTORE, ICON_CLOCK, ICON_COLOR, ICON_CONTRAST, ICON_DELETE,
    ICON_INPUT, ICON_KEYBOARD, ICON_LIGHTNING, ICON_LINK, ICON_MINUS, ICON_MONITOR, ICON_MOON,
    ICON_MOUSE, ICON_POWER, ICON_SETTINGS, ICON_SLIDERS, ICON_SPARKLE, WEIGHT_MEDIUM,
    WEIGHT_NORMAL, WEIGHT_SEMIBOLD, apply_win11_backdrop, draw_fluent_button, draw_fluent_card,
    draw_fluent_icon, draw_fluent_toggle_with_label, draw_text, fill_rect, fill_rounded_rect,
    hit_test, rect_f, stroke_rounded_rect,
};
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER;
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
    SM_CXPADDEDBORDER, SM_CYFRAME, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_CLOSE, WM_GETMINMAXINFO, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCCREATE, WM_NCHITTEST,
    WM_PAINT, WM_SIZE, WM_SYSKEYDOWN, WNDCLASSEXW, WS_CAPTION, WS_EX_APPWINDOW, WS_MAXIMIZE,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
};
use windows_core::{PCWSTR, w};

pub const WM_SETTINGS_CONFIG_CHANGED: u32 = 0x8000 + 30;
pub const WM_SETTINGS_REFRESH_MONITORS: u32 = 0x8000 + 31;

const WIN_W_DIP: f32 = 880.0;
const WIN_H_DIP: f32 = 620.0;
const TITLEBAR_H: f32 = 38.0;
const CAPTION_BTN_W: f32 = 46.0;
const CAPTION_BTN_H: f32 = 32.0;
const NAV_W: f32 = 232.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Monitors,
    Schedule,
    Hotkeys,
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    WinMinimize,
    WinMaxRestore,
    WinClose,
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

struct HitBox {
    rect: D2D_RECT_F,
    action: Action,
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
            // Trigger WM_NCCALCSIZE immediately so classic titlebar vanishes before first paint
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

/// Official WinUI 3 `SettingsCard` (4px corner radius, 56 DIP compact single-line or 68 DIP two-line).
#[allow(clippy::too_many_arguments)]
fn draw_settings_card(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    dwrite: &windows::Win32::Graphics::DirectWrite::IDWriteFactory,
    x: f32,
    y: f32,
    w: f32,
    icon: &str,
    title: &str,
    description: Option<&str>,
    right_reserve: f32,
    hovered: bool,
    pal: &ThemePalette,
) -> (D2D_RECT_F, f32) {
    let h = if description.is_some() { 68.0 } else { 56.0 };
    let r = rect_f(x, y, w, h);
    draw_fluent_card(rt, r, hovered, pal);

    draw_fluent_icon(
        rt,
        dwrite,
        icon,
        rect_f(x + 16.0, y, 24.0, h),
        18.0,
        pal.text_primary,
    );

    let text_x = x + 54.0;
    let text_w = (w - 54.0 - right_reserve - 16.0).max(80.0);
    if let Some(desc) = description {
        draw_text(
            rt,
            dwrite,
            title,
            rect_f(text_x, y + 14.0, text_w, 20.0),
            14.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );
        draw_text(
            rt,
            dwrite,
            desc,
            rect_f(text_x, y + 36.0, text_w, 18.0),
            12.0,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
    } else {
        draw_text(
            rt,
            dwrite,
            title,
            rect_f(text_x, y, text_w, h),
            14.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );
    }
    (r, h)
}

/// Official Win11 recessed segmented selector control.
#[allow(clippy::too_many_arguments)]
fn draw_segmented<T: PartialEq + Clone>(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    dwrite: &windows::Win32::Graphics::DirectWrite::IDWriteFactory,
    right_x: f32,
    center_y: f32,
    item_w: f32,
    items: &[(T, &str, Action)],
    current: &T,
    hover: &Option<Action>,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) {
    let pad = 3.0;
    let total_w = item_w * items.len() as f32 + pad * 2.0;
    let h = 32.0;
    let x0 = right_x - total_w;
    let y0 = center_y - h * 0.5;
    let outer = rect_f(x0, y0, total_w, h);
    fill_rounded_rect(rt, outer, 4.0, pal.control_recessed);
    stroke_rounded_rect(rt, outer, 4.0, 1.0, pal.control_border);

    for (i, (val, label, act)) in items.iter().enumerate() {
        let ir = rect_f(x0 + pad + i as f32 * item_w, y0 + pad, item_w, h - pad * 2.0);
        let active = val == current;
        let hov = hover.as_ref() == Some(act);
        if active {
            fill_rounded_rect(rt, ir, 3.0, pal.accent);
        } else if hov {
            fill_rounded_rect(rt, ir, 3.0, pal.subtle_hover);
        }
        draw_text(
            rt,
            dwrite,
            label,
            ir,
            12.5,
            if active { WEIGHT_MEDIUM } else { WEIGHT_NORMAL },
            if active {
                pal.accent_text
            } else {
                pal.text_primary
            },
            DWRITE_TEXT_ALIGNMENT_CENTER,
        );
        hit_boxes.push(HitBox {
            rect: ir,
            action: act.clone(),
        });
    }
}

/// Compact WinUI 3 NumberBox-style stepper: `[-]` `value` `[+]`
#[allow(clippy::too_many_arguments)]
fn draw_stepper(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    dwrite: &windows::Win32::Graphics::DirectWrite::IDWriteFactory,
    x: f32,
    y: f32,
    value_text: &str,
    dec_act: Action,
    inc_act: Action,
    hover: &Option<Action>,
    pal: &ThemePalette,
    hit_boxes: &mut Vec<HitBox>,
) {
    let w = 104.0;
    let h = 30.0;
    let r = rect_f(x, y, w, h);
    fill_rounded_rect(rt, r, 4.0, pal.control_bg);
    stroke_rounded_rect(rt, r, 4.0, 1.0, pal.control_border);

    let r_dec = rect_f(x + 2.0, y + 2.0, 26.0, h - 4.0);
    let r_inc = rect_f(x + w - 28.0, y + 2.0, 26.0, h - 4.0);

    if hover.as_ref() == Some(&dec_act) {
        fill_rounded_rect(rt, r_dec, 3.0, pal.subtle_hover);
    }
    if hover.as_ref() == Some(&inc_act) {
        fill_rounded_rect(rt, r_inc, 3.0, pal.subtle_hover);
    }

    draw_fluent_icon(rt, dwrite, ICON_MINUS, r_dec, 10.0, pal.text_primary);
    draw_fluent_icon(rt, dwrite, ICON_ADD, r_inc, 10.0, pal.text_primary);
    draw_text(
        rt,
        dwrite,
        value_text,
        rect_f(x + 28.0, y, w - 56.0, h),
        13.0,
        WEIGHT_NORMAL,
        pal.text_primary,
        DWRITE_TEXT_ALIGNMENT_CENTER,
    );

    hit_boxes.push(HitBox {
        rect: r_dec,
        action: dec_act,
    });
    hit_boxes.push(HitBox {
        rect: r_inc,
        action: inc_act,
    });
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
    let maximized = is_window_maximized(hwnd);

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
        // Pure transparent canvas so real Windows 11 Mica flows seamlessly edge-to-edge!

        // ============================================================
        // 1. Seamless Borderless Win11 Mica Titlebar (top 38 DIP)
        // ============================================================
        draw_fluent_icon(
            rt,
            dwrite,
            ICON_BRIGHTNESS,
            rect_f(16.0, 8.0, 22.0, 22.0),
            13.5,
            pal.accent,
        );
        draw_text(
            rt,
            dwrite,
            "Luma",
            rect_f(44.0, 8.0, 120.0, 22.0),
            12.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );

        // Native-spec 46x32 DIP Win11 caption controls (flush top-right over Mica)
        let close_r = rect_f(w - CAPTION_BTN_W, 0.0, CAPTION_BTN_W, CAPTION_BTN_H);
        let max_r = rect_f(w - CAPTION_BTN_W * 2.0, 0.0, CAPTION_BTN_W, CAPTION_BTN_H);
        let min_r = rect_f(w - CAPTION_BTN_W * 3.0, 0.0, CAPTION_BTN_W, CAPTION_BTN_H);

        if hover == Some(Action::WinMinimize) {
            fill_rect(rt, min_r, pal.subtle_hover);
        }
        draw_fluent_icon(rt, dwrite, ICON_CHROME_MINIMIZE, min_r, 10.0, pal.text_primary);
        hit_boxes.push(HitBox {
            rect: min_r,
            action: Action::WinMinimize,
        });

        if hover == Some(Action::WinMaxRestore) {
            fill_rect(rt, max_r, pal.subtle_hover);
        }
        draw_fluent_icon(
            rt,
            dwrite,
            if maximized {
                ICON_CHROME_RESTORE
            } else {
                ICON_CHROME_MAXIMIZE
            },
            max_r,
            10.0,
            pal.text_primary,
        );
        hit_boxes.push(HitBox {
            rect: max_r,
            action: Action::WinMaxRestore,
        });

        let close_hov = hover == Some(Action::WinClose);
        if close_hov {
            fill_rect(rt, close_r, pal.close_hover_bg);
        }
        draw_fluent_icon(
            rt,
            dwrite,
            ICON_CHROME_CLOSE,
            close_r,
            10.0,
            if close_hov {
                pal.close_hover_fg
            } else {
                pal.text_primary
            },
        );
        hit_boxes.push(HitBox {
            rect: close_r,
            action: Action::WinClose,
        });

        // ============================================================
        // 2. Seamless Left NavigationView Rail (NO vertical divider!)
        // ============================================================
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

        // ============================================================
        // 3. Right Content Pane (clipped cleanly below titlebar)
        // ============================================================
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

        let mut y = TITLEBAR_H + 14.0 - scroll_y;

        match tab {
            Tab::General => {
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

                // Section 1: 外观与启动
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

                // Card: 开机自动启动 (compact single-line)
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
                    hover == Some(Action::ToggleAutostart),
                    &pal,
                );
                let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
                draw_fluent_toggle_with_label(
                    rt,
                    dwrite,
                    tr,
                    cfg.open_at_login,
                    hover == Some(Action::ToggleAutostart),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: r,
                    action: Action::ToggleAutostart,
                });
                y += ch + 3.0;

                // Card: 应用主题
                let (r, ch) = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    ICON_COLOR,
                    "应用主题",
                    None,
                    216.0,
                    false,
                    &pal,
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
                    &hover,
                    &pal,
                    &mut hit_boxes,
                );
                y += ch + 22.0;

                // Section 2: 亮度调节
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

                // Card: 多屏亮度联动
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
                    hover == Some(Action::ToggleLinked),
                    &pal,
                );
                let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
                draw_fluent_toggle_with_label(
                    rt,
                    dwrite,
                    tr,
                    cfg.linked_sliders,
                    hover == Some(Action::ToggleLinked),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: r,
                    action: Action::ToggleLinked,
                });
                y += ch + 3.0;

                // Card: 滚轮步进
                let (r, ch) = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    ICON_MOUSE,
                    "滚轮步进",
                    None,
                    174.0,
                    false,
                    &pal,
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
                    &hover,
                    &pal,
                    &mut hit_boxes,
                );
                y += ch + 3.0;

                // Card: 反转滚轮方向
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
                    hover == Some(Action::ToggleInvertScroll),
                    &pal,
                );
                let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
                draw_fluent_toggle_with_label(
                    rt,
                    dwrite,
                    tr,
                    cfg.invert_scroll,
                    hover == Some(Action::ToggleInvertScroll),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: r,
                    action: Action::ToggleInvertScroll,
                });
                y += ch + 3.0;

                // Card: HDR 感知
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
                    hover == Some(Action::ToggleHdrSdr),
                    &pal,
                );
                let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
                draw_fluent_toggle_with_label(
                    rt,
                    dwrite,
                    tr,
                    cfg.hdr_sdr_control,
                    hover == Some(Action::ToggleHdrSdr),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: r,
                    action: Action::ToggleHdrSdr,
                });
                y += ch + 3.0;

                // Card: 软件调光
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
                    hover == Some(Action::ToggleSoftwareGamma),
                    &pal,
                );
                let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
                draw_fluent_toggle_with_label(
                    rt,
                    dwrite,
                    tr,
                    cfg.software_gamma_fallback,
                    hover == Some(Action::ToggleSoftwareGamma),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: r,
                    action: Action::ToggleSoftwareGamma,
                });
                y += ch + 22.0;

                // Section 3: 悬浮面板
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
                    let hov = hover == Some(act.clone());
                    let (r, ch) = draw_settings_card(
                        rt, dwrite, cx, y, cw, icon, label, None, 90.0, hov, &pal,
                    );
                    let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
                    draw_fluent_toggle_with_label(rt, dwrite, tr, val, hov, &pal);
                    hit_boxes.push(HitBox {
                        rect: r,
                        action: act,
                    });
                    y += ch + 3.0;
                }
            }

            Tab::Monitors => {
                draw_text(
                    rt,
                    dwrite,
                    "显示器",
                    rect_f(cx, y, cw - 110.0, 38.0),
                    28.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                let ref_r = rect_f(cx + cw - 92.0, y + 3.0, 92.0, 32.0);
                draw_fluent_button(
                    rt,
                    dwrite,
                    ref_r,
                    "重新扫描",
                    false,
                    hover == Some(Action::RefreshMonitors),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: ref_r,
                    action: Action::RefreshMonitors,
                });
                y += 54.0;

                if monitors.is_empty() {
                    let er = rect_f(cx, y, cw, 68.0);
                    draw_fluent_card(rt, er, false, &pal);
                    draw_text(
                        rt,
                        dwrite,
                        "未检测到显示器",
                        er,
                        13.5,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                    y += 76.0;
                } else {
                    for mon in &monitors {
                        let ov = cfg.override_for(&mon.key);
                        let card_h = 160.0;
                        let cr = rect_f(cx, y, cw, card_h);
                        draw_fluent_card(rt, cr, false, &pal);

                        // Header row
                        draw_fluent_icon(
                            rt,
                            dwrite,
                            ICON_MONITOR,
                            rect_f(cx + 16.0, y + 18.0, 24.0, 24.0),
                            18.0,
                            pal.text_primary,
                        );
                        let name_line = if mon.is_primary {
                            format!("{} · 主显示器", mon.display_name)
                        } else {
                            mon.display_name.clone()
                        };
                        draw_text(
                            rt,
                            dwrite,
                            &name_line,
                            rect_f(cx + 52.0, y + 14.0, cw - 130.0, 22.0),
                            14.5,
                            WEIGHT_SEMIBOLD,
                            pal.text_primary,
                            ALIGN_LEFT,
                        );
                        let hdr_label = match mon.hdr_state {
                            HdrState::Active => "HDR 已开启",
                            HdrState::Supported => "支持 HDR",
                            HdrState::Unsupported => "SDR",
                        };
                        draw_text(
                            rt,
                            dwrite,
                            &format!("{} · {}", mon.backend_badge(), hdr_label),
                            rect_f(cx + 52.0, y + 36.0, cw - 130.0, 18.0),
                            12.0,
                            WEIGHT_NORMAL,
                            pal.text_secondary,
                            ALIGN_LEFT,
                        );

                        // Current brightness pill
                        let pct_r = rect_f(cr.right - 72.0, y + 18.0, 56.0, 26.0);
                        fill_rounded_rect(rt, pct_r, 4.0, pal.control_recessed);
                        draw_text(
                            rt,
                            dwrite,
                            &format!("{}%", mon.brightness),
                            pct_r,
                            13.0,
                            WEIGHT_MEDIUM,
                            pal.text_primary,
                            DWRITE_TEXT_ALIGNMENT_CENTER,
                        );

                        // Row 2: Min / Max brightness calibration
                        let r2_y = y + 72.0;
                        draw_text(
                            rt,
                            dwrite,
                            "最低亮度",
                            rect_f(cx + 20.0, r2_y, 64.0, 30.0),
                            13.0,
                            WEIGHT_NORMAL,
                            pal.text_secondary,
                            ALIGN_LEFT,
                        );
                        draw_stepper(
                            rt,
                            dwrite,
                            cx + 88.0,
                            r2_y,
                            &format!("{}%", ov.min_brightness),
                            Action::MonitorMinDelta(mon.key.clone(), -5),
                            Action::MonitorMinDelta(mon.key.clone(), 5),
                            &hover,
                            &pal,
                            &mut hit_boxes,
                        );

                        draw_text(
                            rt,
                            dwrite,
                            "最高亮度",
                            rect_f(cx + 220.0, r2_y, 64.0, 30.0),
                            13.0,
                            WEIGHT_NORMAL,
                            pal.text_secondary,
                            ALIGN_LEFT,
                        );
                        draw_stepper(
                            rt,
                            dwrite,
                            cx + 288.0,
                            r2_y,
                            &format!("{}%", ov.max_brightness),
                            Action::MonitorMaxDelta(mon.key.clone(), -5),
                            Action::MonitorMaxDelta(mon.key.clone(), 5),
                            &hover,
                            &pal,
                            &mut hit_boxes,
                        );

                        // Row 3: Per-monitor switches
                        let r3_y = y + 118.0;
                        draw_text(
                            rt,
                            dwrite,
                            "HDR 时调节 SDR 亮度",
                            rect_f(cx + 20.0, r3_y, 160.0, 24.0),
                            13.0,
                            WEIGHT_NORMAL,
                            pal.text_primary,
                            ALIGN_LEFT,
                        );
                        let sdr_act = Action::MonitorToggleSdr(mon.key.clone());
                        let sdr_tr = rect_f(cx + 216.0, r3_y + 2.0, 40.0, 20.0);
                        draw_fluent_toggle_with_label(
                            rt,
                            dwrite,
                            sdr_tr,
                            ov.use_sdr_when_hdr,
                            hover == Some(sdr_act.clone()),
                            &pal,
                        );
                        hit_boxes.push(HitBox {
                            rect: rect_f(cx + 180.0, r3_y - 4.0, 82.0, 32.0),
                            action: sdr_act,
                        });

                        draw_text(
                            rt,
                            dwrite,
                            "隐藏此显示器",
                            rect_f(cr.right - 196.0, r3_y, 100.0, 24.0),
                            13.0,
                            WEIGHT_NORMAL,
                            pal.text_primary,
                            ALIGN_LEFT,
                        );
                        let hid_act = Action::MonitorToggleHidden(mon.key.clone());
                        let hid_tr = rect_f(cr.right - 56.0, r3_y + 2.0, 40.0, 20.0);
                        draw_fluent_toggle_with_label(
                            rt,
                            dwrite,
                            hid_tr,
                            ov.hidden,
                            hover == Some(hid_act.clone()),
                            &pal,
                        );
                        hit_boxes.push(HitBox {
                            rect: rect_f(cr.right - 92.0, r3_y - 4.0, 82.0, 32.0),
                            action: hid_act,
                        });

                        y += card_h + 8.0;
                    }
                }
            }

            Tab::Schedule => {
                draw_text(
                    rt,
                    dwrite,
                    "定时调光",
                    rect_f(cx, y, cw - 110.0, 38.0),
                    28.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                let add_r = rect_f(cx + cw - 92.0, y + 3.0, 92.0, 32.0);
                draw_fluent_button(
                    rt,
                    dwrite,
                    add_r,
                    "+ 添加",
                    true,
                    hover == Some(Action::ScheduleAdd),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: add_r,
                    action: Action::ScheduleAdd,
                });
                y += 54.0;

                // Startup catch-up toggle
                let (r, ch) = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    ICON_CLOCK,
                    "启动时应用当前时段亮度",
                    None,
                    90.0,
                    hover == Some(Action::ToggleApplySchedStartup),
                    &pal,
                );
                let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
                draw_fluent_toggle_with_label(
                    rt,
                    dwrite,
                    tr,
                    cfg.apply_schedule_on_startup,
                    hover == Some(Action::ToggleApplySchedStartup),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: r,
                    action: Action::ToggleApplySchedStartup,
                });
                y += ch + 20.0;

                draw_text(
                    rt,
                    dwrite,
                    "时段列表",
                    rect_f(cx, y, cw, 22.0),
                    14.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 28.0;

                for (i, rule) in cfg.schedules.iter().enumerate() {
                    let card_h = 104.0;
                    let cr = rect_f(cx, y, cw, card_h);
                    draw_fluent_card(rt, cr, false, &pal);

                    let title_col = if rule.enabled {
                        pal.text_primary
                    } else {
                        pal.text_muted
                    };
                    draw_fluent_icon(
                        rt,
                        dwrite,
                        ICON_BRIGHTNESS,
                        rect_f(cx + 16.0, y + 14.0, 22.0, 24.0),
                        16.0,
                        if rule.enabled {
                            pal.accent
                        } else {
                            pal.text_muted
                        },
                    );
                    draw_text(
                        rt,
                        dwrite,
                        &format!("{:02}:{:02}  →  {}%", rule.hour, rule.minute, rule.brightness),
                        rect_f(cx + 46.0, y + 12.0, 180.0, 28.0),
                        15.0,
                        WEIGHT_MEDIUM,
                        title_col,
                        ALIGN_LEFT,
                    );

                    // Smooth toggle
                    let sm_r = rect_f(cr.right - 220.0, y + 12.0, 74.0, 28.0);
                    draw_fluent_button(
                        rt,
                        dwrite,
                        sm_r,
                        if rule.smooth_transition { "平滑渐变" } else { "即时切换" },
                        rule.smooth_transition,
                        hover == Some(Action::ScheduleToggleSmooth(i)),
                        &pal,
                    );
                    hit_boxes.push(HitBox {
                        rect: sm_r,
                        action: Action::ScheduleToggleSmooth(i),
                    });

                    // Enable switch
                    let tog_r = rect_f(cr.right - 96.0, y + 16.0, 40.0, 20.0);
                    draw_fluent_toggle_with_label(
                        rt,
                        dwrite,
                        tog_r,
                        rule.enabled,
                        hover == Some(Action::ScheduleToggle(i)),
                        &pal,
                    );
                    hit_boxes.push(HitBox {
                        rect: rect_f(cr.right - 134.0, y + 10.0, 82.0, 32.0),
                        action: Action::ScheduleToggle(i),
                    });

                    // Delete button
                    let del_r = rect_f(cr.right - 44.0, y + 12.0, 28.0, 28.0);
                    let del_hov = hover == Some(Action::ScheduleDelete(i));
                    if del_hov {
                        fill_rounded_rect(rt, del_r, 4.0, pal.danger_hover_bg);
                    }
                    draw_fluent_icon(
                        rt,
                        dwrite,
                        ICON_DELETE,
                        del_r,
                        13.5,
                        if del_hov {
                            pal.danger_text
                        } else {
                            pal.text_secondary
                        },
                    );
                    hit_boxes.push(HitBox {
                        rect: del_r,
                        action: Action::ScheduleDelete(i),
                    });

                    // Row 2: Hour / Minute / Brightness steppers
                    let ry = y + 58.0;
                    draw_text(
                        rt,
                        dwrite,
                        "时",
                        rect_f(cx + 18.0, ry, 24.0, 30.0),
                        12.5,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    draw_stepper(
                        rt,
                        dwrite,
                        cx + 42.0,
                        ry,
                        &format!("{:02}", rule.hour),
                        Action::ScheduleHourDelta(i, -1),
                        Action::ScheduleHourDelta(i, 1),
                        &hover,
                        &pal,
                        &mut hit_boxes,
                    );

                    draw_text(
                        rt,
                        dwrite,
                        "分",
                        rect_f(cx + 162.0, ry, 24.0, 30.0),
                        12.5,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    draw_stepper(
                        rt,
                        dwrite,
                        cx + 186.0,
                        ry,
                        &format!("{:02}", rule.minute),
                        Action::ScheduleMinDelta(i, -15),
                        Action::ScheduleMinDelta(i, 15),
                        &hover,
                        &pal,
                        &mut hit_boxes,
                    );

                    draw_text(
                        rt,
                        dwrite,
                        "亮度",
                        rect_f(cx + 308.0, ry, 34.0, 30.0),
                        12.5,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    draw_stepper(
                        rt,
                        dwrite,
                        cx + 346.0,
                        ry,
                        &format!("{}%", rule.brightness),
                        Action::ScheduleBrightDelta(i, -5),
                        Action::ScheduleBrightDelta(i, 5),
                        &hover,
                        &pal,
                        &mut hit_boxes,
                    );

                    y += card_h + 6.0;
                }
            }

            Tab::Hotkeys => {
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

                // Step size card
                let (r, ch) = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    ICON_SLIDERS,
                    "调节步进",
                    None,
                    174.0,
                    false,
                    &pal,
                );
                draw_segmented(
                    rt,
                    dwrite,
                    r.right - 16.0,
                    y + ch * 0.5,
                    48.0,
                    &[
                        (5, "5%", Action::SetHotkeyStep(5)),
                        (10, "10%", Action::SetHotkeyStep(10)),
                        (15, "15%", Action::SetHotkeyStep(15)),
                    ],
                    &cfg.hotkey_step,
                    &hover,
                    &pal,
                    &mut hit_boxes,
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
                    let (r, ch) = draw_settings_card(
                        rt, dwrite, cx, y, cw, icon, label, None, 250.0, false, &pal,
                    );

                    let is_rec = rec_hk == Some(i);
                    let key_text = if is_rec {
                        "请按下组合键...".to_string()
                    } else {
                        format_hotkey(hk.modifiers, hk.vk)
                    };
                    let kr = rect_f(r.right - 252.0, y + (ch - 30.0) * 0.5, 148.0, 30.0);
                    draw_fluent_button(
                        rt,
                        dwrite,
                        kr,
                        &key_text,
                        is_rec,
                        hover == Some(Action::HotkeyRecord(i)),
                        &pal,
                    );
                    hit_boxes.push(HitBox {
                        rect: kr,
                        action: Action::HotkeyRecord(i),
                    });

                    let tr = rect_f(r.right - 56.0, y + (ch - 20.0) * 0.5, 40.0, 20.0);
                    draw_fluent_toggle_with_label(
                        rt,
                        dwrite,
                        tr,
                        hk.enabled,
                        hover == Some(Action::HotkeyToggle(i)),
                        &pal,
                    );
                    hit_boxes.push(HitBox {
                        rect: rect_f(r.right - 92.0, y + 10.0, 82.0, 36.0),
                        action: Action::HotkeyToggle(i),
                    });

                    y += ch + 3.0;
                }
            }
        }

        content_end_y = y + scroll_y + 24.0;

        // Subtle Win11 scrollbar thumb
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
    let scale = dpi / 96.0;
    (px_x / scale, px_y / scale)
}

fn handle_action(hwnd: HWND, st: &mut SettingsState, act: Action) {
    match act {
        Action::WinMinimize => {
            unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            return;
        }
        Action::WinMaxRestore => {
            unsafe {
                if is_window_maximized(hwnd) {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
            }
            return;
        }
        Action::WinClose => {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            return;
        }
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
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
            let scale = dpi / 96.0;
            let dip_x = pt.x as f32 / scale;
            let dip_y = pt.y as f32 / scale;
            let dip_w = (rc.right - rc.left) as f32 / scale;

            if !is_window_maximized(hwnd) && dip_y < 5.0 {
                return LRESULT(HTTOP as isize);
            }
            if dip_y < TITLEBAR_H {
                // Keep top-right caption buttons in HTCLIENT for hover & click handling
                if dip_x >= dip_w - CAPTION_BTN_W * 3.0 && dip_y < CAPTION_BTN_H {
                    return LRESULT(HTCLIENT as isize);
                }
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
