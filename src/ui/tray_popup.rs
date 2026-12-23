//! Pre-warmed NSH minimalist Windows 11 Fluent Brightness / Contrast / HDR / Input Flyout.
//!
//! - Matches `fluent-tray`'s bright frosted `DesktopAcrylic` (`ACCENT_ENABLE_ACRYLICBLURBEHIND`
//!   + `DWMWCP_ROUND` + hairline `SurfaceStrokeColorFlyout`).
//! - Compact single-card layout with zero wasted footer space: monitor header + subtle top-right
//!   action icons (`Link`, optional `Sleep`, `Settings`) on row 1, full-width WinUI 3 `Slider` +
//!   percentage readout on row 2.
//! - Crisp instant open/close positioned cleanly by NSH `set_bounds` before `show()`, avoiding
//!   `SetWindowPos` dragging or `WS_EX_LAYERED` Acrylic flicker.

use crate::host::{
    HostCommand, HostService, TRAY_POPUP_TITLE, apply_popup_win11_material, effective_is_dark,
    find_popup_hwnd,
};
use crate::monitor::{HdrState, MonitorSnapshot, ddcci::input_source_label};
use crate::ui::luma_app_icon;
use crate::ui::store::LumaStore;
use crate::update::State as UpdateState;
use fluent_ui::{FluentColors, FluentIcon, fluent_icon_button, fluent_slider, icon_sized};
use nsh_base::{button, tooltip};
use nsh_core::{
    WheelEvent,
    color::rgba,
    desktop::{
        Backdrop, SizeToContent, WindowAttributes, WindowFrame, WindowFrameStyle, WindowKind,
        WindowLevel, WindowPosition,
    },
    element::{AdaptiveColor, Color, FontWeight, desktop, next_frame, set_timeout, spawn},
    geometry::{Point, Size, px},
    prelude::*,
};
use std::time::Duration;

const FLYOUT_WIDTH: f32 = 344.0;
const BORDER_V: f32 = 2.0;
const HEADER_H: f32 = 36.0;
const DIVIDER_H: f32 = 1.0;
const PAD_X: f32 = 16.0;
const BODY_PAD_TOP: f32 = 10.0;
const BODY_PAD_BOTTOM: f32 = 12.0;
const MAX_FLYOUT_H: f32 = 520.0;

fn exact_flyout_height(monitors: &[MonitorSnapshot], show_contrast: bool) -> f32 {
    let body_h = if monitors.is_empty() {
        BODY_PAD_TOP + 40.0 + BODY_PAD_BOTTOM
    } else {
        let mut h = BODY_PAD_TOP + BODY_PAD_BOTTOM;
        for (idx, m) in monitors.iter().enumerate() {
            // Monitor header row (26px) + gap (4px) + brightness slider row (30px) = 60px exact.
            h += 60.0;
            if show_contrast && m.contrast.is_some() {
                // gap (4px) + contrast slider row (30px) = 34px exact.
                h += 34.0;
            }
            if idx + 1 < monitors.len() {
                // gap (10px) + 1px hairline divider + gap (10px) = 21px exact.
                h += 21.0;
            }
        }
        h
    };
    BORDER_V + HEADER_H + DIVIDER_H + body_h
}

pub fn estimate_flyout_height(monitors: &[MonitorSnapshot], show_contrast: bool) -> f32 {
    exact_flyout_height(monitors, show_contrast).clamp(100.0, MAX_FLYOUT_H)
}

pub fn shared_tray_popup_window(store: LumaStore) -> impl IntoElement {
    let mut attrs = WindowAttributes::default();
    attrs.frame = Some(WindowFrameStyle::None);
    attrs.backdrop = Some(Backdrop::Popover);
    attrs.resizable = Some(false);
    attrs.minimizable = Some(false);
    attrs.maximizable = Some(false);
    attrs.taskbar = Some(false);
    attrs.level = Some(WindowLevel::Floating);
    attrs.size_to_content = Some(SizeToContent::Off);
    attrs.shadow = Some(true);
    // Start non-activating off-screen for silent pre-warm.
    attrs.focusable = Some(false);
    attrs.activate = Some(false);
    attrs.close_on_blur = Some(false);
    attrs.close_on_escape = Some(false);
    attrs.close_on_press = Some(false);

    desktop::window()
        .id("luma.tray_popup")
        .kind(WindowKind::Popup)
        .title(TRAY_POPUP_TITLE)
        .default_size(Size::new(px(FLYOUT_WIDTH), px(121.0)))
        .default_position(WindowPosition::At(Point::new(px(-10000.0), px(-10000.0))))
        .attributes(attrs)
        .open(move || store.popup_mounted.get())
        .content(move || {
            let win = desktop::current_window();

            // Apply pure `WS_POPUP` + Win11 rounded Acrylic as soon as the HWND exists.
            spawn(async move {
                next_frame().await;
                apply_popup_win11_material(
                    effective_is_dark(store.cfg.get_untracked().theme_mode),
                    store.popup_passive.get_untracked(),
                );
            });

            // Hide after first warm-up frame so idle WorkingSet trims cleanly.
            let win_warm = win.clone();
            let _warm_handle = set_timeout(Duration::from_millis(120), move || {
                apply_popup_win11_material(
                    effective_is_dark(store.cfg.get_untracked().theme_mode),
                    store.popup_passive.get_untracked(),
                );
                store.popup_warmed.set(true);
                if !store.popup_visible.get_untracked() {
                    win_warm.hide();
                }
            });

            let last_seq = stored(0u64);
            let was_visible = stored(false);
            #[derive(Clone, Copy, PartialEq)]
            struct FlyoutGeom {
                passive: bool,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            }
            let last_applied: Stored<Option<FlyoutGeom>> = stored(None);
            let flyout_height = computed(move || {
                let show_contrast = store.cfg.get().show_contrast;
                let vis = store.visible_monitors();
                estimate_flyout_height(&vis, show_contrast)
            });
            let win_ctl = win.clone();
            effect(move || {
                let visible = store.popup_visible.get();
                let seq = store.popup_show_seq.get();
                let passive = store.popup_passive.get();
                let h = flyout_height.get();

                if visible {
                    let w = FLYOUT_WIDTH;
                    let anchor = store.popup_anchor.get_untracked();
                    let (x, y, opener) = if let Some(a) = anchor {
                        let origin = a
                            .display_id
                            .and_then(|id| {
                                desktop::displays()
                                    .into_iter()
                                    .find(|d| d.id == id)
                                    .map(|d| (d.bounds.origin.x.0, d.bounds.origin.y.0))
                            })
                            .unwrap_or_else(|| {
                                let s = a.scale();
                                (a.monitor_origin.0 as f32 / s, a.monitor_origin.1 as f32 / s)
                            });
                        let (dip_x, dip_y) = a.place_flyout_on_display(w, h, origin);
                        (dip_x, dip_y, a.opener_hwnd)
                    } else {
                        (1200.0, 800.0, 0)
                    };

                    let is_new_show = last_seq.replace(seq) != seq;
                    was_visible.replace(true);

                    let next_geom = FlyoutGeom {
                        passive,
                        x,
                        y,
                        w,
                        h,
                    };
                    if is_new_show || last_applied.get() != Some(next_geom) {
                        last_applied.replace(Some(next_geom));
                        let mut mode_attrs = WindowAttributes::default();
                        mode_attrs.focusable = Some(!passive);
                        mode_attrs.activate = Some(!passive);
                        win_ctl.set(mode_attrs);
                        win_ctl.set_bounds(WindowFrame {
                            x: Some(px(x)),
                            y: Some(px(y)),
                            width: Some(px(w)),
                            height: Some(px(h)),
                            animated: None,
                        });
                    }

                    if is_new_show {
                        let is_dark = effective_is_dark(store.cfg.get_untracked().theme_mode);
                        apply_popup_win11_material(is_dark, passive);
                        win_ctl.show();
                        if !passive {
                            win_ctl.focus();
                            if let Some(host) = HostService::global() {
                                host.send(HostCommand::SetPassiveDismiss {
                                    active: false,
                                    opener_hwnd: 0,
                                    popup_hwnd: 0,
                                });
                            }
                        }

                        spawn(async move {
                            next_frame().await;
                            apply_popup_win11_material(is_dark, passive);
                            // Arm passive dismiss only after the popup HWND exists on the UI thread
                            // (prevents first-open overflow race & cross-thread GetWindowTextW).
                            if passive
                                && store.popup_visible.get_untracked()
                                && store.popup_passive.get_untracked()
                                && let Some(host) = HostService::global()
                            {
                                let popup_hwnd = find_popup_hwnd();
                                host.send(HostCommand::SetPassiveDismiss {
                                    active: true,
                                    opener_hwnd: opener,
                                    popup_hwnd,
                                });
                            }
                        });
                    }
                } else if was_visible.replace(false) {
                    last_applied.replace(None);
                    if let Some(host) = HostService::global() {
                        host.send(HostCommand::SetPassiveDismiss {
                            active: false,
                            opener_hwnd: 0,
                            popup_hwnd: 0,
                        });
                    }
                    win_ctl.hide();
                } else if store.popup_warmed.get_untracked() {
                    win_ctl.hide();
                }
            });

            win.on_focus_change(move |focused| {
                if !focused
                    && store.popup_visible.get_untracked()
                    && !store.popup_passive.get_untracked()
                {
                    store.hide_popup();
                }
            });

            on_key("Escape", move |_| {
                store.hide_popup();
            });

            // Root stays transparent so our bright frosted Acrylic renders 1:1 with `fluent-tray`.
            view()
                .size_full()
                .flex_col()
                .rounded(px(8.0))
                .border(px(1.0))
                .border_color(AdaptiveColor::new(
                    Color::rgba(0, 0, 0, 15),
                    Color::rgba(255, 255, 255, 20),
                ))
                .bg(AdaptiveColor::TRANSPARENT)
                .overflow_hidden()
                .child(render_flyout_header(store))
                .child(
                    view()
                        .w_full()
                        .h(px(DIVIDER_H))
                        .flex_shrink(0.0)
                        .bg(FluentColors::divider_stroke()),
                )
                .child(render_flyout_body(store))
        })
}

fn render_flyout_header(store: LumaStore) -> impl IntoElement {
    view()
        .w_full()
        .h(px(HEADER_H))
        .flex_shrink(0.0)
        .pl(px(14.0))
        .pr(px(10.0))
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(luma_app_icon(16.0))
                .child(
                    text("Luma")
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(FluentColors::text_primary()),
                ),
        )
        .child(flyout_header_actions(store))
}

fn flyout_header_actions(store: LumaStore) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .child(dynamic(move || match store.update_state.get() {
            UpdateState::Available(pkg) => {
                let tag = pkg.display_tag();
                let tip_tag = tag.clone();
                button()
                    .h(px(22.0))
                    .px(px(8.0))
                    .mr(px(6.0))
                    .rounded(px(4.0))
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .bg(FluentColors::accent_subtle())
                    .border(px(1.0))
                    .border_color(FluentColors::card_stroke())
                    .hover(|s| s.bg(FluentColors::subtle_secondary()))
                    .active(|s| s.bg(FluentColors::subtle_tertiary()))
                    .tooltip(
                        tooltip()
                            .placement(Placement::Left)
                            .align(Align::Center)
                            .offset(px(6.0))
                            .margin(px(6.0))
                            .delay(350.0)
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(4.0))
                            .bg(AdaptiveColor::new(rgba(0xFCFCFCFF), rgba(0x2C2C2CFF)))
                            .border(px(1.0))
                            .border_color(FluentColors::surface_stroke())
                            .shadow_sm()
                            .child(
                                text(move || {
                                    SharedString::from(store.t().update_available_desc(&tip_tag))
                                })
                                .text_size(px(12.0))
                                .text_color(FluentColors::text_primary()),
                            ),
                    )
                    .on_press(move || store.open_settings(true))
                    .child(icon_sized(
                        FluentIcon::Download,
                        11.5,
                        FluentColors::accent_default(),
                    ))
                    .child(
                        text(move || SharedString::from(store.t().flyout_update_pill(&tag)))
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(FluentColors::accent_default()),
                    )
                    .into_element()
            }
            UpdateState::Downloading(pct) => view()
                .h(px(22.0))
                .px(px(8.0))
                .mr(px(6.0))
                .rounded(px(4.0))
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .bg(FluentColors::accent_subtle())
                .border(px(1.0))
                .border_color(FluentColors::card_stroke())
                .child(icon_sized(
                    FluentIcon::Download,
                    11.5,
                    FluentColors::accent_default(),
                ))
                .child(
                    text(format!("{pct}%"))
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(FluentColors::accent_default()),
                )
                .into_element(),
            _ => view().into_element(),
        }))
        .child(when(
            move || store.visible_monitors().len() > 1,
            move || {
                fluent_icon_button(
                    move || store.cfg.get().linked_sliders,
                    move || {
                        let s = store.t();
                        SharedString::from(if store.cfg.get().linked_sliders {
                            s.menu_unlink_displays
                        } else {
                            s.menu_link_displays
                        })
                    },
                    move || {
                        let linked = store.cfg.get().linked_sliders;
                        icon_sized(
                            FluentIcon::Link,
                            14.5,
                            if linked {
                                FluentColors::text_on_accent()
                            } else {
                                FluentColors::text_secondary()
                            },
                        )
                        .into_element()
                    },
                    move || store.toggle_linked(),
                )
            },
        ))
        .child(fluent_icon_button(
            || false,
            move || SharedString::from(store.t().menu_settings),
            || {
                icon_sized(FluentIcon::Settings, 14.5, FluentColors::text_secondary())
                    .into_element()
            },
            move || store.open_settings(false),
        ))
}

fn render_flyout_body(store: LumaStore) -> impl IntoElement {
    let layout_key = computed(move || {
        let cfg = store.cfg.get();
        let vis = store.visible_monitors();
        let needs_scroll = exact_flyout_height(&vis, cfg.show_contrast) > MAX_FLYOUT_H;
        let entries = vis
            .into_iter()
            .map(|m| (m.key, cfg.show_contrast && m.contrast.is_some()))
            .collect::<Vec<_>>();
        (needs_scroll, entries)
    });

    view().flex_1().w_full().min_h(px(0.0)).child(dynamic(move || {
        let (needs_scroll, entries) = layout_key.get();
        let inner = if entries.is_empty() {
            view()
                .w_full()
                .h(px(40.0))
                .items_center()
                .justify_center()
                .child(
                    text(move || SharedString::from(store.t().no_displays))
                        .text_size(px(13.0))
                        .text_color(FluentColors::text_secondary()),
                )
                .into_element()
        } else {
            let mut list = view().w_full().gap(px(10.0));
            for (idx, (key, show_contrast)) in entries.into_iter().enumerate() {
                if idx > 0 {
                    list = list.child(
                        view()
                            .w_full()
                            .h(px(DIVIDER_H))
                            .bg(FluentColors::divider_stroke()),
                    );
                }
                list = list.child(monitor_flyout_row(store, key, show_contrast));
            }
            list.into_element()
        };

        if needs_scroll {
            scroll()
                .size_full()
                .px(px(PAD_X))
                .pt(px(BODY_PAD_TOP))
                .pb(px(BODY_PAD_BOTTOM))
                .child(inner)
                .into_element()
        } else {
            view()
                .size_full()
                .px(px(PAD_X))
                .pt(px(BODY_PAD_TOP))
                .pb(px(BODY_PAD_BOTTOM))
                .child(inner)
                .into_element()
        }
    }))
}

fn monitor_flyout_row(
    store: LumaStore,
    key: String,
    show_contrast: bool,
) -> impl IntoElement {
    let snapshot_for = move |k: &str| -> Option<MonitorSnapshot> {
        store.monitors.get().into_iter().find(|m| m.key == k)
    };
    let key_wheel = key.clone();
    let key_name = key.clone();
    let key_a11y = key.clone();
    let key_hdr_check = key.clone();
    let key_hdr_active = key.clone();
    let key_hdr_btn = key.clone();
    let key_b_val = key.clone();
    let key_b_set = key.clone();
    let key_b_txt = key.clone();
    let key_input = key.clone();
    let key_sleep = key.clone();

    let hdr_supported = computed(move || {
        snapshot_for(&key_hdr_check).is_some_and(|m| m.hdr_state != HdrState::Unsupported)
    });
    let hdr_active = computed(move || {
        snapshot_for(&key_hdr_active).is_some_and(|m| m.hdr_state == HdrState::Active)
    });

    let header = view()
        .w_full()
        .h(px(26.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    text(move || {
                        SharedString::from(
                            snapshot_for(&key_name)
                                .map(|m| m.display_name)
                                .unwrap_or_else(|| key_name.clone()),
                        )
                    })
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(FluentColors::text_primary()),
                )
                .child(dynamic(move || {
                    if !store.cfg.get().show_input_source {
                        return view().into_element();
                    }
                    let Some(code) = snapshot_for(&key_input).and_then(|m| m.input_source) else {
                        return view().into_element();
                    };
                    view()
                        .h(px(20.0))
                        .px(px(6.0))
                        .rounded(px(4.0))
                        .flex_shrink(0.0)
                        .items_center()
                        .justify_center()
                        .bg(FluentColors::control_alt_secondary())
                        .border(px(1.0))
                        .border_color(FluentColors::card_stroke())
                        .child(
                            text(input_source_label(code))
                                .text_size(px(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(FluentColors::text_secondary()),
                        )
                        .into_element()
                })),
        )
        .child(
            view()
                .flex_shrink(0.0)
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .child(when(
                    move || hdr_supported.get(),
                    move || {
                        let key_h = key_hdr_btn.clone();
                        fluent_icon_button(
                            || false,
                            move || {
                                let s = store.t();
                                SharedString::from(if hdr_active.get() {
                                    s.hdr_turn_off
                                } else {
                                    s.hdr_turn_on
                                })
                            },
                            move || {
                                if hdr_active.get() {
                                    icon_sized(
                                        FluentIcon::Hdr,
                                        14.5,
                                        FluentColors::accent_default(),
                                    )
                                    .into_element()
                                } else {
                                    icon_sized(
                                        FluentIcon::HdrOff,
                                        14.5,
                                        FluentColors::text_secondary(),
                                    )
                                    .into_element()
                                }
                            },
                            move || store.toggle_hdr(&key_h),
                        )
                    },
                ))
                .child(when(
                    move || store.cfg.get().show_sleep_button,
                    move || {
                        let ks = key_sleep.clone();
                        fluent_icon_button(
                            || false,
                            move || SharedString::from(store.t().menu_turn_off_this),
                            || {
                                icon_sized(
                                    FluentIcon::MonitorOff,
                                    14.5,
                                    FluentColors::text_secondary(),
                                )
                                .into_element()
                            },
                            move || store.sleep_monitor(&ks),
                        )
                    },
                )),
        );

    let brightness_row = view()
        .w_full()
        .h(px(30.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(icon_sized(
            FluentIcon::Theme,
            16.0,
            FluentColors::text_primary(),
        ))
        .child(view().flex_1().child(fluent_slider(
            0.0,
            100.0,
            1.0,
            0.0,
            move || {
                SharedString::from(
                    snapshot_for(&key_a11y)
                        .map(|m| m.display_name)
                        .unwrap_or_else(|| key_a11y.clone()),
                )
            },
            move || {
                snapshot_for(&key_b_val)
                    .map(|m| m.brightness as f64)
                    .unwrap_or(50.0)
            },
            move |val| store.set_brightness(&key_b_set, val.round() as u32),
        )))
        .child(
            view().w(px(36.0)).items_end().justify_center().child(
                text(move || {
                    let b = snapshot_for(&key_b_txt).map(|m| m.brightness).unwrap_or(0);
                    SharedString::from(format!("{b}%"))
                })
                .text_size(px(13.5))
                .font_weight(FontWeight::NORMAL)
                .text_color(FluentColors::text_primary()),
            ),
        );

    let contrast_opt = if show_contrast {
        let key_c = key.clone();
        let key_c_val = key.clone();
        let key_c_txt = key.clone();
        Some(
            view()
                .w_full()
                .h(px(30.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(icon_sized(
                    FluentIcon::Contrast,
                    16.0,
                    FluentColors::text_primary(),
                ))
                .child(view().flex_1().child(fluent_slider(
                    0.0,
                    100.0,
                    1.0,
                    0.0,
                    move || SharedString::from("Contrast"),
                    move || {
                        snapshot_for(&key_c_val)
                            .and_then(|m| m.contrast)
                            .unwrap_or(50) as f64
                    },
                    move |val| store.set_contrast(&key_c, val.round() as u32),
                )))
                .child(
                    view().w(px(36.0)).items_end().justify_center().child(
                        text(move || {
                            let c = snapshot_for(&key_c_txt)
                                .and_then(|m| m.contrast)
                                .unwrap_or(50);
                            SharedString::from(format!("{c}%"))
                        })
                        .text_size(px(13.5))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(FluentColors::text_primary()),
                    ),
                ),
        )
    } else {
        None
    };

    let mut container = view()
        .w_full()
        .gap(px(4.0))
        .on_wheel(move |ev: &WheelEvent| {
            let cfg = store.cfg.get_untracked();
            let step = cfg.scroll_step.max(1);
            let (_, dy) = ev.delta.xy();
            // NSH negates WM_MOUSEWHEEL to match DOM/GPUI scroll polarity (scroll up => dy < 0).
            let dir = if dy < 0.0 {
                1
            } else if dy > 0.0 {
                -1
            } else {
                0
            };
            if dir != 0 {
                let signed = if cfg.invert_scroll { -dir } else { dir };
                store.offset_monitor_brightness(&key_wheel, signed * step);
            }
        })
        .child(header)
        .child(brightness_row);

    if let Some(c) = contrast_opt {
        container = container.child(c);
    }
    container
}
