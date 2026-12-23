//! Transient RAII Win32 hooks active strictly while a non-activating (or foreground-fallback)
//! `ContextMenu` chain is visible. Tracks the entire open submenu cascade so clicking inside any
//! child submenu keeps the cascade alive while clicking outside dismisses the root menu cleanly.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicUsize, Ordering};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
            VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SPACE, VK_UP,
        },
        WindowsAndMessaging::*,
    },
};

pub(crate) const WM_MENU_DISMISS: u32 = WM_APP + 39;
pub(crate) const WM_MENU_KEY: u32 = WM_APP + 40;

pub(crate) const MAX_CASCADE_DEPTH: usize = 8;
pub(crate) type ChainEntry = (HWND, (i32, i32, i32, i32));

struct ChainSlot {
    hwnd: AtomicIsize,
    pad_l: AtomicI32,
    pad_t: AtomicI32,
    pad_r: AtomicI32,
    pad_b: AtomicI32,
}

impl ChainSlot {
    const fn new() -> Self {
        Self {
            hwnd: AtomicIsize::new(0),
            pad_l: AtomicI32::new(0),
            pad_t: AtomicI32::new(0),
            pad_r: AtomicI32::new(0),
            pad_b: AtomicI32::new(0),
        }
    }
}

static ACTIVE_ROOT: AtomicIsize = AtomicIsize::new(0);
static CHAIN_LEN: AtomicUsize = AtomicUsize::new(0);
static CHAIN: [ChainSlot; MAX_CASCADE_DEPTH] = [
    ChainSlot::new(),
    ChainSlot::new(),
    ChainSlot::new(),
    ChainSlot::new(),
    ChainSlot::new(),
    ChainSlot::new(),
    ChainSlot::new(),
    ChainSlot::new(),
];
static HAS_SELECTION: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_selection(active: bool) {
    HAS_SELECTION.store(active, Ordering::Release);
}

/// Updates the active cascade window list (`[(hwnd, (pad_l, pad_t, pad_r, pad_b)), ...]`)
/// whenever a submenu opens or closes.
pub(crate) fn set_chain(root: HWND, entries: &[ChainEntry]) {
    if ACTIVE_ROOT.load(Ordering::Acquire) != root.0 as isize {
        return;
    }
    write_chain(entries);
}

fn write_chain(entries: &[ChainEntry]) {
    let count = entries.len().min(MAX_CASCADE_DEPTH);
    for (i, &(hwnd, pad)) in entries.iter().take(count).enumerate() {
        CHAIN[i].hwnd.store(hwnd.0 as isize, Ordering::Release);
        CHAIN[i].pad_l.store(pad.0.max(0), Ordering::Release);
        CHAIN[i].pad_t.store(pad.1.max(0), Ordering::Release);
        CHAIN[i].pad_r.store(pad.2.max(0), Ordering::Release);
        CHAIN[i].pad_b.store(pad.3.max(0), Ordering::Release);
    }
    CHAIN_LEN.store(count, Ordering::Release);
}

pub(crate) fn modifier_key_down() -> bool {
    let down =
        |vk: VIRTUAL_KEY| unsafe { (GetAsyncKeyState(i32::from(vk.0)) as u16 & 0x8000) != 0 };
    down(VK_CONTROL) || down(VK_MENU) || down(VK_LWIN) || down(VK_RWIN)
}

pub(crate) struct ActiveHooks {
    owner_raw: isize,
    mouse: HHOOK,
    keyboard: HHOOK,
    fg_event: HWINEVENTHOOK,
}

impl ActiveHooks {
    pub(crate) fn install(hwnd: HWND, pad: (i32, i32, i32, i32)) -> Self {
        let owner_raw = hwnd.0 as isize;
        // If another passive menu is already active in this process, dismiss it first so it
        // never gets stranded without hooks when this menu claims `ACTIVE_ROOT`.
        let prev = ACTIVE_ROOT.swap(owner_raw, Ordering::AcqRel);
        if prev != 0 && prev != owner_raw {
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(prev as *mut _)),
                    WM_MENU_DISMISS,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
        write_chain(&[(hwnd, pad)]);
        unsafe {
            Self {
                owner_raw,
                mouse: SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0)
                    .unwrap_or_default(),
                keyboard: SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_hook), None, 0)
                    .unwrap_or_default(),
                fg_event: SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(fg_hook),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                ),
            }
        }
    }
}

impl Drop for ActiveHooks {
    fn drop(&mut self) {
        if ACTIVE_ROOT
            .compare_exchange(self.owner_raw, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            CHAIN_LEN.store(0, Ordering::Release);
            HAS_SELECTION.store(false, Ordering::Release);
        }
        unsafe {
            if !self.mouse.is_invalid() {
                let _ = UnhookWindowsHookEx(self.mouse);
            }
            if !self.keyboard.is_invalid() {
                let _ = UnhookWindowsHookEx(self.keyboard);
            }
            if !self.fg_event.is_invalid() {
                let _ = UnhookWinEvent(self.fg_event);
            }
        }
    }
}

fn is_in_chain(target_raw: isize) -> bool {
    let len = CHAIN_LEN.load(Ordering::Acquire).min(MAX_CASCADE_DEPTH);
    (0..len).any(|i| CHAIN[i].hwnd.load(Ordering::Acquire) == target_raw)
}

unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0
        && matches!(
            wp.0 as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
        && let root_raw = ACTIVE_ROOT.load(Ordering::Acquire)
        && root_raw != 0
    {
        // `MSLLHOOKSTRUCT.pt` is always in physical screen pixels, even in DPI-unaware processes.
        // Temporarily switch the hook thread to PMv2 so `GetWindowRect` returns matching physical
        // coordinates on scaled monitors.
        let prev_dpi =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let pt = unsafe { (*(lp.0 as *const MSLLHOOKSTRUCT)).pt };
        let len = CHAIN_LEN.load(Ordering::Acquire).min(MAX_CASCADE_DEPTH);
        let mut inside_any = false;
        for slot in CHAIN.iter().take(len) {
            let raw = slot.hwnd.load(Ordering::Acquire);
            if raw == 0 {
                continue;
            }
            let hwnd = HWND(raw as *mut _);
            let mut rc = RECT::default();
            if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
                let pl = slot.pad_l.load(Ordering::Acquire);
                let pt_pad = slot.pad_t.load(Ordering::Acquire);
                let pr = slot.pad_r.load(Ordering::Acquire);
                let pb = slot.pad_b.load(Ordering::Acquire);
                if pt.x >= rc.left + pl
                    && pt.x < rc.right - pr
                    && pt.y >= rc.top + pt_pad
                    && pt.y < rc.bottom - pb
                {
                    inside_any = true;
                    break;
                }
            }
        }
        if !prev_dpi.is_invalid() {
            let _ = unsafe { SetThreadDpiAwarenessContext(prev_dpi) };
        }
        if !inside_any {
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(root_raw as *mut _)),
                    WM_MENU_DISMISS,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

unsafe extern "system" fn key_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Only intercept unmodified `WM_KEYDOWN` so system combos (`Alt+Enter`, `Alt+Space`,
    // `Ctrl+Esc`, `Win+Up/Down`, etc.) pass through untouched.
    if code >= 0
        && wp.0 as u32 == WM_KEYDOWN
        && !modifier_key_down()
        && let root_raw = ACTIVE_ROOT.load(Ordering::Acquire)
        && root_raw != 0
    {
        let hwnd = HWND(root_raw as *mut _);
        let vk = unsafe { (*(lp.0 as *const KBDLLHOOKSTRUCT)).vkCode as u16 };
        let is_nav = vk == VK_ESCAPE.0
            || vk == VK_DOWN.0
            || vk == VK_UP.0
            || vk == VK_LEFT.0
            || vk == VK_RIGHT.0
            || vk == VK_HOME.0
            || vk == VK_END.0;
        let is_accept =
            (vk == VK_RETURN.0 || vk == VK_SPACE.0) && HAS_SELECTION.load(Ordering::Acquire);
        let is_mnemonic = matches!(vk, 0x30..=0x39 | 0x41..=0x5A);
        if is_nav || is_accept || is_mnemonic {
            let _ = unsafe {
                PostMessageW(Some(hwnd), WM_MENU_KEY, WPARAM(usize::from(vk)), LPARAM(0))
            };
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

unsafe extern "system" fn fg_hook(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let root_raw = ACTIVE_ROOT.load(Ordering::Acquire);
    if root_raw != 0 && !is_in_chain(hwnd.0 as isize) {
        let _ = unsafe {
            PostMessageW(
                Some(HWND(root_raw as *mut _)),
                WM_MENU_DISMISS,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}
