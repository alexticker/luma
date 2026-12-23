//! Direct2D & DirectWrite content surface renderer for WinUI 3 `MenuFlyout` rows, supporting
//! `Segoe Fluent Icons` glyphs, toggle checkmarks (`\uE73E`), radio bullets (`\uE915`), submenu
//! & split-item chevrons (`\uE974` LTR / `\uE973` RTL), custom SVG paths (filled, even-odd, or
//! stroked), full-color RGBA8 bitmap icons (`BitmapIcon`/`ImageIcon`), dual density
//! (`Compact`/`Comfortable`), Right-to-Left mirroring, and `ScrollViewer` vertical scrolling.

use crate::{
    CheckState, InternalItem, MenuIcon, RgbaIcon, SvgFillRule, SvgIcon,
    layout::{
        CHEVRON_MARGIN_LEFT, ICON_GLYPH_SIZE, ITEM_MARGIN_V, ITEM_PAD_H, MenuLayout,
        PRESENTER_BORDER, SEP_H, SMALL_GLYPH_SIZE, SPLIT_CHEVRON_W, SPLIT_SEP_H, content_top_inset,
        item_left_edge, measure_text,
    },
    svg,
    theme::{MenuPalette, rgba},
};
use std::{collections::HashMap, sync::Arc};
use windows::{
    UI::Composition::CompositionDrawingSurface,
    Win32::{
        Foundation::POINT,
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_BITMAP_OPTIONS_NONE,
                D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND,
                D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_LINE_JOIN_ROUND,
                D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory,
                ID2D1PathGeometry, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
                DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING,
                DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
                DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
        System::WinRT::Composition::ICompositionDrawingSurfaceInterop,
    },
};
use windows_core::{Interface, PCWSTR, Result, w};
use windows_numerics::Matrix3x2;

const MAX_SVG_CACHE_ENTRIES: usize = 256;
const MAX_DY_CACHE_ENTRIES: usize = 256;
const MAX_RGBA_CACHE_ENTRIES: usize = 64;
const GLYPH_CHECKMARK: &str = "\u{E73E}";
const GLYPH_RADIO_BULLET: &str = "\u{E915}";
const GLYPH_CHEVRON_LTR: &str = "\u{E974}";
const GLYPH_CHEVRON_RTL: &str = "\u{E973}";

type RgbaBitmapCache = HashMap<(u32, u32, u64), (Arc<[u8]>, ID2D1Bitmap1)>;

struct ResolvedSvg {
    geom: ID2D1PathGeometry,
    viewbox: Option<f32>,
    stroke_width: Option<f32>,
}

struct FrameBrushes {
    primary: ID2D1SolidColorBrush,
    secondary: ID2D1SolidColorBrush,
    disabled: ID2D1SolidColorBrush,
    accent: ID2D1SolidColorBrush,
    separator: ID2D1SolidColorBrush,
}

impl FrameBrushes {
    unsafe fn create(dc: &ID2D1DeviceContext, p: &MenuPalette) -> Result<Self> {
        unsafe {
            Ok(Self {
                primary: dc.CreateSolidColorBrush(&p.text_primary, None)?,
                secondary: dc.CreateSolidColorBrush(&p.text_secondary, None)?,
                disabled: dc.CreateSolidColorBrush(&p.text_disabled, None)?,
                accent: dc.CreateSolidColorBrush(&p.accent, None)?,
                separator: dc.CreateSolidColorBrush(&p.separator, None)?,
            })
        }
    }
}

pub(crate) struct MenuRenderer {
    d2d_factory: ID2D1Factory,
    stroke_style: Option<ID2D1StrokeStyle>,
    pub(crate) dwrite: IDWriteFactory,
    pub(crate) body: IDWriteTextFormat,
    body_rtl: IDWriteTextFormat,
    pub(crate) accel: IDWriteTextFormat,
    accel_rtl: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    small_icon: IDWriteTextFormat,
    body_dy: f32,
    accel_dy: f32,
    svg_cache: HashMap<(String, SvgFillRule), ID2D1PathGeometry>,
    dy_cache: HashMap<(String, u32, u32), f32>,
    rgba_cache: RgbaBitmapCache,
    /// Reusable `(0, 0)`-origin Direct2D scratch bitmap keyed by `(pw, ph, scale.to_bits())` so
    /// DirectWrite rasterizes identically across atlas tile offsets without per-frame reallocation.
    scratch: Option<(ID2D1Bitmap1, u32, u32, u32)>,
}

impl MenuRenderer {
    pub(crate) fn create(d2d_factory: ID2D1Factory) -> Result<Self> {
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let text_family =
            resolve_font_family(&dwrite, &[w!("Segoe UI Variable Text"), w!("Segoe UI")]);
        let icon_family = resolve_font_family(
            &dwrite,
            &[w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")],
        );

        let body = make_fmt(
            &dwrite,
            text_family,
            14.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            false,
        )?;
        let body_rtl = make_fmt(
            &dwrite,
            text_family,
            14.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
            true,
        )?;
        for fmt in [&body, &body_rtl] {
            unsafe {
                let ellipsis = dwrite.CreateEllipsisTrimmingSign(fmt)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                fmt.SetTrimming(&trimming, Some(&ellipsis))?;
            }
        }
        let accel = make_fmt(
            &dwrite,
            text_family,
            12.0,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            false,
        )?;
        let accel_rtl = make_fmt(
            &dwrite,
            text_family,
            12.0,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
            true,
        )?;
        let icon = make_fmt(
            &dwrite,
            icon_family,
            ICON_GLYPH_SIZE,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        let small_icon = make_fmt(
            &dwrite,
            icon_family,
            SMALL_GLYPH_SIZE,
            DWRITE_TEXT_ALIGNMENT_CENTER,
            false,
        )?;
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        let stroke_style = unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None) }.ok();

        Ok(Self {
            d2d_factory,
            stroke_style,
            body,
            body_rtl,
            accel,
            accel_rtl,
            icon,
            small_icon,
            body_dy: -0.5,
            accel_dy: -0.5,
            dwrite,
            svg_cache: HashMap::new(),
            dy_cache: HashMap::new(),
            rgba_cache: HashMap::new(),
            scratch: None,
        })
    }

    /// Drops D2D device-dependent cached resources (must be called after GPU device recovery).
    pub(crate) fn reset_device_resources(&mut self) {
        self.scratch = None;
        self.rgba_cache.clear();
    }

    fn get_or_build_svg(&mut self, svg_icon: &SvgIcon) -> Option<ID2D1PathGeometry> {
        let key = (svg_icon.data.clone(), svg_icon.fill_rule);
        if let Some(g) = self.svg_cache.get(&key) {
            return Some(g.clone());
        }
        let built =
            svg::build_geometry(&self.d2d_factory, &svg_icon.data, svg_icon.fill_rule).ok()?;
        if self.svg_cache.len() >= MAX_SVG_CACHE_ENTRIES {
            self.svg_cache.clear();
        }
        self.svg_cache.insert(key, built.clone());
        Some(built)
    }

    pub(crate) fn draw(
        &mut self,
        surf: &CompositionDrawingSurface,
        params: &DrawParams<'_>,
    ) -> Result<()> {
        let mut resolved_svgs: Vec<Option<ResolvedSvg>> = Vec::with_capacity(params.items.len());
        for item in params.items {
            let icon_ref = match item {
                InternalItem::Action { icon, .. }
                | InternalItem::Submenu { icon, .. }
                | InternalItem::Split { icon, .. } => icon.as_ref(),
                InternalItem::Separator => None,
            };
            let entry = match icon_ref {
                Some(MenuIcon::Svg(spec)) => self.get_or_build_svg(spec).map(|geom| ResolvedSvg {
                    geom,
                    viewbox: spec.viewbox,
                    stroke_width: spec.stroke_width,
                }),
                _ => None,
            };
            resolved_svgs.push(entry);
        }

        let palette = MenuPalette::for_mode(params.dark, params.high_contrast);
        let dpi = 96.0 * params.scale;
        let w = params.dip_w;
        let pw = params.card_pw.max(1) as u32;
        let ph = params.card_ph.max(1) as u32;
        let viewport_dip_h = ph as f32 / params.scale.max(0.5);
        let item_h = params.layout.item_h;
        let left_edge = item_left_edge();
        let icon_off = params.layout.icon_leading_offset();
        let text_off = params.layout.text_leading_offset();
        let rtl = params.rtl;
        let body_fmt = if rtl { &self.body_rtl } else { &self.body };
        let accel_fmt = if rtl { &self.accel_rtl } else { &self.accel };
        let chevron_glyph = if rtl {
            GLYPH_CHEVRON_RTL
        } else {
            GLYPH_CHEVRON_LTR
        };

        let interop: ICompositionDrawingSurfaceInterop = surf.cast()?;
        let mut off = POINT::default();
        let dc: ID2D1DeviceContext = unsafe { interop.BeginDraw(None, &mut off)? };
        let orig_target = unsafe { dc.GetTarget().ok() };
        let scale_bits = params.scale.to_bits();

        let draw_res = (|| -> Result<()> {
            unsafe {
                let scratch = match &self.scratch {
                    Some((bmp, cw, ch, cs)) if *cw == pw && *ch == ph && *cs == scale_bits => {
                        bmp.clone()
                    }
                    _ => {
                        let bmp_props = D2D1_BITMAP_PROPERTIES1 {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: dpi,
                            dpiY: dpi,
                            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                            colorContext: std::mem::ManuallyDrop::new(None),
                        };
                        let bmp = dc.CreateBitmap(
                            D2D_SIZE_U {
                                width: pw,
                                height: ph,
                            },
                            None,
                            0,
                            &bmp_props,
                        )?;
                        self.scratch = Some((bmp.clone(), pw, ph, scale_bits));
                        bmp
                    }
                };
                let brushes = FrameBrushes::create(&dc, &palette)?;

                dc.SetTarget(&scratch);
                dc.SetDpi(dpi, dpi);
                dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                dc.SetTransform(&Matrix3x2::identity());
                dc.Clear(Some(&rgba(0, 0, 0, 0.0)));

                let mut y = content_top_inset() - params.scroll_y;
                for (item_idx, item) in params.items.iter().enumerate() {
                    match item {
                        InternalItem::Separator => {
                            if y + SEP_H >= 0.0 && y <= viewport_dip_h {
                                let sep_h = (1.0 * params.scale).round().max(1.0) / params.scale;
                                let sep_y = ((y + (SEP_H - sep_h) * 0.5) * params.scale).round()
                                    / params.scale;
                                dc.FillRectangle(
                                    &rect_f(
                                        PRESENTER_BORDER,
                                        sep_y,
                                        (w - PRESENTER_BORDER * 2.0).max(0.0),
                                        sep_h,
                                    ),
                                    &brushes.separator,
                                );
                            }
                            y += SEP_H;
                        }
                        InternalItem::Action {
                            label,
                            icon,
                            shortcut,
                            check,
                            enabled,
                            accent,
                            ..
                        } => {
                            let item_top = y + ITEM_MARGIN_V;
                            if item_top + item_h >= 0.0 && item_top <= viewport_dip_h {
                                let ir = rect_f(
                                    left_edge,
                                    item_top,
                                    (w - left_edge * 2.0).max(0.0),
                                    item_h,
                                );
                                let fg = if *enabled {
                                    &brushes.primary
                                } else {
                                    &brushes.disabled
                                };
                                let secondary_fg = if *enabled {
                                    &brushes.secondary
                                } else {
                                    &brushes.disabled
                                };
                                let accent_fg = if *enabled && *accent {
                                    &brushes.accent
                                } else {
                                    fg
                                };

                                let check_glyph = match check {
                                    CheckState::Checked => Some(GLYPH_CHECKMARK),
                                    CheckState::RadioSelected => Some(GLYPH_RADIO_BULLET),
                                    _ => None,
                                };
                                if let Some(glyph) = check_glyph {
                                    let c_brush = if *enabled && *accent && icon.is_none() {
                                        &brushes.accent
                                    } else {
                                        secondary_fg
                                    };
                                    let dy = optical_center_dy_cached(
                                        &mut self.dy_cache,
                                        &self.dwrite,
                                        &self.small_icon,
                                        glyph,
                                        SMALL_GLYPH_SIZE,
                                        item_h,
                                    );
                                    let cx = if rtl {
                                        ir.right - ITEM_PAD_H - SMALL_GLYPH_SIZE
                                    } else {
                                        ir.left + ITEM_PAD_H
                                    };
                                    draw_str(
                                        &dc,
                                        &self.small_icon,
                                        glyph,
                                        rect_f(cx, item_top + dy, SMALL_GLYPH_SIZE, item_h),
                                        c_brush,
                                        false,
                                    );
                                }

                                let ix = if rtl {
                                    ir.right - ITEM_PAD_H - icon_off - ICON_GLYPH_SIZE
                                } else {
                                    ir.left + ITEM_PAD_H + icon_off
                                };
                                draw_leading_icon(
                                    &dc,
                                    &self.dwrite,
                                    &mut self.dy_cache,
                                    &mut self.rgba_cache,
                                    &self.icon,
                                    self.stroke_style.as_ref(),
                                    resolved_svgs[item_idx].as_ref(),
                                    icon.as_ref(),
                                    ix,
                                    item_top,
                                    item_h,
                                    accent_fg,
                                    *enabled,
                                );

                                let avail_sc =
                                    (ir.right - ir.left - ITEM_PAD_H * 2.0 - text_off).max(0.0);
                                let sc_w = shortcut.as_deref().map_or(0.0, |s| {
                                    (measure_text(&self.dwrite, accel_fmt, s) + CHEVRON_MARGIN_LEFT)
                                        .min(avail_sc)
                                });
                                let (text_x, text_w, sc_x) = if rtl {
                                    let tx = ir.left + ITEM_PAD_H + sc_w;
                                    let tw = (ir.right - ITEM_PAD_H - text_off - tx).max(0.0);
                                    (tx, tw, ir.left + ITEM_PAD_H)
                                } else {
                                    let tx = ir.left + ITEM_PAD_H + text_off;
                                    let tw = (ir.right - ITEM_PAD_H - sc_w - tx).max(0.0);
                                    (tx, tw, ir.right - ITEM_PAD_H - sc_w)
                                };
                                draw_str(
                                    &dc,
                                    body_fmt,
                                    label,
                                    rect_f(text_x, item_top + self.body_dy, text_w, item_h),
                                    fg,
                                    true,
                                );
                                if let Some(sc) = shortcut {
                                    draw_str(
                                        &dc,
                                        accel_fmt,
                                        sc,
                                        rect_f(sc_x, item_top + self.accel_dy, sc_w, item_h),
                                        secondary_fg,
                                        true,
                                    );
                                }
                            }
                            y += item_h + ITEM_MARGIN_V * 2.0;
                        }
                        InternalItem::Submenu {
                            label,
                            icon,
                            enabled,
                            accent,
                            ..
                        } => {
                            let item_top = y + ITEM_MARGIN_V;
                            if item_top + item_h >= 0.0 && item_top <= viewport_dip_h {
                                let ir = rect_f(
                                    left_edge,
                                    item_top,
                                    (w - left_edge * 2.0).max(0.0),
                                    item_h,
                                );
                                let fg = if *enabled {
                                    &brushes.primary
                                } else {
                                    &brushes.disabled
                                };
                                let chevron_fg = if *enabled {
                                    &brushes.secondary
                                } else {
                                    &brushes.disabled
                                };
                                let icon_fg = if *enabled && *accent {
                                    &brushes.accent
                                } else {
                                    fg
                                };

                                let ix = if rtl {
                                    ir.right - ITEM_PAD_H - icon_off - ICON_GLYPH_SIZE
                                } else {
                                    ir.left + ITEM_PAD_H + icon_off
                                };
                                draw_leading_icon(
                                    &dc,
                                    &self.dwrite,
                                    &mut self.dy_cache,
                                    &mut self.rgba_cache,
                                    &self.icon,
                                    self.stroke_style.as_ref(),
                                    resolved_svgs[item_idx].as_ref(),
                                    icon.as_ref(),
                                    ix,
                                    item_top,
                                    item_h,
                                    icon_fg,
                                    *enabled,
                                );

                                let reserve = CHEVRON_MARGIN_LEFT + SMALL_GLYPH_SIZE;
                                let (text_x, text_w, chev_x) = if rtl {
                                    let tx = ir.left + ITEM_PAD_H + reserve;
                                    let tw = (ir.right - ITEM_PAD_H - text_off - tx).max(0.0);
                                    (tx, tw, ir.left + ITEM_PAD_H)
                                } else {
                                    let tx = ir.left + ITEM_PAD_H + text_off;
                                    let tw = (ir.right - ITEM_PAD_H - reserve - tx).max(0.0);
                                    (tx, tw, ir.right - ITEM_PAD_H - SMALL_GLYPH_SIZE)
                                };
                                draw_str(
                                    &dc,
                                    body_fmt,
                                    label,
                                    rect_f(text_x, item_top + self.body_dy, text_w, item_h),
                                    fg,
                                    true,
                                );

                                let chevron_dy = optical_center_dy_cached(
                                    &mut self.dy_cache,
                                    &self.dwrite,
                                    &self.small_icon,
                                    chevron_glyph,
                                    SMALL_GLYPH_SIZE,
                                    item_h,
                                );
                                draw_str(
                                    &dc,
                                    &self.small_icon,
                                    chevron_glyph,
                                    rect_f(chev_x, item_top + chevron_dy, SMALL_GLYPH_SIZE, item_h),
                                    chevron_fg,
                                    false,
                                );
                            }
                            y += item_h + ITEM_MARGIN_V * 2.0;
                        }
                        InternalItem::Split {
                            label,
                            icon,
                            enabled,
                            accent,
                            ..
                        } => {
                            let item_top = y + ITEM_MARGIN_V;
                            if item_top + item_h >= 0.0 && item_top <= viewport_dip_h {
                                let ir = rect_f(
                                    left_edge,
                                    item_top,
                                    (w - left_edge * 2.0).max(0.0),
                                    item_h,
                                );
                                let fg = if *enabled {
                                    &brushes.primary
                                } else {
                                    &brushes.disabled
                                };
                                let chevron_fg = if *enabled {
                                    &brushes.secondary
                                } else {
                                    &brushes.disabled
                                };
                                let icon_fg = if *enabled && *accent {
                                    &brushes.accent
                                } else {
                                    fg
                                };

                                let ix = if rtl {
                                    ir.right - ITEM_PAD_H - icon_off - ICON_GLYPH_SIZE
                                } else {
                                    ir.left + ITEM_PAD_H + icon_off
                                };
                                draw_leading_icon(
                                    &dc,
                                    &self.dwrite,
                                    &mut self.dy_cache,
                                    &mut self.rgba_cache,
                                    &self.icon,
                                    self.stroke_style.as_ref(),
                                    resolved_svgs[item_idx].as_ref(),
                                    icon.as_ref(),
                                    ix,
                                    item_top,
                                    item_h,
                                    icon_fg,
                                    *enabled,
                                );

                                let sep_w = (1.0 * params.scale).round().max(1.0) / params.scale;
                                let sep_y = item_top + (item_h - SPLIT_SEP_H) * 0.5;
                                let (text_x, text_w, sep_x, chev_x) = if rtl {
                                    let sx = ((ir.left + SPLIT_CHEVRON_W) * params.scale).round()
                                        / params.scale;
                                    let tx = sx + sep_w + 8.0;
                                    let tw = (ir.right - ITEM_PAD_H - text_off - tx).max(0.0);
                                    let cx = ir.left + (SPLIT_CHEVRON_W - SMALL_GLYPH_SIZE) * 0.5;
                                    (tx, tw, sx, cx)
                                } else {
                                    let sx = ((ir.right - SPLIT_CHEVRON_W - sep_w) * params.scale)
                                        .round()
                                        / params.scale;
                                    let tx = ir.left + ITEM_PAD_H + text_off;
                                    let tw = (sx - 8.0 - tx).max(0.0);
                                    let cx = ir.right - SPLIT_CHEVRON_W
                                        + (SPLIT_CHEVRON_W - SMALL_GLYPH_SIZE) * 0.5;
                                    (tx, tw, sx, cx)
                                };

                                draw_str(
                                    &dc,
                                    body_fmt,
                                    label,
                                    rect_f(text_x, item_top + self.body_dy, text_w, item_h),
                                    fg,
                                    true,
                                );
                                dc.FillRectangle(
                                    &rect_f(sep_x, sep_y, sep_w, SPLIT_SEP_H),
                                    &brushes.separator,
                                );
                                let chevron_dy = optical_center_dy_cached(
                                    &mut self.dy_cache,
                                    &self.dwrite,
                                    &self.small_icon,
                                    chevron_glyph,
                                    SMALL_GLYPH_SIZE,
                                    item_h,
                                );
                                draw_str(
                                    &dc,
                                    &self.small_icon,
                                    chevron_glyph,
                                    rect_f(chev_x, item_top + chevron_dy, SMALL_GLYPH_SIZE, item_h),
                                    chevron_fg,
                                    false,
                                );
                            }
                            y += item_h + ITEM_MARGIN_V * 2.0;
                        }
                    }
                }

                // Subtle WinUI 3 vertical scroll thumb when content exceeds viewport height.
                if params.max_scroll_y > 0.5 && params.layout.dip_h > viewport_dip_h {
                    let track_pad = 6.0;
                    let track_h = (viewport_dip_h - track_pad * 2.0).max(12.0);
                    let thumb_h =
                        (track_h * (viewport_dip_h / params.layout.dip_h)).clamp(24.0, track_h);
                    let ratio = (params.scroll_y / params.max_scroll_y).clamp(0.0, 1.0);
                    let thumb_y = track_pad + (track_h - thumb_h) * ratio;
                    let thumb_w = 2.5;
                    let thumb_x = if rtl {
                        PRESENTER_BORDER + 2.0
                    } else {
                        (w - PRESENTER_BORDER - thumb_w - 2.0).max(0.0)
                    };
                    let mut thumb_color = palette.text_secondary;
                    thumb_color.a *= 0.55;
                    if let Ok(b) = dc.CreateSolidColorBrush(&thumb_color, None) {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: rect_f(thumb_x, thumb_y, thumb_w, thumb_h),
                            radiusX: thumb_w * 0.5,
                            radiusY: thumb_w * 0.5,
                        };
                        dc.FillRoundedRectangle(&rr, &b);
                    }
                }

                // Blit the exact `(0, 0)`-rendered bitmap 1:1 into the Composition atlas tile.
                dc.SetTarget(orig_target.as_ref());
                dc.SetDpi(96.0, 96.0);
                dc.SetTransform(&Matrix3x2::identity());
                dc.Clear(Some(&rgba(0, 0, 0, 0.0)));
                let dst = D2D_RECT_F {
                    left: off.x as f32,
                    top: off.y as f32,
                    right: (off.x + pw as i32) as f32,
                    bottom: (off.y + ph as i32) as f32,
                };
                ID2D1RenderTarget::DrawBitmap(
                    &dc,
                    &scratch,
                    Some(&dst),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    None,
                );
            }
            Ok(())
        })();
        if draw_res.is_err() {
            unsafe {
                dc.SetTarget(orig_target.as_ref());
            }
            self.scratch = None;
            self.rgba_cache.clear();
        }
        unsafe { interop.EndDraw()? };
        draw_res
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_leading_icon(
    dc: &ID2D1DeviceContext,
    dwrite: &IDWriteFactory,
    dy_cache: &mut HashMap<(String, u32, u32), f32>,
    rgba_cache: &mut RgbaBitmapCache,
    icon_fmt: &IDWriteTextFormat,
    stroke_style: Option<&ID2D1StrokeStyle>,
    resolved_svg: Option<&ResolvedSvg>,
    icon: Option<&MenuIcon>,
    ix: f32,
    item_top: f32,
    item_h: f32,
    brush: &ID2D1SolidColorBrush,
    enabled: bool,
) {
    if let Some(svg) = resolved_svg {
        let iy = item_top + (item_h - ICON_GLYPH_SIZE) * 0.5;
        let xf = match svg.viewbox {
            Some(vb) => {
                let sc = ICON_GLYPH_SIZE / vb.max(1.0);
                Some(Matrix3x2 {
                    M11: sc,
                    M12: 0.0,
                    M21: 0.0,
                    M22: sc,
                    M31: ix,
                    M32: iy,
                })
            }
            None => unsafe { svg.geom.GetBounds(None) }.ok().and_then(|b| {
                let pad = svg.stroke_width.unwrap_or(0.0) * 0.5;
                let left = b.left - pad;
                let top = b.top - pad;
                let bw = (b.right + pad) - left;
                let bh = (b.bottom + pad) - top;
                if !bw.is_finite() || !bh.is_finite() || bw <= 1e-3 || bh <= 1e-3 {
                    return None;
                }
                let sc = ICON_GLYPH_SIZE / bw.max(bh);
                Some(Matrix3x2 {
                    M11: sc,
                    M12: 0.0,
                    M21: 0.0,
                    M22: sc,
                    M31: ix + (ICON_GLYPH_SIZE - bw * sc) * 0.5 - left * sc,
                    M32: iy + (ICON_GLYPH_SIZE - bh * sc) * 0.5 - top * sc,
                })
            }),
        };
        if let Some(xf) = xf {
            unsafe {
                dc.SetTransform(&xf);
                if let Some(sw) = svg.stroke_width {
                    dc.DrawGeometry(&svg.geom, brush, sw, stroke_style);
                } else {
                    dc.FillGeometry(&svg.geom, brush, None);
                }
                dc.SetTransform(&Matrix3x2::identity());
            }
        }
    } else if let Some(MenuIcon::Rgba(rgba_icon)) = icon {
        unsafe { draw_rgba_icon(dc, rgba_cache, rgba_icon, ix, item_top, item_h, enabled) };
    } else if let Some(MenuIcon::Glyph(glyph)) = icon {
        let icon_dy =
            optical_center_dy_cached(dy_cache, dwrite, icon_fmt, glyph, ICON_GLYPH_SIZE, item_h);
        draw_str(
            dc,
            icon_fmt,
            glyph,
            rect_f(ix, item_top + icon_dy, ICON_GLYPH_SIZE, item_h),
            brush,
            false,
        );
    }
}

unsafe fn draw_rgba_icon(
    dc: &ID2D1DeviceContext,
    rgba_cache: &mut RgbaBitmapCache,
    icon: &RgbaIcon,
    ix: f32,
    item_top: f32,
    item_h: f32,
    enabled: bool,
) {
    let key = (icon.width, icon.height, icon.hash);
    let bmp = if let Some((cached_pixels, cached_bmp)) = rgba_cache.get(&key)
        && (Arc::ptr_eq(cached_pixels, &icon.pixels) || *cached_pixels == icon.pixels)
    {
        cached_bmp.clone()
    } else {
        let mut bgra = Vec::with_capacity(icon.pixels.len());
        for px in icon.pixels.as_chunks::<4>().0 {
            let a = u16::from(px[3]);
            let r = ((u16::from(px[0]) * a + 127) / 255) as u8;
            let g = ((u16::from(px[1]) * a + 127) / 255) as u8;
            let b = ((u16::from(px[2]) * a + 127) / 255) as u8;
            bgra.extend_from_slice(&[b, g, r, px[3]]);
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        let pitch = icon.width.saturating_mul(4);
        let Ok(built) = (unsafe {
            dc.CreateBitmap(
                D2D_SIZE_U {
                    width: icon.width,
                    height: icon.height,
                },
                Some(bgra.as_ptr().cast()),
                pitch,
                &props,
            )
        }) else {
            return;
        };
        if rgba_cache.len() >= MAX_RGBA_CACHE_ENTRIES {
            rgba_cache.clear();
        }
        rgba_cache.insert(key, (Arc::clone(&icon.pixels), built.clone()));
        built
    };

    let (bw, bh) = (icon.width as f32, icon.height as f32);
    let sc = ICON_GLYPH_SIZE / bw.max(bh);
    let dw = bw * sc;
    let dh = bh * sc;
    let dx = ix + (ICON_GLYPH_SIZE - dw) * 0.5;
    let dy = item_top + (item_h - dh) * 0.5;
    let dst = rect_f(dx, dy, dw, dh);
    let opacity = if enabled { 1.0 } else { 0.4 };
    unsafe {
        ID2D1RenderTarget::DrawBitmap(
            dc,
            &bmp,
            Some(&dst),
            opacity,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            None,
        );
    }
}

pub(crate) struct DrawParams<'a> {
    pub(crate) items: &'a [InternalItem],
    pub(crate) layout: &'a MenuLayout,
    pub(crate) dip_w: f32,
    pub(crate) card_pw: i32,
    pub(crate) card_ph: i32,
    pub(crate) scroll_y: f32,
    pub(crate) max_scroll_y: f32,
    pub(crate) scale: f32,
    pub(crate) dark: bool,
    pub(crate) high_contrast: bool,
    pub(crate) rtl: bool,
}

fn make_fmt(
    dw: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    align: DWRITE_TEXT_ALIGNMENT,
    rtl: bool,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let fmt = dw.CreateTextFormat(
            family,
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!(""),
        )?;
        fmt.SetTextAlignment(align)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        if rtl {
            fmt.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
        }
        Ok(fmt)
    }
}

fn resolve_font_family(dw: &IDWriteFactory, candidates: &[PCWSTR]) -> PCWSTR {
    let mut coll: Option<IDWriteFontCollection> = None;
    if unsafe { dw.GetSystemFontCollection(&mut coll, false) }.is_ok()
        && let Some(coll) = coll
    {
        for &cand in candidates {
            let mut idx = 0u32;
            let mut exists = windows_core::BOOL::from(false);
            if unsafe { coll.FindFamilyName(cand, &mut idx, &mut exists) }.is_ok()
                && exists.as_bool()
            {
                return cand;
            }
        }
    }
    *candidates.last().unwrap_or(&w!("Segoe UI"))
}

fn rect_f(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

fn optical_center_dy_cached(
    cache: &mut HashMap<(String, u32, u32), f32>,
    dw: &IDWriteFactory,
    fmt: &IDWriteTextFormat,
    sample: &str,
    box_w: f32,
    box_h: f32,
) -> f32 {
    let key = (sample.to_owned(), box_w.to_bits(), box_h.to_bits());
    if let Some(&dy) = cache.get(&key) {
        return dy;
    }
    let wide: Vec<u16> = sample.encode_utf16().collect();
    let dy = (|| -> Option<f32> {
        let layout = unsafe { dw.CreateTextLayout(&wide, fmt, box_w, box_h) }.ok()?;
        let oh = unsafe { layout.GetOverhangMetrics() }.ok()?;
        let dy = (oh.top - oh.bottom) * 0.5;
        dy.is_finite().then(|| dy.clamp(-4.0, 4.0))
    })()
    .unwrap_or(0.0);
    if cache.len() >= MAX_DY_CACHE_ENTRIES {
        cache.clear();
    }
    cache.insert(key, dy);
    dy
}

fn draw_str(
    dc: &ID2D1DeviceContext,
    fmt: &IDWriteTextFormat,
    text: &str,
    rect: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
    clip: bool,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let opts = if clip {
        D2D1_DRAW_TEXT_OPTIONS_CLIP
    } else {
        D2D1_DRAW_TEXT_OPTIONS_NONE
    };
    unsafe {
        dc.DrawText(
            &wide,
            fmt,
            &rect,
            brush,
            opts,
            DWRITE_MEASURING_MODE_NATURAL,
        )
    };
}
