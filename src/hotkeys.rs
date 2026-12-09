use crate::config::{AppConfig, HotkeyAction};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};

#[derive(Default)]
pub struct HotkeyManager {
    registered: Vec<(i32, HotkeyAction)>,
}

impl HotkeyManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Re-registers all enabled hotkeys cleanly using Win32 RegisterHotKey (zero global hooks).
    pub fn sync(&mut self, hwnd: HWND, cfg: &AppConfig) {
        self.unregister_all(hwnd);
        for rule in &cfg.hotkeys {
            if !rule.enabled || rule.vk == 0 {
                continue;
            }
            let mods = HOT_KEY_MODIFIERS(rule.modifiers | MOD_NOREPEAT.0);
            let ok = unsafe { RegisterHotKey(Some(hwnd), rule.id, mods, rule.vk).is_ok() };
            if ok {
                self.registered.push((rule.id, rule.action));
            }
        }
    }

    pub fn unregister_all(&mut self, hwnd: HWND) {
        for (id, _) in self.registered.drain(..) {
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
        }
    }

    pub fn action_for_id(&self, id: i32) -> Option<HotkeyAction> {
        self.registered
            .iter()
            .find(|(rid, _)| *rid == id)
            .map(|(_, act)| *act)
    }
}
