//! NSH root application shell for Luma: hosts the Argus-style pre-warmed shared Acrylic tray
//! popup (serving both the brightness flyout and WinUI 3 right-click menu) and the WinUI 3 Mica
//! settings window while keeping the native Win32 background host running in the tray.

pub mod icons;
mod settings;
pub mod store;
mod tray_popup;

use crate::config::{AppConfig, ThemeMode};
use crate::host::{
    HostEvent, HostRx, HostService, TrayPopupAnchor, apply_popup_win11_material, effective_is_dark,
};
use nsh_core::{
    desktop::QuitMode,
    element::{ImageSrc, desktop, image, set_color_scheme, set_timeout, spawn},
    geometry::px,
    platform::Appearance,
    prelude::*,
};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use store::LumaStore;

/// Argus-style warm-up delay: silently pre-warms the shared tray popup after startup finishes
/// (or sooner if the user hovers/clicks the tray icon), so even the very first click opens fast.
const POPUP_WARM_DELAY: Duration = Duration::from_millis(1500);

type BootPayload = (AppConfig, HostRx, Option<&'static str>, bool, bool);

static INITIAL_BOOT: OnceLock<Mutex<Option<BootPayload>>> = OnceLock::new();

pub fn init_boot(
    cfg: AppConfig,
    rx: HostRx,
    initial_view: Option<&'static str>,
    preview_update: bool,
    preview_multi: bool,
) {
    let _ = INITIAL_BOOT.set(Mutex::new(Some((
        cfg,
        rx,
        initial_view,
        preview_update,
        preview_multi,
    ))));
}

fn to_appearance(mode: ThemeMode) -> Appearance {
    match mode {
        ThemeMode::System => Appearance::System,
        ThemeMode::Dark => Appearance::Dark,
        ThemeMode::Light => Appearance::Light,
    }
}

#[component]
pub fn LumaApp() -> impl IntoElement {
    desktop::set_quit_mode(QuitMode::Explicit);

    desktop::on_app_quit(move || async move {
        if let Some(host) = HostService::global() {
            host.stop();
        }
    });

    let (initial_cfg, host_rx, initial_view, preview_update, preview_multi) = INITIAL_BOOT
        .get()
        .and_then(|m| m.lock().ok())
        .and_then(|mut g| g.take())
        .expect("ui::init_boot must be called before run_app");

    let store = LumaStore::new(initial_cfg);
    // Clean up old updater staging files once NSH has finished waiting on `NSH_RESTART_AFTER`.
    crate::update::clean_leftovers(crate::update::APP_ID);
    if preview_update {
        store.update_state.set(crate::update::State::Available(
            crate::update::Package::preview("0.5.0"),
        ));
    }

    // Keep NSH's color scheme and popup Win11 DWM Acrylic tint synced with Luma's ThemeMode.
    effect(move || {
        let mode = store.cfg.get().theme_mode;
        set_color_scheme(to_appearance(mode));
        if store.popup_mounted.get_untracked() {
            apply_popup_win11_material(
                effective_is_dark(mode),
                store.popup_passive.get_untracked(),
            );
        }
    });

    // Optional CLI startup view for isolated testing / visual verification.
    match initial_view {
        Some("flyout") => {
            store.show_popup(default_test_anchor(), false);
        }
        Some("settings") => {
            store.open_settings(false);
        }
        _ => {
            // Argus-style delayed background pre-warm of the NSH brightness flyout.
            let _warm_timer = set_timeout(POPUP_WARM_DELAY, move || {
                store.warm_popup();
            });
            // Silent startup update check after 20s (matching original Luma).
            if store.cfg.get_untracked().auto_check_updates {
                let _update_timer = set_timeout(Duration::from_secs(20), move || {
                    if store.cfg.get_untracked().auto_check_updates {
                        store.run_update(false, true);
                    }
                });
            }
        }
    }

    // Event pump from native Win32 background host thread into reactive signals (zero polling).
    spawn(async move {
        while let Some(ev) = host_rx.recv().await {
            match ev {
                HostEvent::MonitorsUpdated(mut list) => {
                    if preview_multi && list.len() == 1 {
                        let mut second = list[0].clone();
                        second.key = "preview-second-monitor".to_string();
                        second.display_name = "DELL UltraSharp U2723QE".to_string();
                        second.original_name = second.display_name.clone();
                        second.is_primary = false;
                        second.brightness = 55;
                        second.contrast = Some(65);
                        second.input_source = Some(0x11);
                        second.hdr_state = crate::monitor::HdrState::Active;
                        second.sdr_level = Some(55);
                        list.push(second);
                    }
                    store.monitors.set(list);
                }
                HostEvent::WarmPopup => store.warm_popup(),
                HostEvent::ShowFlyout(anchor) => store.show_flyout(anchor),
                HostEvent::ToggleFlyout(anchor) => store.toggle_flyout(anchor),
                HostEvent::DismissPopup => store.hide_popup(),
                HostEvent::LinkedToggled(linked) => {
                    store.cfg.update(|c| c.linked_sliders = linked);
                }
                HostEvent::MenuAction(id) => match id.as_str() {
                    "open_flyout" => {
                        if let Some(host) = HostService::global() {
                            host.request_show_flyout();
                        }
                    }
                    "toggle_link" => store.toggle_linked(),
                    "refresh" => store.refresh_monitors(),
                    "turn_off" => store.sleep_displays(),
                    "open_update" => store.open_settings(true),
                    "settings" => store.open_settings(false),
                    "exit" => store.quit_app(),
                    _ => {}
                },
            }
        }
    });

    view()
        .child(tray_popup::shared_tray_popup_window(store))
        .child(settings::settings_window(store))
}

pub(crate) fn luma_app_icon(size: f32) -> impl IntoElement {
    static RGBA: OnceLock<Arc<[u8]>> = OnceLock::new();
    let pixels = Arc::clone(RGBA.get_or_init(|| {
        const BGRA: &[u8] = include_bytes!("../../assets/luma_48_bgra.bin");
        let mut out = Vec::with_capacity(BGRA.len());
        for px in BGRA.as_chunks::<4>().0 {
            let a = px[3];
            if a == 0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else if a == 255 {
                out.extend_from_slice(&[px[2], px[1], px[0], 255]);
            } else {
                let a16 = u16::from(a);
                let unpremul =
                    |c: u8| ((u16::from(c).min(a16) * 255 + a16 / 2) / a16).min(255) as u8;
                out.extend_from_slice(&[unpremul(px[2]), unpremul(px[1]), unpremul(px[0]), a]);
            }
        }
        out.into()
    }));
    image(ImageSrc::rgba(48, 48, pixels))
        .size(px(size))
        .flex_shrink(0.0)
        .pointer_events(PointerEvents::None)
}

fn default_test_anchor() -> TrayPopupAnchor {
    TrayPopupAnchor {
        tray_rect: None,
        opener_rect: None,
        opener_is_xaml_island: false,
        cursor: (1600, 980),
        monitor_origin: (0, 0),
        work_area: (0, 0, 1920, 1040),
        dpi: 96,
        display_id: None,
        from_overflow: false,
        opener_hwnd: 0,
    }
}
