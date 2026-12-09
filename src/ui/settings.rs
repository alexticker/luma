use crate::autostart;
use crate::config::{AppConfig, HotkeyAction, ScheduleRule, ThemeMode, format_hotkey};
use crate::monitor::{HdrState, MonitorSnapshot};
use crate::theme::{ThemePalette, current_palette};
use crate::ui::d2d::{
    ALIGN_LEFT, D2dCanvas, ICON_ADD, ICON_BRIGHTNESS, ICON_CLOCK, ICON_COLOR, ICON_CONTRAST,
    ICON_DELETE, ICON_INFO, ICON_INPUT, ICON_KEYBOARD, ICON_LIGHTNING, ICON_LINK, ICON_MINUS,
    ICON_MONITOR, ICON_MOON, ICON_MOUSE, ICON_POWER, ICON_SETTINGS, ICON_SLIDERS,
    ICON_SPARKLE, WEIGHT_MEDIUM, WEIGHT_NORMAL, WEIGHT_SEMIBOLD, apply_win11_backdrop,
    draw_fluent_button, draw_fluent_card, draw_fluent_icon, draw_fluent_toggle_with_label,
    draw_text, fill_rect, fill_rounded_rect, hit_test, rect_f, stroke_rounded_rect,
};
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, HBRUSH, InvalidateRect, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_MENU,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GetClientRect, GetWindowLongPtrW, HWND_TOP, IDC_ARROW, LoadCursorW, LoadIconW, PostMessageW,
    RegisterClassExW, SW_HIDE, SW_RESTORE, SW_SHOW, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_CLOSE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_SYSKEYDOWN, WNDCLASSEXW,
    WS_CAPTION, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};
use windows_core::{PCWSTR, w};

pub const WM_SETTINGS_CONFIG_CHANGED: u32 = 0x8000 + 30;
pub const WM_SETTINGS_REFRESH_MONITORS: u32 = 0x8000 + 31;

const WIN_W_DIP: f32 = 860.0;
const WIN_H_DIP: f32 = 600.0;
const NAV_W: f32 = 228.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Monitors,
    Schedule,
    Hotkeys,
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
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
    MonMinDelta(String, i32),
    MonMaxDelta(String, i32),
    MonToggleHdrSdr(String),
    MonToggleHidden(String),
    ToggleScheduleStartup,
    AddSchedule,
    SchedToggle(usize),
    SchedHourDelta(usize, i32),
    SchedMinDelta(usize, i32),
    SchedBrightDelta(usize, i32),
    SchedToggleSmooth(usize),
    SchedDelete(usize),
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

        let hmon = unsafe {
            MonitorFromPoint(
                windows::Win32::Foundation::POINT { x: 0, y: 0 },
                MONITOR_DEFAULTTOPRIMARY,
            )
        };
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
                w!("Luma 设置"),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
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
            let _ = ShowWindow(self.hwnd, SW_RESTORE);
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

/// Official WinUI 3 `SettingsCard` row: left Fluent icon + Title + Description + right control area.
#[allow(clippy::too_many_arguments)]
fn draw_settings_card(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    dwrite: &windows::Win32::Graphics::DirectWrite::IDWriteFactory,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    icon_glyph: &str,
    title: &str,
    description: &str,
    pal: &ThemePalette,
) -> D2D_RECT_F {
    let r = rect_f(x, y, w, h);
    draw_fluent_card(rt, r, 6.0, false, pal);

    draw_fluent_icon(
        rt,
        dwrite,
        icon_glyph,
        rect_f(x + 14.0, y, 26.0, h),
        18.0,
        pal.text_primary,
    );

    let text_x = x + 52.0;
    let text_w = (w - 220.0).max(120.0);
    if description.is_empty() {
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
    } else {
        draw_text(
            rt,
            dwrite,
            title,
            rect_f(text_x, y + 12.0, text_w, 20.0),
            14.0,
            WEIGHT_NORMAL,
            pal.text_primary,
            ALIGN_LEFT,
        );
        draw_text(
            rt,
            dwrite,
            description,
            rect_f(text_x, y + 34.0, text_w, 18.0),
            12.0,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
    }
    r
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
    fill_rounded_rect(rt, outer, 6.0, pal.control_recessed);
    stroke_rounded_rect(rt, outer, 6.0, 1.0, pal.card_border);

    for (i, (val, label, act)) in items.iter().enumerate() {
        let ir = rect_f(x0 + pad + i as f32 * item_w, y0 + pad, item_w, h - pad * 2.0);
        let active = val == current;
        let hov = hover.as_ref() == Some(act);
        if active {
            fill_rounded_rect(rt, ir, 4.0, pal.pill_active_bg);
        } else if hov {
            fill_rounded_rect(rt, ir, 4.0, pal.subtle_hover);
        }
        draw_text(
            rt,
            dwrite,
            label,
            ir,
            12.0,
            if active { WEIGHT_SEMIBOLD } else { WEIGHT_NORMAL },
            if active {
                pal.pill_active_text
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

/// Compact Win11 NumberBox-style stepper: `[-]` `value` `[+]`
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
    let h = 28.0;
    let r = rect_f(x, y, w, h);
    fill_rounded_rect(rt, r, 5.0, pal.control_recessed);
    stroke_rounded_rect(rt, r, 5.0, 1.0, pal.card_border);

    let r_dec = rect_f(x + 2.0, y + 2.0, 26.0, h - 4.0);
    let r_inc = rect_f(x + w - 28.0, y + 2.0, 26.0, h - 4.0);

    if hover.as_ref() == Some(&dec_act) {
        fill_rounded_rect(rt, r_dec, 4.0, pal.subtle_hover);
    }
    if hover.as_ref() == Some(&inc_act) {
        fill_rounded_rect(rt, r_inc, 4.0, pal.subtle_hover);
    }

    draw_fluent_icon(rt, dwrite, ICON_MINUS, r_dec, 10.5, pal.text_primary);
    draw_fluent_icon(rt, dwrite, ICON_ADD, r_inc, 10.5, pal.text_primary);
    draw_text(
        rt,
        dwrite,
        value_text,
        rect_f(x + 28.0, y, w - 56.0, h),
        12.5,
        WEIGHT_SEMIBOLD,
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
        viewport_h = h;
        // Translucent Win11 Mica base tint
        fill_rect(rt, rect_f(0.0, 0.0, w, h), pal.surface_tint);

        // ============================================================
        // Left Win11 NavigationView Rail
        // ============================================================
        let nav_pad = 12.0;

        // App identity header
        let badge = rect_f(nav_pad + 6.0, 18.0, 32.0, 32.0);
        fill_rounded_rect(rt, badge, 8.0, pal.accent_soft);
        draw_fluent_icon(rt, dwrite, ICON_BRIGHTNESS, badge, 17.0, pal.sun_glow);

        draw_text(
            rt,
            dwrite,
            "Luma",
            rect_f(nav_pad + 48.0, 15.0, 140.0, 22.0),
            15.5,
            WEIGHT_SEMIBOLD,
            pal.text_primary,
            ALIGN_LEFT,
        );
        draw_text(
            rt,
            dwrite,
            "v0.1.0 · Win11 原生",
            rect_f(nav_pad + 48.0, 36.0, 140.0, 16.0),
            11.0,
            WEIGHT_NORMAL,
            pal.text_muted,
            ALIGN_LEFT,
        );

        let nav_items = [
            (Tab::General, ICON_SETTINGS, "常规"),
            (Tab::Monitors, ICON_MONITOR, "显示器"),
            (Tab::Schedule, ICON_CLOCK, "定时调光"),
            (Tab::Hotkeys, ICON_KEYBOARD, "快捷键"),
        ];
        let mut ny = 74.0f32;
        for (t, glyph, label) in nav_items {
            let nr = rect_f(nav_pad, ny, NAV_W - nav_pad * 2.0, 38.0);
            let active = tab == t;
            let hov = hover == Some(Action::SelectTab(t));
            if active {
                fill_rounded_rect(rt, nr, 5.0, pal.nav_selected_bg);
                // Signature Win11 NavigationView 3x16px accent pill
                fill_rounded_rect(
                    rt,
                    rect_f(nav_pad + 2.0, ny + 11.0, 3.0, 16.0),
                    1.5,
                    pal.accent,
                );
            } else if hov {
                fill_rounded_rect(rt, nr, 5.0, pal.subtle_hover);
            }
            draw_fluent_icon(
                rt,
                dwrite,
                glyph,
                rect_f(nav_pad + 14.0, ny, 22.0, 38.0),
                15.0,
                if active { pal.accent } else { pal.text_primary },
            );
            draw_text(
                rt,
                dwrite,
                label,
                rect_f(nav_pad + 44.0, ny, NAV_W - 68.0, 38.0),
                13.5,
                if active { WEIGHT_SEMIBOLD } else { WEIGHT_NORMAL },
                pal.text_primary,
                ALIGN_LEFT,
            );
            hit_boxes.push(HitBox {
                rect: nr,
                action: Action::SelectTab(t),
            });
            ny += 42.0;
        }

        // Bottom status mini-card on nav rail
        let status_r = rect_f(nav_pad, h - 68.0, NAV_W - nav_pad * 2.0, 52.0);
        draw_fluent_card(rt, status_r, 6.0, false, &pal);
        let mon_summary = if let Some(m) = monitors.first() {
            if monitors.len() == 1 {
                format!("{} · {}%", m.display_name, m.brightness)
            } else {
                format!("已连接 {} 台显示器", monitors.len())
            }
        } else {
            "未检测到显示器".to_string()
        };
        draw_text(
            rt,
            dwrite,
            &mon_summary,
            rect_f(status_r.left + 12.0, status_r.top + 8.0, status_r.right - status_r.left - 24.0, 18.0),
            12.0,
            WEIGHT_MEDIUM,
            pal.text_primary,
            ALIGN_LEFT,
        );
        draw_text(
            rt,
            dwrite,
            "Rust + windows-rs · 零显存",
            rect_f(status_r.left + 12.0, status_r.top + 28.0, status_r.right - status_r.left - 24.0, 16.0),
            10.5,
            WEIGHT_NORMAL,
            pal.text_muted,
            ALIGN_LEFT,
        );

        // Subtle rail divider
        fill_rect(rt, rect_f(NAV_W, 0.0, 1.0, h), pal.divider);

        // ============================================================
        // Right Win11 Settings Content Area (Scrollable)
        // ============================================================
        let cx = NAV_W + 28.0;
        let cw = (w - cx - 28.0).max(260.0);
        let mut y = 22.0 - scroll_y;

        match tab {
            Tab::General => {
                draw_text(
                    rt,
                    dwrite,
                    "常规",
                    rect_f(cx, y, cw, 34.0),
                    26.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 46.0;

                // Section 1: 应用与外观
                draw_text(
                    rt,
                    dwrite,
                    "应用与外观",
                    rect_f(cx, y, cw, 22.0),
                    13.5,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 28.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_LIGHTNING,
                    "开机自动启动",
                    "登录 Windows 时静默常驻任务栏托盘（~5 MB 私有内存）",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(rt, dwrite, tg, cfg.open_at_login, hover == Some(Action::ToggleAutostart), &pal);
                hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: Action::ToggleAutostart });
                y += 68.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_COLOR,
                    "外观主题",
                    "同步 Windows 11 深浅色模式与系统强调色",
                    &pal,
                );
                draw_segmented(
                    rt,
                    dwrite,
                    r.right - 16.0,
                    r.top + 32.0,
                    66.0,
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
                y += 82.0;

                // Section 2: 调光行为
                draw_text(
                    rt,
                    dwrite,
                    "调光行为",
                    rect_f(cx, y, cw, 22.0),
                    13.5,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 28.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_LINK,
                    "多屏亮度联动",
                    "拖动任一滑块时按相对差值同步调节全部显示器",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(rt, dwrite, tg, cfg.linked_sliders, hover == Some(Action::ToggleLinked), &pal);
                hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: Action::ToggleLinked });
                y += 68.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_MOUSE,
                    "滚轮单步幅度",
                    "在悬浮面板显示器卡片上滚动鼠标滚轮时的步进百分比",
                    &pal,
                );
                draw_segmented(
                    rt,
                    dwrite,
                    r.right - 16.0,
                    r.top + 32.0,
                    50.0,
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
                y += 68.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_SPARKLE,
                    "HDR 感知（自动切换 Windows SDR 内容亮度）",
                    "显示器开启 HDR 时自动调节 SDR 白电平，适配 MiniLED / OLED",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(rt, dwrite, tg, cfg.hdr_sdr_control, hover == Some(Action::ToggleHdrSdr), &pal);
                hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: Action::ToggleHdrSdr });
                y += 68.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_SLIDERS,
                    "无 DDC/CI 显示器启用软件 Gamma 兜底",
                    "仅对不支持硬件调光的屏幕生效，最低限制 20% 防黑屏",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(rt, dwrite, tg, cfg.software_gamma_fallback, hover == Some(Action::ToggleSoftwareGamma), &pal);
                hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: Action::ToggleSoftwareGamma });
                y += 68.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_MOUSE,
                    "反转滚轮方向",
                    "向下滚动提高亮度、向上滚动降低亮度",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(rt, dwrite, tg, cfg.invert_scroll, hover == Some(Action::ToggleInvertScroll), &pal);
                hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: Action::ToggleInvertScroll });
                y += 82.0;

                // Section 3: 悬浮面板扩展控件
                draw_text(
                    rt,
                    dwrite,
                    "悬浮面板控件",
                    rect_f(cx, y, cw, 22.0),
                    13.5,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 28.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_CONTRAST,
                    "显示对比度滑块（VCP 0x12）",
                    "在支持 DDC/CI 的显示器卡片内显示对比度调节滑块",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(rt, dwrite, tg, cfg.show_contrast, hover == Some(Action::ToggleShowContrast), &pal);
                hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: Action::ToggleShowContrast });
                y += 68.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_INPUT,
                    "显示输入源快切（VCP 0x60）",
                    "快捷切换 DP / HDMI / USB-C 信号输入",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(rt, dwrite, tg, cfg.show_input_source, hover == Some(Action::ToggleShowInput), &pal);
                hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: Action::ToggleShowInput });
                y += 68.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_MOON,
                    "底栏显示「熄灭屏幕」快捷按钮",
                    "调用系统原生 SC_MONITORPOWER 立即息屏，动鼠标即亮",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(rt, dwrite, tg, cfg.show_sleep_button, hover == Some(Action::ToggleShowSleep), &pal);
                hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: Action::ToggleShowSleep });
                y += 78.0;
            }
            Tab::Monitors => {
                draw_text(
                    rt,
                    dwrite,
                    "显示器",
                    rect_f(cx, y, cw - 120.0, 34.0),
                    26.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                let ref_r = rect_f(cx + cw - 110.0, y + 2.0, 110.0, 32.0);
                draw_fluent_button(
                    rt,
                    dwrite,
                    ref_r,
                    "重新扫描",
                    true,
                    hover == Some(Action::RefreshMonitors),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: ref_r,
                    action: Action::RefreshMonitors,
                });
                y += 48.0;

                if monitors.is_empty() {
                    let r = rect_f(cx, y, cw, 72.0);
                    draw_fluent_card(rt, r, 6.0, false, &pal);
                    draw_text(
                        rt,
                        dwrite,
                        "未检测到活动显示器，请点击右上角「重新扫描」",
                        r,
                        13.5,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                    y += 84.0;
                }

                for mon in &monitors {
                    let ov = cfg.override_for(&mon.key);
                    // Win11 SettingsExpander style card: header block + divider + settings rows
                    let card_h = 166.0;
                    let r = rect_f(cx, y, cw, card_h);
                    draw_fluent_card(rt, r, 6.0, false, &pal);

                    // Top monitor header strip
                    draw_fluent_icon(
                        rt,
                        dwrite,
                        ICON_MONITOR,
                        rect_f(cx + 16.0, y + 14.0, 28.0, 34.0),
                        22.0,
                        pal.accent,
                    );
                    let hdr_tag = match mon.hdr_state {
                        HdrState::Active => "HDR 已开启",
                        HdrState::Supported => "支持 HDR",
                        HdrState::Unsupported => "SDR",
                    };
                    draw_text(
                        rt,
                        dwrite,
                        &format!(
                            "{}{}",
                            mon.display_name,
                            if mon.is_primary { "  （主显示器）" } else { "" }
                        ),
                        rect_f(cx + 54.0, y + 12.0, cw - 170.0, 22.0),
                        14.5,
                        WEIGHT_SEMIBOLD,
                        pal.text_primary,
                        ALIGN_LEFT,
                    );
                    draw_text(
                        rt,
                        dwrite,
                        &format!(
                            "{} · {} · {} ({})",
                            mon.backend_badge(),
                            hdr_tag,
                            mon.gdi_name,
                            mon.key
                        ),
                        rect_f(cx + 54.0, y + 34.0, cw - 170.0, 18.0),
                        11.5,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );

                    // Right live brightness badge
                    let br_badge = rect_f(r.right - 88.0, y + 17.0, 72.0, 28.0);
                    fill_rounded_rect(rt, br_badge, 5.0, pal.accent_soft);
                    draw_text(
                        rt,
                        dwrite,
                        &format!("{}%", mon.brightness),
                        br_badge,
                        13.5,
                        WEIGHT_SEMIBOLD,
                        pal.accent,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );

                    // Divider
                    fill_rect(rt, rect_f(cx + 1.0, y + 62.0, cw - 2.0, 1.0), pal.divider);

                    // Sub-row 1: Min & Max brightness calibration remap
                    let sub1_y = y + 74.0;
                    draw_text(
                        rt,
                        dwrite,
                        "最低映射",
                        rect_f(cx + 18.0, sub1_y, 64.0, 28.0),
                        13.0,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    draw_stepper(
                        rt,
                        dwrite,
                        cx + 84.0,
                        sub1_y,
                        &format!("{}%", ov.min_brightness),
                        Action::MonMinDelta(mon.key.clone(), -5),
                        Action::MonMinDelta(mon.key.clone(), 5),
                        &hover,
                        &pal,
                        &mut hit_boxes,
                    );

                    draw_text(
                        rt,
                        dwrite,
                        "最高映射",
                        rect_f(cx + 220.0, sub1_y, 64.0, 28.0),
                        13.0,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    draw_stepper(
                        rt,
                        dwrite,
                        cx + 286.0,
                        sub1_y,
                        &format!("{}%", ov.max_brightness),
                        Action::MonMaxDelta(mon.key.clone(), -5),
                        Action::MonMaxDelta(mon.key.clone(), 5),
                        &hover,
                        &pal,
                        &mut hit_boxes,
                    );

                    // Sub-row 2: HDR SDR pref + Hidden toggle
                    fill_rect(rt, rect_f(cx + 16.0, y + 114.0, cw - 32.0, 1.0), pal.divider);
                    let sub2_y = y + 126.0;
                    draw_text(
                        rt,
                        dwrite,
                        "HDR 时优先调节 SDR 亮度",
                        rect_f(cx + 18.0, sub2_y, 170.0, 24.0),
                        13.0,
                        WEIGHT_NORMAL,
                        pal.text_primary,
                        ALIGN_LEFT,
                    );
                    let t_sdr = rect_f(cx + 222.0, sub2_y + 2.0, 40.0, 20.0);
                    let a_sdr = Action::MonToggleHdrSdr(mon.key.clone());
                    draw_fluent_toggle_with_label(
                        rt,
                        dwrite,
                        t_sdr,
                        ov.use_sdr_when_hdr,
                        hover == Some(a_sdr.clone()),
                        &pal,
                    );
                    hit_boxes.push(HitBox {
                        rect: rect_f(t_sdr.left - 34.0, t_sdr.top - 4.0, 74.0, 28.0),
                        action: a_sdr,
                    });

                    draw_text(
                        rt,
                        dwrite,
                        "在面板中隐藏",
                        rect_f(r.right - 196.0, sub2_y, 96.0, 24.0),
                        13.0,
                        WEIGHT_NORMAL,
                        pal.text_primary,
                        ALIGN_LEFT,
                    );
                    let t_hid = rect_f(r.right - 56.0, sub2_y + 2.0, 40.0, 20.0);
                    let a_hid = Action::MonToggleHidden(mon.key.clone());
                    draw_fluent_toggle_with_label(
                        rt,
                        dwrite,
                        t_hid,
                        ov.hidden,
                        hover == Some(a_hid.clone()),
                        &pal,
                    );
                    hit_boxes.push(HitBox {
                        rect: rect_f(t_hid.left - 34.0, t_hid.top - 4.0, 74.0, 28.0),
                        action: a_hid,
                    });

                    y += card_h + 12.0;
                }
            }
            Tab::Schedule => {
                draw_text(
                    rt,
                    dwrite,
                    "定时调光",
                    rect_f(cx, y, cw - 120.0, 34.0),
                    26.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                let add_r = rect_f(cx + cw - 110.0, y + 2.0, 110.0, 32.0);
                draw_fluent_button(
                    rt,
                    dwrite,
                    add_r,
                    "+ 添加时段",
                    true,
                    hover == Some(Action::AddSchedule),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: add_r,
                    action: Action::AddSchedule,
                });
                y += 48.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_CLOCK,
                    "启动时自动应用当前时段亮度",
                    "启动 Luma 后自动匹配最近一条已启用的定时规则",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 22.0, 40.0, 20.0);
                draw_fluent_toggle_with_label(
                    rt,
                    dwrite,
                    tg,
                    cfg.apply_schedule_on_startup,
                    hover == Some(Action::ToggleScheduleStartup),
                    &pal,
                );
                hit_boxes.push(HitBox {
                    rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0),
                    action: Action::ToggleScheduleStartup,
                });
                y += 78.0;

                draw_text(
                    rt,
                    dwrite,
                    "定时规则列表",
                    rect_f(cx, y, cw, 22.0),
                    13.5,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 28.0;

                for (idx, rule) in cfg.schedules.iter().enumerate() {
                    let ch = 96.0;
                    let r = rect_f(cx, y, cw, ch);
                    draw_fluent_card(rt, r, 6.0, false, &pal);

                    // Top row: Clock + big time -> target + smooth pill + toggle + delete icon
                    draw_fluent_icon(
                        rt,
                        dwrite,
                        ICON_BRIGHTNESS,
                        rect_f(cx + 14.0, y + 12.0, 24.0, 28.0),
                        16.5,
                        if rule.enabled { pal.sun_glow } else { pal.text_muted },
                    );
                    draw_text(
                        rt,
                        dwrite,
                        &format!("{:02}:{:02}   →   {}%", rule.hour, rule.minute, rule.brightness),
                        rect_f(cx + 46.0, y + 12.0, 200.0, 28.0),
                        15.5,
                        WEIGHT_SEMIBOLD,
                        if rule.enabled { pal.text_primary } else { pal.text_muted },
                        ALIGN_LEFT,
                    );

                    // Delete icon button
                    let del_r = rect_f(r.right - 44.0, y + 12.0, 30.0, 28.0);
                    let a_del = Action::SchedDelete(idx);
                    let del_hov = hover == Some(a_del.clone());
                    if del_hov {
                        fill_rounded_rect(rt, del_r, 5.0, pal.danger_hover_bg);
                    }
                    draw_fluent_icon(
                        rt,
                        dwrite,
                        ICON_DELETE,
                        del_r,
                        14.0,
                        if del_hov { pal.danger_text } else { pal.text_secondary },
                    );
                    hit_boxes.push(HitBox { rect: del_r, action: a_del });

                    // Toggle switch
                    let t_en = rect_f(r.right - 98.0, y + 16.0, 40.0, 20.0);
                    let a_en = Action::SchedToggle(idx);
                    draw_fluent_toggle_with_label(rt, dwrite, t_en, rule.enabled, hover == Some(a_en.clone()), &pal);
                    hit_boxes.push(HitBox { rect: rect_f(t_en.left - 34.0, t_en.top - 4.0, 74.0, 28.0), action: a_en });

                    // Smooth fade pill
                    let sm_r = rect_f(r.right - 214.0, y + 12.0, 76.0, 28.0);
                    let a_sm = Action::SchedToggleSmooth(idx);
                    draw_fluent_button(rt, dwrite, sm_r, "平滑渐变", rule.smooth_transition, hover == Some(a_sm.clone()), &pal);
                    hit_boxes.push(HitBox { rect: sm_r, action: a_sm });

                    // Bottom row: Hour / Minute / Brightness steppers
                    fill_rect(rt, rect_f(cx + 14.0, y + 48.0, cw - 28.0, 1.0), pal.divider);
                    let bot = y + 57.0;
                    draw_text(rt, dwrite, "小时", rect_f(cx + 16.0, bot, 34.0, 28.0), 12.0, WEIGHT_NORMAL, pal.text_secondary, ALIGN_LEFT);
                    draw_stepper(rt, dwrite, cx + 52.0, bot, &format!("{:02}", rule.hour), Action::SchedHourDelta(idx, -1), Action::SchedHourDelta(idx, 1), &hover, &pal, &mut hit_boxes);

                    draw_text(rt, dwrite, "分钟", rect_f(cx + 174.0, bot, 34.0, 28.0), 12.0, WEIGHT_NORMAL, pal.text_secondary, ALIGN_LEFT);
                    draw_stepper(rt, dwrite, cx + 210.0, bot, &format!("{:02}", rule.minute), Action::SchedMinDelta(idx, -15), Action::SchedMinDelta(idx, 15), &hover, &pal, &mut hit_boxes);

                    draw_text(rt, dwrite, "亮度", rect_f(cx + 332.0, bot, 34.0, 28.0), 12.0, WEIGHT_NORMAL, pal.text_secondary, ALIGN_LEFT);
                    draw_stepper(rt, dwrite, cx + 368.0, bot, &format!("{}%", rule.brightness), Action::SchedBrightDelta(idx, -5), Action::SchedBrightDelta(idx, 5), &hover, &pal, &mut hit_boxes);

                    y += ch + 8.0;
                }
            }
            Tab::Hotkeys => {
                draw_text(
                    rt,
                    dwrite,
                    "快捷键",
                    rect_f(cx, y, cw, 34.0),
                    26.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 46.0;

                // Win11 Fluent InfoBar
                let info_r = rect_f(cx, y, cw, 44.0);
                fill_rounded_rect(rt, info_r, 6.0, pal.info_bar_bg);
                stroke_rounded_rect(rt, info_r, 6.0, 1.0, pal.card_border);
                draw_fluent_icon(rt, dwrite, ICON_INFO, rect_f(cx + 12.0, y, 24.0, 44.0), 16.0, pal.info_bar_accent);
                draw_text(
                    rt,
                    dwrite,
                    "基于 Win32 原生 RegisterHotKey，不注入任何全局键盘钩子，对 FPS 游戏零输入延迟影响。",
                    rect_f(cx + 42.0, y, cw - 54.0, 44.0),
                    12.5,
                    WEIGHT_NORMAL,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 56.0;

                let r = draw_settings_card(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    64.0,
                    ICON_SLIDERS,
                    "单次调节幅度",
                    "按下提高/降低亮度快捷键时的变化百分比",
                    &pal,
                );
                draw_segmented(
                    rt,
                    dwrite,
                    r.right - 16.0,
                    r.top + 32.0,
                    52.0,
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
                y += 78.0;

                draw_text(
                    rt,
                    dwrite,
                    "快捷键绑定（点击组合键按钮可重新录制）",
                    rect_f(cx, y, cw, 22.0),
                    13.5,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 28.0;

                for (idx, hk) in cfg.hotkeys.iter().enumerate() {
                    let (icon, title) = match hk.action {
                        HotkeyAction::BrightnessUp => (ICON_BRIGHTNESS, "提高全部显示器亮度"),
                        HotkeyAction::BrightnessDown => (ICON_BRIGHTNESS, "降低全部显示器亮度"),
                        HotkeyAction::ToggleFlyout => (ICON_SLIDERS, "呼出 / 隐藏 Luma 悬浮面板"),
                        HotkeyAction::DisplaysOff => (ICON_POWER, "立即关闭显示器屏幕"),
                    };
                    let r = draw_settings_card(rt, dwrite, cx, y, cw, 60.0, icon, title, "", &pal);

                    let key_label = if rec_hk == Some(idx) {
                        "请按下组合键... (Esc 取消)".to_string()
                    } else {
                        format_hotkey(hk.modifiers, hk.vk)
                    };
                    let btn_w = 164.0;
                    let kr = rect_f(r.right - 102.0 - btn_w, r.top + 15.0, btn_w, 30.0);
                    let a_rec = Action::HotkeyRecord(idx);
                    draw_fluent_button(
                        rt,
                        dwrite,
                        kr,
                        &key_label,
                        rec_hk == Some(idx),
                        hover == Some(a_rec.clone()),
                        &pal,
                    );
                    hit_boxes.push(HitBox { rect: kr, action: a_rec });

                    let tg = rect_f(r.right - 56.0, r.top + 20.0, 40.0, 20.0);
                    let a_tg = Action::HotkeyToggle(idx);
                    draw_fluent_toggle_with_label(rt, dwrite, tg, hk.enabled, hover == Some(a_tg.clone()), &pal);
                    hit_boxes.push(HitBox { rect: rect_f(tg.left - 34.0, tg.top - 4.0, 74.0, 28.0), action: a_tg });

                    y += 64.0;
                }
            }
        }

        content_end_y = y + scroll_y;

        // Subtle Win11 Scrollbar indicator when content overflows
        if content_end_y > h - 8.0 {
            let max_s = (content_end_y - h + 20.0).max(1.0);
            let track_h = h - 24.0;
            let thumb_h = ((h / content_end_y) * track_h).clamp(32.0, track_h);
            let thumb_y = 12.0 + (scroll_y / max_s).clamp(0.0, 1.0) * (track_h - thumb_h);
            fill_rounded_rect(rt, rect_f(w - 7.0, thumb_y, 3.5, thumb_h), 2.0, pal.scrollbar);
        }
    });

    st.hit_boxes = hit_boxes;
    st.max_scroll = (content_end_y - viewport_h + 20.0).max(0.0);
    st.scroll_y = st.scroll_y.clamp(0.0, st.max_scroll);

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

fn handle_action(hwnd: HWND, st: &mut SettingsState, action: Action) {
    st.recording_hotkey = None;
    match action {
        Action::SelectTab(t) => {
            st.tab = t;
            st.scroll_y = 0.0;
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
        Action::SetTheme(tm) => st.cfg.theme_mode = tm,
        Action::ToggleLinked => st.cfg.linked_sliders = !st.cfg.linked_sliders,
        Action::SetScrollStep(s) => st.cfg.scroll_step = s,
        Action::ToggleInvertScroll => st.cfg.invert_scroll = !st.cfg.invert_scroll,
        Action::ToggleHdrSdr => st.cfg.hdr_sdr_control = !st.cfg.hdr_sdr_control,
        Action::ToggleSoftwareGamma => {
            st.cfg.software_gamma_fallback = !st.cfg.software_gamma_fallback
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
        Action::MonMinDelta(key, delta) => {
            let ov = st.cfg.override_mut(&key);
            let next =
                (ov.min_brightness as i32 + delta).clamp(0, (ov.max_brightness as i32 - 5).max(0));
            ov.min_brightness = next as u32;
        }
        Action::MonMaxDelta(key, delta) => {
            let ov = st.cfg.override_mut(&key);
            let next = (ov.max_brightness as i32 + delta)
                .clamp((ov.min_brightness as i32 + 5).min(100), 100);
            ov.max_brightness = next as u32;
        }
        Action::MonToggleHdrSdr(key) => {
            let ov = st.cfg.override_mut(&key);
            ov.use_sdr_when_hdr = !ov.use_sdr_when_hdr;
        }
        Action::MonToggleHidden(key) => {
            let ov = st.cfg.override_mut(&key);
            ov.hidden = !ov.hidden;
        }
        Action::ToggleScheduleStartup => {
            st.cfg.apply_schedule_on_startup = !st.cfg.apply_schedule_on_startup;
        }
        Action::AddSchedule => {
            let next_id = st.cfg.schedules.iter().map(|r| r.id).max().unwrap_or(0) + 1;
            st.cfg.schedules.push(ScheduleRule {
                id: next_id,
                enabled: true,
                hour: 22,
                minute: 0,
                brightness: 30,
                smooth_transition: true,
                label: "自定义时段".to_string(),
            });
        }
        Action::SchedToggle(i) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.enabled = !r.enabled;
            }
        }
        Action::SchedHourDelta(i, d) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.hour = ((r.hour as i32 + d).rem_euclid(24)) as u8;
            }
        }
        Action::SchedMinDelta(i, d) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.minute = ((r.minute as i32 + d).rem_euclid(60)) as u8;
            }
        }
        Action::SchedBrightDelta(i, d) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.brightness = (r.brightness as i32 + d).clamp(0, 100) as u32;
            }
        }
        Action::SchedToggleSmooth(i) => {
            if let Some(r) = st.cfg.schedules.get_mut(i) {
                r.smooth_transition = !r.smooth_transition;
            }
        }
        Action::SchedDelete(i) => {
            if i < st.cfg.schedules.len() {
                st.cfg.schedules.remove(i);
            }
        }
        Action::SetHotkeyStep(s) => st.cfg.hotkey_step = s,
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
        WM_PAINT => {
            paint_settings(hwnd, st);
            LRESULT(0)
        }
        WM_CLOSE => {
            st.visible = false;
            st.recording_hotkey = None;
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
