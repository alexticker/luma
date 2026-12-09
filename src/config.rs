use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en-US")]
    EnUs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorOverride {
    pub custom_name: Option<String>,
    pub min_brightness: u32,
    pub max_brightness: u32,
    pub hidden: bool,
    pub disable_ddcci: bool,
    pub custom_vcp: Option<u8>,
    pub use_sdr_when_hdr: bool,
}

impl Default for MonitorOverride {
    fn default() -> Self {
        Self {
            custom_name: None,
            min_brightness: 0,
            max_brightness: 100,
            hidden: false,
            disable_ddcci: false,
            custom_vcp: None,
            use_sdr_when_hdr: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduleRule {
    pub id: u32,
    pub enabled: bool,
    pub hour: u8,
    pub minute: u8,
    pub brightness: u32,
    pub smooth_transition: bool,
    pub label: String,
}

impl Default for ScheduleRule {
    fn default() -> Self {
        Self {
            id: 1,
            enabled: false,
            hour: 21,
            minute: 0,
            brightness: 35,
            smooth_transition: true,
            label: "夜间护眼".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    BrightnessUp,
    BrightnessDown,
    ToggleFlyout,
    DisplaysOff,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyRule {
    pub id: i32,
    pub enabled: bool,
    /// Win32 MOD_* flags: MOD_ALT=1, MOD_CONTROL=2, MOD_SHIFT=4, MOD_WIN=8
    pub modifiers: u32,
    /// Win32 VK_* code
    pub vk: u32,
    pub action: HotkeyAction,
}

impl Default for HotkeyRule {
    fn default() -> Self {
        Self {
            id: 1,
            enabled: false,
            modifiers: 0x0002 | 0x0001, // Ctrl+Alt
            vk: 0x26,                   // VK_UP
            action: HotkeyAction::BrightnessUp,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme_mode: ThemeMode,
    pub language: Language,
    pub open_at_login: bool,
    pub auto_check_updates: bool,
    pub linked_sliders: bool,
    pub scroll_step: i32,
    pub invert_scroll: bool,
    pub hotkey_step: i32,
    pub hdr_sdr_control: bool,
    pub software_gamma_fallback: bool,
    pub show_contrast: bool,
    pub show_input_source: bool,
    pub show_sleep_button: bool,
    pub apply_schedule_on_startup: bool,
    pub schedules: Vec<ScheduleRule>,
    pub hotkeys: Vec<HotkeyRule>,
    pub monitor_overrides: HashMap<String, MonitorOverride>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::System,
            language: Language::Auto,
            open_at_login: false,
            auto_check_updates: true,
            linked_sliders: false,
            scroll_step: 5,
            invert_scroll: false,
            hotkey_step: 10,
            hdr_sdr_control: true,
            software_gamma_fallback: false,
            show_contrast: false,
            show_input_source: false,
            show_sleep_button: true,
            apply_schedule_on_startup: true,
            schedules: vec![
                ScheduleRule {
                    id: 1,
                    enabled: false,
                    hour: 8,
                    minute: 30,
                    brightness: 80,
                    smooth_transition: true,
                    label: "日间明亮".to_string(),
                },
                ScheduleRule {
                    id: 2,
                    enabled: false,
                    hour: 21,
                    minute: 30,
                    brightness: 35,
                    smooth_transition: true,
                    label: "夜间护眼".to_string(),
                },
            ],
            hotkeys: vec![
                HotkeyRule {
                    id: 101,
                    enabled: false,
                    modifiers: 0x0002 | 0x0001, // Ctrl+Alt+Up
                    vk: 0x26,
                    action: HotkeyAction::BrightnessUp,
                },
                HotkeyRule {
                    id: 102,
                    enabled: false,
                    modifiers: 0x0002 | 0x0001, // Ctrl+Alt+Down
                    vk: 0x28,
                    action: HotkeyAction::BrightnessDown,
                },
                HotkeyRule {
                    id: 103,
                    enabled: false,
                    modifiers: 0x0002 | 0x0001, // Ctrl+Alt+L
                    vk: 0x4C,
                    action: HotkeyAction::ToggleFlyout,
                },
                HotkeyRule {
                    id: 104,
                    enabled: false,
                    modifiers: 0x0002 | 0x0001, // Ctrl+Alt+End
                    vk: 0x23,
                    action: HotkeyAction::DisplaysOff,
                },
            ],
            monitor_overrides: HashMap::new(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir());
        base.join("Luma").join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&text) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    pub fn override_for(&self, key: &str) -> MonitorOverride {
        self.monitor_overrides
            .get(key)
            .cloned()
            .unwrap_or_default()
    }

    pub fn override_mut(&mut self, key: &str) -> &mut MonitorOverride {
        self.monitor_overrides
            .entry(key.to_string())
            .or_default()
    }
}

pub fn format_hotkey(modifiers: u32, vk: u32) -> String {
    let mut parts = Vec::new();
    if modifiers & 0x0002 != 0 {
        parts.push("Ctrl");
    }
    if modifiers & 0x0001 != 0 {
        parts.push("Alt");
    }
    if modifiers & 0x0004 != 0 {
        parts.push("Shift");
    }
    if modifiers & 0x0008 != 0 {
        parts.push("Win");
    }
    let key_str = match vk {
        0x26 => "↑".to_string(),
        0x28 => "↓".to_string(),
        0x25 => "←".to_string(),
        0x27 => "→".to_string(),
        0x23 => "End".to_string(),
        0x24 => "Home".to_string(),
        0x21 => "PgUp".to_string(),
        0x22 => "PgDn".to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        _ => format!("0x{:02X}", vk),
    };
    parts.push(&key_str);
    parts.join(" + ")
}
