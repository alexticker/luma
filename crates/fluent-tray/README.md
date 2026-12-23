# fluent-tray

Native Windows 11 WinUI 3 `DesktopAcrylic` context menu (`MenuFlyout`) for Rust system tray and Win32 applications — zero WebView, zero XAML Islands, zero `windows` crate leakage in the public API.

## Highlights

- **Zero `windows` crate dependency for callers**: public API uses plain Rust types (`Point` / `(i32, i32)`, `isize` owner HWNDs, `Error` + `ErrorKind`, `RgbaIcon`), auto-initializes COM STA on the thread, offers `show_at_cursor` + `cursor_position()`, and supports `winit`/`tao`/`tauri`/`egui` via the optional `raw-window-handle` feature.
- **Event-driven & blocking modes, single-threaded & `Send + Sync`**:
  - `ContextMenu<Id>`: for apps with an existing Win32 message loop (`show` / `on_event`, or modal `popup` / `popup_at_cursor -> Option<Id>`).
  - `ThreadedMenu<Id>` (`Send + Sync`): built-in lightweight STA message-pump thread, callable from any thread (`tokio`, `tray-icon`, `global-hotkey`, CLI tools) with both `show` and blocking `popup`.
- **Pixel-verified native WinUI 3 `MenuFlyout` parity**:
  - Real-time Windows 11 `DesktopAcrylic` (`HostBackdropBrush`), official `ThemeShadow`, 1px vector hairline border (`InnerBorderEdge`), 120fps GPU `MenuPopupThemeTransition`, and jitter-free GPU hover/press pills.
  - Automatic OS & accessibility fallbacks: Light/Dark mode, accent color, **Transparency effects** (`EnableTransparency == 0`), **High Contrast** (`GetSysColor`), **Windows 10** (`build < 22000`) solid `FallbackColor`, **Right-to-Left** (`FlowDirection`), and native **Windows UI Automation** (`IRawElementProviderFragmentRoot`, `Invoke`, `Toggle`, `SelectionItem`, `ExpandCollapse`, `ScrollItem`).
  - Complete native controls: `MenuItem::action`, `MenuItem::toggle` (`\u{E73E}`), `MenuItem::radio` (`\u{E915}`) + `Menu::with_radio_group`, cascading `MenuItem::submenu` (`\u{E974}` / `\u{E973}`), `MenuItem::split` (`SplitMenuFlyoutItem`), `MenuItem::separator`, dual `Density` (`Compact` 28 DIP / `Comfortable` 36 DIP), and automatic vertical `ScrollViewer` scrolling.
  - Unified `.icon(...)` accepting `Segoe Fluent Icons` glyphs (`'\u{E713}'`), custom Direct2D `SvgIcon` paths (`fill`, `stroke`, `even_odd`, `viewbox`), and full-color `RgbaIcon` bitmaps.

## Quick Start (`ThreadedMenu`, Callable from Any Thread)

```rust
use fluent_tray::{Menu, MenuItem, ShowOptions, ThreadedMenu};

let menu = ThreadedMenu::spawn(|id: String| println!("Clicked: {id}"))?;
let items = Menu::new()
    .with(MenuItem::action("settings", "Settings").icon('\u{E713}'))
    .with(MenuItem::action("exit", "Exit").icon('\u{E7E8}'));

menu.show_at_cursor(&items, ShowOptions::overflow_tray());
```

## Quick Start (Typed Enum + Blocking `popup_at_cursor`)

```rust
use fluent_tray::{ContextMenu, Density, FlowDirection, Menu, MenuItem, ShowOptions, SvgIcon, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Open,
    AutoStart,
    ShareDefault,
    ShareCopyLink,
    ThemeSystem,
    ThemeLight,
    ThemeDark,
    Exit,
}

let menu = ContextMenu::<Action>::builder().build()?;
let items = Menu::new()
    .with(MenuItem::action(Action::Open, "Open").icon('\u{E706}').shortcut("Ctrl+O"))
    .with_separator()
    .with(MenuItem::toggle(Action::AutoStart, "Launch at startup", true).icon('\u{E713}'))
    .with(
        MenuItem::split(
            Action::ShareDefault,
            "Share",
            Menu::new().with(MenuItem::action(Action::ShareCopyLink, "Copy link")),
        )
        .icon('\u{E72D}'),
    )
    .with(
        MenuItem::submenu(
            "Theme",
            Menu::new().with_radio_group(
                [
                    (Action::ThemeSystem, "System"),
                    (Action::ThemeLight, "Light"),
                    (Action::ThemeDark, "Dark"),
                ],
                &Action::ThemeSystem,
            ),
        )
        .icon('\u{E790}'),
    )
    .with_separator()
    .with(
        MenuItem::action(Action::Exit, "Exit")
            .icon(SvgIcon::stroke("M12 2v10M6.4 6.6a8 8 0 1 0 11.2 0", 1.75).viewbox(24.0)),
    );

if let Some(action) = menu.popup_at_cursor(
    &items,
    ShowOptions::taskbar()
        .theme(Theme::System)
        .density(Density::Compact)
        .flow_direction(FlowDirection::LeftToRight),
) {
    println!("Selected: {action:?}");
}
```

## Cargo Features

- `raw-window-handle`: enables `ContextMenuBuilder::owner_window(&window)` for `winit`, `tao`, `tauri`, `egui`, etc.

## Keyboard Shortcuts

- `Up` / `Down`: move selection across enabled items (auto-scrolls into view)
- `Home` / `End`: jump to first / last enabled item
- `Right` (`Left` in RTL): open submenu / split submenu and focus its first item
- `Left` (`Right` in RTL) / `Esc`: close deepest open submenu, or dismiss root menu
- `Enter` / `Space`: activate leaf or split primary item, or open submenu
- `A`–`Z` / `0`–`9`: jump to next enabled item starting with that character
