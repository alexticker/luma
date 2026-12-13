use super::*;
use crate::config::{HotkeyAction, format_hotkey};
use crate::uia::{self, Kind, Node, Request};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_SHIFT};

fn info(st: &SettingsState, a: &Action) -> Option<(String, String, Kind)> {
    use Action::*;
    use Kind::*;
    let c = &st.cfg;
    let s = strings(c.language);
    let id = action_key(a);
    let (label, kind) = match a {
        SelectTab(tab) => (
            match tab {
                Tab::General => s.tab_general,
                Tab::Monitors => s.tab_displays,
                Tab::Hotkeys => s.tab_hotkeys,
                Tab::Schedule => s.tab_schedules,
            },
            Choice(*tab == st.tab),
        ),
        SetTheme(m) => (
            match m {
                ThemeMode::Light => s.theme_light,
                ThemeMode::Dark => s.theme_dark,
                ThemeMode::System => s.theme_system,
            },
            Choice(*m == c.theme_mode),
        ),
        SetLanguage(lang) => (
            match lang {
                Language::Auto => s.lang_auto,
                Language::EnUs => "English",
                Language::ZhCn => "简体中文",
            },
            Choice(*lang == c.language),
        ),
        ToggleAutostart => (s.autostart, Toggle(c.open_at_login)),
        ToggleAutoUpdates => (s.auto_check_updates, Toggle(c.auto_check_updates)),
        CheckForUpdates => (s.btn_check_updates, Button),
        InstallUpdate => (s.btn_update_now, Button),
        ToggleLinked => (s.link_sliders, Toggle(c.linked_sliders)),
        SetScrollStep(v) => {
            return Some((
                id,
                format!("{} {v}%", s.scroll_step),
                Choice(*v == c.scroll_step),
            ));
        }
        SetHotkeyStep(v) => {
            return Some((
                id,
                format!("{} {v}%", s.hotkey_step),
                Choice(*v == c.hotkey_step),
            ));
        }
        ToggleInvertScroll => (s.invert_scroll, Toggle(c.invert_scroll)),
        ToggleHdrSdr => (s.hdr_awareness, Toggle(c.hdr_sdr_control)),
        ToggleSoftwareGamma => (s.software_gamma, Toggle(c.software_gamma_fallback)),
        ToggleShowContrast => (s.show_contrast, Toggle(c.show_contrast)),
        ToggleShowInput => (s.show_input, Toggle(c.show_input_source)),
        ToggleShowSleep => (s.show_sleep, Toggle(c.show_sleep_button)),
        RefreshMonitors => (s.rescan, Button),
        MonitorToggleHidden(key)
        | MonitorToggleSdr(key)
        | MonitorMinDelta(key, _)
        | MonitorMaxDelta(key, _) => {
            let m = st.monitors.iter().find(|m| &m.key == key)?;
            let ov = c.override_for(key);
            let (what, kind) = match a {
                MonitorMinDelta(_, d) => (
                    format!("{} {}% {d:+}", s.min_brightness, ov.min_brightness),
                    Button,
                ),
                MonitorMaxDelta(_, d) => (
                    format!("{} {}% {d:+}", s.max_brightness, ov.max_brightness),
                    Button,
                ),
                MonitorToggleHidden(_) => (s.hide_display.to_string(), Toggle(ov.hidden)),
                _ => (s.sdr_when_hdr.to_string(), Toggle(ov.use_sdr_when_hdr)),
            };
            return Some((id, format!("{} {what}", m.display_name), kind));
        }
        ToggleApplySchedStartup => (s.apply_sched_startup, Toggle(c.apply_schedule_on_startup)),
        ScheduleAdd => (s.add_schedule, Button),
        ScheduleDelete(i)
        | ScheduleToggle(i)
        | ScheduleToggleSmooth(i)
        | ScheduleHourDelta(i, _)
        | ScheduleMinDelta(i, _)
        | ScheduleBrightDelta(i, _) => {
            let r = c.schedules.get(*i)?;
            let (name, kind) = match a {
                ScheduleDelete(_) => (
                    (if s.locale == crate::i18n::Locale::ZhCn {
                        "删除"
                    } else {
                        "Delete"
                    })
                    .to_string(),
                    Button,
                ),
                ScheduleHourDelta(_, d) => (format!("{} {d:+}", s.label_hour), Button),
                ScheduleMinDelta(_, d) => (format!("{} {d:+}", s.label_minute), Button),
                ScheduleBrightDelta(_, d) => (format!("{} {d:+}", s.label_brightness), Button),
                ScheduleToggleSmooth(_) => {
                    (s.transition_smooth.to_string(), Toggle(r.smooth_transition))
                }
                _ => (s.tab_schedules.to_string(), Toggle(r.enabled)),
            };
            return Some((
                format!("{id}-{}", r.id),
                format!("{:02}:{:02} {}% {name}", r.hour, r.minute, r.brightness),
                kind,
            ));
        }
        HotkeyRecord(i) | HotkeyToggle(i) => {
            let hk = c.hotkeys.get(*i)?;
            let label = match hk.action {
                HotkeyAction::BrightnessUp => s.hk_brightness_up,
                HotkeyAction::BrightnessDown => s.hk_brightness_down,
                HotkeyAction::DisplaysOff => s.hk_displays_off,
                HotkeyAction::ToggleFlyout => s.hk_toggle_flyout,
            };
            if matches!(a, HotkeyRecord(_)) {
                let key = if st.recording_hotkey == Some(*i) {
                    s.hk_recording.to_owned()
                } else {
                    format_hotkey(hk.modifiers, hk.vk)
                };
                return Some((id, format!("{label} {key}"), Button));
            }
            (label, Toggle(hk.enabled))
        }
    };
    Some((id, label.to_owned(), kind))
}

pub(super) fn publish(hwnd: HWND, dpi: u32, st: &SettingsState) {
    uia::publish(hwnd, dpi, || {
        st.hit_boxes
            .iter()
            .map(|hit| {
                let (key, label, kind) = info(st, &hit.action)
                    .unwrap_or_else(|| (action_key(&hit.action), String::new(), Kind::Button));
                Node::new(
                    key,
                    label,
                    kind,
                    hit.rect,
                    TITLEBAR_H,
                    st.focus.as_ref() == Some(&hit.action),
                )
            })
            .collect()
    })
}

fn focus(hwnd: HWND, st: &mut SettingsState, index: usize, req: Request) {
    let Some(hit) = st.hit_boxes.get(index) else {
        return;
    };
    let action = hit.action.clone();
    if !matches!(action, Action::SelectTab(_)) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let bottom = rc.bottom as f32 * 96. / unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 - 6.;
        let delta = (hit.rect.top - TITLEBAR_H - 6.).min(0.) + (hit.rect.bottom - bottom).max(0.);
        st.scroll_y = (st.scroll_y + delta).clamp(0., st.max_scroll);
        st.anim.scroll_target = st.scroll_y;
    }
    if req != Request::Scroll {
        st.focus = Some(action.clone());
        if req == Request::Focus {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
        if req == Request::Activate {
            st.recording_hotkey = None;
            handle_action(hwnd, st, action);
        }
    }
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub(super) fn dispatch(hwnd: HWND, st: &mut SettingsState) {
    if let Some((index, id, req)) = uia::take(hwnd)
        && let Some(hit) = st.hit_boxes.get(index)
        && info(st, &hit.action).is_some_and(|v| v.0 == id)
    {
        focus(hwnd, st, index, req)
    }
}
pub(super) fn keyboard(hwnd: HWND, st: &mut SettingsState, key: usize) -> bool {
    let n = st.hit_boxes.len();
    if n == 0 {
        return false;
    }
    let active = st
        .hit_boxes
        .iter()
        .position(|hit| Some(&hit.action) == st.focus.as_ref());
    match key {
        9 => {
            let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            let index = if back {
                (active.unwrap_or(0) + n - 1) % n
            } else {
                active.map_or(0, |i| (i + 1) % n)
            };
            focus(hwnd, st, index, Request::Focus);
        }
        13 | 32 => {
            if let Some(i) = active {
                focus(hwnd, st, i, Request::Activate)
            } else {
                return false;
            }
        }
        _ => return false,
    }
    true
}
