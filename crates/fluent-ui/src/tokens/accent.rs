//! Unified Windows 11 system accent palette reader and reactive subscription helpers.
//!
//! Reads `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent\AccentPalette`
//! via a single `#[cfg(windows)]` `advapi32::RegGetValueW` call, exposing all 7 official
//! WinUI 3 accent ramp slots (`Light3` through `Dark3`), paired with NSH's reactive
//! [`nsh_core::element::accent_color`] signal so live Windows personalization changes
//! trigger immediate re-evaluation across every control.

use nsh_core::{
    color::{Hsla, rgb},
    element::{AdaptiveColor, accent_color},
};
use std::sync::Mutex;

/// Official 7-slot Windows 11 `AccentPalette` ramp (`Common_themeresources_any.xaml`).
///
/// Matches the 32-byte `REG_BINARY` layout (`8 × [R, G, B, 0x00]`) written by Windows
/// under `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent\AccentPalette`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum AccentSlot {
    /// Slot 0 — `SystemAccentColorLight3` (lightest tint).
    Light3 = 0,
    /// Slot 1 — `SystemAccentColorLight2` (Dark-mode `AccentFillColorDefault` & `SystemFillColorAttention`).
    Light2 = 1,
    /// Slot 2 — `SystemAccentColorLight1`.
    Light1 = 2,
    /// Slot 3 — `SystemAccentColor` (base accent; Light-mode `SystemFillColorAttention`).
    Base = 3,
    /// Slot 4 — `SystemAccentColorDark1` (Light-mode `AccentFillColorDefault`).
    Dark1 = 4,
    /// Slot 5 — `SystemAccentColorDark2`.
    Dark2 = 5,
    /// Slot 6 — `SystemAccentColorDark3` (darkest shade).
    Dark3 = 6,
}

/// All 7 official RGB (`0xRRGGBB`) slots decoded from the Windows `AccentPalette`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowsAccentPalette {
    pub light3: u32,
    pub light2: u32,
    pub light1: u32,
    pub base: u32,
    pub dark1: u32,
    pub dark2: u32,
    pub dark3: u32,
}

impl WindowsAccentPalette {
    /// Minimum registry payload length required to decode all 7 official slots (`7 × 4 = 28` bytes).
    pub const MIN_BYTES: usize = 28;

    /// Decodes a raw `AccentPalette` `REG_BINARY` slice (`>= 28` bytes) into its 7 RGB slots.
    pub fn from_registry_bytes(buf: &[u8]) -> Option<Self> {
        if buf.len() < Self::MIN_BYTES {
            return None;
        }
        let read_slot = |idx: usize| -> u32 {
            let o = idx * 4;
            ((buf[o] as u32) << 16) | ((buf[o + 1] as u32) << 8) | (buf[o + 2] as u32)
        };
        Some(Self {
            light3: read_slot(0),
            light2: read_slot(1),
            light1: read_slot(2),
            base: read_slot(3),
            dark1: read_slot(4),
            dark2: read_slot(5),
            dark3: read_slot(6),
        })
    }

    /// Returns the `0xRRGGBB` value for `slot`.
    #[inline]
    pub const fn slot(self, slot: AccentSlot) -> u32 {
        match slot {
            AccentSlot::Light3 => self.light3,
            AccentSlot::Light2 => self.light2,
            AccentSlot::Light1 => self.light1,
            AccentSlot::Base => self.base,
            AccentSlot::Dark1 => self.dark1,
            AccentSlot::Dark2 => self.dark2,
            AccentSlot::Dark3 => self.dark3,
        }
    }

    /// Returns the opaque [`Hsla`] color for `slot`.
    #[inline]
    pub fn color(self, slot: AccentSlot) -> Hsla {
        rgb(self.slot(slot)).into()
    }

    /// Builds a Light/Dark [`AdaptiveColor`] from two slots of this palette.
    #[inline]
    pub fn adaptive(self, light_slot: AccentSlot, dark_slot: AccentSlot) -> AdaptiveColor {
        AdaptiveColor::new(rgb(self.slot(light_slot)), rgb(self.slot(dark_slot)))
    }
}

/// Reads the live Windows 11 `AccentPalette` from `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent`.
#[cfg(windows)]
pub fn read_windows_accent_palette() -> Option<WindowsAccentPalette> {
    use core::ffi::c_void;
    const HKEY_CURRENT_USER: isize = -2147483647_i32 as isize;
    const RRF_RT_REG_BINARY: u32 = 0x0000_0008;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    // UTF-16 null-terminated: "Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"
    const SUBKEY: &[u16] = &[
        b'S' as u16,
        b'o' as u16,
        b'f' as u16,
        b't' as u16,
        b'w' as u16,
        b'a' as u16,
        b'r' as u16,
        b'e' as u16,
        b'\\' as u16,
        b'M' as u16,
        b'i' as u16,
        b'c' as u16,
        b'r' as u16,
        b'o' as u16,
        b's' as u16,
        b'o' as u16,
        b'f' as u16,
        b't' as u16,
        b'\\' as u16,
        b'W' as u16,
        b'i' as u16,
        b'n' as u16,
        b'd' as u16,
        b'o' as u16,
        b'w' as u16,
        b's' as u16,
        b'\\' as u16,
        b'C' as u16,
        b'u' as u16,
        b'r' as u16,
        b'r' as u16,
        b'e' as u16,
        b'n' as u16,
        b't' as u16,
        b'V' as u16,
        b'e' as u16,
        b'r' as u16,
        b's' as u16,
        b'i' as u16,
        b'o' as u16,
        b'n' as u16,
        b'\\' as u16,
        b'E' as u16,
        b'x' as u16,
        b'p' as u16,
        b'l' as u16,
        b'o' as u16,
        b'r' as u16,
        b'e' as u16,
        b'r' as u16,
        b'\\' as u16,
        b'A' as u16,
        b'c' as u16,
        b'c' as u16,
        b'e' as u16,
        b'n' as u16,
        b't' as u16,
        0,
    ];
    const VALUE: &[u16] = &[
        b'A' as u16,
        b'c' as u16,
        b'c' as u16,
        b'e' as u16,
        b'n' as u16,
        b't' as u16,
        b'P' as u16,
        b'a' as u16,
        b'l' as u16,
        b'e' as u16,
        b't' as u16,
        b't' as u16,
        b'e' as u16,
        0,
    ];

    let mut buf = [0u8; 32];
    let mut len = buf.len() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            SUBKEY.as_ptr(),
            VALUE.as_ptr(),
            RRF_RT_REG_BINARY,
            core::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if status != 0 {
        return None;
    }
    WindowsAccentPalette::from_registry_bytes(&buf[..(len as usize).min(buf.len())])
}

/// Non-Windows stub returning `None` so cross-platform targets fall back cleanly.
#[cfg(not(windows))]
pub fn read_windows_accent_palette() -> Option<WindowsAccentPalette> {
    None
}

type HslaBits = (u32, u32, u32, u32);
type AccentCacheKey = Option<(HslaBits, HslaBits)>;

#[inline]
fn hsla_bits(c: Hsla) -> HslaBits {
    (c.h.to_bits(), c.s.to_bits(), c.l.to_bits(), c.a.to_bits())
}

#[inline]
fn accent_cache_key(reactive: Option<AdaptiveColor>) -> AccentCacheKey {
    reactive.map(|c| (hsla_bits(c.light), hsla_bits(c.dark)))
}

struct AccentPaletteCache {
    inner: Mutex<Option<(AccentCacheKey, Option<WindowsAccentPalette>)>>,
}

impl AccentPaletteCache {
    const fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    fn get_or_load(
        &self,
        reactive: Option<AdaptiveColor>,
        loader: impl FnOnce() -> Option<WindowsAccentPalette>,
    ) -> Option<WindowsAccentPalette> {
        let key = accent_cache_key(reactive);
        {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((cached_key, cached_palette)) = *guard
                && cached_key == key
            {
                return cached_palette;
            }
        }
        let loaded = loader();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some((key, loaded));
        loaded
    }
}

static ACCENT_PALETTE_CACHE: AccentPaletteCache = AccentPaletteCache::new();

#[inline]
fn cached_windows_accent_palette(reactive: Option<AdaptiveColor>) -> Option<WindowsAccentPalette> {
    ACCENT_PALETTE_CACHE.get_or_load(reactive, read_windows_accent_palette)
}

/// Subscribes to NSH's reactive system accent signal so live Windows theme changes re-evaluate.
#[inline]
pub fn reactive_accent_color() -> Option<AdaptiveColor> {
    accent_color()
}

/// Resolves an arbitrary Light/Dark slot pair from the live Windows `AccentPalette`,
/// subscribing to [`reactive_accent_color`] and falling back to `fallback` when unavailable.
pub fn accent_slots_or(
    light_slot: AccentSlot,
    dark_slot: AccentSlot,
    fallback: AdaptiveColor,
) -> AdaptiveColor {
    let reactive = reactive_accent_color();
    if let Some(palette) = cached_windows_accent_palette(reactive) {
        return palette.adaptive(light_slot, dark_slot);
    }
    fallback
}

/// Official `AccentFillColorDefault`: `SystemAccentColorDark1` (Slot 4) in Light mode and
/// `SystemAccentColorLight2` (Slot 1) in Dark mode, matching `Common_themeresources_any.xaml` 1:1.
pub fn accent_fill_default(fallback: AdaptiveColor) -> AdaptiveColor {
    let reactive_raw = reactive_accent_color();
    if let Some(palette) = cached_windows_accent_palette(reactive_raw) {
        return palette.adaptive(AccentSlot::Dark1, AccentSlot::Light2);
    }
    let raw = reactive_raw.unwrap_or(fallback);
    AdaptiveColor::new(
        Hsla {
            l: raw.light.l.min(0.45),
            ..raw.light
        },
        Hsla {
            l: raw.dark.l.max(0.66),
            ..raw.dark
        },
    )
}

/// Official `SystemFillColorAttentionBrush` (`Common_themeresources_any.xaml`):
/// `SystemAccentColor` (Slot 3) in Light mode and `SystemAccentColorLight2` (Slot 1) in Dark mode.
pub fn system_attention_accent() -> AdaptiveColor {
    let reactive_raw = reactive_accent_color();
    if let Some(palette) = cached_windows_accent_palette(reactive_raw) {
        return palette.adaptive(AccentSlot::Base, AccentSlot::Light2);
    }
    let fallback = AdaptiveColor::new(rgb(0x0078D4), rgb(0x60CDFF));
    match reactive_raw {
        Some(raw) => AdaptiveColor::new(
            raw.light,
            Hsla {
                l: raw.dark.l.max(0.66),
                ..raw.dark
            },
        ),
        None => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_all_seven_accent_palette_slots() {
        // Synthetic Windows 11 blue AccentPalette (32 bytes, 8 × RGBX)
        let bytes: [u8; 32] = [
            0x99, 0xEB, 0xFF, 0x00, // Slot 0: Light3
            0x60, 0xCD, 0xFF, 0x00, // Slot 1: Light2
            0x28, 0x99, 0xF5, 0x00, // Slot 2: Light1
            0x00, 0x78, 0xD4, 0x00, // Slot 3: Base
            0x00, 0x5F, 0xB8, 0x00, // Slot 4: Dark1
            0x00, 0x45, 0x8A, 0x00, // Slot 5: Dark2
            0x00, 0x2B, 0x5C, 0x00, // Slot 6: Dark3
            0xFF, 0xFF, 0xFF, 0x00, // Slot 7: Unused
        ];
        let pal = WindowsAccentPalette::from_registry_bytes(&bytes).expect("valid 32B palette");
        assert_eq!(pal.slot(AccentSlot::Light3), 0x99EBFF);
        assert_eq!(pal.slot(AccentSlot::Light2), 0x60CDFF);
        assert_eq!(pal.slot(AccentSlot::Light1), 0x2899F5);
        assert_eq!(pal.slot(AccentSlot::Base), 0x0078D4);
        assert_eq!(pal.slot(AccentSlot::Dark1), 0x005FB8);
        assert_eq!(pal.slot(AccentSlot::Dark2), 0x00458A);
        assert_eq!(pal.slot(AccentSlot::Dark3), 0x002B5C);

        let def = pal.adaptive(AccentSlot::Dark1, AccentSlot::Light2);
        assert_eq!(def.light, Hsla::from(rgb(0x005FB8)));
        assert_eq!(def.dark, Hsla::from(rgb(0x60CDFF)));

        let attn = pal.adaptive(AccentSlot::Base, AccentSlot::Light2);
        assert_eq!(attn.light, Hsla::from(rgb(0x0078D4)));
        assert_eq!(attn.dark, Hsla::from(rgb(0x60CDFF)));
    }

    #[test]
    fn rejects_truncated_registry_payload() {
        assert!(WindowsAccentPalette::from_registry_bytes(&[0u8; 27]).is_none());
    }

    #[test]
    fn palette_cache_reuses_entry_and_refreshes_on_accent_change() {
        let cache = AccentPaletteCache::new();
        let pal_a = WindowsAccentPalette {
            light3: 0x99EBFF,
            light2: 0x60CDFF,
            light1: 0x2899F5,
            base: 0x0078D4,
            dark1: 0x005FB8,
            dark2: 0x00458A,
            dark3: 0x002B5C,
        };
        let pal_b = WindowsAccentPalette {
            light3: 0xFFB3C7,
            light2: 0xFF7096,
            light1: 0xE83E6B,
            base: 0xC41E4A,
            dark1: 0x9E1439,
            dark2: 0x7A0C2A,
            dark3: 0x54061B,
        };

        let mut loads = 0usize;
        let blue = Some(AdaptiveColor::new(rgb(0x0078D4), rgb(0x60CDFF)));
        let rose = Some(AdaptiveColor::new(rgb(0xC41E4A), rgb(0xFF7096)));

        assert_eq!(
            cache.get_or_load(blue, || {
                loads += 1;
                Some(pal_a)
            }),
            Some(pal_a)
        );
        assert_eq!(loads, 1);

        // Same reactive accent hits cache without calling loader again.
        assert_eq!(
            cache.get_or_load(blue, || {
                loads += 1;
                Some(pal_b)
            }),
            Some(pal_a)
        );
        assert_eq!(loads, 1);

        // Changed reactive accent immediately invalidates cache and reloads.
        assert_eq!(
            cache.get_or_load(rose, || {
                loads += 1;
                Some(pal_b)
            }),
            Some(pal_b)
        );
        assert_eq!(loads, 2);

        // Transitioning to None also invalidates and reloads.
        assert_eq!(
            cache.get_or_load(None, || {
                loads += 1;
                None
            }),
            None
        );
        assert_eq!(loads, 3);
    }

    #[cfg(windows)]
    #[test]
    fn windows_palette_slots_are_opaque() {
        if let Some(pal) = read_windows_accent_palette() {
            for slot in [
                AccentSlot::Light3,
                AccentSlot::Light2,
                AccentSlot::Light1,
                AccentSlot::Base,
                AccentSlot::Dark1,
                AccentSlot::Dark2,
                AccentSlot::Dark3,
            ] {
                assert!((pal.color(slot).a - 1.0).abs() < f32::EPSILON);
            }
        }
    }
}
