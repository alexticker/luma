//! Fine-grained reactive state store shared across Luma's pre-warmed tray popup
//! (serving both the brightness flyout and WinUI 3 right-click menu) and settings window.

use crate::autostart;
use crate::config::{AppConfig, HotkeyAction, HotkeyRule, MonitorOverride, ScheduleRule};
use crate::host::{HostCommand, HostService, TrayPopupAnchor};
use crate::i18n::{self, Strings};
use crate::monitor::MonitorSnapshot;
use crate::update::{self, UpdateEvent};
use nsh_core::{
    element::{desktop, spawn},
    prelude::*,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Displays,
    Schedules,
    Hotkeys,
}

#[derive(Clone, Copy)]
pub struct LumaStore {
    pub cfg: Signal<AppConfig>,
    pub monitors: Signal<Vec<MonitorSnapshot>>,
    pub update_state: Signal<update::State>,
    app_owner: Owner,
    /// True once the pre-warmed NSH brightness flyout HWND is mounted.
    pub popup_mounted: Signal<bool>,
    /// True once the off-screen warm-up frame has finished and hidden itself.
    pub popup_warmed: Signal<bool>,
    pub popup_visible: Signal<bool>,
    /// True when opened from the `^` overflow tray so the overflow panel stays open.
    pub popup_passive: Signal<bool>,
    pub popup_anchor: Signal<Option<TrayPopupAnchor>>,
    pub popup_show_seq: Signal<u64>,
    pub last_popup_hidden: Stored<Instant>,
    pub settings_open: Signal<bool>,
    pub settings_reveal_seq: Signal<u64>,
    pub settings_page: Signal<SettingsPage>,
    pub recording_hotkey: Signal<Option<i32>>,
}

impl LumaStore {
    pub fn new(initial_cfg: AppConfig) -> Self {
        Self {
            cfg: signal(initial_cfg),
            monitors: signal(Vec::new()),
            update_state: signal(update::State::Idle),
            app_owner: Owner::current(),
            popup_mounted: signal(false),
            popup_warmed: signal(false),
            popup_visible: signal(false),
            popup_passive: signal(false),
            popup_anchor: signal(None),
            popup_show_seq: signal(0),
            last_popup_hidden: stored(Instant::now() - Duration::from_secs(5)),
            settings_open: signal(false),
            settings_reveal_seq: signal(0),
            settings_page: signal(SettingsPage::General),
            recording_hotkey: signal(None),
        }
    }

    pub fn t(self) -> &'static Strings {
        i18n::strings(self.cfg.get().language)
    }

    pub fn visible_monitors(self) -> Vec<MonitorSnapshot> {
        self.monitors
            .get()
            .into_iter()
            .filter(|m| !m.hidden)
            .collect()
    }

    /// Triggers silent background pre-warming of the shared tray popup window.
    pub fn warm_popup(self) {
        if !self.popup_mounted.get_untracked() {
            self.popup_mounted.set(true);
        }
    }

    pub fn show_flyout(self, anchor: TrayPopupAnchor) {
        self.show_popup(anchor, anchor.from_overflow);
    }

    pub fn toggle_flyout(self, anchor: TrayPopupAnchor) {
        if self.popup_visible.get_untracked() {
            self.hide_popup();
            return;
        }
        // Press-slack guard: if the flyout was just dismissed by the click that hit the tray icon,
        // do not immediately reopen it.
        if self.last_popup_hidden.get().elapsed() < Duration::from_millis(260) {
            return;
        }
        self.show_popup(anchor, anchor.from_overflow);
    }

    pub fn show_popup(self, anchor: TrayPopupAnchor, passive: bool) {
        self.popup_anchor.set(Some(anchor));
        self.popup_passive.set(passive);
        self.popup_mounted.set(true);
        self.popup_visible.set(true);
        self.popup_show_seq.update(|s| *s = s.wrapping_add(1));
    }

    pub fn hide_popup(self) {
        if self.popup_visible.get_untracked() {
            self.last_popup_hidden.replace(Instant::now());
            self.popup_visible.set(false);
        }
    }

    pub fn open_settings(self, scroll_to_updates: bool) {
        self.hide_popup();
        if scroll_to_updates {
            self.settings_page.set(SettingsPage::General);
        }
        self.settings_open.set(true);
        self.settings_reveal_seq.update(|s| *s = s.wrapping_add(1));
    }

    pub fn set_recording_hotkey(self, rule_id: Option<i32>) {
        let prev = self.recording_hotkey.get_untracked();
        self.recording_hotkey.set(rule_id);
        if prev.is_some() != rule_id.is_some()
            && let Some(host) = HostService::global()
        {
            host.send(HostCommand::SetHotkeysPaused(rule_id.is_some()));
        }
    }

    pub fn close_settings(self) {
        self.set_recording_hotkey(None);
        self.settings_open.set(false);
    }

    pub fn quit_app(self) {
        self.hide_popup();
        desktop::quit();
    }

    pub fn update_cfg(self, f: impl FnOnce(&mut AppConfig)) {
        let mut next = self.cfg.get_untracked();
        f(&mut next);
        next.save();
        self.cfg.set(next.clone());
        if let Some(host) = HostService::global() {
            host.send(HostCommand::UpdateConfig(next));
        }
    }

    pub fn set_open_at_login(self, enabled: bool) {
        let _ = autostart::set_enabled(enabled);
        let actual = autostart::is_enabled();
        self.update_cfg(|c| c.open_at_login = actual);
    }

    pub fn toggle_linked(self) {
        self.update_cfg(|c| c.linked_sliders = !c.linked_sliders);
    }

    pub fn set_brightness(self, key: &str, percent: u32) {
        let clamped = percent.min(100);
        let linked = self.cfg.get_untracked().linked_sliders;
        self.monitors.update(|list| {
            let delta = list
                .iter()
                .find(|m| m.key == key)
                .map(|m| clamped as i32 - m.brightness as i32)
                .unwrap_or(0);
            for m in list.iter_mut() {
                if m.key == key {
                    m.brightness = clamped;
                } else if linked && !m.hidden && m.is_controllable() {
                    m.brightness = (m.brightness as i32 + delta).clamp(0, 100) as u32;
                }
            }
        });
        if let Some(host) = HostService::global() {
            host.send(HostCommand::SetBrightness {
                key: key.to_string(),
                percent: clamped,
            });
        }
    }

    pub fn offset_monitor_brightness(self, key: &str, delta: i32) {
        let current = self
            .monitors
            .get_untracked()
            .into_iter()
            .find(|m| m.key == key)
            .map(|m| m.brightness)
            .unwrap_or(50);
        let next = (current as i32 + delta).clamp(0, 100) as u32;
        if next != current {
            self.set_brightness(key, next);
        }
    }

    pub fn set_contrast(self, key: &str, percent: u32) {
        let clamped = percent.min(100);
        self.monitors.update(|list| {
            if let Some(m) = list.iter_mut().find(|m| m.key == key) {
                m.contrast = Some(clamped);
            }
        });
        if let Some(host) = HostService::global() {
            host.send(HostCommand::SetContrast {
                key: key.to_string(),
                percent: clamped,
            });
        }
    }

    pub fn toggle_hdr(self, key: &str) {
        if let Some(host) = HostService::global() {
            host.send(HostCommand::ToggleHdr {
                key: key.to_string(),
            });
        }
    }

    pub fn update_monitor_override(self, key: &str, f: impl FnOnce(&mut MonitorOverride)) {
        self.update_cfg(|c| {
            let entry = c.override_mut(key);
            f(entry);
        });
    }

    pub fn add_schedule(self) {
        let label = match self.t().locale {
            i18n::Locale::ZhCn => "定时亮度".to_string(),
            i18n::Locale::EnUs => "Scheduled".to_string(),
        };
        self.update_cfg(|c| {
            let next_id = c.schedules.iter().map(|r| r.id).max().unwrap_or(0) + 1;
            c.schedules.push(ScheduleRule {
                id: next_id,
                enabled: true,
                hour: 22,
                minute: 0,
                brightness: 40,
                smooth_transition: true,
                label,
            });
        });
    }

    pub fn remove_schedule(self, id: u32) {
        self.update_cfg(|c| c.schedules.retain(|r| r.id != id));
    }

    pub fn update_schedule(self, id: u32, f: impl FnOnce(&mut ScheduleRule)) {
        self.update_cfg(|c| {
            if let Some(r) = c.schedules.iter_mut().find(|r| r.id == id) {
                f(r);
            }
        });
    }

    pub fn ensure_hotkey_rule(self, action: HotkeyAction) -> i32 {
        let cfg = self.cfg.get_untracked();
        if let Some(existing) = cfg.hotkeys.iter().find(|h| h.action == action) {
            return existing.id;
        }
        let next_id = cfg.hotkeys.iter().map(|h| h.id).max().unwrap_or(100) + 1;
        let (mods, vk) = match action {
            HotkeyAction::BrightnessUp => (0x0002 | 0x0001, 0x26),
            HotkeyAction::BrightnessDown => (0x0002 | 0x0001, 0x28),
            HotkeyAction::ToggleFlyout => (0x0002 | 0x0001, b'L' as u32),
            HotkeyAction::DisplaysOff => (0x0002 | 0x0001, 0x23),
        };
        self.update_cfg(|c| {
            c.hotkeys.push(HotkeyRule {
                id: next_id,
                enabled: false,
                modifiers: mods,
                vk,
                action,
            });
        });
        next_id
    }

    pub fn update_hotkey(self, id: i32, f: impl FnOnce(&mut HotkeyRule)) {
        self.update_cfg(|c| {
            if let Some(h) = c.hotkeys.iter_mut().find(|h| h.id == id) {
                f(h);
            }
        });
    }

    pub fn refresh_monitors(self) {
        if let Some(host) = HostService::global() {
            host.send(HostCommand::RefreshMonitors);
        }
    }

    pub fn sleep_displays(self) {
        self.hide_popup();
        if let Some(host) = HostService::global() {
            host.send(HostCommand::TurnOffDisplays);
        }
    }

    pub fn sleep_monitor(self, key: &str) {
        self.hide_popup();
        if let Some(host) = HostService::global() {
            host.send(HostCommand::TurnOffMonitor {
                key: key.to_string(),
            });
        }
    }

    pub fn run_update(self, install: bool, automatic: bool) {
        let current = self.update_state.get_untracked();
        if matches!(
            current,
            update::State::Checking | update::State::Downloading(_)
        ) {
            return;
        }
        let pkg = match current {
            update::State::Available(p) if install => Some(p),
            _ => None,
        };
        self.update_state.set(if pkg.is_some() {
            update::State::Downloading(0)
        } else {
            update::State::Checking
        });
        let rx = update::spawn_job(pkg, automatic);
        let receive = async move {
            while let Some(ev) = rx.next().await {
                match ev {
                    UpdateEvent::State(st) => {
                        let avail = match &st {
                            update::State::Available(p) => Some(p.display_tag()),
                            _ => None,
                        };
                        if let Some(host) = HostService::global() {
                            host.send(HostCommand::SetAvailableUpdate(avail));
                        }
                        self.update_state.set(st);
                    }
                    UpdateEvent::Installed => {
                        if let Some(host) = HostService::global() {
                            host.stop();
                        }
                        crate::release_single_instance_mutex();
                        desktop::restart();
                        break;
                    }
                }
            }
        };
        // Keep receiver alive with the app root even if the Settings window closes mid-download.
        self.app_owner.run(|| spawn(receive));
    }
}
