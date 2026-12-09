use std::f32::consts::TAU;
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1CreateFactory, ID2D1Factory,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    HICON, ICONINFO, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, RegisterWindowMessageW,
    SM_CXSMICON, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON,
    TrackPopupMenu,
};
use windows_core::{PCWSTR, w};
use windows_numerics::Vector2;

pub const WM_LUMA_TRAY: u32 = 0x8000 + 1; // WM_APP + 1

pub const CMD_OPEN_FLYOUT: usize = 1001;
pub const CMD_REFRESH: usize = 1002;
pub const CMD_TOGGLE_LINK: usize = 1003;
pub const CMD_DISPLAYS_OFF: usize = 1004;
pub const CMD_OPEN_SETTINGS: usize = 1005;
pub const CMD_EXIT: usize = 1006;

const TRAY_UID: u32 = 0x4C55_4D41; // "LUMA"

pub struct TrayIcon {
    hwnd: HWND,
    current_icon: Option<HICON>,
    last_bucket: u32,
    last_light: bool,
    last_dpi: u32,
    pub msg_taskbar_created: u32,
    d2d_factory: Option<ID2D1Factory>,
}

impl TrayIcon {
    pub fn new(hwnd: HWND, initial_brightness: u32, taskbar_light: bool, dpi: u32) -> Self {
        let msg_taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        let d2d_factory: Option<ID2D1Factory> =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok() };

        let mut tray = Self {
            hwnd,
            current_icon: None,
            last_bucket: u32::MAX,
            last_light: taskbar_light,
            last_dpi: dpi,
            msg_taskbar_created,
            d2d_factory,
        };
        tray.add(initial_brightness, taskbar_light, dpi);
        tray
    }

    pub fn add(&mut self, brightness: u32, taskbar_light: bool, dpi: u32) {
        let icon = self.render_dynamic_sun_icon(brightness, taskbar_light, dpi);
        let mut nid = self.base_nid();
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_LUMA_TRAY;
        if let Some(h) = icon {
            nid.hIcon = h;
        }
        write_tip(&mut nid.szTip, &format!("Luma · {}%", brightness.min(100)));

        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
            nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
        }

        self.replace_icon_handle(icon);
        self.last_bucket = brightness_bucket(brightness);
        self.last_light = taskbar_light;
        self.last_dpi = dpi;
    }

    /// Updates dynamic T1 sun icon & tooltip cleanly (re-renders HICON only when visual bucket/theme/DPI changes).
    pub fn update(&mut self, brightness: u32, taskbar_light: bool, dpi: u32, tooltip: &str) {
        let bucket = brightness_bucket(brightness);
        let need_icon = bucket != self.last_bucket
            || taskbar_light != self.last_light
            || dpi != self.last_dpi
            || self.current_icon.is_none();

        let mut nid = self.base_nid();
        nid.uFlags = NIF_TIP;
        write_tip(&mut nid.szTip, tooltip);

        if need_icon {
            let new_icon = self.render_dynamic_sun_icon(brightness, taskbar_light, dpi);
            if let Some(h) = new_icon {
                nid.uFlags |= NIF_ICON;
                nid.hIcon = h;
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                }
                self.replace_icon_handle(Some(h));
                self.last_bucket = bucket;
                self.last_light = taskbar_light;
                self.last_dpi = dpi;
                return;
            }
        }

        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn icon_rect(&self) -> Option<RECT> {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_UID,
            guidItem: Default::default(),
        };
        unsafe { Shell_NotifyIconGetRect(&id).ok() }
    }

    pub fn show_context_menu(&self, linked_sliders: bool) {
        unsafe {
            let Ok(hmenu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(hmenu, MF_STRING, CMD_OPEN_FLYOUT, w!("打开 Luma 亮度面板"));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let link_flags = MF_STRING | if linked_sliders { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(hmenu, link_flags, CMD_TOGGLE_LINK, w!("多屏亮度联动"));
            let _ = AppendMenuW(hmenu, MF_STRING, CMD_REFRESH, w!("刷新显示器"));
            let _ = AppendMenuW(hmenu, MF_STRING, CMD_DISPLAYS_OFF, w!("关闭显示器屏幕"));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(hmenu, MF_STRING, CMD_OPEN_SETTINGS, w!("设置..."));
            let _ = AppendMenuW(hmenu, MF_STRING, CMD_EXIT, w!("退出 Luma"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(hmenu);
        }
    }

    fn base_nid(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = TRAY_UID;
        nid
    }

    fn replace_icon_handle(&mut self, next: Option<HICON>) {
        if let Some(old) = self.current_icon.replace(next.unwrap_or_default()) {
            if !old.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(old);
                }
            }
        }
        if next.is_none() {
            self.current_icon = None;
        }
    }

    /// T1 Dynamic Fluent Sun / Brightness Ring rendered via Direct2D onto a 32-bit premultiplied DIB.
    /// Pixel-crisp at any DPI (16px @ 100%, 24px @ 150%, 32px @ 200%), auto light/dark monochrome,
    /// with sun core fill & ray length smoothly reflecting brightness 0..=100%.
    fn render_dynamic_sun_icon(
        &self,
        brightness: u32,
        taskbar_light: bool,
        dpi: u32,
    ) -> Option<HICON> {
        let factory = self.d2d_factory.as_ref()?;
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi.max(96)) }.clamp(16, 64);

        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            if mem_dc.is_invalid() {
                return None;
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let hbm_color = match CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(h) => h,
                Err(_) => {
                    let _ = DeleteDC(mem_dc);
                    return None;
                }
            };
            let old_bm = SelectObject(mem_dc, hbm_color.into());

            // Create Direct2D DC render target (96 DPI so coordinates map 1:1 to exact device pixels!)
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

            if let Ok(rt) = factory.CreateDCRenderTarget(&rt_props) {
                let rc = RECT {
                    left: 0,
                    top: 0,
                    right: size,
                    bottom: size,
                };
                if rt.BindDC(mem_dc, &rc).is_ok() {
                    rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    rt.BeginDraw();
                    rt.Clear(Some(&D2D1_COLOR_F {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    }));

                    let fg = if taskbar_light {
                        D2D1_COLOR_F {
                            r: 0.11,
                            g: 0.12,
                            b: 0.14,
                            a: 1.0,
                        }
                    } else {
                        D2D1_COLOR_F {
                            r: 0.96,
                            g: 0.97,
                            b: 0.99,
                            a: 1.0,
                        }
                    };
                    let fg_soft = D2D1_COLOR_F { a: 0.55, ..fg };

                    if let (Ok(brush), Ok(soft_brush)) = (
                        rt.CreateSolidColorBrush(&fg, None),
                        rt.CreateSolidColorBrush(&fg_soft, None),
                    ) {
                        let s = size as f32;
                        let cx = s * 0.5;
                        let cy = s * 0.5;
                        let level = (brightness.min(100) as f32) / 100.0;
                        let stroke_w = (s * 0.088).max(1.35);

                        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                            startCap: D2D1_CAP_STYLE_ROUND,
                            endCap: D2D1_CAP_STYLE_ROUND,
                            ..Default::default()
                        };
                        let stroke_style = factory.CreateStrokeStyle(&stroke_props, None).ok();

                        // Outer ring of the Fluent sun
                        let core_r = s * 0.225;
                        let ellipse = D2D1_ELLIPSE {
                            point: Vector2 { x: cx, y: cy },
                            radiusX: core_r,
                            radiusY: core_r,
                        };
                        rt.DrawEllipse(&ellipse, &brush, stroke_w, None);

                        // Dynamic inner fill scales smoothly with brightness (0% hollow -> 100% solid glowing core)
                        if level > 0.06 {
                            let fill_r = core_r * (0.28 + 0.64 * level);
                            let inner = D2D1_ELLIPSE {
                                point: Vector2 { x: cx, y: cy },
                                radiusX: fill_r,
                                radiusY: fill_r,
                            };
                            rt.FillEllipse(&inner, &brush);
                        }

                        // 8 symmetrical Fluent sun rays whose length dynamically grows with brightness
                        let ray_start = s * 0.345;
                        let ray_min_end = s * 0.375;
                        let ray_max_end = s * 0.455;
                        let ray_end = ray_min_end + (ray_max_end - ray_min_end) * level;
                        let active_rays = if level < 0.05 { 4 } else { 8 };

                        for i in 0..8 {
                            let angle = (i as f32) * (TAU / 8.0);
                            let is_cardinal = i % 2 == 0;
                            let use_soft = active_rays == 4 && !is_cardinal;
                            let (cos_a, sin_a) = (angle.cos(), angle.sin());
                            let r1 = ray_start;
                            let r2 = if use_soft { ray_min_end } else { ray_end };
                            let p0 = Vector2 {
                                x: cx + cos_a * r1,
                                y: cy + sin_a * r1,
                            };
                            let p1 = Vector2 {
                                x: cx + cos_a * r2,
                                y: cy + sin_a * r2,
                            };
                            let b = if use_soft { &soft_brush } else { &brush };
                            rt.DrawLine(p0, p1, b, stroke_w, stroke_style.as_ref());
                        }
                    }

                    let _ = rt.EndDraw(None, None);
                }
            }

            SelectObject(mem_dc, old_bm);
            let _ = DeleteDC(mem_dc);

            // Empty monochrome mask bitmap (alpha channel in 32bpp DIB controls transparency)
            let hbm_mask = CreateBitmap(size, size, 1, 1, None);
            let icon_info = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: hbm_mask,
                hbmColor: hbm_color,
            };
            let hicon = CreateIconIndirect(&icon_info).ok();

            let _ = DeleteObject(hbm_color.into());
            let _ = DeleteObject(hbm_mask.into());
            hicon
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        let nid = self.base_nid();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.replace_icon_handle(None);
    }
}

fn brightness_bucket(brightness: u32) -> u32 {
    // 11 smooth visual steps (0, 10, 20, ..., 100) to avoid redundant icon churn during drags
    ((brightness.min(100) + 5) / 10).min(10)
}

fn write_tip(dst: &mut [u16; 128], text: &str) {
    dst.fill(0);
    for (i, u) in text.encode_utf16().take(127).enumerate() {
        dst[i] = u;
    }
}
