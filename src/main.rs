#![windows_subsystem = "windows"]

mod autostart;
mod config;
mod hotkeys;
mod i18n;
mod monitor;
mod scheduler;
mod theme;
mod tray;
mod ui;

use config::{AppConfig, HotkeyAction};
use hotkeys::HotkeyManager;
use monitor::{MonitorCommand, MonitorManager, WM_LUMA_MONITORS_UPDATED};
use scheduler::BrightnessScheduler;
use std::mem::size_of;
use theme::{current_palette, system_taskbar_light_theme};
use tray::{
    CMD_DISPLAYS_OFF, CMD_EXIT, CMD_OPEN_FLYOUT, CMD_OPEN_SETTINGS, CMD_REFRESH, CMD_TOGGLE_LINK,
    TrayIcon, WM_LUMA_TRAY,
};
use ui::context_menu::FluentContextMenu;
use ui::flyout::{
    FLYOUT_ACT_OPEN_SETTINGS, FLYOUT_ACT_REFRESH, FLYOUT_ACT_SLEEP_DISPLAYS,
    FLYOUT_ACT_TOGGLE_LINK, FlyoutWindow, WM_FLYOUT_ACTION, WM_FLYOUT_SET_BRIGHTNESS,
    WM_FLYOUT_SET_CONTRAST, WM_FLYOUT_SET_INPUT, WM_FLYOUT_TOGGLE_SDR,
};
use ui::settings::{SettingsWindow, WM_SETTINGS_CONFIG_CHANGED, WM_SETTINGS_REFRESH_MONITORS};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    HPOWERNOTIFY, RegisterPowerSettingNotification, UnregisterPowerSettingNotification,
};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    GetWindowLongPtrW, KillTimer, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetTimer, SetWindowLongPtrW, TranslateMessage, WM_COMMAND,
    WM_CONTEXTMENU, WM_DESTROY, WM_DEVICECHANGE, WM_DISPLAYCHANGE, WM_HOTKEY, WM_MBUTTONUP,
    WM_NCCREATE, WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_POPUP,
};
use windows_core::w;

const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const TIMER_SCHEDULE: usize = 10;
const TIMER_TRANSITION: usize = 11;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
const PBT_POWERSETTINGCHANGE: usize = 0x8013;

struct AppState {
    hwnd: HWND,
    cfg: AppConfig,
    monitors: MonitorManager,
    tray: TrayIcon,
    flyout: FlyoutWindow,
    context_menu: FluentContextMenu,
    settings_win: Option<SettingsWindow>,
    hotkeys: HotkeyManager,
    scheduler: BrightnessScheduler,
    startup_schedule_checked: bool,
    msg_show_flyout: u32,
    power_notify: Option<HPOWERNOTIFY>,
}

impl AppState {
    fn sync_ui(&mut self) {
        let pal = current_palette(self.cfg.theme_mode);
        let vis = self.monitors.visible_snapshots();
        let all = self.monitors.snapshots();
        let primary_b = self.monitors.primary_brightness();
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);

        let s = i18n::strings(self.cfg.language);
        let tip = if let Some(first) = vis.first() {
            if vis.len() == 1 {
                format!("Luma · {} ({}%)", first.display_name, first.brightness)
            } else {
                s.tray_multi_display_tip(vis.len(), primary_b)
            }
        } else {
            format!("Luma · {}%", primary_b)
        };

        self.tray
            .update(primary_b, pal.taskbar_light, dpi, &tip);
        self.flyout.update_data(vis, pal, &self.cfg);
        if let Some(ref mut sw) = self.settings_win {
            sw.update_data(all, pal);
        }
    }

    fn toggle_flyout(&mut self) {
        if self.flyout.is_visible() {
            self.context_menu.hide();
            self.flyout.hide();
            return;
        }
        if self.flyout.was_just_hidden() {
            self.context_menu.hide();
            return;
        }
        let pal = current_palette(self.cfg.theme_mode);
        let vis = self.monitors.visible_snapshots();
        self.flyout.update_data(vis, pal, &self.cfg);
        self.flyout.show_near(self.tray.icon_rect());
        self.context_menu.hide();
    }

    fn open_settings(&mut self) {
        let pal = current_palette(self.cfg.theme_mode);
        let all = self.monitors.snapshots();
        if self.settings_win.is_none() {
            self.settings_win =
                SettingsWindow::create(self.hwnd, self.cfg.clone(), all.clone(), pal);
        }
        if let Some(ref mut sw) = self.settings_win {
            sw.show(self.cfg.clone(), all, pal);
        }
        // Hide flyout / context menu AFTER Settings takes foreground so Windows never drops focus
        self.flyout.hide();
        self.context_menu.hide();
    }

    fn apply_brightness_to_all(&mut self, target: u32) {
        let vis = self.monitors.visible_snapshots();
        for m in vis {
            if m.is_controllable() {
                self.monitors
                    .set_brightness_optimistic(&m.key, target, false);
            }
        }
        self.sync_ui();
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    // Optional read-only diagnostics mode: `luma.exe --diagnostics <out_file>`
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--diagnostics") {
        let cfg = AppConfig::load();
        let list = monitor::diagnose_displays(&cfg);
        let mut lines = Vec::new();
        for m in &list {
            lines.push(format!(
                "Display: {} (orig='{}', key='{}', model='{}', gdi='{}', primary={}, internal={}) | backend={} | brightness={}% (raw_max={}) | hdr={:?} | sdr={:?} | using_sdr={}",
                m.display_name, m.original_name, m.key, m.model_code, m.gdi_name,
                m.is_primary, m.is_internal, m.backend_badge(), m.brightness,
                m.raw_max, m.hdr_state, m.sdr_level, m.using_sdr
            ));
        }
        let report = if lines.is_empty() {
            "No active displays detected.\n".to_string()
        } else {
            lines.join("\n") + "\n"
        };
        if let Some(out_path) = args.get(pos + 1) {
            let _ = std::fs::write(out_path, &report);
        }
        unsafe {
            CoUninitialize();
        }
        return;
    }

    // Single-instance guard: second launch directly wakes the existing Luma flyout
    let msg_show_flyout = unsafe { RegisterWindowMessageW(w!("LumaShowFlyoutSingleInstance")) };
    let _mutex = unsafe { CreateMutexW(None, false, w!("Local\\LumaSingleInstanceMutex")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            if let Ok(existing) = FindWindowW(w!("LumaControllerHostClass"), None) {
                let _ = PostMessageW(Some(existing), msg_show_flyout, WPARAM(0), LPARAM(0));
            }
            CoUninitialize();
        }
        return;
    }

    let mut cfg = AppConfig::load();
    cfg.open_at_login = autostart::is_enabled();

    let hinst = unsafe { GetModuleHandleW(None).expect("GetModuleHandleW failed") };
    let class_name = w!("LumaControllerHostClass");
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(host_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            w!("LumaHost"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("Failed to create Luma host window")
    };

    let pal = current_palette(cfg.theme_mode);
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let monitors = MonitorManager::spawn(hwnd, cfg.clone());
    let tray = TrayIcon::new(hwnd, 75, system_taskbar_light_theme(), dpi);
    let flyout = FlyoutWindow::create(hwnd, pal, &cfg).expect("Failed to create flyout window");
    let context_menu =
        FluentContextMenu::create(hwnd, pal).expect("Failed to create Fluent context menu");
    let mut hotkeys = HotkeyManager::new();
    hotkeys.sync(hwnd, &cfg);

    let power_notify = unsafe {
        RegisterPowerSettingNotification(
            windows::Win32::Foundation::HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            windows::Win32::UI::WindowsAndMessaging::REGISTER_NOTIFICATION_FLAGS(0),
        )
        .ok()
    };

    let state = Box::into_raw(Box::new(AppState {
        hwnd,
        cfg,
        monitors,
        tray,
        flyout,
        context_menu,
        settings_win: None,
        hotkeys,
        scheduler: BrightnessScheduler::new(),
        startup_schedule_checked: false,
        msg_show_flyout,
        power_notify,
    }));

    unsafe {
        SetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            state as isize,
        );
        // Check time-of-day brightness schedules every 15s (negligible CPU)
        SetTimer(Some(hwnd), TIMER_SCHEDULE, 15_000, None);
    }

    // Standard Win32 message loop (sleeps cleanly in kernel with 0% idle CPU)
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    // Clean teardown
    unsafe {
        let mut boxed = Box::from_raw(state);
        boxed.hotkeys.unregister_all(hwnd);
        if let Some(pn) = boxed.power_notify.take() {
            let _ = UnregisterPowerSettingNotification(pn);
        }
        boxed.monitors.send(MonitorCommand::Shutdown);
        drop(boxed);
        let _ = DestroyWindow(hwnd);
        CoUninitialize();
    }
}

unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let ptr = unsafe {
        GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA)
            as *mut AppState
    };
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let app = unsafe { &mut *ptr };

    // Handle Explorer restart -> re-register tray icon automatically
    if msg == app.tray.msg_taskbar_created && app.tray.msg_taskbar_created != 0 {
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        app.tray.add(
            app.monitors.primary_brightness(),
            system_taskbar_light_theme(),
            dpi,
        );
        return LRESULT(0);
    }

    // Handle second-instance launch -> open flyout
    if msg == app.msg_show_flyout && app.msg_show_flyout != 0 {
        app.toggle_flyout();
        return LRESULT(0);
    }

    match msg {
        WM_LUMA_TRAY => {
            // NOTIFYICON_VERSION_4 packs the notification event in LOWORD(lparam).
            // A single left-click fires BOTH WM_LBUTTONUP and NIN_SELECT back-to-back,
            // so we MUST handle ONLY NIN_SELECT / NIN_KEYSELECT (otherwise the flyout
            // opens on WM_LBUTTONUP and immediately closes 1ms later on NIN_SELECT!).
            // Similarly, right-click fires both WM_RBUTTONUP and WM_CONTEXTMENU.
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                NIN_SELECT | NIN_KEYSELECT => {
                    app.toggle_flyout();
                }
                WM_MBUTTONUP => {
                    app.cfg.linked_sliders = !app.cfg.linked_sliders;
                    app.cfg.save();
                    app.sync_ui();
                }
                WM_CONTEXTMENU => {
                    app.flyout.hide();
                    let pal = current_palette(app.cfg.theme_mode);
                    app.context_menu
                        .show_at_cursor(pal, app.cfg.linked_sliders, app.cfg.language);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd_id = wparam.0 & 0xFFFF;
            match cmd_id {
                CMD_OPEN_FLYOUT => app.toggle_flyout(),
                CMD_REFRESH => app.monitors.send(MonitorCommand::Refresh),
                CMD_TOGGLE_LINK => {
                    app.cfg.linked_sliders = !app.cfg.linked_sliders;
                    app.cfg.save();
                    app.sync_ui();
                }
                CMD_DISPLAYS_OFF => app.monitors.send(MonitorCommand::TurnOffDisplays),
                CMD_OPEN_SETTINGS => app.open_settings(),
                CMD_EXIT => unsafe { PostQuitMessage(0) },
                _ => {}
            }
            LRESULT(0)
        }
        WM_LUMA_MONITORS_UPDATED => {
            app.sync_ui();
            // Run startup time-of-day brightness check once after first discovery completes
            if !app.startup_schedule_checked {
                app.startup_schedule_checked = true;
                if app.cfg.apply_schedule_on_startup {
                    let cur = app.monitors.primary_brightness();
                    if let Some(target) = app.scheduler.check_schedule(&app.cfg, cur, true) {
                        app.apply_brightness_to_all(target);
                    }
                }
            }
            LRESULT(0)
        }
        WM_FLYOUT_SET_BRIGHTNESS => {
            app.scheduler.cancel_transition();
            let idx = wparam.0;
            let val = lparam.0 as u32;
            let vis = app.monitors.visible_snapshots();
            if let Some(mon) = vis.get(idx) {
                app.monitors
                    .set_brightness_optimistic(&mon.key, val, app.cfg.linked_sliders);
                let pal = current_palette(app.cfg.theme_mode);
                let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                let pb = app.monitors.primary_brightness();
                app.tray
                    .update(pb, pal.taskbar_light, dpi, &format!("Luma · {}%", pb));
            }
            LRESULT(0)
        }
        WM_FLYOUT_SET_CONTRAST => {
            let idx = wparam.0;
            let val = lparam.0 as u32;
            let vis = app.monitors.visible_snapshots();
            if let Some(mon) = vis.get(idx) {
                app.monitors.set_contrast_optimistic(&mon.key, val);
            }
            LRESULT(0)
        }
        WM_FLYOUT_SET_INPUT => {
            let idx = wparam.0;
            let code = lparam.0 as u32;
            let vis = app.monitors.visible_snapshots();
            if let Some(mon) = vis.get(idx) {
                app.monitors.set_input_optimistic(&mon.key, code);
            }
            LRESULT(0)
        }
        WM_FLYOUT_TOGGLE_SDR => {
            let idx = wparam.0;
            let vis = app.monitors.visible_snapshots();
            if let Some(mon) = vis.get(idx) {
                app.monitors
                    .send(MonitorCommand::ToggleSdrMode { key: mon.key.clone() });
            }
            LRESULT(0)
        }
        WM_FLYOUT_ACTION => {
            match wparam.0 {
                FLYOUT_ACT_TOGGLE_LINK => {
                    app.cfg.linked_sliders = !app.cfg.linked_sliders;
                    app.cfg.save();
                    app.sync_ui();
                }
                FLYOUT_ACT_REFRESH => app.monitors.send(MonitorCommand::Refresh),
                FLYOUT_ACT_SLEEP_DISPLAYS => app.monitors.send(MonitorCommand::TurnOffDisplays),
                FLYOUT_ACT_OPEN_SETTINGS => app.open_settings(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_SETTINGS_CONFIG_CHANGED => {
            if let Some(ref sw) = app.settings_win {
                app.cfg = sw.take_config();
                app.hotkeys.sync(hwnd, &app.cfg);
                app.monitors
                    .send(MonitorCommand::UpdateConfig(app.cfg.clone()));
                app.sync_ui();
            }
            LRESULT(0)
        }
        WM_SETTINGS_REFRESH_MONITORS => {
            app.monitors.send(MonitorCommand::Refresh);
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            if let Some(act) = app.hotkeys.action_for_id(id) {
                match act {
                    HotkeyAction::BrightnessUp => {
                        app.scheduler.cancel_transition();
                        let pb = app.monitors.offset_all_optimistic(app.cfg.hotkey_step.max(1));
                        let pal = current_palette(app.cfg.theme_mode);
                        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                        app.tray
                            .update(pb, pal.taskbar_light, dpi, &format!("Luma · {}%", pb));
                        app.sync_ui();
                    }
                    HotkeyAction::BrightnessDown => {
                        app.scheduler.cancel_transition();
                        let pb = app.monitors.offset_all_optimistic(-app.cfg.hotkey_step.max(1));
                        let pal = current_palette(app.cfg.theme_mode);
                        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                        app.tray
                            .update(pb, pal.taskbar_light, dpi, &format!("Luma · {}%", pb));
                        app.sync_ui();
                    }
                    HotkeyAction::ToggleFlyout => app.toggle_flyout(),
                    HotkeyAction::DisplaysOff => app.monitors.send(MonitorCommand::TurnOffDisplays),
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SCHEDULE {
                let cur = app.monitors.primary_brightness();
                if let Some(target) = app.scheduler.check_schedule(&app.cfg, cur, false) {
                    app.apply_brightness_to_all(target);
                    if app.scheduler.has_active_transition() {
                        unsafe {
                            SetTimer(Some(hwnd), TIMER_TRANSITION, 150, None);
                        }
                    }
                }
            } else if wparam.0 == TIMER_TRANSITION {
                if let Some(step_val) = app.scheduler.tick_transition() {
                    app.apply_brightness_to_all(step_val);
                }
                if !app.scheduler.has_active_transition() {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_TRANSITION);
                    }
                }
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            // Live sync when user switches Windows Dark/Light mode or Accent Color
            app.sync_ui();
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DEVICECHANGE => {
            // Debounced re-enumeration after display hotplug/mode change
            app.monitors.send(MonitorCommand::RefreshDebounced(900));
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wparam.0 == PBT_APMRESUMEAUTOMATIC || wparam.0 == PBT_POWERSETTINGCHANGE {
                // DP monitors need ~1s after wake to finish link training before DDC/CI responds
                app.monitors.send(MonitorCommand::RefreshDebounced(1100));
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
