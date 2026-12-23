//! Official WinUI 3 Light, Dark, and High Contrast color tokens
//! (`Common_themeresources_any.xaml` & `AcrylicBrush_themeresources.xaml`), plus Windows system
//! preference queries (dark mode, transparency effects, high contrast, OS build, cursor, menu delay).

use crate::Point;
use std::{mem::size_of, sync::OnceLock};
use windows::{
    UI::Color as UiColor,
    Win32::{
        Foundation::POINT,
        Globalization::{GetLocaleInfoEx, LOCALE_IREADINGLAYOUT},
        Graphics::{
            Direct2D::Common::D2D1_COLOR_F,
            Gdi::{
                COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWFRAME, COLOR_WINDOWTEXT,
                GetSysColor,
            },
        },
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                GetCursorPos, SPI_GETHIGHCONTRAST, SPI_GETMENUSHOWDELAY,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
            },
        },
    },
};
use windows_core::{s, w};

pub(crate) const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

pub(crate) const fn rgba_hex(r: u8, g: u8, b: u8, a: u8) -> D2D1_COLOR_F {
    rgba(r, g, b, a as f32 / 255.0)
}

const fn colorref_to_rgb(c: u32) -> (u8, u8, u8) {
    (
        (c & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        ((c >> 16) & 0xFF) as u8,
    )
}

const fn ui_color(a: u8, r: u8, g: u8, b: u8) -> UiColor {
    UiColor {
        A: a,
        R: r,
        G: g,
        B: b,
    }
}

pub(crate) struct MenuPalette {
    pub(crate) fallback_bg: UiColor,
    pub(crate) separator: D2D1_COLOR_F,
    pub(crate) hover: UiColor,
    pub(crate) pressed: UiColor,
    pub(crate) text_primary: D2D1_COLOR_F,
    pub(crate) text_secondary: D2D1_COLOR_F,
    pub(crate) text_disabled: D2D1_COLOR_F,
    pub(crate) accent: D2D1_COLOR_F,
    pub(crate) border: UiColor,
    pub(crate) shadow: UiColor,
}

impl MenuPalette {
    /// Exact hex tokens from `microsoft-ui-xaml/controls/dev/CommonStyles/Common_themeresources_any.xaml`
    /// and `AcrylicBrush_themeresources.xaml` (`HighContrast` uses live `GetSysColor`).
    pub(crate) fn for_mode(dark: bool, high_contrast: bool) -> Self {
        if high_contrast {
            let (wr, wg, wb) = colorref_to_rgb(unsafe { GetSysColor(COLOR_WINDOW) });
            let (tr, tg, tb) = colorref_to_rgb(unsafe { GetSysColor(COLOR_WINDOWTEXT) });
            let (gr, gg, gb) = colorref_to_rgb(unsafe { GetSysColor(COLOR_GRAYTEXT) });
            let (hr, hg, hb) = colorref_to_rgb(unsafe { GetSysColor(COLOR_HIGHLIGHT) });
            let (br, bg, bb) = colorref_to_rgb(unsafe { GetSysColor(COLOR_WINDOWFRAME) });
            return Self {
                fallback_bg: ui_color(255, wr, wg, wb),
                separator: rgba(tr, tg, tb, 0.6),
                hover: ui_color(0x55, hr, hg, hb),
                pressed: ui_color(0x78, hr, hg, hb),
                text_primary: rgba(tr, tg, tb, 1.0),
                text_secondary: rgba(tr, tg, tb, 1.0),
                text_disabled: rgba(gr, gg, gb, 1.0),
                accent: rgba(hr, hg, hb, 1.0),
                border: ui_color(255, br, bg, bb),
                shadow: ui_color(0, 0, 0, 0),
            };
        }

        if dark {
            Self {
                fallback_bg: ui_color(255, 44, 44, 44), // #2C2C2C (`AcrylicBrush_themeresources.xaml:43`)
                separator: rgba_hex(255, 255, 255, 0x15), // DividerStrokeColorDefault (#15FFFFFF, line 53)
                hover: ui_color(0x0F, 255, 255, 255), // SubtleFillColorSecondary (#0FFFFFFF, line 26)
                pressed: ui_color(0x0A, 255, 255, 255), // SubtleFillColorTertiary (#0AFFFFFF, line 27)
                text_primary: rgba_hex(255, 255, 255, 0xFF), // TextFillColorPrimary (#FFFFFFFF, line 5)
                text_secondary: rgba_hex(255, 255, 255, 0xC5), // TextFillColorSecondary (#C5FFFFFF, line 6)
                text_disabled: rgba_hex(255, 255, 255, 0x5D), // TextFillColorDisabled (#5DFFFFFF, line 8)
                accent: system_accent(true),
                border: ui_color(0x33, 0, 0, 0), // SurfaceStrokeColorFlyout (#33000000, line 51)
                // `DropShadowRecipe.h:128-131` + `ElevationHelper.cpp:20` (`translationZ = 32` -> `Elevation = 16`):
                // Dark `DirectionalOpacity = 0.26` -> `uint8_t(0.26 * 255) = 66`.
                shadow: ui_color(66, 0, 0, 0),
            }
        } else {
            Self {
                fallback_bg: ui_color(255, 249, 249, 249), // #F9F9F9 (`AcrylicBrush_themeresources.xaml:95`)
                separator: rgba_hex(0, 0, 0, 0x0F), // DividerStrokeColorDefault (#0F000000, line 263)
                hover: ui_color(0x09, 0, 0, 0), // SubtleFillColorSecondary (#09000000, line 236)
                pressed: ui_color(0x06, 0, 0, 0), // SubtleFillColorTertiary (#06000000, line 237)
                text_primary: rgba_hex(0, 0, 0, 0xE4), // TextFillColorPrimary (#E4000000, line 215)
                text_secondary: rgba_hex(0, 0, 0, 0x9E), // TextFillColorSecondary (#9E000000, line 216)
                text_disabled: rgba_hex(0, 0, 0, 0x5C), // TextFillColorDisabled (#5C000000, line 218)
                accent: system_accent(false),
                border: ui_color(0x0F, 0, 0, 0), // SurfaceStrokeColorFlyout (#0F000000, line 261)
                // `DropShadowRecipe.h:126` + `ElevationHelper.cpp:20` (`translationZ = 32` -> `Elevation = 16`):
                // Light `DirectionalOpacity = min(16/100 + 0.06, 0.14) = 0.14` -> `uint8_t(0.14 * 255) = 35`.
                shadow: ui_color(35, 0, 0, 0),
            }
        }
    }
}

/// Returns the current physical cursor position on screen.
pub(crate) fn cursor_position() -> Option<Point> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }
        .is_ok()
        .then_some(Point::new(pt.x, pt.y))
}

/// Returns `true` on Windows 11 (build >= 22000) where `DWMWA_USE_HOSTBACKDROPBRUSH` supports
/// live `DesktopAcrylic` on `WS_EX_NOREDIRECTIONBITMAP` Win32 windows. On Windows 10, `fluent-tray`
/// automatically falls back to solid WinUI 3 `FallbackColor` to prevent black backdrops.
pub(crate) fn supports_host_backdrop() -> bool {
    static IS_WIN11: OnceLock<bool> = OnceLock::new();
    *IS_WIN11.get_or_init(|| {
        #[repr(C)]
        struct RtlOsVersionInfoW {
            dw_os_version_info_size: u32,
            dw_major_version: u32,
            dw_minor_version: u32,
            dw_build_number: u32,
            dw_platform_id: u32,
            sz_csd_version: [u16; 128],
        }
        type RtlGetVersionFn = unsafe extern "system" fn(*mut RtlOsVersionInfoW) -> i32;

        unsafe {
            let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) else {
                return false;
            };
            let Some(proc_addr) = GetProcAddress(ntdll, s!("RtlGetVersion")) else {
                return false;
            };
            let rtl_get_version: RtlGetVersionFn = std::mem::transmute(proc_addr);
            let mut info = RtlOsVersionInfoW {
                dw_os_version_info_size: size_of::<RtlOsVersionInfoW>() as u32,
                dw_major_version: 0,
                dw_minor_version: 0,
                dw_build_number: 0,
                dw_platform_id: 0,
                sz_csd_version: [0; 128],
            };
            rtl_get_version(&mut info) == 0 && info.dw_build_number >= 22000
        }
    })
}

pub(crate) fn system_dark() -> bool {
    let (mut val, mut size) = (1u32, size_of::<u32>() as u32);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut val).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
        && val == 0
}

/// Returns `true` when the user's Windows UI locale uses a Right-to-Left reading layout
/// (`LOCALE_IREADINGLAYOUT == 1`, e.g. Arabic or Hebrew).
pub(crate) fn system_rtl() -> bool {
    let mut buf = [0u16; 8];
    // Win32 `LOCALE_NAME_USER_DEFAULT` is `NULL` (`PCWSTR::null()`).
    let len = unsafe {
        GetLocaleInfoEx(
            windows_core::PCWSTR::null(),
            LOCALE_IREADINGLAYOUT,
            Some(&mut buf),
        )
    };
    len > 0 && buf[0] == u16::from(b'1')
}

/// Reads Windows Settings -> Personalization -> Colors -> **Transparency effects**.
/// Returns `true` when enabled (or if the registry value is absent).
pub(crate) fn system_transparency_enabled() -> bool {
    let (mut val, mut size) = (1u32, size_of::<u32>() as u32);
    if unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut val).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    {
        val != 0
    } else {
        true
    }
}

/// Returns `true` when Windows High Contrast mode (`HCF_HIGHCONTRASTON`) is active.
pub(crate) fn system_high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&raw mut hc).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok()
        && (hc.dwFlags & HCF_HIGHCONTRASTON).0 != 0
}

/// Reads Windows' `MenuShowDelay` (`SPI_GETMENUSHOWDELAY`) for submenu hover open/close timers.
pub(crate) fn system_menu_show_delay_ms() -> u32 {
    let mut delay = 250u32;
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETMENUSHOWDELAY,
            0,
            Some((&raw mut delay).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    delay.clamp(80, 400)
}

pub(crate) fn system_accent(dark: bool) -> D2D1_COLOR_F {
    let (mut abgr, mut size) = (0u32, size_of::<u32>() as u32);
    if unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut abgr).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
        && abgr != 0
    {
        let (r, g, b) = colorref_to_rgb(abgr);
        return rgba(r, g, b, 1.0);
    }
    if dark {
        rgba(96, 205, 255, 1.0)
    } else {
        rgba(0, 95, 184, 1.0)
    }
}
