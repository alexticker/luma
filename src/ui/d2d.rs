use crate::theme::ThemePalette;
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
    ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMWA_CAPTION_COLOR,
    DWMWA_COLOR_NONE, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SRCCOPY, SelectObject,
};
use windows::Win32::UI::Controls::MARGINS;
use windows_core::{BOOL, PCWSTR, w};
use windows_numerics::Vector2;

// =========================================================================
// Official Windows 11 Segoe Fluent Icons Codepoints (SegoeIcons.ttf)
// =========================================================================
pub const ICON_BRIGHTNESS: &str = "\u{E706}";
pub const ICON_MOON: &str = "\u{E708}";
pub const ICON_ADD: &str = "\u{E710}";
pub const ICON_SETTINGS: &str = "\u{E713}";
pub const ICON_LINK: &str = "\u{E71B}";
pub const ICON_REFRESH: &str = "\u{E72C}";
pub const ICON_SPARKLE: &str = "\u{E734}";
pub const ICON_MINUS: &str = "\u{E738}";
pub const ICON_DELETE: &str = "\u{E74D}";
pub const ICON_KEYBOARD: &str = "\u{E765}";
pub const ICON_COLOR: &str = "\u{E790}";
pub const ICON_CONTRAST: &str = "\u{E793}";
pub const ICON_POWER: &str = "\u{E7E8}";
pub const ICON_MONITOR: &str = "\u{E7F4}";
pub const ICON_CLOCK: &str = "\u{E823}";
pub const ICON_INPUT: &str = "\u{E839}";
pub const ICON_CHROME_CLOSE: &str = "\u{E8BB}";
pub const ICON_CHROME_MINIMIZE: &str = "\u{E921}";
pub const ICON_CHROME_MAXIMIZE: &str = "\u{E922}";
pub const ICON_CHROME_RESTORE: &str = "\u{E923}";
pub const ICON_LIGHTNING: &str = "\u{E945}";
pub const ICON_MOUSE: &str = "\u{E962}";
pub const ICON_SLIDERS: &str = "\u{E9E9}";

pub const WEIGHT_NORMAL: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_NORMAL;
pub const WEIGHT_MEDIUM: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_MEDIUM;
pub const WEIGHT_SEMIBOLD: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_SEMI_BOLD;
pub const ALIGN_LEFT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_LEADING;

/// Applies native Windows 11 rounded corners, dark/light DWM chrome, and Acrylic (`acrylic=true`)
/// or Mica (`acrylic=false`), extending the glass sheet across the full client frame.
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

        // Suppress Windows' solid accent-colored titlebar strip (when user enabled ColorPrevalence)
        // so Mica / Acrylic extends seamlessly all the way to y = 0.
        let caption_none: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption_none as *const _ as *const _,
            size_of::<u32>() as u32,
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

/// Reusable 32bpp premultiplied offscreen DIB + Software Direct2D RenderTarget (0 MB GPU VRAM).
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
                // Clear to pure transparent so DWM paints genuine Win11 Mica / Acrylic underneath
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
// Fluent 2 Geometry, Typography & Official Segoe Fluent Icons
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

fn make_font_format(
    dwrite: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
    valign: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Option<IDWriteTextFormat> {
    unsafe {
        let fmt = dwrite
            .CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-CN"),
            )
            .ok()?;
        let _ = fmt.SetTextAlignment(align);
        let _ = fmt.SetParagraphAlignment(valign);
        let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        Some(fmt)
    }
}

/// Draws text using official Windows 11 `Segoe UI Variable Text` / `Display` (auto CJK YaHei fallback).
#[allow(clippy::too_many_arguments)]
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
    let family = if size >= 22.0 {
        w!("Segoe UI Variable Display")
    } else {
        w!("Segoe UI Variable Text")
    };
    let Some(fmt) = make_font_format(
        dwrite,
        family,
        size,
        weight,
        align,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    ) else {
        return;
    };
    unsafe {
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
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

/// Draws a razor-sharp official Windows 11 `Segoe Fluent Icons` glyph centered inside `rect`.
pub fn draw_fluent_icon(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    glyph: &str,
    rect: D2D_RECT_F,
    size: f32,
    color: D2D1_COLOR_F,
) {
    let Some(fmt) = make_font_format(
        dwrite,
        w!("Segoe Fluent Icons"),
        size,
        WEIGHT_NORMAL,
        DWRITE_TEXT_ALIGNMENT_CENTER,
        DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    ) else {
        return;
    };
    unsafe {
        let Ok(brush) = rt.CreateSolidColorBrush(&color, None) else {
            return;
        };
        let wide: Vec<u16> = glyph.encode_utf16().collect();
        rt.DrawText(
            &wide,
            &fmt,
            &rect,
            &brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

const APP_ICON_48_BGRA: &[u8] = include_bytes!("../../assets/luma_48_bgra.bin");

/// Draws the embedded 48x48 premultiplied BGRA Luma Fluent app icon cleanly into `dest`.
pub fn draw_app_icon(rt: &ID2D1DCRenderTarget, dest: D2D_RECT_F) {
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    unsafe {
        if let Ok(bmp) = rt.CreateBitmap(
            D2D_SIZE_U {
                width: 48,
                height: 48,
            },
            Some(APP_ICON_48_BGRA.as_ptr() as *const _),
            48 * 4,
            &props,
        ) {
            rt.DrawBitmap(
                &bmp,
                Some(&dest),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }
}

pub fn fill_rect(rt: &ID2D1DCRenderTarget, rect: D2D_RECT_F, color: D2D1_COLOR_F) {
    unsafe {
        if let Ok(brush) = rt.CreateSolidColorBrush(&color, None) {
            rt.FillRectangle(&rect, &brush);
        }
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

/// Official WinUI 3 `SettingsCard` surface (4px corner radius, `CardBackgroundFillColorDefault`).
pub fn draw_fluent_card(
    rt: &ID2D1DCRenderTarget,
    rect: D2D_RECT_F,
    hovered: bool,
    pal: &ThemePalette,
) {
    fill_rounded_rect(
        rt,
        rect,
        4.0,
        if hovered { pal.card_bg_hover } else { pal.card_bg },
    );
    stroke_rounded_rect(rt, rect, 4.0, 1.0, pal.card_border);
}

/// Official WinUI 3 standard / accent Button (4px radius + elevation hairline).
#[allow(clippy::too_many_arguments)]
pub fn draw_fluent_button(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    rect: D2D_RECT_F,
    label: &str,
    accent: bool,
    hovered: bool,
    pal: &ThemePalette,
) {
    let bg = if accent {
        if hovered { pal.accent_hover } else { pal.accent }
    } else if hovered {
        pal.control_hover
    } else {
        pal.control_bg
    };
    let fg = if accent {
        pal.accent_text
    } else {
        pal.text_primary
    };
    fill_rounded_rect(rt, rect, 4.0, bg);
    if !accent {
        stroke_rounded_rect(rt, rect, 4.0, 1.0, pal.control_border);
        let edge_y = if pal.is_dark {
            rect.top + 0.5
        } else {
            rect.bottom - 0.5
        };
        unsafe {
            if let Ok(eb) = rt.CreateSolidColorBrush(&pal.control_elevation_edge, None) {
                rt.DrawLine(
                    Vector2 {
                        x: rect.left + 4.0,
                        y: edge_y,
                    },
                    Vector2 {
                        x: rect.right - 4.0,
                        y: edge_y,
                    },
                    &eb,
                    1.0,
                    None,
                );
            }
        }
    }
    draw_text(
        rt,
        dwrite,
        label,
        rect,
        13.0,
        if accent { WEIGHT_MEDIUM } else { WEIGHT_NORMAL },
        fg,
        DWRITE_TEXT_ALIGNMENT_CENTER,
    );
}

/// Authentic Windows 11 Quick-Settings / WinUI 3 Slider (4px track, 20px thumb, morphing inner disc).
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

    // Unfilled rail
    fill_rounded_rect(
        rt,
        D2D_RECT_F {
            left,
            top: cy - track_h * 0.5,
            right,
            bottom: cy + track_h * 0.5,
        },
        track_h * 0.5,
        pal.slider_track,
    );

    // Active filled progress
    if thumb_x > left + 1.0 {
        fill_rounded_rect(
            rt,
            D2D_RECT_F {
                left,
                top: cy - track_h * 0.5,
                right: thumb_x,
                bottom: cy + track_h * 0.5,
            },
            track_h * 0.5,
            accent,
        );
    }

    // WinUI 3 Slider thumb: 20px outer circle, inner accent disc 5.2 -> 6.8 (hover) -> 4.2 (pressed)
    let outer_r = 10.0f32;
    let inner_r = if dragging {
        4.2
    } else if hovered {
        6.8
    } else {
        5.2
    };

    unsafe {
        let shadow_col = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: if pal.is_dark { 0.36 } else { 0.12 },
        };
        if let Ok(sb) = rt.CreateSolidColorBrush(&shadow_col, None) {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 {
                        x: thumb_x,
                        y: cy + 1.1,
                    },
                    radiusX: outer_r + 0.3,
                    radiusY: outer_r + 0.3,
                },
                &sb,
            );
        }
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
        if let Ok(bb) = rt.CreateSolidColorBrush(&pal.thumb_border, None) {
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

/// Official WinUI 3 ToggleSwitch (40x20 DIP) with "开" / "关" label to its left.
pub fn draw_fluent_toggle_with_label(
    rt: &ID2D1DCRenderTarget,
    dwrite: &IDWriteFactory,
    toggle_rect: D2D_RECT_F,
    on: bool,
    hovered: bool,
    pal: &ThemePalette,
) {
    draw_text(
        rt,
        dwrite,
        if on { "开" } else { "关" },
        rect_f(toggle_rect.left - 34.0, toggle_rect.top - 2.0, 24.0, 24.0),
        13.5,
        WEIGHT_NORMAL,
        pal.text_primary,
        DWRITE_TEXT_ALIGNMENT_TRAILING,
    );
    draw_fluent_toggle(rt, toggle_rect, on, hovered, pal);
}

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
        if hovered {
            fill_rounded_rect(rt, rect, r, pal.subtle_hover);
        }
        stroke_rounded_rect(rt, rect, r, 1.0, pal.control_strong_border);
    }

    let knob_r = if hovered { 6.8 } else { 6.0 };
    let knob_x = if on {
        rect.right - r
    } else {
        rect.left + r
    };
    let knob_col = if on {
        pal.accent_text
    } else {
        pal.control_strong_border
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
