//! Official Microsoft WinUI 3 control dimensions, corner radii, and Segoe UI Variable Type Ramp.

/// `ControlCornerRadius` (4px): buttons, text inputs, nav items, settings cards.
pub const CONTROL_CORNER_RADIUS: f32 = 4.0;
/// `OverlayCornerRadius` (8px): dialogs, flyouts, popovers, NavigationView content layer.
pub const OVERLAY_CORNER_RADIUS: f32 = 8.0;

/// Standard interactive button / input height (`32px`).
pub const CONTROL_HEIGHT: f32 = 32.0;

/// `NavigationView` left pane metrics (`NavigationView_themeresources.xaml` / Win11 standard 32px titlebar).
pub const TITLE_BAR_HEIGHT: f32 = 32.0;
pub const NAV_PANE_WIDTH: f32 = 188.0;
pub const NAV_ITEM_HEIGHT: f32 = 36.0;
pub const NAV_ITEM_GAP: f32 = 2.0;
pub const NAV_ITEM_STRIDE: f32 = NAV_ITEM_HEIGHT + NAV_ITEM_GAP;
pub const NAV_INDICATOR_WIDTH: f32 = 3.0;
pub const NAV_INDICATOR_HEIGHT: f32 = 16.0;
pub const NAV_INDICATOR_RADIUS: f32 = 2.0;

/// `ToggleSwitch` official geometry (`ToggleSwitch_themeresources.xaml`).
pub const SWITCH_TRACK_WIDTH: f32 = 40.0;
pub const SWITCH_TRACK_HEIGHT: f32 = 20.0;
pub const SWITCH_THUMB_SIZE: f32 = 12.0;
pub const SWITCH_THUMB_TRAVEL: f32 = 20.0;

/// `Slider` official geometry (`Slider_themeresources.xaml`).
pub const SLIDER_TRACK_HEIGHT: f32 = 4.0;
pub const SLIDER_TRACK_RADIUS: f32 = 2.0;
pub const SLIDER_THUMB_OUTER: f32 = 18.0;
pub const SLIDER_THUMB_INNER: f32 = 10.0;

/// `SettingsCard` official geometry (CommunityToolkit.WinUI.Controls).
pub const SETTINGS_CARD_MIN_HEIGHT: f32 = 56.0;
pub const SETTINGS_SUB_ROW_MIN_HEIGHT: f32 = 48.0;
pub const SETTINGS_CARD_PAD_X: f32 = 16.0;
pub const SETTINGS_SUB_ROW_INDENT: f32 = 52.0;

/// Official WinUI 3 Type Ramp (`Segoe UI Variable`, points).
pub const TYPE_TITLE: f32 = 28.0;
pub const TYPE_SUBTITLE: f32 = 20.0;
pub const TYPE_BODY_STRONG: f32 = 14.0;
pub const TYPE_BODY: f32 = 14.0;
pub const TYPE_CAPTION: f32 = 12.0;
pub const TYPE_SMALL_CAPTION: f32 = 11.0;

/// Official Windows 11 UI font family stack.
pub const FONT_UI: &str = "Segoe UI Variable";
/// Official Windows 11 icon font family.
pub const FONT_ICONS: &str = "Segoe Fluent Icons";
