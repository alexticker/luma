use crate::config::Language;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    ZhCn,
    EnUs,
}

/// Detects the current Windows user UI language (`LANG_CHINESE` = 0x04 -> `ZhCn`, otherwise `EnUs`).
pub fn system_locale() -> Locale {
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if (lang_id & 0x03FF) == 0x04 {
        Locale::ZhCn
    } else {
        Locale::EnUs
    }
}

pub fn resolve_locale(lang: Language) -> Locale {
    match lang {
        Language::Auto => system_locale(),
        Language::ZhCn => Locale::ZhCn,
        Language::EnUs => Locale::EnUs,
    }
}

pub fn strings(lang: Language) -> &'static Strings {
    match resolve_locale(lang) {
        Locale::ZhCn => &ZH_CN,
        Locale::EnUs => &EN_US,
    }
}

#[allow(dead_code)]
pub struct Strings {
    pub locale: Locale,
    // Common
    pub on: &'static str,
    pub off: &'static str,
    pub no_displays: &'static str,
    // Navigation tabs
    pub tab_general: &'static str,
    pub tab_displays: &'static str,
    pub tab_schedules: &'static str,
    pub tab_hotkeys: &'static str,
    // Tray context menu & flyout footer
    pub menu_open_flyout: &'static str,
    pub menu_link_displays: &'static str,
    pub menu_unlink_displays: &'static str,
    pub menu_refresh: &'static str,
    pub menu_turn_off: &'static str,
    pub menu_turn_off_this: &'static str,
    pub menu_settings: &'static str,
    pub menu_exit: &'static str,
    // General tab
    pub sec_appearance: &'static str,
    pub autostart: &'static str,
    pub app_theme: &'static str,
    pub theme_system: &'static str,
    pub theme_dark: &'static str,
    pub theme_light: &'static str,
    pub language: &'static str,
    pub lang_auto: &'static str,
    pub sec_brightness: &'static str,
    pub link_sliders: &'static str,
    pub link_sliders_desc: &'static str,
    pub scroll_step: &'static str,
    pub invert_scroll: &'static str,
    pub hdr_awareness: &'static str,
    pub hdr_awareness_desc: &'static str,
    pub software_gamma: &'static str,
    pub software_gamma_desc: &'static str,
    pub sec_flyout: &'static str,
    pub show_contrast: &'static str,
    pub show_input: &'static str,
    pub show_sleep: &'static str,
    // Displays tab
    pub rescan: &'static str,
    pub primary_display: &'static str,
    pub hdr_active: &'static str,
    pub hdr_ready: &'static str,
    pub hdr_turn_on: &'static str,
    pub hdr_turn_off: &'static str,
    pub backend_internal: &'static str,
    pub backend_software: &'static str,
    pub backend_unsupported: &'static str,
    pub brightness_range: &'static str,
    pub min_brightness: &'static str,
    pub max_brightness: &'static str,
    pub sdr_when_hdr: &'static str,
    pub hide_display: &'static str,
    // Schedules tab
    pub add_schedule: &'static str,
    pub apply_sched_startup: &'static str,
    pub sec_schedule_list: &'static str,
    pub transition_smooth: &'static str,
    pub transition_instant: &'static str,
    pub label_hour: &'static str,
    pub label_minute: &'static str,
    pub label_brightness: &'static str,
    // Hotkeys tab
    pub hotkey_step: &'static str,
    pub sec_keybindings: &'static str,
    pub hk_brightness_up: &'static str,
    pub hk_brightness_down: &'static str,
    pub hk_toggle_flyout: &'static str,
    pub hk_displays_off: &'static str,
    pub hk_recording: &'static str,
    // About & Updates
    pub sec_about: &'static str,
    pub auto_check_updates: &'static str,
    pub auto_check_updates_desc: &'static str,
    pub btn_check_updates: &'static str,
    pub btn_please_wait: &'static str,
    pub btn_update_now: &'static str,
    pub update_idle_desc: &'static str,
    pub update_checking_desc: &'static str,
    pub update_up_to_date: &'static str,
    pub update_unpublished: &'static str,
    pub update_err_network: &'static str,
    pub update_err_rate_limit: &'static str,
    pub update_err_no_asset: &'static str,
    pub update_err_invalid: &'static str,
    pub update_err_checksum: &'static str,
    pub update_err_install: &'static str,
}

impl Strings {
    pub fn tray_multi_display_tip(&self, count: usize, brightness: u32) -> String {
        match self.locale {
            Locale::ZhCn => format!("Luma · {count} 台显示器 ({brightness}%)"),
            Locale::EnUs => format!("Luma · {count} displays ({brightness}%)"),
        }
    }

    pub fn update_available_desc(&self, ver: &str) -> String {
        match self.locale {
            Locale::ZhCn => format!("发现新版本 {ver}"),
            Locale::EnUs => format!("Update available: {ver}"),
        }
    }

    pub fn update_downloading_desc(&self, pct: u8) -> String {
        match self.locale {
            Locale::ZhCn => format!("正在下载更新... {pct}%"),
            Locale::EnUs => format!("Downloading update... {pct}%"),
        }
    }

    pub fn menu_update_available(&self, ver: &str) -> String {
        match self.locale {
            Locale::ZhCn => format!("有可用更新 ({ver})"),
            Locale::EnUs => format!("Update available ({ver})"),
        }
    }

    pub fn flyout_update_pill(&self, ver: &str) -> String {
        match self.locale {
            Locale::ZhCn => format!("更新 {ver}"),
            Locale::EnUs => format!("Update {ver}"),
        }
    }
}

pub const ZH_CN: Strings = Strings {
    locale: Locale::ZhCn,
    on: "开",
    off: "关",
    no_displays: "未检测到显示器",
    tab_general: "常规",
    tab_displays: "显示器",
    tab_schedules: "定时调光",
    tab_hotkeys: "快捷键",
    menu_open_flyout: "打开亮度面板",
    menu_link_displays: "多屏亮度联动",
    menu_unlink_displays: "取消多屏联动",
    menu_refresh: "刷新显示器",
    menu_turn_off: "关闭显示器",
    menu_turn_off_this: "关闭此显示器",
    menu_settings: "设置",
    menu_exit: "退出",
    sec_appearance: "外观与启动",
    autostart: "开机自动启动",
    app_theme: "应用主题",
    theme_system: "跟随系统",
    theme_dark: "深色",
    theme_light: "浅色",
    language: "语言",
    lang_auto: "自动",
    sec_brightness: "亮度调节",
    link_sliders: "多屏亮度联动",
    link_sliders_desc: "拖动任一滑块时同步调节全部显示器",
    scroll_step: "滚轮步进",
    invert_scroll: "反转滚轮方向",
    hdr_awareness: "HDR 感知",
    hdr_awareness_desc: "HDR 开启时调节 Windows SDR 内容亮度",
    software_gamma: "软件调光兜底",
    software_gamma_desc: "仅对不支持 DDC/CI 的显示器生效",
    sec_flyout: "悬浮面板",
    show_contrast: "显示对比度滑块",
    show_input: "显示输入源标签",
    show_sleep: "显示关闭显示器按钮",
    rescan: "重新扫描",
    primary_display: "主显示器",
    hdr_active: "HDR 已开启",
    hdr_ready: "支持 HDR",
    hdr_turn_on: "开启 HDR",
    hdr_turn_off: "关闭 HDR",
    backend_internal: "内置屏",
    backend_software: "软件调光",
    backend_unsupported: "不支持 DDC/CI",
    brightness_range: "亮度范围 (%)",
    min_brightness: "最低亮度",
    max_brightness: "最高亮度",
    sdr_when_hdr: "HDR 时调节 SDR 亮度",
    hide_display: "在悬浮面板中隐藏",
    add_schedule: "+ 添加",
    apply_sched_startup: "启动时应用当前时段亮度",
    sec_schedule_list: "时段列表",
    transition_smooth: "平滑渐变",
    transition_instant: "即时切换",
    label_hour: "时",
    label_minute: "分",
    label_brightness: "亮度 (%)",
    hotkey_step: "调节步进",
    sec_keybindings: "按键绑定",
    hk_brightness_up: "提高亮度",
    hk_brightness_down: "降低亮度",
    hk_toggle_flyout: "显示 / 隐藏面板",
    hk_displays_off: "关闭显示器",
    hk_recording: "请按下组合键...",
    sec_about: "关于",
    auto_check_updates: "自动检查更新",
    auto_check_updates_desc: "应用启动时检查新版本",
    btn_check_updates: "检查更新",
    btn_please_wait: "请稍候...",
    btn_update_now: "更新并重启",
    update_idle_desc: "从 GitHub 检查最新版本",
    update_checking_desc: "正在检查更新...",
    update_up_to_date: "已是最新版本",
    update_unpublished: "尚未发布稳定版本",
    update_err_network: "网络请求失败，请检查网络连接",
    update_err_rate_limit: "GitHub 请求频率受限，请稍后再试",
    update_err_no_asset: "该版本暂无适配当前架构的安装包",
    update_err_invalid: "更新清单格式无效",
    update_err_checksum: "文件校验失败，已取消更新",
    update_err_install: "更新安装失败，请检查写入权限",
};

pub const EN_US: Strings = Strings {
    locale: Locale::EnUs,
    on: "On",
    off: "Off",
    no_displays: "No displays detected",
    tab_general: "General",
    tab_displays: "Displays",
    tab_schedules: "Schedules",
    tab_hotkeys: "Hotkeys",
    menu_open_flyout: "Open brightness panel",
    menu_link_displays: "Link displays",
    menu_unlink_displays: "Unlink displays",
    menu_refresh: "Refresh displays",
    menu_turn_off: "Turn off displays",
    menu_turn_off_this: "Turn off this display",
    menu_settings: "Settings",
    menu_exit: "Exit",
    sec_appearance: "Appearance & startup",
    autostart: "Start with Windows",
    app_theme: "App theme",
    theme_system: "System",
    theme_dark: "Dark",
    theme_light: "Light",
    language: "Language",
    lang_auto: "Auto",
    sec_brightness: "Brightness",
    link_sliders: "Link monitor brightness",
    link_sliders_desc: "Adjust all displays together when dragging a slider",
    scroll_step: "Scroll step",
    invert_scroll: "Invert scroll direction",
    hdr_awareness: "HDR awareness",
    hdr_awareness_desc: "Adjust Windows SDR content brightness while HDR is active",
    software_gamma: "Software dimming fallback",
    software_gamma_desc: "Used only for displays without DDC/CI support",
    sec_flyout: "Flyout",
    show_contrast: "Show contrast slider",
    show_input: "Show input source badge",
    show_sleep: "Show turn off displays button",
    rescan: "Refresh",
    primary_display: "Primary",
    hdr_active: "HDR active",
    hdr_ready: "HDR ready",
    hdr_turn_on: "Turn on HDR",
    hdr_turn_off: "Turn off HDR",
    backend_internal: "Internal",
    backend_software: "Software",
    backend_unsupported: "No DDC/CI",
    brightness_range: "Brightness range (%)",
    min_brightness: "Min level",
    max_brightness: "Max level",
    sdr_when_hdr: "SDR brightness in HDR",
    hide_display: "Hide from flyout",
    add_schedule: "+ Add",
    apply_sched_startup: "Apply active schedule on startup",
    sec_schedule_list: "Schedules",
    transition_smooth: "Smooth",
    transition_instant: "Instant",
    label_hour: "Hour",
    label_minute: "Min",
    label_brightness: "Level (%)",
    hotkey_step: "Step size",
    sec_keybindings: "Shortcuts",
    hk_brightness_up: "Increase brightness",
    hk_brightness_down: "Decrease brightness",
    hk_toggle_flyout: "Toggle flyout",
    hk_displays_off: "Turn off displays",
    hk_recording: "Press keys...",
    sec_about: "About",
    auto_check_updates: "Automatically check for updates",
    auto_check_updates_desc: "Check for new releases on startup",
    btn_check_updates: "Check for updates",
    btn_please_wait: "Please wait...",
    btn_update_now: "Update & restart",
    update_idle_desc: "Check GitHub for the latest release",
    update_checking_desc: "Checking for updates...",
    update_up_to_date: "You're up to date",
    update_unpublished: "No stable release published yet",
    update_err_network: "Network error while checking or downloading",
    update_err_rate_limit: "GitHub rate limit reached; try again later",
    update_err_no_asset: "No binary available for this architecture",
    update_err_invalid: "Invalid release manifest",
    update_err_checksum: "Checksum verification failed",
    update_err_install: "Failed to install update; check write permissions",
};
