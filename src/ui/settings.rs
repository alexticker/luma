use crate::autostart;
use crate::config::{AppConfig, HotkeyAction, ScheduleRule, ThemeMode, format_hotkey};
use crate::monitor::{HdrState, MonitorSnapshot};
use crate::theme::{ThemePalette, current_palette};
use crate::ui::d2d::{
    ALIGN_LEFT, D2dCanvas, WEIGHT_MEDIUM, WEIGHT_NORMAL, WEIGHT_SEMIBOLD, apply_win11_backdrop,
    draw_fluent_toggle, draw_sun_icon, draw_text, fill_rounded_rect, hit_test, rect_f,
    stroke_rounded_rect,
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
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_MENU,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetWindowLongPtrW, IDC_ARROW, LoadCursorW, LoadIconW, PostMessageW, RegisterClassExW, SW_HIDE,
    SW_RESTORE, SW_SHOW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, WM_CLOSE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT,
    WM_SYSKEYDOWN, WNDCLASSEXW, WS_CAPTION, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_OVERLAPPED,
    WS_SYSMENU,
};
use windows_core::{PCWSTR, w};

pub const WM_SETTINGS_CONFIG_CHANGED: u32 = 0x8000 + 30;
pub const WM_SETTINGS_REFRESH_MONITORS: u32 = 0x8000 + 31;

const WIN_W_DIP: f32 = 760.0;
const WIN_H_DIP: f32 = 540.0;
const NAV_W: f32 = 184.0;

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

        // Center on primary monitor work area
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

fn draw_setting_row(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    dwrite: &windows::Win32::Graphics::DirectWrite::IDWriteFactory,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    subtitle: &str,
    pal: &ThemePalette,
) -> D2D_RECT_F {
    let r = rect_f(x, y, w, h);
    fill_rounded_rect(rt, r, 8.0, pal.card_bg);
    stroke_rounded_rect(rt, r, 8.0, 1.0, pal.card_border);
    if subtitle.is_empty() {
        draw_text(
            rt,
            dwrite,
            title,
            rect_f(x + 16.0, y, w - 160.0, h),
            13.5,
            WEIGHT_MEDIUM,
            pal.text_primary,
            ALIGN_LEFT,
        );
    } else {
        draw_text(
            rt,
            dwrite,
            title,
            rect_f(x + 16.0, y + 8.0, w - 160.0, 22.0),
            13.5,
            WEIGHT_MEDIUM,
            pal.text_primary,
            ALIGN_LEFT,
        );
        draw_text(
            rt,
            dwrite,
            subtitle,
            rect_f(x + 16.0, y + 30.0, w - 160.0, 18.0),
            11.5,
            WEIGHT_NORMAL,
            pal.text_secondary,
            ALIGN_LEFT,
        );
    }
    r
}

fn draw_pill_btn(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    dwrite: &windows::Win32::Graphics::DirectWrite::IDWriteFactory,
    r: D2D_RECT_F,
    label: &str,
    active: bool,
    hovered: bool,
    pal: &ThemePalette,
) {
    let bg = if active {
        pal.pill_active_bg
    } else if hovered {
        pal.pill_hover
    } else {
        pal.pill_bg
    };
    let fg = if active {
        pal.pill_active_text
    } else {
        pal.text_primary
    };
    fill_rounded_rect(rt, r, 6.0, bg);
    if !active {
        stroke_rounded_rect(rt, r, 6.0, 1.0, pal.card_border);
    }
    draw_text(
        rt,
        dwrite,
        label,
        r,
        12.0,
        if active { WEIGHT_SEMIBOLD } else { WEIGHT_NORMAL },
        fg,
        DWRITE_TEXT_ALIGNMENT_CENTER,
    );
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
    let mut viewport_h = 480.0f32;

    st.canvas.render(hdc, px_w, px_h, dpi, |rt, dwrite, stroke, w, h| {
        viewport_h = h;
        // Translucent Mica surface tint
        fill_rounded_rect(rt, rect_f(0.0, 0.0, w, h), 0.0, pal.surface_tint);

        // ============================================================
        // Left Navigation Rail
        // ============================================================
        let nav_x = 12.0;
        draw_sun_icon(rt, stroke, nav_x + 18.0, 30.0, 10.0, 85, pal.sun_glow);
        draw_text(
            rt,
            dwrite,
            "Luma",
            rect_f(nav_x + 36.0, 14.0, 100.0, 22.0),
            16.5,
            WEIGHT_SEMIBOLD,
            pal.text_primary,
            ALIGN_LEFT,
        );
        draw_text(
            rt,
            dwrite,
            "v0.1.0 · Win11 原生",
            rect_f(nav_x + 36.0, 34.0, 130.0, 16.0),
            10.5,
            WEIGHT_NORMAL,
            pal.text_muted,
            ALIGN_LEFT,
        );

        let nav_items = [
            (Tab::General, "常规设置"),
            (Tab::Monitors, "显示器与校准"),
            (Tab::Schedule, "定时自动调光"),
            (Tab::Hotkeys, "全局快捷键"),
        ];
        let mut ny = 68.0f32;
        for (t, label) in nav_items {
            let nr = rect_f(nav_x, ny, NAV_W - 20.0, 36.0);
            let active = tab == t;
            let hov = hover == Some(Action::SelectTab(t));
            if active {
                fill_rounded_rect(rt, nr, 6.0, pal.card_bg_hover);
                // Win11 signature vertical accent indicator pill
                fill_rounded_rect(rt, rect_f(nav_x + 2.0, ny + 9.0, 3.0, 18.0), 1.5, pal.accent);
            } else if hov {
                fill_rounded_rect(rt, nr, 6.0, pal.card_bg);
            }
            draw_text(
                rt,
                dwrite,
                label,
                rect_f(nav_x + 16.0, ny, NAV_W - 40.0, 36.0),
                13.5,
                if active { WEIGHT_SEMIBOLD } else { WEIGHT_NORMAL },
                if active { pal.text_primary } else { pal.text_secondary },
                ALIGN_LEFT,
            );
            hit_boxes.push(HitBox {
                rect: nr,
                action: Action::SelectTab(t),
            });
            ny += 42.0;
        }

        // Vertical rail separator
        fill_rounded_rect(rt, rect_f(NAV_W, 12.0, 1.0, h - 24.0), 0.5, pal.divider);

        // ============================================================
        // Right Content Pane
        // ============================================================
        let cx = NAV_W + 22.0;
        let cw = (w - cx - 22.0).max(200.0);
        let mut y = 20.0 - scroll_y;

        match tab {
            Tab::General => {
                draw_text(
                    rt,
                    dwrite,
                    "常规设置",
                    rect_f(cx, y, cw, 28.0),
                    19.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 38.0;

                // 1. Autostart
                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "开机自动启动",
                    "登录 Windows 时静默常驻系统托盘（极低内存占用）",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 19.0, 40.0, 20.0);
                draw_fluent_toggle(rt, tg, cfg.open_at_login, hover == Some(Action::ToggleAutostart), &pal);
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleAutostart });
                y += 66.0;

                // 2. Theme selector
                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "外观主题",
                    "自动同步 Win11 深浅色模式与系统强调色",
                    &pal,
                );
                let themes = [
                    (ThemeMode::System, "跟随系统"),
                    (ThemeMode::Dark, "深色"),
                    (ThemeMode::Light, "浅色"),
                ];
                let mut bx = r.right - 16.0 - (68.0 * 3.0 + 12.0);
                for (tm, lbl) in themes {
                    let br = rect_f(bx, r.top + 15.0, 68.0, 28.0);
                    let act = Action::SetTheme(tm);
                    draw_pill_btn(rt, dwrite, br, lbl, cfg.theme_mode == tm, hover == Some(act.clone()), &pal);
                    hit_boxes.push(HitBox { rect: br, action: act });
                    bx += 74.0;
                }
                y += 66.0;

                // 3. Linked sliders
                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "多屏亮度联动",
                    "拖动任意显示器滑块时，其他显示器按相对差值同步调节",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 19.0, 40.0, 20.0);
                draw_fluent_toggle(rt, tg, cfg.linked_sliders, hover == Some(Action::ToggleLinked), &pal);
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleLinked });
                y += 66.0;

                // 4. Wheel step + invert
                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "滚轮单步调节幅度",
                    "在悬浮面板显示器卡片上滚动鼠标滚轮时的步进百分比",
                    &pal,
                );
                let steps = [2, 5, 10];
                let mut bx = r.right - 16.0 - (52.0 * 3.0 + 12.0);
                for stp in steps {
                    let br = rect_f(bx, r.top + 15.0, 52.0, 28.0);
                    let act = Action::SetScrollStep(stp);
                    draw_pill_btn(rt, dwrite, br, &format!("{}%", stp), cfg.scroll_step == stp, hover == Some(act.clone()), &pal);
                    hit_boxes.push(HitBox { rect: br, action: act });
                    bx += 58.0;
                }
                y += 66.0;

                // 5. HDR SDR White Level
                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "HDR 感知（自动调节 Windows SDR 内容亮度）",
                    "开启 HDR 时自动切至 SDR 白电平控制，适配 MiniLED / OLED 屏",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 19.0, 40.0, 20.0);
                draw_fluent_toggle(rt, tg, cfg.hdr_sdr_control, hover == Some(Action::ToggleHdrSdr), &pal);
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleHdrSdr });
                y += 66.0;

                // 6. Extra flyout controls (Contrast / Input / Sleep)
                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "面板显示对比度滑块（VCP 0x12）",
                    "在支持 DDC/CI 的显示器卡片下方附加对比度调节条",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 19.0, 40.0, 20.0);
                draw_fluent_toggle(rt, tg, cfg.show_contrast, hover == Some(Action::ToggleShowContrast), &pal);
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleShowContrast });
                y += 66.0;

                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "面板显示输入源快切（VCP 0x60）",
                    "快捷切换 DP / HDMI / USB-C 输入信号源（多主机党实用）",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 19.0, 40.0, 20.0);
                draw_fluent_toggle(rt, tg, cfg.show_input_source, hover == Some(Action::ToggleShowInput), &pal);
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleShowInput });
                y += 66.0;

                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "面板顶部显示「一键熄屏」按钮",
                    "使用系统原生 SC_MONITORPOWER 立即关闭屏幕，动鼠标即亮",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 19.0, 40.0, 20.0);
                draw_fluent_toggle(rt, tg, cfg.show_sleep_button, hover == Some(Action::ToggleShowSleep), &pal);
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleShowSleep });
                y += 66.0;

                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "反转滚轮方向",
                    "向下滚动提高亮度、向上滚动降低亮度",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 19.0, 40.0, 20.0);
                draw_fluent_toggle(rt, tg, cfg.invert_scroll, hover == Some(Action::ToggleInvertScroll), &pal);
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleInvertScroll });
                y += 66.0;

                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    58.0,
                    "无 DDC/CI 显示器启用软件 Gamma 兜底",
                    "仅对不支持硬件调光的屏幕生效，最低限制 20% 防误黑屏",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 19.0, 40.0, 20.0);
                draw_fluent_toggle(rt, tg, cfg.software_gamma_fallback, hover == Some(Action::ToggleSoftwareGamma), &pal);
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleSoftwareGamma });
                y += 74.0;
            }
            Tab::Monitors => {
                draw_text(
                    rt,
                    dwrite,
                    "显示器与亮度校准",
                    rect_f(cx, y, cw - 120.0, 28.0),
                    19.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                let ref_r = rect_f(cx + cw - 108.0, y, 108.0, 28.0);
                draw_pill_btn(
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
                y += 40.0;

                if monitors.is_empty() {
                    let r = rect_f(cx, y, cw, 64.0);
                    fill_rounded_rect(rt, r, 8.0, pal.card_bg);
                    draw_text(
                        rt,
                        dwrite,
                        "未检测到活动显示器，请点击「重新扫描」",
                        r,
                        13.0,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                    y += 74.0;
                }

                for mon in &monitors {
                    let ov = cfg.override_for(&mon.key);
                    let card_h = 122.0;
                    let r = rect_f(cx, y, cw, card_h);
                    fill_rounded_rect(rt, r, 8.0, pal.card_bg);
                    stroke_rounded_rect(rt, r, 8.0, 1.0, pal.card_border);

                    let hdr_tag = match mon.hdr_state {
                        HdrState::Active => "HDR 已开启",
                        HdrState::Supported => "支持 HDR（当前 SDR）",
                        HdrState::Unsupported => "SDR",
                    };
                    let head = format!(
                        "{}   [{} · {} · 当前 {}%]",
                        mon.display_name,
                        mon.backend_badge(),
                        hdr_tag,
                        mon.brightness
                    );
                    draw_text(
                        rt,
                        dwrite,
                        &head,
                        rect_f(cx + 16.0, y + 10.0, cw - 32.0, 24.0),
                        13.5,
                        WEIGHT_SEMIBOLD,
                        pal.text_primary,
                        ALIGN_LEFT,
                    );
                    draw_text(
                        rt,
                        dwrite,
                        &format!("标识: {}  ({})", mon.key, mon.gdi_name),
                        rect_f(cx + 16.0, y + 32.0, cw - 32.0, 18.0),
                        11.0,
                        WEIGHT_NORMAL,
                        pal.text_muted,
                        ALIGN_LEFT,
                    );

                    // Min / Max remap controls
                    let row2_y = y + 58.0;
                    draw_text(
                        rt,
                        dwrite,
                        &format!("最低映射: {}%", ov.min_brightness),
                        rect_f(cx + 16.0, row2_y, 108.0, 26.0),
                        12.0,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    let b_min_dec = rect_f(cx + 124.0, row2_y, 26.0, 26.0);
                    let b_min_inc = rect_f(cx + 154.0, row2_y, 26.0, 26.0);
                    let a_md = Action::MonMinDelta(mon.key.clone(), -5);
                    let a_mi = Action::MonMinDelta(mon.key.clone(), 5);
                    draw_pill_btn(rt, dwrite, b_min_dec, "-", false, hover == Some(a_md.clone()), &pal);
                    draw_pill_btn(rt, dwrite, b_min_inc, "+", false, hover == Some(a_mi.clone()), &pal);
                    hit_boxes.push(HitBox { rect: b_min_dec, action: a_md });
                    hit_boxes.push(HitBox { rect: b_min_inc, action: a_mi });

                    draw_text(
                        rt,
                        dwrite,
                        &format!("最高映射: {}%", ov.max_brightness),
                        rect_f(cx + 206.0, row2_y, 108.0, 26.0),
                        12.0,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    let b_max_dec = rect_f(cx + 314.0, row2_y, 26.0, 26.0);
                    let b_max_inc = rect_f(cx + 344.0, row2_y, 26.0, 26.0);
                    let a_xd = Action::MonMaxDelta(mon.key.clone(), -5);
                    let a_xi = Action::MonMaxDelta(mon.key.clone(), 5);
                    draw_pill_btn(rt, dwrite, b_max_dec, "-", false, hover == Some(a_xd.clone()), &pal);
                    draw_pill_btn(rt, dwrite, b_max_inc, "+", false, hover == Some(a_xi.clone()), &pal);
                    hit_boxes.push(HitBox { rect: b_max_dec, action: a_xd });
                    hit_boxes.push(HitBox { rect: b_max_inc, action: a_xi });

                    // Row 3: HDR SDR preference & Hide
                    let row3_y = y + 90.0;
                    draw_text(
                        rt,
                        dwrite,
                        "HDR 时优先调 SDR 亮度",
                        rect_f(cx + 16.0, row3_y, 150.0, 22.0),
                        12.0,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    let t_sdr = rect_f(cx + 168.0, row3_y + 1.0, 38.0, 19.0);
                    let a_sdr = Action::MonToggleHdrSdr(mon.key.clone());
                    draw_fluent_toggle(rt, t_sdr, ov.use_sdr_when_hdr, hover == Some(a_sdr.clone()), &pal);
                    hit_boxes.push(HitBox { rect: t_sdr, action: a_sdr });

                    draw_text(
                        rt,
                        dwrite,
                        "在面板中隐藏",
                        rect_f(cx + 240.0, row3_y, 92.0, 22.0),
                        12.0,
                        WEIGHT_NORMAL,
                        pal.text_secondary,
                        ALIGN_LEFT,
                    );
                    let t_hid = rect_f(cx + 334.0, row3_y + 1.0, 38.0, 19.0);
                    let a_hid = Action::MonToggleHidden(mon.key.clone());
                    draw_fluent_toggle(rt, t_hid, ov.hidden, hover == Some(a_hid.clone()), &pal);
                    hit_boxes.push(HitBox { rect: t_hid, action: a_hid });

                    y += card_h + 12.0;
                }
            }
            Tab::Schedule => {
                draw_text(
                    rt,
                    dwrite,
                    "定时自动调光",
                    rect_f(cx, y, cw - 120.0, 28.0),
                    19.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                let add_r = rect_f(cx + cw - 104.0, y, 104.0, 28.0);
                draw_pill_btn(rt, dwrite, add_r, "+ 添加时段", true, hover == Some(Action::AddSchedule), &pal);
                hit_boxes.push(HitBox { rect: add_r, action: Action::AddSchedule });
                y += 40.0;

                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    54.0,
                    "启动时自动应用当前时段亮度",
                    "开启 Luma 时立即对齐最近一条已启用的定时规则",
                    &pal,
                );
                let tg = rect_f(r.right - 56.0, r.top + 17.0, 40.0, 20.0);
                draw_fluent_toggle(
                    rt,
                    tg,
                    cfg.apply_schedule_on_startup,
                    hover == Some(Action::ToggleScheduleStartup),
                    &pal,
                );
                hit_boxes.push(HitBox { rect: tg, action: Action::ToggleScheduleStartup });
                y += 64.0;

                for (idx, rule) in cfg.schedules.iter().enumerate() {
                    let ch = 82.0;
                    let r = rect_f(cx, y, cw, ch);
                    fill_rounded_rect(rt, r, 8.0, pal.card_bg);
                    stroke_rounded_rect(rt, r, 8.0, 1.0, pal.card_border);

                    let top_row = y + 12.0;
                    let t_en = rect_f(cx + 14.0, top_row + 3.0, 38.0, 19.0);
                    let a_en = Action::SchedToggle(idx);
                    draw_fluent_toggle(rt, t_en, rule.enabled, hover == Some(a_en.clone()), &pal);
                    hit_boxes.push(HitBox { rect: t_en, action: a_en });

                    draw_text(
                        rt,
                        dwrite,
                        &format!("{:02}:{:02}  →  {}%", rule.hour, rule.minute, rule.brightness),
                        rect_f(cx + 64.0, top_row, 180.0, 24.0),
                        14.5,
                        WEIGHT_SEMIBOLD,
                        if rule.enabled { pal.text_primary } else { pal.text_muted },
                        ALIGN_LEFT,
                    );

                    // Smooth toggle + Delete
                    let sm_r = rect_f(r.right - 144.0, top_row, 74.0, 24.0);
                    let a_sm = Action::SchedToggleSmooth(idx);
                    draw_pill_btn(rt, dwrite, sm_r, "平滑渐变", rule.smooth_transition, hover == Some(a_sm.clone()), &pal);
                    hit_boxes.push(HitBox { rect: sm_r, action: a_sm });

                    let del_r = rect_f(r.right - 62.0, top_row, 48.0, 24.0);
                    let a_del = Action::SchedDelete(idx);
                    draw_pill_btn(rt, dwrite, del_r, "删除", false, hover == Some(a_del.clone()), &pal);
                    hit_boxes.push(HitBox { rect: del_r, action: a_del });

                    // Steppers row: Hour, Minute, Brightness
                    let bot = y + 46.0;
                    draw_text(rt, dwrite, "时:", rect_f(cx + 16.0, bot, 24.0, 24.0), 12.0, WEIGHT_NORMAL, pal.text_secondary, ALIGN_LEFT);
                    let bh1 = rect_f(cx + 40.0, bot, 26.0, 24.0);
                    let bh2 = rect_f(cx + 70.0, bot, 26.0, 24.0);
                    let ah1 = Action::SchedHourDelta(idx, -1);
                    let ah2 = Action::SchedHourDelta(idx, 1);
                    draw_pill_btn(rt, dwrite, bh1, "-", false, hover == Some(ah1.clone()), &pal);
                    draw_pill_btn(rt, dwrite, bh2, "+", false, hover == Some(ah2.clone()), &pal);
                    hit_boxes.push(HitBox { rect: bh1, action: ah1 });
                    hit_boxes.push(HitBox { rect: bh2, action: ah2 });

                    draw_text(rt, dwrite, "分:", rect_f(cx + 112.0, bot, 24.0, 24.0), 12.0, WEIGHT_NORMAL, pal.text_secondary, ALIGN_LEFT);
                    let bm1 = rect_f(cx + 136.0, bot, 26.0, 24.0);
                    let bm2 = rect_f(cx + 166.0, bot, 26.0, 24.0);
                    let am1 = Action::SchedMinDelta(idx, -15);
                    let am2 = Action::SchedMinDelta(idx, 15);
                    draw_pill_btn(rt, dwrite, bm1, "-", false, hover == Some(am1.clone()), &pal);
                    draw_pill_btn(rt, dwrite, bm2, "+", false, hover == Some(am2.clone()), &pal);
                    hit_boxes.push(HitBox { rect: bm1, action: am1 });
                    hit_boxes.push(HitBox { rect: bm2, action: am2 });

                    draw_text(rt, dwrite, "亮度:", rect_f(cx + 210.0, bot, 36.0, 24.0), 12.0, WEIGHT_NORMAL, pal.text_secondary, ALIGN_LEFT);
                    let bb1 = rect_f(cx + 248.0, bot, 26.0, 24.0);
                    let bb2 = rect_f(cx + 278.0, bot, 26.0, 24.0);
                    let ab1 = Action::SchedBrightDelta(idx, -5);
                    let ab2 = Action::SchedBrightDelta(idx, 5);
                    draw_pill_btn(rt, dwrite, bb1, "-", false, hover == Some(ab1.clone()), &pal);
                    draw_pill_btn(rt, dwrite, bb2, "+", false, hover == Some(ab2.clone()), &pal);
                    hit_boxes.push(HitBox { rect: bb1, action: ab1 });
                    hit_boxes.push(HitBox { rect: bb2, action: ab2 });

                    y += ch + 10.0;
                }
            }
            Tab::Hotkeys => {
                draw_text(
                    rt,
                    dwrite,
                    "全局快捷键（原生零钩子）",
                    rect_f(cx, y, cw, 28.0),
                    19.0,
                    WEIGHT_SEMIBOLD,
                    pal.text_primary,
                    ALIGN_LEFT,
                );
                y += 32.0;
                draw_text(
                    rt,
                    dwrite,
                    "基于 Win32 RegisterHotKey，不注入全局键盘钩子，对 FPS 游戏零输入延迟影响。",
                    rect_f(cx, y, cw, 20.0),
                    11.5,
                    WEIGHT_NORMAL,
                    pal.text_secondary,
                    ALIGN_LEFT,
                );
                y += 30.0;

                // Hotkey step size
                let r = draw_setting_row(
                    rt,
                    dwrite,
                    cx,
                    y,
                    cw,
                    54.0,
                    "快捷键单次调光幅度",
                    "按下提高/降低亮度快捷键时的变化百分比",
                    &pal,
                );
                let mut bx = r.right - 16.0 - (52.0 * 3.0 + 12.0);
                for stp in [5, 10, 15] {
                    let br = rect_f(bx, r.top + 13.0, 52.0, 28.0);
                    let act = Action::SetHotkeyStep(stp);
                    draw_pill_btn(rt, dwrite, br, &format!("{}%", stp), cfg.hotkey_step == stp, hover == Some(act.clone()), &pal);
                    hit_boxes.push(HitBox { rect: br, action: act });
                    bx += 58.0;
                }
                y += 64.0;

                for (idx, hk) in cfg.hotkeys.iter().enumerate() {
                    let title = match hk.action {
                        HotkeyAction::BrightnessUp => "提高全部显示器亮度",
                        HotkeyAction::BrightnessDown => "降低全部显示器亮度",
                        HotkeyAction::ToggleFlyout => "呼出 / 隐藏 Luma 悬浮面板",
                        HotkeyAction::DisplaysOff => "立即关闭显示器屏幕",
                    };
                    let r = draw_setting_row(rt, dwrite, cx, y, cw, 56.0, title, "", &pal);

                    // Record hotkey pill
                    let key_label = if rec_hk == Some(idx) {
                        "请按组合键... (Esc取消)".to_string()
                    } else {
                        format_hotkey(hk.modifiers, hk.vk)
                    };
                    let btn_w = 156.0;
                    let kr = rect_f(r.right - 68.0 - btn_w, r.top + 14.0, btn_w, 28.0);
                    let a_rec = Action::HotkeyRecord(idx);
                    draw_pill_btn(
                        rt,
                        dwrite,
                        kr,
                        &key_label,
                        rec_hk == Some(idx),
                        hover == Some(a_rec.clone()),
                        &pal,
                    );
                    hit_boxes.push(HitBox { rect: kr, action: a_rec });

                    // Enable toggle
                    let tg = rect_f(r.right - 54.0, r.top + 18.0, 40.0, 20.0);
                    let a_tg = Action::HotkeyToggle(idx);
                    draw_fluent_toggle(rt, tg, hk.enabled, hover == Some(a_tg.clone()), &pal);
                    hit_boxes.push(HitBox { rect: tg, action: a_tg });

                    y += 64.0;
                }
            }
        }

        content_end_y = y + scroll_y;
    });

    st.hit_boxes = hit_boxes;
    st.max_scroll = (content_end_y - viewport_h + 16.0).max(0.0);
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
            let next = (ov.min_brightness as i32 + delta).clamp(0, (ov.max_brightness as i32 - 5).max(0));
            ov.min_brightness = next as u32;
        }
        Action::MonMaxDelta(key, delta) => {
            let ov = st.cfg.override_mut(&key);
            let next = (ov.max_brightness as i32 + delta).clamp((ov.min_brightness as i32 + 5).min(100), 100);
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
        }
        return LRESULT(1);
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
            // Hide instead of destroying so reopening Settings is instant
            st.visible = false;
            st.recording_hotkey = None;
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
            st.scroll_y = (st.scroll_y - (delta as f32 / 120.0) * 44.0).clamp(0.0, st.max_scroll);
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
                // Ignore standalone modifier presses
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
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
