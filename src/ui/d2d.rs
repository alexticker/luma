use crate::theme::ThemePalette;
use std::f32::consts::TAU;
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory,
    ID2D1DCRenderTarget, ID2D1Factory, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SRCCOPY, SelectObject,
};
use windows::Win32::UI::Controls::MARGINS;
use windows_core::{BOOL, w};
use windows_numerics::Vector2;

/// Applies native Windows 11 rounded corners, dark/light frame, and Acrylic (`acrylic=true`) or Mica (`acrylic=false`).
pub fn apply_win11_backdrop(hwnd: HWND, is_dark: bool, acrylic: bool) {
    unsafe {
        let dark_val = BOOL::from(is_dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const _ as *const _,
            size_of::<BOOL>() as u32,
        );

        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        // 2 = DWMSBT_MAINWINDOW (Mica), 3 = DWMSBT_TRANSIENTWINDOW (Acrylic)
        let backdrop = DWM_SYSTEMBACKDROP_TYPE(if acrylic { 3 } else { 2 });
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const _,
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );

        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

/// Reusable 32bpp premultiplied offscreen DIB + Direct2D DC RenderTarget for flicker-free glass rendering.
pub struct D2dCanvas {
    #[allow(dead_code)]
    pub factory: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub rt: ID2D1DCRenderTarget,
    pub round_stroke: ID2D1StrokeStyle,
    mem_dc: HDC,
    bitmap: Option<HBITMAP>,
    old_obj: Option<HGDIOBJ>,
    width: i32,
    height: i32,
}

impl D2dCanvas {
    pub fn new() -> windows_core::Result<Self> {
        unsafe {
            let factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = factory.CreateDCRenderTarget(&rt_props)?;
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            // Grayscale antialiasing avoids dark fringes on translucent Acrylic/Mica surfaces
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                ..Default::default()
            };
            let round_stroke = factory.CreateStrokeStyle(&stroke_props, None)?;
            let mem_dc = CreateCompatibleDC(None);

            Ok(Self {
                factory,
                dwrite,
                rt,
                round_stroke,
                mem_dc,
                bitmap: None,
                old_obj: None,
                width: 0,
                height: 0,
            })
        }
    }

    pub fn ensure_size(&mut self, width: i32, height: i32) -> bool {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h && self.bitmap.is_some() {
            return true;
        }
        self.release_bitmap();

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        unsafe {
            if let Ok(bm) =
                CreateDIBSection(Some(self.mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                let old = SelectObject(self.mem_dc, bm.into());
                self.bitmap = Some(bm);
                self.old_obj = Some(old);
                self.width = w;
                self.height = h;
                return true;
            }
        }
        false
    }

    /// Executes `draw_fn` using Direct2D in DIPs (auto-scaled to `dpi`) and blits to `dst_hdc`.
    pub fn render<F>(&mut self, dst_hdc: HDC, px_w: i32, px_h: i32, dpi: u32, draw_fn: F)
    where
        F: FnOnce(&ID2D1DCRenderTarget, &IDWriteFactory, &ID2D1StrokeStyle, f32, f32),
    {
        if !self.ensure_size(px_w, px_h) {
            return;
        }
        let scale = (dpi.max(96) as f32) / 96.0;
        let dip_w = px_w as f32 / scale;
        let dip_h = px_h as f32 / scale;

        let rc = RECT {
            left: 0,
            top: 0,
            right: px_w,
            bottom: px_h,
        };
        unsafe {
            self.rt.SetDpi(dpi.max(96) as f32, dpi.max(96) as f32);
            if self.rt.BindDC(self.mem_dc, &rc).is_ok() {
                self.rt.BeginDraw();
                self.rt.Clear(Some(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }));
                draw_fn(&self.rt, &self.dwrite, &self.round_stroke, dip_w, dip_h);
                let _ = self.rt.EndDraw(None, None);

                let _ = BitBlt(dst_hdc, 0, 0, px_w, px_h, Some(self.mem_dc), 0, 0, SRCCOPY);
            }
        }
    }

    pub fn release_bitmap(&mut self) {
        unsafe {
            if let Some(old) = self.old_obj.take() {
                SelectObject(self.mem_dc, old);
            }
            if let Some(bm) = self.bitmap.take() {
                let _ = DeleteObject(bm.into());
            }
        }
        self.width = 0;
        self.height = 0;
    }
}

impl Drop for D2dCanvas {
    fn drop(&mut self) {
        self.release_bitmap();
        unsafe {
            if !self.mem_dc.is_invalid() {
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

// =========================================================================
// Fluent Geometry & Drawing Primitives
// =========================================================================

#[inline]
pub fn rect_f(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

#[inline]
pub fn hit_test(r: D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

pub fn make_text_format(
    dwrite: &IDWriteFactory,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    unsafe {
        let fmt = dwrite
            .CreateTextFormat(
                w!("Microsoft YaHei UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-CN"),
            )
            .ok()?;
        let _ = fmt.SetTextAlignment(align);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        Some(fmt)
    }
}

pub fn draw_text(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    text: &str,
    rect: D2D_RECT_F,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    color: D2D1_COLOR_F,
    align: DWRITE_TEXT_ALIGNMENT,
) {
    draw_text_aligned(
        rt,
        dwrite,
        text,
        rect,
        size,
        weight,
        color,
        align,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_aligned(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    text: &str,
    rect: D2D_RECT_F,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    color: D2D1_COLOR_F,
    align: DWRITE_TEXT_ALIGNMENT,
    valign: DWRITE_PARAGRAPH_ALIGNMENT,
) {
    let Some(fmt) = make_text_format(dwrite, size, weight, align) else {
        return;
    };
    unsafe {
        let _ = fmt.SetParagraphAlignment(valign);
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        rt.DrawText(
            &wide,
            &fmt,
            &rect,
            &brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

pub fn fill_rounded_rect(
    rt: &ID2D1DCRenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            let rr = D2D1_ROUNDED_RECT {
                rect,
                radiusX: radius,
                radiusY: radius,
            };
            rt.FillRoundedRectangle(&rr, &brush);
        }
    }
}

pub fn stroke_rounded_rect(
    rt: &ID2D1DCRenderTarget,
    rect: D2D_RECT_F,
    radius: f32,
    width: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            let rr = D2D1_ROUNDED_RECT {
                rect,
                radiusX: radius,
                radiusY: radius,
            };
            rt.DrawRoundedRectangle(&rr, &brush, width, None);
        }
    }
}

/// Draws a Windows 11 Quick-Settings-style Fluent slider with hover/pressed thumb morphing.
#[allow(clippy::too_many_arguments)]
pub fn draw_fluent_slider(
    rt: &ID2D1DCRenderTarget,
    track_rect: D2D_RECT_F,
    value_0_100: u32,
    hovered: bool,
    dragging: bool,
    pal: &ThemePalette,
    fill_color_override: Option<D2D1_COLOR_F>,
) {
    let frac = (value_0_100.min(100) as f32) / 100.0;
    let cy = (track_rect.top + track_rect.bottom) * 0.5;
    let track_h = 4.0f32;
    let left = track_rect.left;
    let right = track_rect.right;
    let width = (right - left).max(1.0);
    let thumb_x = left + width * frac;

    let accent = fill_color_override.unwrap_or(pal.accent);

    // Background track
    let bg_r = D2D_RECT_F {
        left,
        top: cy - track_h * 0.5,
        right,
        bottom: cy + track_h * 0.5,
    };
    fill_rounded_rect(rt, bg_r, track_h * 0.5, pal.slider_track);

    // Active filled progress
    if thumb_x > left + 1.0 {
        let fg_r = D2D_RECT_F {
            left,
            top: cy - track_h * 0.5,
            right: thumb_x,
            bottom: cy + track_h * 0.5,
        };
        fill_rounded_rect(rt, fg_r, track_h * 0.5, accent);
    }

    // Subtle shadow/halo + Win11 double-ring thumb (outer 9.5px radius, inner morphs 5.2 -> 6.4 -> 4.3px)
    let outer_r = 9.5f32;
    let inner_r = if dragging {
        4.3
    } else if hovered {
        6.5
    } else {
        5.2
    };

    unsafe {
        // Soft shadow ring
        let shadow_col = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: if pal.is_dark { 0.36 } else { 0.16 },
        };
        if let Ok(sb) = rt.CreateSolidColorBrush(&shadow_col, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 {
                        x: thumb_x,
                        y: cy + 1.0,
                    },
                    radiusX: outer_r + 0.5,
                    radiusY: outer_r + 0.5,
                },
                &sb,
            );
        }
        // Outer thumb shell
        if let Ok(ob) = rt.CreateSolidColorBrush(&pal.thumb_outer, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: thumb_x, y: cy },
                    radiusX: outer_r,
                    radiusY: outer_r,
                },
                &ob,
            );
        }
        // Subtle border around thumb
        if let Ok(bb) = rt.CreateSolidColorBrush(&pal.card_border, None) {
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: thumb_x, y: cy },
                    radiusX: outer_r,
                    radiusY: outer_r,
                },
                &bb,
                1.0,
                None,
            );
        }
        // Morphing inner accent dot
        if let Ok(ib) = rt.CreateSolidColorBrush(&accent, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: thumb_x, y: cy },
                    radiusX: inner_r,
                    radiusY: inner_r,
                },
                &ib,
            );
        }
    }
}

/// Draws a Windows 11 Fluent toggle switch (40x20 DIP).
pub fn draw_fluent_toggle(
    rt: &ID2D1DCRenderTarget,
    rect: D2D_RECT_F,
    on: bool,
    hovered: bool,
    pal: &ThemePalette,
) {
    let h = rect.bottom - rect.top;
    let r = h * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    if on {
        let bg = if hovered { pal.accent_hover } else { pal.accent };
        fill_rounded_rect(rt, rect, r, bg);
    } else {
        let bg = if hovered { pal.pill_hover } else { pal.pill_bg };
        fill_rounded_rect(rt, rect, r, bg);
        stroke_rounded_rect(rt, rect, r, 1.0, pal.text_muted);
    }

    let knob_r = if hovered { 6.5 } else { 5.8 };
    let knob_x = if on {
        rect.right - r
    } else {
        rect.left + r
    };
    let knob_col = if on {
        pal.pill_active_text
    } else {
        pal.text_secondary
    };
    unsafe {
        if let Ok(b) = rt.CreateSolidColorBrush(&knob_col, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: knob_x, y: cy },
                    radiusX: knob_r,
                    radiusY: knob_r,
                },
                &b,
            );
        }
    }
}

// =========================================================================
// Crisp Vector Icons (Fluent 1.5px rounded stroke)
// =========================================================================

/// Dynamic Fluent Sun glyph whose ray length & core fill scale with brightness.
pub fn draw_sun_icon(
    rt: &ID2D1DCRenderTarget,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    radius: f32,
    brightness: u32,
    color: D2D1_COLOR_F,
) {
    let level = (brightness.min(100) as f32) / 100.0;
    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };
        let core_r = radius * 0.44;
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { x: cx, y: cy },
                radiusX: core_r,
                radiusY: core_r,
            },
            &brush,
            1.5,
            None,
        );
        if level > 0.08 {
            let fill_r = core_r * (0.28 + 0.65 * level);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { x: cx, y: cy },
                    radiusX: fill_r,
                    radiusY: fill_r,
                },
                &brush,
            );
        }
        let r1 = radius * 0.72;
        let r2 = radius * (0.80 + 0.20 * level);
        for i in 0..8 {
            let a = (i as f32) * (TAU / 8.0);
            let (ca, sa) = (a.cos(), a.sin());
            rt.DrawLine(
                Vector2 {
                    x: cx + ca * r1,
                    y: cy + sa * r1,
                },
                Vector2 {
                    x: cx + ca * r2,
                    y: cy + sa * r2,
                },
                &brush,
                1.5,
                stroke,
            );
        }
    }
}

/// Contrast glyph (circle with left-half fill indicator).
pub fn draw_contrast_icon(rt: &ID2D1DCRenderTarget, cx: f32, cy: f32, r: f32, color: D2D1_COLOR_F) {
    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            },
            &brush,
            1.4,
            None,
        );
        // Inner right semi-bar indicator
        let inner = D2D_RECT_F {
            left: cx,
            top: cy - r * 0.58,
            right: cx + r * 0.58,
            bottom: cy + r * 0.58,
        };
        fill_rounded_rect(rt, inner, r * 0.25, color);
    }
}

/// Link / sync chain icon
pub fn draw_link_icon(
    rt: &ID2D1DCRenderTarget,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };
        let left_r = D2D1_ROUNDED_RECT {
            rect: rect_f(cx - 7.5, cy - 3.2, 6.8, 6.4),
            radiusX: 3.0,
            radiusY: 3.0,
        };
        let right_r = D2D1_ROUNDED_RECT {
            rect: rect_f(cx + 0.7, cy - 3.2, 6.8, 6.4),
            radiusX: 3.0,
            radiusY: 3.0,
        };
        rt.DrawRoundedRectangle(&left_r, &brush, 1.4, None);
        rt.DrawRoundedRectangle(&right_r, &brush, 1.4, None);
        rt.DrawLine(
            Vector2 { x: cx - 2.4, y: cy },
            Vector2 { x: cx + 2.4, y: cy },
            &brush,
            1.5,
            stroke,
        );
    }
}

/// Refresh circular icon
pub fn draw_refresh_icon(
    rt: &ID2D1DCRenderTarget,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };
        let r = 5.6f32;
        // Draw segmented arc (270 deg) cleanly using 14 smooth line steps
        let steps = 14;
        let start = -0.35f32;
        let sweep = 4.95f32;
        let mut prev = Vector2 {
            x: cx + start.cos() * r,
            y: cy + start.sin() * r,
        };
        for i in 1..=steps {
            let a = start + sweep * (i as f32 / steps as f32);
            let cur = Vector2 {
                x: cx + a.cos() * r,
                y: cy + a.sin() * r,
            };
            rt.DrawLine(prev, cur, &brush, 1.45, stroke);
            prev = cur;
        }
        // Arrow head near start
        let tip = Vector2 {
            x: cx + start.cos() * r,
            y: cy + start.sin() * r,
        };
        rt.DrawLine(
            tip,
            Vector2 {
                x: tip.x - 3.0,
                y: tip.y - 0.8,
            },
            &brush,
            1.45,
            stroke,
        );
        rt.DrawLine(
            tip,
            Vector2 {
                x: tip.x - 0.5,
                y: tip.y - 3.2,
            },
            &brush,
            1.45,
            stroke,
        );
    }
}

/// Power / Sleep display icon
pub fn draw_power_icon(
    rt: &ID2D1DCRenderTarget,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };
        let r = 5.5f32;
        let steps = 14;
        let start = -1.05f32; // slightly right of top
        let sweep = 5.24f32;
        let mut prev = Vector2 {
            x: cx + start.cos() * r,
            y: cy + start.sin() * r,
        };
        for i in 1..=steps {
            let a = start + sweep * (i as f32 / steps as f32);
            let cur = Vector2 {
                x: cx + a.cos() * r,
                y: cy + a.sin() * r,
            };
            rt.DrawLine(prev, cur, &brush, 1.45, stroke);
            prev = cur;
        }
        // Top vertical power stem
        rt.DrawLine(
            Vector2 {
                x: cx,
                y: cy - r - 1.2,
            },
            Vector2 {
                x: cx,
                y: cy - 0.6,
            },
            &brush,
            1.5,
            stroke,
        );
    }
}

/// Settings gear icon
pub fn draw_settings_icon(
    rt: &ID2D1DCRenderTarget,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    color: D2D1_COLOR_F,
) {
    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { x: cx, y: cy },
                radiusX: 4.3,
                radiusY: 4.3,
            },
            &brush,
            1.45,
            None,
        );
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { x: cx, y: cy },
                radiusX: 1.6,
                radiusY: 1.6,
            },
            &brush,
            1.2,
            None,
        );
        for i in 0..8 {
            let a = (i as f32) * (TAU / 8.0);
            let (ca, sa) = (a.cos(), a.sin());
            rt.DrawLine(
                Vector2 {
                    x: cx + ca * 4.9,
                    y: cy + sa * 4.9,
                },
                Vector2 {
                    x: cx + ca * 6.5,
                    y: cy + sa * 6.5,
                },
                &brush,
                1.55,
                stroke,
            );
        }
    }
}

pub const WEIGHT_NORMAL: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_NORMAL;
pub const WEIGHT_MEDIUM: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_MEDIUM;
pub const WEIGHT_SEMIBOLD: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_SEMI_BOLD;
#[allow(dead_code)]
pub const WEIGHT_BOLD: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_BOLD;
pub const ALIGN_LEFT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_LEADING;
