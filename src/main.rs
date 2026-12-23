#![windows_subsystem = "windows"]

mod autostart;
mod config;
mod host;
mod hotkeys;
mod i18n;
mod monitor;
mod scheduler;
mod tray;
mod ui;
mod update;

use config::{AppConfig, ThemeMode};
use host::HostService;
use nsh_platform_windows::{AppOptions, AppSource, Appearance, Limits, Root, run_app};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, PostMessageW, RegisterWindowMessageW,
};
use windows_core::w;

static SINGLE_INSTANCE_MUTEX: AtomicIsize = AtomicIsize::new(0);

/// Releases the single-instance mutex prior to `desktop::restart()` so the relaunched process
/// never races against the exiting process.
pub(crate) fn release_single_instance_mutex() {
    let raw = SINGLE_INSTANCE_MUTEX.swap(0, Ordering::AcqRel);
    if raw != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(raw as *mut _));
        }
    }
}

fn appearance_of(mode: ThemeMode) -> Appearance {
    match mode {
        ThemeMode::System => Appearance::System,
        ThemeMode::Dark => Appearance::Dark,
        ThemeMode::Light => Appearance::Light,
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let is_updated_relaunch = std::env::var_os("NSH_RESTART_AFTER").is_some();
    let is_test_instance = args.iter().any(|a| a == "--test-instance");
    let preview_update = is_test_instance && args.iter().any(|a| a == "--preview-update");
    let preview_multi = is_test_instance && args.iter().any(|a| a == "--preview-multi");
    let initial_view = if args.iter().any(|a| a == "--open-flyout") {
        Some("flyout")
    } else if args.iter().any(|a| a == "--open-settings") {
        Some("settings")
    } else {
        None
    };

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // Diagnostic CLI mode: `--diagnostics <output_path>`
    if let Some(pos) = args.iter().position(|a| a == "--diagnostics") {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let cfg = AppConfig::load();
        let monitors = monitor::diagnose_displays(&cfg);
        let mut lines = Vec::new();
        for (idx, m) in monitors.iter().enumerate() {
            lines.push(format!(
                "[{}] name='{}' orig='{}' gdi='{}' key='{}' primary={} internal={} backend={:?} brightness={}% raw_max={} contrast={:?} input={:?} hdr={:?} sdr={:?} using_sdr={}",
                idx,
                m.display_name,
                m.original_name,
                m.gdi_name,
                m.key,
                m.is_primary,
                m.is_internal,
                m.backend,
                m.brightness,
                m.raw_max,
                m.contrast,
                m.input_source,
                m.hdr_state,
                m.sdr_level,
                m.using_sdr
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
        return std::process::ExitCode::SUCCESS;
    }

    // Single-instance guard: second launch wakes the existing Luma flyout.
    if !is_test_instance {
        let msg_show_flyout =
            unsafe { RegisterWindowMessageW(w!("LumaShowFlyoutSingleInstance")) };
        let max_tries = if is_updated_relaunch { 20 } else { 1 };
        for attempt in 0..max_tries {
            let h = unsafe {
                CreateMutexW(None, false, w!("Local\\LumaSingleInstanceMutex")).ok()
            };
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                if let Some(handle) = h {
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                }
                if is_updated_relaunch && attempt + 1 < max_tries {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    continue;
                }
                unsafe {
                    if let Ok(existing) = FindWindowW(w!("LumaControllerHostClass"), None) {
                        let _ =
                            PostMessageW(Some(existing), msg_show_flyout, WPARAM(0), LPARAM(0));
                    }
                }
                return std::process::ExitCode::SUCCESS;
            }
            if let Some(handle) = h {
                SINGLE_INSTANCE_MUTEX.store(handle.0 as isize, Ordering::Release);
            }
            break;
        }
    }

    let mut cfg = AppConfig::load();
    cfg.open_at_login = autostart::is_enabled();
    let appearance = appearance_of(cfg.theme_mode);

    let (host_svc, host_rx) = HostService::start(cfg.clone());
    ui::init_boot(cfg, host_rx, initial_view, preview_update, preview_multi);

    let options = AppOptions {
        app_id: update::APP_ID.to_owned(),
        title: "Luma".to_owned(),
        size: (880, 620),
        appearance,
        limits: Limits::standalone(),
        single_instance: false,
        login_item: false,
        ..AppOptions::default()
    };

    let code = run_app(AppSource::Rust(Root::of::<ui::LumaApp>()), options);
    host_svc.stop();
    release_single_instance_mutex();
    code
}
