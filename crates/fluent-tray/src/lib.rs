//! Native Windows 11 WinUI 3 `DesktopAcrylic` `MenuFlyout` ([`ContextMenu`] / [`ThreadedMenu`])
//! rendered on `Windows.UI.Composition`, aligned strictly with Microsoft's official
//! `microsoft-ui-xaml` tokens and controls.
//!
//! # Highlights
//! - **Zero `windows` crate leakage**: public API uses plain Rust types ([`Point`], `isize`,
//!   [`Error`], [`RgbaIcon`]), automatic thread COM STA setup, [`ContextMenu::show_at_cursor`],
//!   and optional `raw-window-handle` support (`--features raw-window-handle`).
//! - **Pixel-verified WinUI 3 visuals**: real-time Windows 11 `DesktopAcrylic` (`HostBackdropBrush`),
//!   official `ThemeShadow`, 1px vector hairline border, 120fps GPU `MenuPopupThemeTransition`,
//!   and jitter-free GPU hover/press pills.
//! - **Automatic OS & accessibility support**: follows Windows Light/Dark mode, accent color,
//!   **Transparency effects** (`EnableTransparency == 0`), **High Contrast**, Windows 10
//!   (build < 22000) solid fallback, [`FlowDirection`] RTL mirroring, and native Windows
//!   **UI Automation** (screen readers & automated UI testing).
//! - **Complete native WinUI 3 `MenuFlyout` controls**:
//!   - [`MenuItem::action`], [`MenuItem::toggle`] (`ToggleMenuFlyoutItem`), [`MenuItem::radio`]
//!     (`RadioMenuFlyoutItem`), cascading [`MenuItem::submenu`] (`MenuFlyoutSubItem`),
//!     [`MenuItem::split`] (`SplitMenuFlyoutItem`), and [`MenuItem::separator`].
//!   - Official dual [`Density`] (`Compact` 28 DIP narrow / `Comfortable` 36 DIP touch).
//!   - Unified `.icon(...)` accepting `Segoe Fluent Icons` glyphs, custom [`SvgIcon`] paths
//!     (filled, `even-odd`, or stroked), or full-color [`RgbaIcon`] bitmaps.
//!   - Automatic vertical `ScrollViewer` mouse-wheel and keyboard scrolling for tall menus.
//!   - Event-driven (`show` / `on_event`) AND synchronous blocking (`popup` / `popup_at_cursor`)
//!     modes on both single-threaded [`ContextMenu<Id>`] and `Send + Sync` [`ThreadedMenu<Id>`].
//!
//! # Example (Typed Action Enum + Blocking `popup_at_cursor`)
//! ```no_run
//! use fluent_tray::{ContextMenu, Density, Menu, MenuItem, ShowOptions, SvgIcon, Theme};
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq)]
//! enum Action {
//!     Open,
//!     AutoStart,
//!     ThemeSystem,
//!     ThemeLight,
//!     ThemeDark,
//!     ShareDefault,
//!     ShareCopyLink,
//!     Exit,
//! }
//!
//! let menu = ContextMenu::<Action>::builder().build()?;
//! let items = Menu::new()
//!     .with(MenuItem::action(Action::Open, "Open").icon('\u{E706}').shortcut("Ctrl+O"))
//!     .with_separator()
//!     .with(MenuItem::toggle(Action::AutoStart, "Launch at startup", true).icon('\u{E713}'))
//!     .with(
//!         MenuItem::split(
//!             Action::ShareDefault,
//!             "Share",
//!             Menu::new().with(MenuItem::action(Action::ShareCopyLink, "Copy link")),
//!         )
//!         .icon('\u{E72D}'),
//!     )
//!     .with(
//!         MenuItem::submenu(
//!             "Theme",
//!             Menu::new().with_radio_group(
//!                 [
//!                     (Action::ThemeSystem, "System"),
//!                     (Action::ThemeLight, "Light"),
//!                     (Action::ThemeDark, "Dark"),
//!                 ],
//!                 &Action::ThemeSystem,
//!             ),
//!         )
//!         .icon('\u{E790}'),
//!     )
//!     .with_separator()
//!     .with(
//!         MenuItem::action(Action::Exit, "Exit").icon(
//!             SvgIcon::stroke("M12 2v10M6.4 6.6a8 8 0 1 0 11.2 0", 1.75).viewbox(24.0),
//!         ),
//!     );
//!
//! if let Some(action) = menu.popup_at_cursor(
//!     &items,
//!     ShowOptions::taskbar().theme(Theme::System).density(Density::Compact),
//! ) {
//!     println!("selected: {action:?}");
//! }
//! # Ok::<(), fluent_tray::Error>(())
//! ```
//!
//! # Example (Thread-Safe `ThreadedMenu` from Any Thread)
//! ```no_run
//! use fluent_tray::{Menu, MenuItem, ShowOptions, ThreadedMenu};
//!
//! let menu = ThreadedMenu::spawn(|id: String| println!("clicked: {id}"))?;
//! let items = Menu::new()
//!     .with(MenuItem::action("settings", "Settings").icon('\u{E713}'))
//!     .with(MenuItem::action("exit", "Exit").icon('\u{E7E8}'));
//! menu.show_at_cursor(&items, ShowOptions::overflow_tray());
//! # Ok::<(), fluent_tray::Error>(())
//! ```

mod acrylic;
mod composition;
mod hooks;
mod layout;
mod menu;
mod render;
mod svg;
mod theme;
mod uia;

use std::fmt;
use std::ops::Deref;

pub use layout::{place_menu_px, place_submenu_px, place_taskbar_menu_px};
pub use menu::{ContextMenu, ContextMenuBuilder, ThreadedMenu};

/// Returns the current cursor position in physical screen pixels.
pub fn cursor_position() -> Option<Point> {
    theme::cursor_position()
}

/// Result alias returned by `fluent-tray` operations.
pub type Result<T> = std::result::Result<T, Error>;

/// High-level failure category for [`Error`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Failed to initialize COM Single-Threaded Apartment (e.g. thread already initialized as MTA).
    ComInit,
    /// Failed to create or configure the Win32 popup window.
    WindowCreation,
    /// Failed to create Direct3D 11, Direct2D, DirectWrite, or Windows Composition resources.
    Graphics,
    /// Another Win32 or thread initialization error.
    Other,
}

/// Error returned when initializing Win32 / Direct2D / Windows Composition resources fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
    hresult: i32,
    message: String,
}

impl Error {
    pub(crate) fn from_win(kind: ErrorKind, err: windows_core::Error) -> Self {
        Self {
            kind,
            hresult: err.code().0,
            message: err.message(),
        }
    }

    pub(crate) fn custom(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            hresult: 0,
            message: message.into(),
        }
    }

    /// Categorized error kind.
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Underlying Win32 / COM `HRESULT` code (`0` for non-HRESULT errors).
    pub const fn hresult(&self) -> i32 {
        self.hresult
    }

    /// Human-readable error message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.message.is_empty() {
            write!(f, "{:?} error (0x{:08X})", self.kind, self.hresult as u32)
        } else if self.hresult != 0 {
            write!(f, "{} (0x{:08X})", self.message, self.hresult as u32)
        } else {
            f.write_str(&self.message)
        }
    }
}

impl std::error::Error for Error {}

/// Screen-space anchor coordinate in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

impl From<(i32, i32)> for Point {
    fn from((x, y): (i32, i32)) -> Self {
        Self { x, y }
    }
}

impl From<[i32; 2]> for Point {
    fn from([x, y]: [i32; 2]) -> Self {
        Self { x, y }
    }
}

/// Theme preference for a [`ContextMenu`] or [`ThreadedMenu`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    /// Follows the Windows `AppsUseLightTheme` setting (and High Contrast when enabled).
    #[default]
    System,
    /// Forces Light appearance (unless Windows High Contrast is active).
    Light,
    /// Forces Dark appearance (unless Windows High Contrast is active).
    Dark,
}

/// Positioning strategy for [`ContextMenu::show`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    /// Pins Y flush against the taskbar edge (`rcWork`) and tracks cursor X (standard tray menu).
    #[default]
    Taskbar,
    /// Anchors both X and Y to the anchor point (e.g. inside `^` overflow tray or app windows).
    Cursor,
}

/// Official WinUI 3 `MenuFlyoutItem` vertical density (`MenuFlyout_themeresources.xaml:260-261`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    /// `MenuFlyoutItemThemePaddingNarrow` (`11, 4, 11, 5`, 28 DIP row height) — default for
    /// mouse and keyboard invocation.
    #[default]
    Compact,
    /// `MenuFlyoutItemThemePadding` (`11, 8, 11, 9`, 36 DIP row height) — touch / spacious layout.
    Comfortable,
}

/// Text and layout reading direction (`WinUI 3 FlowDirection`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlowDirection {
    /// Standard Left-to-Right layout.
    #[default]
    LeftToRight,
    /// Mirrored Right-to-Left layout (icons/checks on right, chevrons/shortcuts on left,
    /// submenus open leftward by default, `Left`/`Right` arrow keys swap).
    RightToLeft,
    /// Follows the current Windows user locale reading direction (`LOCALE_IREADINGLAYOUT`).
    System,
}

/// Unified event emitted by [`ContextMenu`] and [`ThreadedMenu`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MenuEvent<Id = String> {
    /// User activated an action, toggle, radio, or split primary item (menu has already closed).
    Selected(Id),
    /// Keyboard or pointer focus moved to an item (`None` when focus leaves all items or a
    /// submenu header without an ID is hovered).
    Hovered(Option<Id>),
    /// Menu closed without activating an item (click outside, `Esc`, focus loss, or `hide()`).
    Dismissed,
}

/// Display options for [`ContextMenu::show`] / [`ThreadedMenu::show`].
///
/// Prefer the preset constructors [`ShowOptions::taskbar`], [`ShowOptions::cursor`], and
/// [`ShowOptions::overflow_tray`], chained with `.theme(...)` / `.density(...)` /
/// `.flow_direction(...)` / `.transparency(...)`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ShowOptions {
    theme: Theme,
    placement: Placement,
    density: Density,
    flow_direction: FlowDirection,
    passive: bool,
    transparency: Option<bool>,
    max_width: f32,
}

impl Default for ShowOptions {
    fn default() -> Self {
        Self::taskbar()
    }
}

impl ShowOptions {
    /// Standard taskbar tray menu: pins Y flush above/beside the taskbar and activates normally.
    pub const fn taskbar() -> Self {
        Self {
            theme: Theme::System,
            placement: Placement::Taskbar,
            density: Density::Compact,
            flow_direction: FlowDirection::LeftToRight,
            passive: false,
            transparency: None,
            max_width: layout::MAX_W,
        }
    }

    /// Anchors at the given cursor coordinate and activates normally (e.g. in-app right-click).
    pub const fn cursor() -> Self {
        Self {
            theme: Theme::System,
            placement: Placement::Cursor,
            density: Density::Compact,
            flow_direction: FlowDirection::LeftToRight,
            passive: false,
            transparency: None,
            max_width: layout::MAX_W,
        }
    }

    /// Windows 11 `^` overflow tray mode: anchors at the cursor with `WS_EX_NOACTIVATE` + RAII
    /// cascade dismissal hooks so the overflow tray panel never collapses on right-click.
    pub const fn overflow_tray() -> Self {
        Self {
            theme: Theme::System,
            placement: Placement::Cursor,
            density: Density::Compact,
            flow_direction: FlowDirection::LeftToRight,
            passive: true,
            transparency: None,
            max_width: layout::MAX_W,
        }
    }

    /// Sets the menu theme (`System`, `Light`, or `Dark`).
    pub const fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Sets the anchor placement strategy (`Taskbar` or `Cursor`).
    pub const fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Sets the official WinUI 3 row density (`Compact` 28 DIP or `Comfortable` 36 DIP).
    pub const fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// Sets layout reading direction (`LeftToRight`, `RightToLeft`, or `System`).
    pub const fn flow_direction(mut self, flow_direction: FlowDirection) -> Self {
        self.flow_direction = flow_direction;
        self
    }

    /// Controls non-activating passive mode (`WS_EX_NOACTIVATE` + transient dismissal hooks).
    pub const fn passive(mut self, passive: bool) -> Self {
        self.passive = passive;
        self
    }

    /// Overrides Windows' **Transparency effects** preference (`None` follows system settings).
    pub const fn transparency(mut self, enabled: Option<bool>) -> Self {
        self.transparency = enabled;
        self
    }

    /// Forces opaque solid WinUI 3 `FallbackColor` instead of `DesktopAcrylic`.
    pub const fn solid_fallback(self) -> Self {
        self.transparency(Some(false))
    }

    /// Overrides maximum menu width in DIPs (default `360.0`, clamped to `96.0..=600.0`).
    pub fn max_width(mut self, dip: f32) -> Self {
        self.max_width = dip.clamp(layout::MIN_W, 600.0);
        self
    }

    pub(crate) const fn theme_value(self) -> Theme {
        self.theme
    }

    pub(crate) const fn placement_value(self) -> Placement {
        self.placement
    }

    pub(crate) const fn density_value(self) -> Density {
        self.density
    }

    pub(crate) const fn flow_direction_value(self) -> FlowDirection {
        self.flow_direction
    }

    pub(crate) const fn is_passive(self) -> bool {
        self.passive
    }

    pub(crate) const fn transparency_override(self) -> Option<bool> {
        self.transparency
    }

    pub(crate) const fn max_width_dip(self) -> f32 {
        self.max_width
    }
}

/// Fill rule for custom [`SvgIcon`] geometries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SvgFillRule {
    /// SVG `nonzero` (`D2D1_FILL_MODE_WINDING`, default).
    #[default]
    Winding,
    /// SVG `evenodd` (`D2D1_FILL_MODE_ALTERNATE`), needed for hollow / cutout icons.
    EvenOdd,
}

/// Custom SVG path icon rendered cleanly via Direct2D.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgIcon {
    pub(crate) data: String,
    pub(crate) viewbox: Option<f32>,
    pub(crate) fill_rule: SvgFillRule,
    pub(crate) stroke_width: Option<f32>,
}

impl SvgIcon {
    /// Creates a filled SVG path icon auto-fitted into the `16×16` DIP icon slot.
    pub fn fill(data: impl Into<String>) -> Self {
        Self {
            data: data.into(),
            viewbox: None,
            fill_rule: SvgFillRule::Winding,
            stroke_width: None,
        }
    }

    /// Creates a stroked (outline) SVG path icon with rounded caps and joins.
    ///
    /// `stroke_width` is specified in the path's own coordinate space (e.g. `1.5` or `2.0` for a
    /// `24×24` Lucide / Heroicons icon).
    pub fn stroke(data: impl Into<String>, stroke_width: f32) -> Self {
        Self {
            data: data.into(),
            viewbox: None,
            fill_rule: SvgFillRule::Winding,
            stroke_width: Some(stroke_width.max(0.1)),
        }
    }

    /// Scales strictly from a square `viewbox × viewbox` coordinate space into `16×16` DIP.
    pub fn viewbox(mut self, viewbox: f32) -> Self {
        self.viewbox = Some(viewbox.max(1.0));
        self
    }

    /// Sets the fill rule (`Winding` or `EvenOdd`).
    pub fn fill_rule(mut self, rule: SvgFillRule) -> Self {
        self.fill_rule = rule;
        self
    }

    /// Convenience for `.fill_rule(SvgFillRule::EvenOdd)`.
    pub fn even_odd(self) -> Self {
        self.fill_rule(SvgFillRule::EvenOdd)
    }
}

/// Full-color RGBA8 bitmap icon (`WinUI 3 BitmapIcon` with `ShowAsMonochrome="False"` / `ImageIcon`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaIcon {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: std::sync::Arc<[u8]>,
    pub(crate) hash: u64,
}

impl RgbaIcon {
    /// Creates an RGBA8 icon from unpremultiplied `(R, G, B, A)` bytes.
    ///
    /// Returns `None` if `width == 0`, `height == 0`, or `pixels.len() != width * height * 4`.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if pixels.len() != expected {
            return None;
        }
        let hash = fnv1a_64(width, height, &pixels);
        Some(Self {
            width,
            height,
            pixels: pixels.into(),
            hash,
        })
    }
}

fn fnv1a_64(width: u32, height: u32, bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in width
        .to_le_bytes()
        .into_iter()
        .chain(height.to_le_bytes())
        .chain(bytes.iter().copied())
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Leading icon source passed to `.icon(...)`.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuIcon {
    /// Windows `Segoe Fluent Icons` font glyph (e.g. `'\u{E713}'` or `"\u{E713}"`).
    Glyph(String),
    /// Custom Direct2D-rendered SVG path icon (filled, even-odd, or stroked).
    Svg(SvgIcon),
    /// Full-color RGBA8 bitmap icon scaled smoothly into `16×16` DIP.
    Rgba(RgbaIcon),
}

impl From<&str> for MenuIcon {
    fn from(glyph: &str) -> Self {
        Self::Glyph(glyph.to_owned())
    }
}

impl From<String> for MenuIcon {
    fn from(glyph: String) -> Self {
        Self::Glyph(glyph)
    }
}

impl From<char> for MenuIcon {
    fn from(glyph: char) -> Self {
        Self::Glyph(glyph.to_string())
    }
}

impl From<SvgIcon> for MenuIcon {
    fn from(svg: SvgIcon) -> Self {
        Self::Svg(svg)
    }
}

impl From<RgbaIcon> for MenuIcon {
    fn from(rgba: RgbaIcon) -> Self {
        Self::Rgba(rgba)
    }
}

/// Selection indicator state for toggle and radio menu items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    /// Regular action row (`MenuFlyoutItem`).
    #[default]
    None,
    /// Unchecked `ToggleMenuFlyoutItem` (reserves check column).
    Unchecked,
    /// Checked `ToggleMenuFlyoutItem` (`\u{E73E}` checkmark).
    Checked,
    /// Unselected `RadioMenuFlyoutItem` (reserves check column).
    RadioUnselected,
    /// Selected `RadioMenuFlyoutItem` (`\u{E915}` radio bullet).
    RadioSelected,
}

impl CheckState {
    pub(crate) const fn is_checkable(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Opaque, SemVer-safe menu entry owned by a [`Menu`] or slice passed to [`ContextMenu::show`].
///
/// Construct items with [`MenuItem::action`], [`MenuItem::toggle`], [`MenuItem::radio`],
/// [`MenuItem::submenu`], [`MenuItem::split`], and [`MenuItem::separator`].
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem<Id = String>(pub(crate) MenuItemKind<Id>);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MenuItemKind<Id> {
    Action {
        id: Id,
        label: String,
        icon: Option<MenuIcon>,
        shortcut: Option<String>,
        check: CheckState,
        enabled: bool,
        accent: bool,
    },
    Submenu {
        label: String,
        icon: Option<MenuIcon>,
        items: Vec<MenuItem<Id>>,
        enabled: bool,
        accent: bool,
    },
    Split {
        id: Id,
        label: String,
        icon: Option<MenuIcon>,
        items: Vec<MenuItem<Id>>,
        enabled: bool,
        accent: bool,
    },
    Separator,
}

impl<Id> MenuItem<Id> {
    /// Starts building an enabled action row (`MenuFlyoutItem`).
    pub fn action(id: impl Into<Id>, label: impl Into<String>) -> ActionItem<Id> {
        ActionItem {
            id: id.into(),
            label: label.into(),
            icon: None,
            shortcut: None,
            check: CheckState::None,
            enabled: true,
            accent: false,
        }
    }

    /// Starts building a toggleable checkbox row (`ToggleMenuFlyoutItem`).
    pub fn toggle(id: impl Into<Id>, label: impl Into<String>, checked: bool) -> ActionItem<Id> {
        ActionItem {
            id: id.into(),
            label: label.into(),
            icon: None,
            shortcut: None,
            check: if checked {
                CheckState::Checked
            } else {
                CheckState::Unchecked
            },
            enabled: true,
            accent: false,
        }
    }

    /// Starts building a radio selection row (`RadioMenuFlyoutItem`, `\u{E915}` bullet).
    pub fn radio(id: impl Into<Id>, label: impl Into<String>, selected: bool) -> ActionItem<Id> {
        ActionItem {
            id: id.into(),
            label: label.into(),
            icon: None,
            shortcut: None,
            check: if selected {
                CheckState::RadioSelected
            } else {
                CheckState::RadioUnselected
            },
            enabled: true,
            accent: false,
        }
    }

    /// Starts building a cascading submenu row (`MenuFlyoutSubItem`).
    pub fn submenu(
        label: impl Into<String>,
        items: impl Into<Vec<MenuItem<Id>>>,
    ) -> SubmenuItem<Id> {
        SubmenuItem {
            label: label.into(),
            icon: None,
            items: items.into(),
            enabled: true,
            accent: false,
        }
    }

    /// Starts building a native WinUI 3 `SplitMenuFlyoutItem`: clicking the primary portion
    /// activates `id`, while clicking or hovering the trailing `38 DIP` chevron opens `items`.
    pub fn split(
        id: impl Into<Id>,
        label: impl Into<String>,
        items: impl Into<Vec<MenuItem<Id>>>,
    ) -> SplitItem<Id> {
        SplitItem {
            id: id.into(),
            label: label.into(),
            icon: None,
            items: items.into(),
            enabled: true,
            accent: false,
        }
    }

    /// Creates a horizontal `MenuFlyoutSeparator`.
    pub const fn separator() -> Self {
        Self(MenuItemKind::Separator)
    }
}

/// Type-safe builder for action, toggle, and radio rows.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionItem<Id = String> {
    id: Id,
    label: String,
    icon: Option<MenuIcon>,
    shortcut: Option<String>,
    check: CheckState,
    enabled: bool,
    accent: bool,
}

impl<Id> ActionItem<Id> {
    /// Sets the leading icon (`'\u{E713}'`, `"\u{E713}"`, [`SvgIcon`], or [`RgbaIcon`]).
    pub fn icon(mut self, icon: impl Into<MenuIcon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Sets the right-aligned keyboard accelerator hint (e.g. `"Ctrl+Q"`).
    pub fn shortcut(mut self, text: impl Into<String>) -> Self {
        self.shortcut = Some(text.into());
        self
    }

    /// Controls whether the row accepts pointer/keyboard activation.
    pub fn enabled(mut self, is_enabled: bool) -> Self {
        self.enabled = is_enabled;
        self
    }

    /// Tints the leading icon (or check/radio glyph) with the Windows system accent color.
    pub fn accent(mut self, is_accent: bool) -> Self {
        self.accent = is_accent;
        self
    }

    /// Finalizes into a [`MenuItem`].
    pub fn build(self) -> MenuItem<Id> {
        self.into()
    }
}

impl<Id> From<ActionItem<Id>> for MenuItem<Id> {
    fn from(a: ActionItem<Id>) -> Self {
        Self(MenuItemKind::Action {
            id: a.id,
            label: a.label,
            icon: a.icon,
            shortcut: a.shortcut,
            check: a.check,
            enabled: a.enabled,
            accent: a.accent,
        })
    }
}

/// Type-safe builder for cascading submenu rows (`MenuFlyoutSubItem`).
#[derive(Clone, Debug, PartialEq)]
pub struct SubmenuItem<Id = String> {
    label: String,
    icon: Option<MenuIcon>,
    items: Vec<MenuItem<Id>>,
    enabled: bool,
    accent: bool,
}

impl<Id> SubmenuItem<Id> {
    /// Sets the leading icon (`'\u{E790}'`, `"\u{E790}"`, [`SvgIcon`], or [`RgbaIcon`]).
    pub fn icon(mut self, icon: impl Into<MenuIcon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Controls whether the submenu row can be opened.
    pub fn enabled(mut self, is_enabled: bool) -> Self {
        self.enabled = is_enabled;
        self
    }

    /// Tints the leading icon with the Windows system accent color.
    pub fn accent(mut self, is_accent: bool) -> Self {
        self.accent = is_accent;
        self
    }

    /// Finalizes into a [`MenuItem`].
    pub fn build(self) -> MenuItem<Id> {
        self.into()
    }
}

impl<Id> From<SubmenuItem<Id>> for MenuItem<Id> {
    fn from(s: SubmenuItem<Id>) -> Self {
        Self(MenuItemKind::Submenu {
            label: s.label,
            icon: s.icon,
            items: s.items,
            enabled: s.enabled,
            accent: s.accent,
        })
    }
}

/// Type-safe builder for native WinUI 3 `SplitMenuFlyoutItem` rows (primary action + secondary
/// submenu chevron separated by an `18 DIP` hairline divider).
#[derive(Clone, Debug, PartialEq)]
pub struct SplitItem<Id = String> {
    id: Id,
    label: String,
    icon: Option<MenuIcon>,
    items: Vec<MenuItem<Id>>,
    enabled: bool,
    accent: bool,
}

impl<Id> SplitItem<Id> {
    /// Sets the leading icon (`'\u{E72D}'`, `"\u{E72D}"`, [`SvgIcon`], or [`RgbaIcon`]).
    pub fn icon(mut self, icon: impl Into<MenuIcon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Controls whether the split item accepts interaction.
    pub fn enabled(mut self, is_enabled: bool) -> Self {
        self.enabled = is_enabled;
        self
    }

    /// Tints the leading icon with the Windows system accent color.
    pub fn accent(mut self, is_accent: bool) -> Self {
        self.accent = is_accent;
        self
    }

    /// Finalizes into a [`MenuItem`].
    pub fn build(self) -> MenuItem<Id> {
        self.into()
    }
}

impl<Id> From<SplitItem<Id>> for MenuItem<Id> {
    fn from(s: SplitItem<Id>) -> Self {
        Self(MenuItemKind::Split {
            id: s.id,
            label: s.label,
            icon: s.icon,
            items: s.items,
            enabled: s.enabled,
            accent: s.accent,
        })
    }
}

/// Ergonomic menu list builder that accepts [`ActionItem`], [`SubmenuItem`], [`SplitItem`], and
/// [`MenuItem`] seamlessly without manual `.into()` calls.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu<Id = String>(Vec<MenuItem<Id>>);

impl<Id> Default for Menu<Id> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Id> Menu<Id> {
    /// Creates an empty menu list.
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// Appends an item in chained builder style.
    pub fn with(mut self, item: impl Into<MenuItem<Id>>) -> Self {
        self.0.push(item.into());
        self
    }

    /// Appends a separator in chained builder style.
    pub fn with_separator(mut self) -> Self {
        self.0.push(MenuItem::separator());
        self
    }

    /// Appends a mutually exclusive group of `RadioMenuFlyoutItem` entries, marking the entry
    /// matching `selected` with `\u{E915}`.
    pub fn with_radio_group<S, I>(mut self, options: I, selected: &Id) -> Self
    where
        Id: PartialEq,
        S: Into<String>,
        I: IntoIterator<Item = (Id, S)>,
    {
        for (id, label) in options {
            let is_selected = &id == selected;
            self.0.push(MenuItem::radio(id, label, is_selected).into());
        }
        self
    }

    /// Appends an item mutably (handy for conditional items).
    pub fn push(&mut self, item: impl Into<MenuItem<Id>>) -> &mut Self {
        self.0.push(item.into());
        self
    }

    /// Appends a separator mutably.
    pub fn push_separator(&mut self) -> &mut Self {
        self.0.push(MenuItem::separator());
        self
    }

    /// Converts into the underlying `Vec<MenuItem<Id>>`.
    pub fn into_vec(self) -> Vec<MenuItem<Id>> {
        self.0
    }
}

impl<Id> Deref for Menu<Id> {
    type Target = [MenuItem<Id>];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<Id> AsRef<[MenuItem<Id>]> for Menu<Id> {
    fn as_ref(&self) -> &[MenuItem<Id>] {
        &self.0
    }
}

impl<Id> From<Menu<Id>> for Vec<MenuItem<Id>> {
    fn from(menu: Menu<Id>) -> Self {
        menu.0
    }
}

impl<Id, T: Into<MenuItem<Id>>> FromIterator<T> for Menu<Id> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self(iter.into_iter().map(Into::into).collect())
    }
}

impl<Id, T: Into<MenuItem<Id>>> Extend<T> for Menu<Id> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.0.extend(iter.into_iter().map(Into::into));
    }
}

impl<Id> IntoIterator for Menu<Id> {
    type Item = MenuItem<Id>;
    type IntoIter = std::vec::IntoIter<MenuItem<Id>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Non-generic internal representation used by the rendering and Win32 popup engine so
/// `ContextMenu<Id>` incurs zero monomorphization bloat across different ID types.
#[derive(Clone, Debug)]
pub(crate) enum InternalItem {
    Action {
        slot_id: usize,
        label: String,
        icon: Option<MenuIcon>,
        shortcut: Option<String>,
        check: CheckState,
        enabled: bool,
        accent: bool,
    },
    Submenu {
        label: String,
        icon: Option<MenuIcon>,
        items: Vec<InternalItem>,
        enabled: bool,
        accent: bool,
    },
    Split {
        slot_id: usize,
        label: String,
        icon: Option<MenuIcon>,
        items: Vec<InternalItem>,
        enabled: bool,
        accent: bool,
    },
    Separator,
}

pub(crate) fn lower_items<Id: Clone>(items: &[MenuItem<Id>]) -> (Vec<InternalItem>, Vec<Id>) {
    let mut ids = Vec::new();
    let lowered = lower_items_into(items, &mut ids);
    (lowered, ids)
}

fn lower_items_into<Id: Clone>(items: &[MenuItem<Id>], ids: &mut Vec<Id>) -> Vec<InternalItem> {
    items
        .iter()
        .map(|item| match &item.0 {
            MenuItemKind::Action {
                id,
                label,
                icon,
                shortcut,
                check,
                enabled,
                accent,
            } => {
                let slot_id = ids.len();
                ids.push(id.clone());
                InternalItem::Action {
                    slot_id,
                    label: label.clone(),
                    icon: icon.clone(),
                    shortcut: shortcut.clone(),
                    check: *check,
                    enabled: *enabled,
                    accent: *accent,
                }
            }
            MenuItemKind::Submenu {
                label,
                icon,
                items,
                enabled,
                accent,
            } => InternalItem::Submenu {
                label: label.clone(),
                icon: icon.clone(),
                items: lower_items_into(items, ids),
                enabled: *enabled,
                accent: *accent,
            },
            MenuItemKind::Split {
                id,
                label,
                icon,
                items,
                enabled,
                accent,
            } => {
                let slot_id = ids.len();
                ids.push(id.clone());
                InternalItem::Split {
                    slot_id,
                    label: label.clone(),
                    icon: icon.clone(),
                    items: lower_items_into(items, ids),
                    enabled: *enabled,
                    accent: *accent,
                }
            }
            MenuItemKind::Separator => InternalItem::Separator,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn public_data_types_are_send_and_sync() {
        assert_send_sync::<Error>();
        assert_send_sync::<ErrorKind>();
        assert_send_sync::<Point>();
        assert_send_sync::<Theme>();
        assert_send_sync::<Placement>();
        assert_send_sync::<Density>();
        assert_send_sync::<FlowDirection>();
        assert_send_sync::<ShowOptions>();
        assert_send_sync::<SvgFillRule>();
        assert_send_sync::<SvgIcon>();
        assert_send_sync::<RgbaIcon>();
        assert_send_sync::<MenuIcon>();
        assert_send_sync::<SplitItem<String>>();
        assert_send_sync::<MenuItem<String>>();
        assert_send_sync::<Menu<String>>();
        assert_send_sync::<MenuEvent<String>>();
        assert_send_sync::<ThreadedMenu<String>>();
    }

    #[test]
    fn rgba_icon_and_collection_traits_work() {
        assert!(RgbaIcon::new(0, 16, vec![]).is_none());
        assert!(RgbaIcon::new(2, 2, vec![0; 15]).is_none());
        let icon = RgbaIcon::new(2, 2, vec![255; 16]).expect("valid 2x2 RGBA8");
        assert_eq!(MenuIcon::from(icon.clone()), MenuIcon::Rgba(icon));

        let mut collected: Menu<i32> = [1, 2, 3]
            .into_iter()
            .map(|n| MenuItem::action(n, format!("Item {n}")))
            .collect();
        collected.extend([MenuItem::action(4, "Item 4")]);
        assert_eq!(collected.len(), 4);

        let radios = Menu::new().with_radio_group([(1, "One"), (2, "Two")], &2);
        assert_eq!(radios.len(), 2);
    }
}
