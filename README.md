<p align="center">
  <img src="assets/luma.png" width="96" height="96" alt="Luma" />
</p>

<h1 align="center">Luma</h1>

<p align="center">
  Native Windows 11 display brightness &amp; DDC/CI control.
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://github.com/alexticker/luma/releases/latest">Download</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#features">Features</a> ·
  <a href="#build">Build</a>
</p>

---

## Screenshots

<table>
  <tr>
    <td align="center" width="58%">
      <img src="assets/screenshots/flyout.png" alt="Brightness Flyout" width="440" /><br />
      <sub>Brightness Flyout (Acrylic)</sub>
    </td>
    <td align="center" width="42%">
      <img src="assets/screenshots/context-menu.png" alt="Tray Context Menu" width="235" /><br />
      <sub>Fluent Tray Context Menu (WinUI 3 DesktopAcrylic)</sub>
    </td>
  </tr>
</table>

<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/screenshots/settings-light.png" alt="Settings - Light Mode" /><br />
      <sub>Settings (Light · Mica)</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/screenshots/settings-dark.png" alt="Settings - Dark Mode" /><br />
      <sub>Settings (Dark · Mica)</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="assets/screenshots/settings-schedule.png" alt="Time-of-day Schedules" width="680" /><br />
  <sub>Time-of-Day Schedules</sub>
</p>

## Features

- **Native Windows 11 Fluent UI**: Built on [NSH](https://nsh.dev) with WinUI 3 controls (`fluent-ui`), a compact Acrylic brightness flyout, a pixel-accurate Windows 11 `DesktopAcrylic` + `ThemeShadow` tray context menu (`fluent-tray`), Mica settings window, automatic Light/Dark & system accent sync, and a dynamic monochrome tray icon.
- **Hardware & Internal Backends**: DDC/CI (`dxva2.dll`) for external monitors (brightness, optional contrast slider, input source badge such as `DP2` / `HDMI1`, and per-monitor display power off), native WMI for laptop panels, and optional software gamma fallback.
- **HDR Control & Awareness**: One-click per-monitor HDR toggle directly in the brightness flyout (`DISPLAYCONFIG_SET_HDR_STATE` with `SET_ADVANCED_COLOR_STATE` fallback), plus automatic Windows SDR content brightness control (`DISPLAYCONFIG_SET_SDR_WHITE_LEVEL`) while HDR is active.
- **Multi-Monitor Controls**: Per-display minimum/maximum brightness limits, monitor visibility toggles, linked brightness adjustment, per-display power off, and mouse-wheel control.
- **Time-of-Day Scheduling**: Automatic brightness rules with optional smooth transitions and startup catch-up.
- **Global Hotkeys**: Configurable keyboard shortcuts via Win32 `RegisterHotKey` (brightness up/down, toggle flyout, turn displays off).
- **Accessibility**: Windows UI Automation exposes the settings window, brightness flyout, and tray context menu, with full keyboard navigation (`Tab` / `Shift + Tab`, `Enter` / `Space`, and arrow keys).
- **Single Executable & Self-Update**: Standalone Windows `.exe` for both **x64** and **ARM64** built with Rust and `windows-rs`, with in-app SHA-256 verified updates and a quick update badge in the flyout header when a new release is available.

## Download

Download the latest standalone binary (`luma-x64.exe` or `luma-arm64.exe`) from the [Releases](https://github.com/alexticker/luma/releases/latest) page (Windows 10/11 x64 & ARM64).

## Build

Requires Windows, Rust 1.97+ (MSVC toolchain), Visual Studio C++ Build Tools, and the Windows SDK:

```powershell
cargo build -p luma --release --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

The executable is written to `target\release\luma.exe`.

### Workspace

- `src/` — Win32 host, DDC/CI & WMI monitor controller, scheduler, hotkeys, WinHTTP + Windows CNG updater, and NSH UI.
- [`crates/fluent-ui`](crates/fluent-ui) — WinUI 3 controls and motion built on [NSH](https://nsh.dev).
- [`crates/fluent-tray`](crates/fluent-tray) — Standalone native Windows 11 `DesktopAcrylic` + `ThemeShadow` context menu.

## Configuration

Settings are saved automatically to `%APPDATA%\Luma\config.json`.

## Acknowledgements

Inspired by [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray).

## License

[MIT](LICENSE)
