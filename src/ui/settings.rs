//! WinUI 3 Mica Settings window for Luma.
//!
//! Strictly 1:1 with original Luma's 4 tabs (`General`, `Displays`, `Schedules`, `Hotkeys`)
//! using official `fluent-ui` WinUI 3 controls and proper flex-constrained scrolling.

use crate::config::{HotkeyAction, Language, ThemeMode, format_hotkey};
use crate::monitor::{HdrState, MonitorSnapshot};
use crate::ui::luma_app_icon;
use crate::ui::store::{LumaStore, SettingsPage};
use crate::update::{ARCH, Error as UpdateError, State as UpdateState, VERSION};
use fluent_ui::{
    ButtonVariant, FluentColors, FluentIcon, InfoSeverity, NavItemSpec, accent_button,
    content_surface, divider, fluent_button, fluent_number_box, icon_sized, info_bar,
    navigation_pane, page_container, section_header, segmented, segmented_reactive,
    settings_card_standalone, settings_group, settings_stack,
    theme::geometry::{CONTROL_CORNER_RADIUS, TYPE_TITLE},
    title_bar_with_icon, toggle_switch,
};
use nsh_base::button;
use nsh_core::{
    KeyEvent,
    desktop::{
        Backdrop, TitleBarControls, TitleBarOptions, TitleBarStyle, WindowAttributes, WindowKind,
        WindowPosition,
    },
    element::{AdaptiveColor, FontWeight, desktop},
    geometry::{Size, px},
    prelude::*,
};

const SETTINGS_W: f32 = 880.0;
const SETTINGS_H: f32 = 620.0;
const SETTINGS_MIN_W: f32 = 760.0;
const SETTINGS_MIN_H: f32 = 520.0;

pub fn settings_window(store: LumaStore) -> impl IntoElement {
    let mut tb = TitleBarOptions::default();
    tb.style = TitleBarStyle::Hidden;
    tb.controls = TitleBarControls::System;
    tb.height = Some(px(fluent_ui::theme::geometry::TITLE_BAR_HEIGHT));

    let mut attrs = WindowAttributes::default();
    attrs.backdrop = Some(Backdrop::Window);
    attrs.min_size = Some(Some(Size::new(px(SETTINGS_MIN_W), px(SETTINGS_MIN_H))));
    attrs.close_on_press = Some(false);
    attrs.title_bar = Some(tb);

    desktop::window()
        .id("luma.settings")
        .kind(WindowKind::Normal)
        .title("Luma")
        .default_size(Size::new(px(SETTINGS_W), px(SETTINGS_H)))
        .default_position(WindowPosition::Center)
        .attributes(attrs)
        .open(move || store.settings_open.get())
        .on_close_press(move |_| store.close_settings())
        .content(move || {
            let win = desktop::current_window();

            let last_reveal = stored(0u64);
            let win_rev = win.clone();
            effect(move || {
                let seq = store.settings_reveal_seq.get();
                if store.settings_open.get_untracked() && last_reveal.replace(seq) != seq {
                    win_rev.show();
                    win_rev.focus();
                }
            });

            let nav_items = vec![
                NavItemSpec {
                    value: SettingsPage::General,
                    test_id: "nav-general",
                    icon: FluentIcon::Settings,
                    label: Box::new(move || SharedString::from(store.t().tab_general)),
                    badge: Some(Box::new(move || {
                        matches!(store.update_state.get(), UpdateState::Available(_))
                    })),
                },
                NavItemSpec {
                    value: SettingsPage::Displays,
                    test_id: "nav-displays",
                    icon: FluentIcon::Monitor,
                    label: Box::new(move || SharedString::from(store.t().tab_displays)),
                    badge: None,
                },
                NavItemSpec {
                    value: SettingsPage::Schedules,
                    test_id: "nav-schedules",
                    icon: FluentIcon::Clock,
                    label: Box::new(move || SharedString::from(store.t().tab_schedules)),
                    badge: None,
                },
                NavItemSpec {
                    value: SettingsPage::Hotkeys,
                    test_id: "nav-hotkeys",
                    icon: FluentIcon::Keyboard,
                    label: Box::new(move || SharedString::from(store.t().tab_hotkeys)),
                    badge: None,
                },
            ];

            // Fixed page header (matches CenterDot & Windows 11 Settings: stays pinned above scroll).
            let page_header = view()
                .px(px(28.0))
                .pt(px(20.0))
                .pb(px(14.0))
                .flex_row()
                .items_center()
                .justify_between()
                .flex_shrink(0.0)
                .child(
                    text(move || {
                        let s = store.t();
                        SharedString::from(match store.settings_page.get() {
                            SettingsPage::General => s.tab_general,
                            SettingsPage::Displays => s.tab_displays,
                            SettingsPage::Schedules => s.tab_schedules,
                            SettingsPage::Hotkeys => s.tab_hotkeys,
                        })
                    })
                    .text_size(px(TYPE_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(FluentColors::text_primary()),
                )
                .child(dynamic(move || match store.settings_page.get() {
                    SettingsPage::Displays => fluent_button(
                        ButtonVariant::Standard,
                        move || SharedString::from(store.t().rescan),
                        false,
                        move || store.refresh_monitors(),
                    )
                    .into_element(),
                    SettingsPage::Schedules => accent_button(
                        move || SharedString::from(store.t().add_schedule),
                        false,
                        move || store.add_schedule(),
                    )
                    .into_element(),
                    SettingsPage::General | SettingsPage::Hotkeys => view().into_element(),
                }));

            // Properly constrained vertical scroll container inside `content_surface()`.
            let content_area = content_surface().child(page_header).child(
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(view().px(px(28.0)).pb(px(28.0)).child(dynamic(move || {
                        match store.settings_page.get() {
                            SettingsPage::General => {
                                page_container(render_general_page(store)).into_element()
                            }
                            SettingsPage::Displays => {
                                page_container(render_displays_page(store)).into_element()
                            }
                            SettingsPage::Schedules => {
                                page_container(render_schedules_page(store)).into_element()
                            }
                            SettingsPage::Hotkeys => {
                                page_container(render_hotkeys_page(store)).into_element()
                            }
                        }
                    }))),
            );

            let body = view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(navigation_pane(
                    nav_items,
                    move || store.settings_page.get(),
                    move |p| {
                        store.set_recording_hotkey(None);
                        store.settings_page.set(p);
                    },
                    view(),
                ))
                .child(content_area);

            view()
                .size_full()
                .flex_col()
                .bg(AdaptiveColor::TRANSPARENT)
                .on_key_down(move |ev: &KeyEvent| {
                    let Some(rule_id) = store.recording_hotkey.get_untracked() else {
                        return;
                    };
                    if ev.key == "Escape" {
                        store.set_recording_hotkey(None);
                        return;
                    }
                    if let Some((mods, vk)) = key_event_to_win32_hotkey(ev) {
                        store.update_hotkey(rule_id, |h| {
                            h.modifiers = mods;
                            h.vk = vk;
                            h.enabled = true;
                        });
                        store.set_recording_hotkey(None);
                    }
                })
                .child(title_bar_with_icon(luma_app_icon(16.0), "Luma"))
                .child(body)
        })
}

fn on_off_text(
    store: LumaStore,
    checked: impl Fn() -> bool + Copy + 'static,
) -> impl Fn() -> SharedString + 'static {
    move || {
        let s = store.t();
        SharedString::from(if checked() { s.on } else { s.off })
    }
}

fn render_general_page(store: LumaStore) -> impl IntoElement {
    view()
        .w_full()
        .gap(px(4.0))
        .child(section_header(move || {
            SharedString::from(store.t().sec_appearance)
        }))
        .child(
            settings_stack()
                .child(settings_card_standalone(
                    FluentIcon::Flash,
                    move || SharedString::from(store.t().autostart),
                    Option::<&'static str>::None,
                    toggle_switch(
                        move || store.cfg.get().open_at_login,
                        move || SharedString::from(store.t().autostart),
                        Some(on_off_text(store, move || store.cfg.get().open_at_login)),
                        move |v| store.set_open_at_login(v),
                    ),
                ))
                .child(settings_card_standalone(
                    FluentIcon::Color,
                    move || SharedString::from(store.t().app_theme),
                    Option::<&'static str>::None,
                    segmented_reactive(
                        vec![
                            (
                                Box::new(move || SharedString::from(store.t().theme_system)),
                                ThemeMode::System,
                            ),
                            (
                                Box::new(move || SharedString::from(store.t().theme_dark)),
                                ThemeMode::Dark,
                            ),
                            (
                                Box::new(move || SharedString::from(store.t().theme_light)),
                                ThemeMode::Light,
                            ),
                        ],
                        move || store.cfg.get().theme_mode,
                        move |mode| store.update_cfg(|c| c.theme_mode = mode),
                    ),
                ))
                .child(settings_card_standalone(
                    FluentIcon::Globe,
                    move || SharedString::from(store.t().language),
                    Option::<&'static str>::None,
                    segmented_reactive(
                        vec![
                            (
                                Box::new(move || SharedString::from(store.t().lang_auto)),
                                Language::Auto,
                            ),
                            (Box::new(|| SharedString::from("中文")), Language::ZhCn),
                            (Box::new(|| SharedString::from("English")), Language::EnUs),
                        ],
                        move || store.cfg.get().language,
                        move |lang| store.update_cfg(|c| c.language = lang),
                    ),
                )),
        )
        .child(section_header(move || {
            SharedString::from(store.t().sec_brightness)
        }))
        .child(
            settings_stack()
                .child(settings_card_standalone(
                    FluentIcon::Link,
                    move || SharedString::from(store.t().link_sliders),
                    Some(move || SharedString::from(store.t().link_sliders_desc)),
                    toggle_switch(
                        move || store.cfg.get().linked_sliders,
                        move || SharedString::from(store.t().link_sliders),
                        Some(on_off_text(store, move || store.cfg.get().linked_sliders)),
                        move |v| store.update_cfg(|c| c.linked_sliders = v),
                    ),
                ))
                .child(settings_card_standalone(
                    FluentIcon::Mouse,
                    move || SharedString::from(store.t().scroll_step),
                    Option::<&'static str>::None,
                    segmented(
                        vec![
                            (SharedString::from("2%"), 2i32),
                            (SharedString::from("5%"), 5i32),
                            (SharedString::from("10%"), 10i32),
                        ],
                        move || {
                            let st = store.cfg.get().scroll_step;
                            if st <= 2 {
                                2
                            } else if st >= 10 {
                                10
                            } else {
                                5
                            }
                        },
                        move |step| store.update_cfg(|c| c.scroll_step = step),
                    ),
                ))
                .child(settings_card_standalone(
                    FluentIcon::Mouse,
                    move || SharedString::from(store.t().invert_scroll),
                    Option::<&'static str>::None,
                    toggle_switch(
                        move || store.cfg.get().invert_scroll,
                        move || SharedString::from(store.t().invert_scroll),
                        Some(on_off_text(store, move || store.cfg.get().invert_scroll)),
                        move |v| store.update_cfg(|c| c.invert_scroll = v),
                    ),
                ))
                .child(settings_card_standalone(
                    FluentIcon::Star,
                    move || SharedString::from(store.t().hdr_awareness),
                    Some(move || SharedString::from(store.t().hdr_awareness_desc)),
                    toggle_switch(
                        move || store.cfg.get().hdr_sdr_control,
                        move || SharedString::from(store.t().hdr_awareness),
                        Some(on_off_text(store, move || store.cfg.get().hdr_sdr_control)),
                        move |v| store.update_cfg(|c| c.hdr_sdr_control = v),
                    ),
                ))
                .child(settings_card_standalone(
                    FluentIcon::Sliders,
                    move || SharedString::from(store.t().software_gamma),
                    Some(move || SharedString::from(store.t().software_gamma_desc)),
                    toggle_switch(
                        move || store.cfg.get().software_gamma_fallback,
                        move || SharedString::from(store.t().software_gamma),
                        Some(on_off_text(store, move || {
                            store.cfg.get().software_gamma_fallback
                        })),
                        move |v| store.update_cfg(|c| c.software_gamma_fallback = v),
                    ),
                )),
        )
        .child(section_header(move || {
            SharedString::from(store.t().sec_flyout)
        }))
        .child(
            settings_stack()
                .child(settings_card_standalone(
                    FluentIcon::Contrast,
                    move || SharedString::from(store.t().show_contrast),
                    Option::<&'static str>::None,
                    toggle_switch(
                        move || store.cfg.get().show_contrast,
                        move || SharedString::from(store.t().show_contrast),
                        Some(on_off_text(store, move || store.cfg.get().show_contrast)),
                        move |v| store.update_cfg(|c| c.show_contrast = v),
                    ),
                ))
                .child(settings_card_standalone(
                    FluentIcon::Input,
                    move || SharedString::from(store.t().show_input),
                    Option::<&'static str>::None,
                    toggle_switch(
                        move || store.cfg.get().show_input_source,
                        move || SharedString::from(store.t().show_input),
                        Some(on_off_text(store, move || {
                            store.cfg.get().show_input_source
                        })),
                        move |v| store.update_cfg(|c| c.show_input_source = v),
                    ),
                ))
                .child(settings_card_standalone(
                    FluentIcon::Moon,
                    move || SharedString::from(store.t().show_sleep),
                    Option::<&'static str>::None,
                    toggle_switch(
                        move || store.cfg.get().show_sleep_button,
                        move || SharedString::from(store.t().show_sleep),
                        Some(on_off_text(store, move || {
                            store.cfg.get().show_sleep_button
                        })),
                        move |v| store.update_cfg(|c| c.show_sleep_button = v),
                    ),
                )),
        )
        .child(section_header(move || {
            SharedString::from(store.t().sec_about)
        }))
        .child(
            settings_stack()
                .child(settings_card_standalone(
                    FluentIcon::Download,
                    move || SharedString::from(store.t().auto_check_updates),
                    Some(move || SharedString::from(store.t().auto_check_updates_desc)),
                    toggle_switch(
                        move || store.cfg.get().auto_check_updates,
                        move || SharedString::from(store.t().auto_check_updates),
                        Some(on_off_text(store, move || {
                            store.cfg.get().auto_check_updates
                        })),
                        move |v| store.update_cfg(|c| c.auto_check_updates = v),
                    ),
                ))
                .child(update_card(store)),
        )
}

fn update_card(store: LumaStore) -> impl IntoElement {
    // Progress updates only change the subtitle; rebuild the button only when action changes.
    let action = computed(move || {
        let st = store.update_state.get();
        (
            matches!(st, UpdateState::Checking | UpdateState::Downloading(_)),
            matches!(st, UpdateState::Available(_)),
        )
    });
    settings_card_standalone(
        FluentIcon::Info,
        SharedString::from(format!("Luma v{VERSION} ({ARCH})")),
        Some(move || {
            let s = store.t();
            let msg = match store.update_state.get() {
                UpdateState::Idle => s.update_idle_desc.to_string(),
                UpdateState::Checking => s.update_checking_desc.to_string(),
                UpdateState::Current => s.update_up_to_date.to_string(),
                UpdateState::Unpublished => s.update_unpublished.to_string(),
                UpdateState::Available(pkg) => s.update_available_desc(&pkg.display_tag()),
                UpdateState::Downloading(pct) => s.update_downloading_desc(pct),
                UpdateState::Failed(err) => match err {
                    UpdateError::Network => s.update_err_network,
                    UpdateError::RateLimit => s.update_err_rate_limit,
                    UpdateError::Missing => s.update_err_no_asset,
                    UpdateError::Invalid => s.update_err_invalid,
                    UpdateError::Checksum => s.update_err_checksum,
                    UpdateError::Install => s.update_err_install,
                }
                .to_string(),
            };
            SharedString::from(msg)
        }),
        dynamic(move || {
            let s = store.t();
            let (busy, available) = action.get();
            let label = SharedString::from(if available {
                s.btn_update_now
            } else if busy {
                s.btn_please_wait
            } else {
                s.btn_check_updates
            });
            if available {
                accent_button(label, busy, move || store.run_update(true, false)).into_element()
            } else {
                fluent_button(ButtonVariant::Standard, label, busy, move || {
                    store.run_update(false, false);
                })
                .into_element()
            }
        }),
    )
}

fn render_displays_page(store: LumaStore) -> impl IntoElement {
    // Key strictly on the list of monitor keys so live brightness edits inside a NumberBox never
    // unmount the card or steal keyboard focus.
    let monitor_keys = computed(move || {
        store
            .monitors
            .get()
            .into_iter()
            .map(|m| m.key)
            .collect::<Vec<_>>()
    });

    view().w_full().child(dynamic(move || {
        let keys = monitor_keys.get();
        if keys.is_empty() {
            return info_bar(InfoSeverity::Informational, move || {
                SharedString::from(store.t().no_displays)
            })
            .into_element();
        }

        let mut stack = view().w_full().gap(px(10.0));
        for key in keys {
            stack = stack.child(monitor_settings_card(store, key));
        }
        stack.into_element()
    }))
}

fn meta_badge(
    label: impl Fn() -> SharedString + 'static,
    accent: impl Fn() -> bool + Copy + 'static,
) -> impl IntoElement {
    view()
        .h(px(20.0))
        .px(px(7.0))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .items_center()
        .justify_center()
        .border(px(1.0))
        .bg(move || {
            if accent() {
                FluentColors::accent_subtle()
            } else {
                FluentColors::subtle_secondary()
            }
        })
        .border_color(move || {
            if accent() {
                AdaptiveColor::TRANSPARENT
            } else {
                FluentColors::card_stroke()
            }
        })
        .child(
            text(label)
                .text_size(px(11.0))
                .font_weight(FontWeight::NORMAL)
                .style_when(accent, |s| s.font_weight(FontWeight::MEDIUM))
                .text_color(move || {
                    if accent() {
                        FluentColors::accent_default()
                    } else {
                        FluentColors::text_secondary()
                    }
                }),
        )
}

fn monitor_settings_card(store: LumaStore, key: String) -> impl IntoElement {
    let snapshot_for = move |k: &str| -> Option<MonitorSnapshot> {
        store
            .monitors
            .get()
            .into_iter()
            .find(|m| m.key == k)
    };
    let ov = store.cfg.get_untracked().override_for(&key);
    let min_val = signal(ov.min_brightness);
    let max_val = signal(ov.max_brightness);
    let sdr_state = signal(ov.use_sdr_when_hdr);
    let hidden_state = signal(ov.hidden);

    let key_name = key.clone();
    let key_primary = key.clone();
    let key_backend = key.clone();
    let key_hdr_lbl = key.clone();
    let key_hdr_acc = key.clone();
    let key_hdr_sup = key.clone();
    let key_cur_val = key.clone();
    let key_cur_set = key.clone();
    let key_cur_dec = key.clone();
    let key_cur_inc = key.clone();
    let key_min_set = key.clone();
    let key_min_dec = key.clone();
    let key_min_inc = key.clone();
    let key_max_set = key.clone();
    let key_max_dec = key.clone();
    let key_max_inc = key.clone();
    let key_sdr = key.clone();
    let key_hide = key;

    let hdr_active = computed(move || {
        snapshot_for(&key_hdr_acc).is_some_and(|m| matches!(m.hdr_state, HdrState::Active))
    });
    let hdr_supported = computed(move || {
        snapshot_for(&key_hdr_sup).is_some_and(|m| !matches!(m.hdr_state, HdrState::Unsupported))
    });

    let title_row = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            text(move || {
                SharedString::from(
                    snapshot_for(&key_name)
                        .map(|m| m.display_name)
                        .unwrap_or_else(|| key_name.clone()),
                )
            })
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(FluentColors::text_primary()),
        )
        .child(when(
            move || snapshot_for(&key_primary).is_some_and(|m| m.is_primary),
            move || {
                meta_badge(
                    move || SharedString::from(store.t().primary_display),
                    || true,
                )
            },
        ));

    let badge_row = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(meta_badge(
            move || {
                let s = store.t();
                let badge = snapshot_for(&key_backend)
                    .map(|m| m.backend_badge_i18n(s))
                    .unwrap_or(s.backend_unsupported);
                SharedString::from(badge)
            },
            || false,
        ))
        .child(meta_badge(
            move || {
                let s = store.t();
                let lbl = match snapshot_for(&key_hdr_lbl).map(|m| m.hdr_state) {
                    Some(HdrState::Active) => s.hdr_active,
                    Some(HdrState::Supported) => s.hdr_ready,
                    Some(HdrState::Unsupported) | None => "SDR",
                };
                SharedString::from(lbl)
            },
            move || hdr_active.get(),
        ));

    settings_group()
        .child(
            view()
                .w_full()
                .px(px(16.0))
                .py(px(14.0))
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(icon_sized(
                            FluentIcon::Monitor,
                            20.0,
                            FluentColors::text_primary(),
                        ))
                        .child(view().gap(px(5.0)).child(title_row).child(badge_row)),
                )
                .child(fluent_number_box(
                    96.0,
                    0.0,
                    100.0,
                    1.0,
                    "%",
                    move || SharedString::from(store.t().sec_brightness),
                    move || {
                        snapshot_for(&key_cur_val)
                            .map(|m| m.brightness as f64)
                            .unwrap_or(0.0)
                    },
                    move |v| {
                        let clamped = v.round().clamp(0.0, 100.0) as u32;
                        store.set_brightness(&key_cur_set, clamped);
                    },
                    move || store.offset_monitor_brightness(&key_cur_dec, -5),
                    move || store.offset_monitor_brightness(&key_cur_inc, 5),
                )),
        )
        .child(divider())
        .child(
            view()
                .w_full()
                .pl(px(48.0))
                .pr(px(16.0))
                .py(px(12.0))
                .bg(FluentColors::card_secondary())
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    text(move || SharedString::from(store.t().brightness_range))
                        .text_size(px(13.5))
                        .text_color(FluentColors::text_primary()),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(fluent_number_box(
                            92.0,
                            0.0,
                            80.0,
                            5.0,
                            "%",
                            move || SharedString::from(store.t().min_brightness),
                            move || min_val.get() as f64,
                            move |v| {
                                let cap = max_val.get_untracked().saturating_sub(5);
                                let next = (v.round().clamp(0.0, 80.0) as u32).min(cap);
                                min_val.set(next);
                                store.update_monitor_override(&key_min_set, |o| {
                                    o.min_brightness = next;
                                });
                            },
                            move || {
                                let next = min_val.get_untracked().saturating_sub(5);
                                min_val.set(next);
                                store.update_monitor_override(&key_min_dec, |o| {
                                    o.min_brightness = next;
                                });
                            },
                            move || {
                                let cap = max_val.get_untracked().saturating_sub(5);
                                let next = (min_val.get_untracked() + 5).min(cap).min(80);
                                min_val.set(next);
                                store.update_monitor_override(&key_min_inc, |o| {
                                    o.min_brightness = next;
                                });
                            },
                        ))
                        .child(
                            text("–")
                                .text_size(px(13.0))
                                .text_color(FluentColors::text_tertiary()),
                        )
                        .child(fluent_number_box(
                            92.0,
                            20.0,
                            100.0,
                            5.0,
                            "%",
                            move || SharedString::from(store.t().max_brightness),
                            move || max_val.get() as f64,
                            move |v| {
                                let floor = min_val.get_untracked() + 5;
                                let next = (v.round().clamp(20.0, 100.0) as u32).max(floor);
                                max_val.set(next);
                                store.update_monitor_override(&key_max_set, |o| {
                                    o.max_brightness = next;
                                });
                            },
                            move || {
                                let floor = min_val.get_untracked() + 5;
                                let next = max_val.get_untracked().saturating_sub(5).max(floor).max(20);
                                max_val.set(next);
                                store.update_monitor_override(&key_max_dec, |o| {
                                    o.max_brightness = next;
                                });
                            },
                            move || {
                                let next = (max_val.get_untracked() + 5).min(100);
                                max_val.set(next);
                                store.update_monitor_override(&key_max_inc, |o| {
                                    o.max_brightness = next;
                                });
                            },
                        )),
                ),
        )
        .child(when(
            move || hdr_supported.get(),
            move || {
                let key_sdr_row = key_sdr.clone();
                view()
                    .w_full()
                    .flex_col()
                    .child(divider())
                    .child(
                        view()
                            .w_full()
                            .pl(px(48.0))
                            .pr(px(16.0))
                            .py(px(12.0))
                            .bg(FluentColors::card_secondary())
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(16.0))
                            .child(
                                text(move || SharedString::from(store.t().sdr_when_hdr))
                                    .text_size(px(13.5))
                                    .text_color(FluentColors::text_primary()),
                            )
                            .child(toggle_switch(
                                move || sdr_state.get(),
                                move || SharedString::from(store.t().sdr_when_hdr),
                                Some(on_off_text(store, move || sdr_state.get())),
                                move |v| {
                                    sdr_state.set(v);
                                    store.update_monitor_override(&key_sdr_row, |o| {
                                        o.use_sdr_when_hdr = v;
                                    });
                                },
                            )),
                    )
            },
        ))
        .child(divider())
        .child(
            view()
                .w_full()
                .pl(px(48.0))
                .pr(px(16.0))
                .py(px(12.0))
                .bg(FluentColors::card_secondary())
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    text(move || SharedString::from(store.t().hide_display))
                        .text_size(px(13.5))
                        .text_color(FluentColors::text_primary()),
                )
                .child(toggle_switch(
                    move || hidden_state.get(),
                    move || SharedString::from(store.t().hide_display),
                    Some(on_off_text(store, move || hidden_state.get())),
                    move |v| {
                        hidden_state.set(v);
                        store.update_monitor_override(&key_hide, |o| o.hidden = v);
                    },
                )),
        )
}

/// Startup toggle + per-rule Hour/Minute/Brightness editable steppers (keyed by rule ID so
/// edits never unmount a card or drop focus/animations).
fn render_schedules_page(store: LumaStore) -> impl IntoElement {
    let rule_ids = computed(move || {
        store
            .cfg
            .get()
            .schedules
            .into_iter()
            .map(|r| r.id)
            .collect::<Vec<_>>()
    });

    view()
        .w_full()
        .gap(px(4.0))
        .child(settings_card_standalone(
            FluentIcon::Clock,
            move || SharedString::from(store.t().apply_sched_startup),
            Option::<&'static str>::None,
            toggle_switch(
                move || store.cfg.get().apply_schedule_on_startup,
                move || SharedString::from(store.t().apply_sched_startup),
                Some(on_off_text(store, move || {
                    store.cfg.get().apply_schedule_on_startup
                })),
                move |v| store.update_cfg(|c| c.apply_schedule_on_startup = v),
            ),
        ))
        .child(section_header(move || {
            SharedString::from(store.t().sec_schedule_list)
        }))
        .child(dynamic(move || {
            let ids = rule_ids.get();
            let mut stack = settings_stack();
            for id in ids {
                stack = stack.child(schedule_rule_card(store, id));
            }
            stack.into_element()
        }))
}

fn schedule_rule_card(store: LumaStore, id: u32) -> impl IntoElement {
    let rule_of = move || {
        store
            .cfg
            .get()
            .schedules
            .into_iter()
            .find(|r| r.id == id)
    };
    let is_enabled = move || rule_of().is_some_and(|r| r.enabled);
    let is_smooth = move || rule_of().is_some_and(|r| r.smooth_transition);

    settings_group()
        .child(
            view()
                .w_full()
                .px(px(16.0))
                .py(px(12.0))
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(dynamic(move || {
                            icon_sized(
                                FluentIcon::Theme,
                                16.0,
                                if is_enabled() {
                                    FluentColors::accent_default()
                                } else {
                                    FluentColors::text_tertiary()
                                },
                            )
                            .into_element()
                        }))
                        .child(
                            text(move || {
                                let (h, m, b) = rule_of()
                                    .map(|r| (r.hour, r.minute, r.brightness))
                                    .unwrap_or((0, 0, 50));
                                SharedString::from(format!("{h:02}:{m:02}  →  {b}%"))
                            })
                            .text_size(px(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                if is_enabled() {
                                    FluentColors::text_primary()
                                } else {
                                    FluentColors::text_tertiary()
                                }
                            }),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(dynamic(move || {
                            let smooth = is_smooth();
                            fluent_button(
                                if smooth {
                                    ButtonVariant::Accent
                                } else {
                                    ButtonVariant::Standard
                                },
                                move || {
                                    let s = store.t();
                                    SharedString::from(if is_smooth() {
                                        s.transition_smooth
                                    } else {
                                        s.transition_instant
                                    })
                                },
                                false,
                                move || {
                                    store.update_schedule(id, |r| {
                                        r.smooth_transition = !r.smooth_transition;
                                    });
                                },
                            )
                            .into_element()
                        }))
                        .child(toggle_switch(
                            is_enabled,
                            || SharedString::from("Schedule enabled"),
                            Some(on_off_text(store, is_enabled)),
                            move |v| store.update_schedule(id, |r| r.enabled = v),
                        ))
                        .child(
                            button()
                                .size(px(30.0))
                                .rounded(px(CONTROL_CORNER_RADIUS))
                                .items_center()
                                .justify_center()
                                .bg(AdaptiveColor::TRANSPARENT)
                                .hover(|st| st.bg(FluentColors::subtle_secondary()))
                                .active(|st| st.bg(FluentColors::subtle_tertiary()))
                                .on_press(move || store.remove_schedule(id))
                                .child(icon_sized(
                                    FluentIcon::Delete,
                                    15.0,
                                    FluentColors::text_secondary(),
                                )),
                        ),
                ),
        )
        .child(divider())
        .child(
            view()
                .w_full()
                .pl(px(42.0))
                .pr(px(16.0))
                .py(px(12.0))
                .bg(FluentColors::card_secondary())
                .flex_row()
                .items_center()
                .gap(px(20.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(move || SharedString::from(store.t().label_hour))
                                .text_size(px(13.0))
                                .text_color(FluentColors::text_primary()),
                        )
                        .child(fluent_number_box(
                            80.0,
                            0.0,
                            23.0,
                            1.0,
                            "",
                            move || SharedString::from(store.t().label_hour),
                            move || rule_of().map(|r| r.hour as f64).unwrap_or(0.0),
                            move |v| {
                                let next = v.round().clamp(0.0, 23.0) as u8;
                                store.update_schedule(id, |r| r.hour = next);
                            },
                            move || {
                                store.update_schedule(id, |r| {
                                    r.hour = (r.hour as i32 - 1).rem_euclid(24) as u8;
                                });
                            },
                            move || {
                                store.update_schedule(id, |r| {
                                    r.hour = (r.hour as i32 + 1).rem_euclid(24) as u8;
                                });
                            },
                        )),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(move || SharedString::from(store.t().label_minute))
                                .text_size(px(13.0))
                                .text_color(FluentColors::text_primary()),
                        )
                        .child(fluent_number_box(
                            80.0,
                            0.0,
                            59.0,
                            1.0,
                            "",
                            move || SharedString::from(store.t().label_minute),
                            move || rule_of().map(|r| r.minute as f64).unwrap_or(0.0),
                            move |v| {
                                let next = v.round().clamp(0.0, 59.0) as u8;
                                store.update_schedule(id, |r| r.minute = next);
                            },
                            move || {
                                store.update_schedule(id, |r| {
                                    r.minute = (r.minute as i32 - 15).rem_euclid(60) as u8;
                                });
                            },
                            move || {
                                store.update_schedule(id, |r| {
                                    r.minute = (r.minute as i32 + 15).rem_euclid(60) as u8;
                                });
                            },
                        )),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(move || SharedString::from(store.t().label_brightness))
                                .text_size(px(13.0))
                                .text_color(FluentColors::text_primary()),
                        )
                        .child(fluent_number_box(
                            96.0,
                            0.0,
                            100.0,
                            5.0,
                            "%",
                            move || SharedString::from(store.t().label_brightness),
                            move || rule_of().map(|r| r.brightness as f64).unwrap_or(50.0),
                            move |v| {
                                let next = v.round().clamp(0.0, 100.0) as u32;
                                store.update_schedule(id, |r| r.brightness = next);
                            },
                            move || {
                                store.update_schedule(id, |r| {
                                    r.brightness = r.brightness.saturating_sub(5);
                                });
                            },
                            move || {
                                store.update_schedule(id, |r| {
                                    r.brightness = (r.brightness + 5).min(100);
                                });
                            },
                        )),
                ),
        )
}

/// 1:1 with original `tab_hotkeys.rs`: step segmented + clickable hotkey button + toggle.
fn render_hotkeys_page(store: LumaStore) -> impl IntoElement {
    let actions = [
        HotkeyAction::BrightnessUp,
        HotkeyAction::BrightnessDown,
        HotkeyAction::ToggleFlyout,
        HotkeyAction::DisplaysOff,
    ];

    view()
        .w_full()
        .gap(px(4.0))
        .child(settings_card_standalone(
            FluentIcon::Sliders,
            move || SharedString::from(store.t().hotkey_step),
            Option::<&'static str>::None,
            segmented(
                vec![
                    (SharedString::from("5%"), 5i32),
                    (SharedString::from("10%"), 10i32),
                    (SharedString::from("15%"), 15i32),
                ],
                move || {
                    let st = store.cfg.get().hotkey_step;
                    if st <= 5 {
                        5
                    } else if st >= 15 {
                        15
                    } else {
                        10
                    }
                },
                move |step| store.update_cfg(|c| c.hotkey_step = step),
            ),
        ))
        .child(section_header(move || {
            SharedString::from(store.t().sec_keybindings)
        }))
        .child({
            let mut stack = settings_stack();
            for act in actions {
                let icon_kind = match act {
                    HotkeyAction::BrightnessUp | HotkeyAction::BrightnessDown => FluentIcon::Theme,
                    HotkeyAction::ToggleFlyout => FluentIcon::Sliders,
                    HotkeyAction::DisplaysOff => FluentIcon::Power,
                };
                let label_for = move || {
                    let s = store.t();
                    SharedString::from(match act {
                        HotkeyAction::BrightnessUp => s.hk_brightness_up,
                        HotkeyAction::BrightnessDown => s.hk_brightness_down,
                        HotkeyAction::ToggleFlyout => s.hk_toggle_flyout,
                        HotkeyAction::DisplaysOff => s.hk_displays_off,
                    })
                };
                let is_enabled = move || {
                    store
                        .cfg
                        .get()
                        .hotkeys
                        .iter()
                        .find(|h| h.action == act)
                        .is_some_and(|r| r.enabled)
                };
                let is_recording = move || {
                    let rule_id = store
                        .cfg
                        .get()
                        .hotkeys
                        .iter()
                        .find(|h| h.action == act)
                        .map(|r| r.id);
                    rule_id.is_some() && store.recording_hotkey.get() == rule_id
                };
                let key_text = move || {
                    if is_recording() {
                        SharedString::from(store.t().hk_recording)
                    } else {
                        SharedString::from(
                            store
                                .cfg
                                .get()
                                .hotkeys
                                .iter()
                                .find(|h| h.action == act)
                                .map(|r| format_hotkey(r.modifiers, r.vk))
                                .unwrap_or_else(|| "—".to_string()),
                        )
                    }
                };

                stack = stack.child(settings_card_standalone(
                    icon_kind,
                    label_for,
                    Option::<&'static str>::None,
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(dynamic(move || {
                            let rec = is_recording();
                            fluent_button(
                                if rec {
                                    ButtonVariant::Accent
                                } else {
                                    ButtonVariant::Standard
                                },
                                key_text(),
                                false,
                                move || {
                                    if rec {
                                        store.set_recording_hotkey(None);
                                    } else {
                                        let id = store.ensure_hotkey_rule(act);
                                        store.set_recording_hotkey(Some(id));
                                    }
                                },
                            )
                            .into_element()
                        }))
                        .child(toggle_switch(
                            is_enabled,
                            label_for,
                            Some(on_off_text(store, is_enabled)),
                            move |v| {
                                let id = store.ensure_hotkey_rule(act);
                                store.update_hotkey(id, |h| h.enabled = v);
                            },
                        )),
                ));
            }
            stack
        })
}

fn key_event_to_win32_hotkey(ev: &KeyEvent) -> Option<(u32, u32)> {
    let mut mods = 0u32;
    if ev.modifiers.alt {
        mods |= 0x0001;
    }
    if ev.modifiers.ctrl {
        mods |= 0x0002;
    }
    if ev.modifiers.shift {
        mods |= 0x0004;
    }
    if ev.modifiers.cmd {
        mods |= 0x0008;
    }

    let vk = match ev.key.as_str() {
        "ArrowUp" => 0x26,
        "ArrowDown" => 0x28,
        "ArrowLeft" => 0x25,
        "ArrowRight" => 0x27,
        "End" => 0x23,
        "Home" => 0x24,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        k => {
            if let Some(n) = k
                .strip_prefix('F')
                .or_else(|| k.strip_prefix('f'))
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|n| (1..=12).contains(n))
            {
                0x6F + n
            } else if let Some(ch) = ev
                .code
                .strip_prefix("Key")
                .and_then(|s| s.bytes().next())
                .filter(|b| b.is_ascii_uppercase())
            {
                ch as u32
            } else {
                let ch = ev
                    .code
                    .strip_prefix("Digit")
                    .and_then(|s| s.bytes().next())
                    .filter(|b| b.is_ascii_digit())?;
                ch as u32
            }
        }
    };

    if mods == 0 && !(0x70..=0x7B).contains(&vk) {
        return None;
    }
    Some((mods, vk))
}
