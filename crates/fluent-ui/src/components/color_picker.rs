//! Official Microsoft WinUI 3 `ColorPicker` (`ColorPicker.xaml`, `ColorSpectrum.xaml`,
//! `ColorPicker_themeresources.xaml`) hosted inside a WinUI 3 `ContentDialog`.
//!
//! Matches official WinUI 3 `ColorPicker` default visual structure:
//! - Row 1 (`ColorSpectrumGrid`): Square `Hue × Saturation` (`ColorSpectrumComponents::HueSaturation`)
//!   2D spectrum (`240 × 240`, cached once + 120Hz GPU brightness overlay + adaptive light/dark
//!   `16×16` `SelectionEllipse`) beside a full-height `44 × 240` `ColorPreviewRectangle`.
//! - Row 2 (`ThirdDimensionSliderGrid`): Horizontal Value/Brightness gradient slider (`#000000` →
//!   full-brightness hue/sat, `12px` track, `6px` radius) with WinUI 3 `ColorPickerSlider` double-
//!   ring thumb (`22×22` outer cap matching `SliderHorizontalThumbWidth`, Dark top-bevel
//!   `ControlElevationBorderBrush`, no shadow + `10×10` `TextFillColorPrimary` inner dot).
//! - Row 3 (`TextEntryGrid`): `RGB`/`HSV` `ComboBox` + `#RRGGBB` `HexTextBox` + collapsible `More`
//!   panel with smooth `0° ↔ 180°` rotating chevron (honoring `reduce_motion()`) and 3-channel
//!   numeric editors.
//! - Footer: Official `ContentDialog` 50/50 equal-width stretched primary/close buttons.

use crate::{
    components::{
        button::{ButtonVariant, fluent_button_stretch},
        combo_box::{ComboBoxOption, combo_box_sized},
        dialog::content_dialog,
        text_box::fluent_text_box,
    },
    primitives::{segoe_glyphs::animated_chevron_up_down, surface::focus_ring},
    tokens::{
        CONTROL_CORNER_RADIUS, CONTROL_HEIGHT, DURATION_FAST_MS, DURATION_FASTER_MS,
        DURATION_NORMAL_MS, FAST_OUT_SLOW_IN, FluentColors, RADIUS_LARGE, SLIDER_THUMB_INNER,
        SLIDER_THUMB_OUTER, SPACE_M, SPACE_M_NUDGE, SPACE_S, SPACE_S_NUDGE, STROKE_THICK,
        STROKE_THIN, TYPE_BODY, bezier_easing, expander_reveal,
    },
};
use nsh_base::button;
use nsh_core::{
    color::rgb,
    element::{
        AdaptiveColor, ClaimRequest, ImageSrc, Painter, ResponderEvent, TouchClaim, canvas,
        color as resolve_color,
    },
    geometry::{Bounds, Point, Points, Size, px},
    prelude::*,
};
use std::sync::OnceLock;

const SPECTRUM_SIZE: f32 = 240.0;
const PREVIEW_BAR_W: f32 = 44.0;
const SPECTRUM_GAP: f32 = SPACE_M;
const PICKER_WIDTH: f32 = SPECTRUM_SIZE + SPECTRUM_GAP + PREVIEW_BAR_W; // 296px (+ 48px dialog pad = 344px)
const VALUE_TRACK_H: f32 = 12.0;
const THUMB_SIZE: f32 = SLIDER_THUMB_OUTER; // 22px (`SliderHorizontalThumbWidth` in ColorPicker.xaml)
const THUMB_INNER_REST_DIAMETER: f32 = 10.0;
const ELLIPSE_SIZE: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorMode {
    Rgb,
    Hsv,
}

/// Localized labels for [`color_picker_dialog`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorPickerLabels {
    pub color_representation: &'static str,
    pub more_channels: &'static str,
    pub red: &'static str,
    pub green: &'static str,
    pub blue: &'static str,
    pub hue: &'static str,
    pub saturation: &'static str,
    pub value: &'static str,
}

impl ColorPickerLabels {
    pub const fn en() -> Self {
        Self {
            color_representation: "Color representation",
            more_channels: "More color channels",
            red: "Red",
            green: "Green",
            blue: "Blue",
            hue: "Hue",
            saturation: "Saturation",
            value: "Value",
        }
    }

    pub const fn zh_cn() -> Self {
        Self {
            color_representation: "颜色模式",
            more_channels: "更多颜色通道",
            red: "红色",
            green: "绿色",
            blue: "蓝色",
            hue: "色相",
            saturation: "饱和度",
            value: "明度",
        }
    }
}

impl Default for ColorPickerLabels {
    fn default() -> Self {
        Self::en()
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as i32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn hsv_to_u32(h: f32, s: f32, v: f32) -> u32 {
    let (r, g, b) = hsv_to_rgb(h, s, v);
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

fn rgb_parts(color: u32) -> (u8, u8, u8) {
    (
        ((color >> 16) & 0xFF) as u8,
        ((color >> 8) & 0xFF) as u8,
        (color & 0xFF) as u8,
    )
}

fn rgb_to_hsv(color: u32) -> (f32, f32, f32) {
    let (rb, gb, bb) = rgb_parts(color);
    let r = rb as f32 / 255.0;
    let g = gb as f32 / 255.0;
    let b = bb as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if (max - g).abs() < 1e-6 {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max < 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

/// Perceived luminance in `[0, 1]` used for WinUI 3 `SelectionEllipseLight` / `SelectionEllipseDark`.
fn relative_luma(color: u32) -> f32 {
    let (r, g, b) = rgb_parts(color);
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0
}

fn parse_hex(raw: &str) -> Option<u32> {
    let trimmed = raw.trim().trim_start_matches('#');
    if trimmed.len() == 6 {
        u32::from_str_radix(trimmed, 16).ok()
    } else {
        None
    }
}

/// Cached full-brightness `Hue × Saturation` bitmap (official WinUI 3 `ColorSpectrum` default).
/// Brightness is applied on the GPU via `SpectrumOverlayRectangle` opacity `1.0 - V` (zero CPU cost).
fn hue_saturation_spectrum() -> ImageSrc {
    static PIXELS: OnceLock<Vec<u8>> = OnceLock::new();
    let side = 180usize;
    let bytes = PIXELS.get_or_init(|| {
        let mut buf = vec![0u8; side * side * 4];
        for y in 0..side {
            let s = 1.0 - (y as f32 / (side - 1) as f32);
            for x in 0..side {
                let h = (x as f32 / (side - 1) as f32) * 360.0;
                let (r, g, b) = hsv_to_rgb(h, s, 1.0);
                let idx = (y * side + x) * 4;
                buf[idx] = r;
                buf[idx + 1] = g;
                buf[idx + 2] = b;
                buf[idx + 3] = 255;
            }
        }
        buf
    });
    ImageSrc::rgba(side as u32, side as u32, bytes.clone())
        .size(Size::new(px(SPECTRUM_SIZE), px(SPECTRUM_SIZE)))
}

fn channel_row(
    label: &'static str,
    value: impl Fn() -> String + 'static,
    on_change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(SPACE_M_NUDGE))
        .child(fluent_text_box(
            Some(116.0),
            3,
            false,
            None,
            value,
            on_change,
            None,
        ))
        .child(
            text(label)
                .text_size(px(TYPE_BODY))
                .text_color(FluentColors::text_primary()),
        )
}

/// Renders an official Microsoft WinUI 3 `ColorPicker` inside a `ContentDialog`.
#[allow(clippy::too_many_arguments)]
pub fn color_picker_dialog(
    title: impl IntoReactive<SharedString>,
    initial_color: u32,
    apply_label: impl IntoReactive<SharedString>,
    cancel_label: impl IntoReactive<SharedString>,
    labels: ColorPickerLabels,
    on_apply: impl Fn(u32) + 'static,
    on_cancel: impl Fn() + 'static,
) -> impl IntoElement {
    let (x1, y1, x2, y2) = FAST_OUT_SLOW_IN;
    let (h0, s0, v0) = rgb_to_hsv(initial_color);
    let hue = signal(h0);
    let sat = signal(s0);
    let val = signal(v0);
    let hex_text = signal(format!("#{initial_color:06X}"));
    let show_more = signal(false);
    let color_mode = signal(ColorMode::Rgb);
    let chevron_angle = animated_value(0.0_f32);

    effect(move || {
        let expanded = show_more.get();
        let target = if expanded {
            std::f32::consts::PI
        } else {
            0.0_f32
        };
        if reduce_motion() {
            chevron_angle.set(target);
        } else {
            let duration = if expanded {
                DURATION_NORMAL_MS
            } else {
                DURATION_FAST_MS
            };
            let _ = chevron_angle.timing(target, duration, bezier_easing(FAST_OUT_SLOW_IN));
        }
    });

    let current_rgb = computed(move || hsv_to_u32(hue.get(), sat.get(), val.get()));
    let spectrum_img = hue_saturation_spectrum();

    let spectrum_bounds = stored(Bounds::<Points>::default());
    let spectrum_drag_start = stored((0.0_f32, 0.0_f32));
    let val_bounds = stored(Bounds::<Points>::default());
    let val_drag_start = stored(0.0_f32);

    let sync_hex = move |h: f32, s: f32, v: f32| {
        let c = hsv_to_u32(h, s, v);
        hex_text.set(format!("#{c:06X}"));
    };

    let apply_rgb_channels = move |r: u8, g: u8, b: u8| {
        let packed = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
        let (h, s, v) = rgb_to_hsv(packed);
        hue.set(h);
        sat.set(s);
        val.set(v);
        hex_text.set(format!("#{packed:06X}"));
    };

    // Row 1 Left: Official WinUI 3 `ColorSpectrum` (`Box` + `HueSaturation` + brightness overlay).
    let spectrum_box = view()
        .relative()
        .size(px(SPECTRUM_SIZE))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .border(px(STROKE_THIN))
        .border_color(FluentColors::control_stroke_default())
        .overflow_hidden()
        .on_layout(move |b: &Bounds<Points>| {
            spectrum_bounds.replace(*b);
        })
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| req.claim()))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            let b = spectrum_bounds.get();
            let w = if b.size.width.0 > 1.0 {
                b.size.width.0
            } else {
                SPECTRUM_SIZE
            };
            let h = if b.size.height.0 > 1.0 {
                b.size.height.0
            } else {
                SPECTRUM_SIZE
            };
            let nh = (e.location.x.0 / w).clamp(0.0, 1.0) * 359.9;
            let ns = 1.0 - (e.location.y.0 / h).clamp(0.0, 1.0);
            spectrum_drag_start.replace((e.location.x.0, e.location.y.0));
            hue.set(nh);
            sat.set(ns);
            sync_hex(nh, ns, val.get_untracked());
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let b = spectrum_bounds.get();
            let w = if b.size.width.0 > 1.0 {
                b.size.width.0
            } else {
                SPECTRUM_SIZE
            };
            let h = if b.size.height.0 > 1.0 {
                b.size.height.0
            } else {
                SPECTRUM_SIZE
            };
            let (sx, sy) = spectrum_drag_start.get();
            let nh = ((sx + e.gesture.delta.x.0) / w).clamp(0.0, 1.0) * 359.9;
            let ns = 1.0 - ((sy + e.gesture.delta.y.0) / h).clamp(0.0, 1.0);
            hue.set(nh);
            sat.set(ns);
            sync_hex(nh, ns, val.get_untracked());
        })
        .child(
            image(spectrum_img)
                .size_full()
                .pointer_events(PointerEvents::None),
        )
        // `SpectrumOverlayRectangle`: GPU darkening driven directly by `1 - Value`.
        .child(
            view()
                .absolute()
                .inset(px(0.0))
                .bg(rgb(0x000000))
                .pointer_events(PointerEvents::None)
                .style_with(move |s| s.opacity((1.0 - val.get()).clamp(0.0, 1.0))),
        )
        // Official `SelectionEllipse` (`16×16`, 2px stroke, auto light/dark contrast).
        .child(
            view()
                .absolute()
                .size(px(ELLIPSE_SIZE))
                .rounded_full()
                .border(px(STROKE_THICK))
                .bg(AdaptiveColor::TRANSPARENT)
                .pointer_events(PointerEvents::None)
                .style_with(move |s| {
                    let inner = SPECTRUM_SIZE - 2.0;
                    let half = ELLIPSE_SIZE * 0.5;
                    let cx = (hue.get() / 360.0).clamp(0.0, 1.0) * inner;
                    let cy = (1.0 - sat.get().clamp(0.0, 1.0)) * inner;
                    let stroke = if relative_luma(current_rgb.get()) > 0.62 {
                        rgb(0x1B1B1B)
                    } else {
                        rgb(0xFFFFFF)
                    };
                    s.left(px(cx.clamp(half, inner - half) - half))
                        .top(px(cy.clamp(half, inner - half) - half))
                        .border_color(stroke)
                }),
        );

    // Row 1 Right: Official `ColorPreviewRectangleGrid` (`44 × 240`).
    let preview_bar = view()
        .w(px(PREVIEW_BAR_W))
        .h(px(SPECTRUM_SIZE))
        .rounded(px(CONTROL_CORNER_RADIUS))
        .border(px(STROKE_THIN))
        .border_color(FluentColors::control_stroke_default())
        .bg(move || rgb(current_rgb.get()));

    let spectrum_row = view()
        .flex_row()
        .items_center()
        .gap(px(SPECTRUM_GAP))
        .child(spectrum_box)
        .child(preview_bar);

    // Row 2: Official `ThirdDimensionSliderGrid` (Value / Brightness gradient slider `#000000 → color`).
    let value_gradient = canvas(move || {
        let top_col = hsv_to_u32(hue.get(), sat.get(), 1.0);
        let grad = nsh_core::canvas::CanvasGradient::linear(
            Point::new(px(0.0), px(0.0)),
            Point::new(px(PICKER_WIDTH), px(0.0)),
        )
        .add_color_stop(Percentage(0.0), rgb(0x000000))
        .add_color_stop(Percentage(1.0), rgb(top_col));
        let border = resolve_color(FluentColors::control_stroke_default());
        Painter::new()
            .begin_path()
            .round_rect(
                Bounds::new(
                    Point::new(px(0.0), px(0.0)),
                    Size::new(px(PICKER_WIDTH), px(VALUE_TRACK_H)),
                ),
                px(RADIUS_LARGE),
            )
            .fill_style(grad)
            .fill()
            .stroke_color(border)
            .line_width(STROKE_THIN)
            .stroke()
    })
    .w(px(PICKER_WIDTH))
    .h(px(VALUE_TRACK_H))
    .pointer_events(PointerEvents::None);

    let val_dragging = signal(false);

    let value_slider = view()
        .relative()
        .group()
        .w(px(PICKER_WIDTH))
        .h(px(CONTROL_HEIGHT))
        .justify_center()
        .on_layout(move |b: &Bounds<Points>| {
            val_bounds.replace(*b);
        })
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| req.claim()))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            val_dragging.set(true);
            let w = if val_bounds.get().size.width.0 > 1.0 {
                val_bounds.get().size.width.0
            } else {
                PICKER_WIDTH
            };
            let nv = (e.location.x.0 / w).clamp(0.0, 1.0);
            val_drag_start.replace(e.location.x.0);
            val.set(nv);
            sync_hex(hue.get_untracked(), sat.get_untracked(), nv);
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let w = if val_bounds.get().size.width.0 > 1.0 {
                val_bounds.get().size.width.0
            } else {
                PICKER_WIDTH
            };
            let nv = ((val_drag_start.get() + e.gesture.delta.x.0) / w).clamp(0.0, 1.0);
            val.set(nv);
            sync_hex(hue.get_untracked(), sat.get_untracked(), nv);
        })
        .on_responder_release(move |_: &ResponderEvent| val_dragging.set(false))
        .on_responder_terminate(move |_: &ResponderEvent| val_dragging.set(false))
        .child(value_gradient)
        // Official `ColorPickerSliderStyle` thumb: `22×22` outer cap (`ControlElevationBorderBrush`
        // Dark top bevel / Light bottom bevel, no shadow) + `12px` inner dot scaled
        // (`10/12` rest → `1.167` hover → `0.71` pressed/dragging).
        .child(
            view()
                .absolute()
                .top(px((CONTROL_HEIGHT - THUMB_SIZE) * 0.5))
                .size(px(THUMB_SIZE))
                .rounded_full()
                .bg(FluentColors::slider_thumb_outer())
                .border(px(STROKE_THIN))
                .border_color(FluentColors::control_stroke_default())
                .border_t_color(FluentColors::elevation_border_top())
                .border_b_color(FluentColors::elevation_border_bottom())
                .pointer_events(PointerEvents::None)
                .items_center()
                .justify_center()
                .style_with(move |s| {
                    let x = val.get().clamp(0.0, 1.0) * (PICKER_WIDTH - THUMB_SIZE);
                    s.left(px(x))
                })
                .child(
                    view()
                        .size(px(SLIDER_THUMB_INNER))
                        .rounded_full()
                        .origin_center()
                        .bg(FluentColors::text_primary())
                        .scale(THUMB_INNER_REST_DIAMETER / SLIDER_THUMB_INNER)
                        .transition_transform()
                        .duration(DURATION_FAST_MS)
                        .ease_bezier(x1, y1, x2, y2)
                        .group_hover(|s| s.scale(1.167).duration(DURATION_NORMAL_MS))
                        .style_when(
                            move || val_dragging.get(),
                            |s| s.scale(0.71).duration(DURATION_NORMAL_MS),
                        ),
                ),
        );

    // Row 3: Official `ColorPicker.xaml` `TextEntryGrid` top row:
    // Left `112px` `RGB/HSV` ComboBox + Right `132px` `#RRGGBB` Hex TextBox (matching `WinUI Gallery`),
    // plus subtle expand button for the 3-channel inputs.
    let mode_picker = combo_box_sized(
        112.0,
        move || {
            vec![
                ComboBoxOption::new("rgb", "RGB"),
                ComboBoxOption::new("hsv", "HSV"),
            ]
        },
        move || {
            SharedString::from(match color_mode.get() {
                ColorMode::Rgb => "rgb",
                ColorMode::Hsv => "hsv",
            })
        },
        move || SharedString::from(labels.color_representation),
        || {},
        move |v| {
            color_mode.set(if v.as_ref() == "hsv" {
                ColorMode::Hsv
            } else {
                ColorMode::Rgb
            });
            show_more.set(true);
        },
    );

    let hex_and_mode_row = view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(mode_picker)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(SPACE_S_NUDGE))
                .child(fluent_text_box(
                    Some(132.0),
                    7,
                    false,
                    None,
                    move || hex_text.get(),
                    move |raw| {
                        hex_text.set(raw.to_owned());
                        if let Some(parsed) = parse_hex(raw) {
                            let (h, s, v) = rgb_to_hsv(parsed);
                            hue.set(h);
                            sat.set(s);
                            val.set(v);
                        }
                    },
                    None,
                ))
                .child(
                    button()
                        .accessibility_label(SharedString::from(labels.more_channels))
                        .size(px(CONTROL_HEIGHT))
                        .rounded(px(CONTROL_CORNER_RADIUS))
                        .items_center()
                        .justify_center()
                        .bg(AdaptiveColor::TRANSPARENT)
                        .transition_colors()
                        .duration(DURATION_FASTER_MS)
                        .ease_bezier(x1, y1, x2, y2)
                        .hover(|s| s.bg(FluentColors::subtle_secondary()))
                        .active(|s| s.bg(FluentColors::subtle_tertiary()))
                        .focus_visible(focus_ring)
                        .on_press(move |_: &()| show_more.update(|m| *m = !*m))
                        .child(animated_chevron_up_down(
                            chevron_angle,
                            FluentColors::text_secondary(),
                        )),
                ),
        );

    let channel_editors = when(
        move || show_more.get(),
        move || {
            let reveal = motion().entering(expander_reveal());
            view()
                .bind_motion(&reveal)
                .child(dynamic(move || match color_mode.get() {
                    ColorMode::Rgb => view()
                        .gap(px(SPACE_S))
                        .child(channel_row(
                            labels.red,
                            move || rgb_parts(current_rgb.get()).0.to_string(),
                            move |raw| {
                                if let Ok(r) = raw.trim().parse::<u8>() {
                                    let (_, g, b) = rgb_parts(current_rgb.get_untracked());
                                    apply_rgb_channels(r, g, b);
                                }
                            },
                        ))
                        .child(channel_row(
                            labels.green,
                            move || rgb_parts(current_rgb.get()).1.to_string(),
                            move |raw| {
                                if let Ok(g) = raw.trim().parse::<u8>() {
                                    let (r, _, b) = rgb_parts(current_rgb.get_untracked());
                                    apply_rgb_channels(r, g, b);
                                }
                            },
                        ))
                        .child(channel_row(
                            labels.blue,
                            move || rgb_parts(current_rgb.get()).2.to_string(),
                            move |raw| {
                                if let Ok(b) = raw.trim().parse::<u8>() {
                                    let (r, g, _) = rgb_parts(current_rgb.get_untracked());
                                    apply_rgb_channels(r, g, b);
                                }
                            },
                        ))
                        .into_element(),
                    ColorMode::Hsv => view()
                        .gap(px(SPACE_S))
                        .child(channel_row(
                            labels.hue,
                            move || (hue.get().round() as i32).to_string(),
                            move |raw| {
                                if let Ok(h) = raw.trim().parse::<f32>()
                                    && h.is_finite()
                                {
                                    let nh = h.clamp(0.0, 359.9);
                                    hue.set(nh);
                                    sync_hex(nh, sat.get_untracked(), val.get_untracked());
                                }
                            },
                        ))
                        .child(channel_row(
                            labels.saturation,
                            move || ((sat.get() * 100.0).round() as i32).to_string(),
                            move |raw| {
                                if let Ok(s) = raw.trim().parse::<f32>()
                                    && s.is_finite()
                                {
                                    let ns = (s / 100.0).clamp(0.0, 1.0);
                                    sat.set(ns);
                                    sync_hex(hue.get_untracked(), ns, val.get_untracked());
                                }
                            },
                        ))
                        .child(channel_row(
                            labels.value,
                            move || ((val.get() * 100.0).round() as i32).to_string(),
                            move |raw| {
                                if let Ok(v) = raw.trim().parse::<f32>()
                                    && v.is_finite()
                                {
                                    let nv = (v / 100.0).clamp(0.0, 1.0);
                                    val.set(nv);
                                    sync_hex(hue.get_untracked(), sat.get_untracked(), nv);
                                }
                            },
                        ))
                        .into_element(),
                }))
        },
    );

    let body = view()
        .w(px(PICKER_WIDTH))
        .gap(px(SPACE_M))
        .child(spectrum_row)
        .child(value_slider)
        .child(hex_and_mode_row)
        .child(channel_editors);

    content_dialog(
        title,
        body,
        fluent_button_stretch(ButtonVariant::Accent, apply_label, false, move || {
            on_apply(current_rgb.get_untracked());
        }),
        fluent_button_stretch(ButtonVariant::Standard, cancel_label, false, on_cancel),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_rgb_roundtrip_and_hex_parsing_work() {
        for color in [
            0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0x005FB8, 0x60CDFF,
        ] {
            let (h, s, v) = rgb_to_hsv(color);
            assert_eq!(hsv_to_u32(h, s, v), color);
        }
        assert_eq!(parse_hex("#005FB8"), Some(0x005FB8));
        assert_eq!(parse_hex("60cdff"), Some(0x60CDFF));
        assert_eq!(parse_hex("#FFF"), None);
        assert_eq!(parse_hex("not-hex"), None);
    }

    #[test]
    fn luminance_and_thumb_geometry_match_winui3() {
        assert!(relative_luma(0xFFFFFF) > 0.99);
        assert!(relative_luma(0x000000) < 0.01);
        assert_eq!(THUMB_SIZE, 22.0);
        assert_eq!(THUMB_INNER_REST_DIAMETER, 10.0);
        assert_eq!(ColorPickerLabels::default(), ColorPickerLabels::en());
        assert_ne!(ColorPickerLabels::zh_cn().red, ColorPickerLabels::en().red);
    }
}
