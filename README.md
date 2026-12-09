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
      <sub>Fluent Tray Context Menu</sub>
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

- **Windows 11 Fluent UI**: Native Acrylic flyout and tray context menu, Mica settings window, automatic Light/Dark mode and system accent color synchronization, dynamic monochrome tray icon, and VSync animations.
- **Hardware & Internal Backends**: DDC/CI (`dxva2.dll`) for external monitors (brightness, optional contrast and input source switching), native WMI for laptop panels, and optional software gamma fallback.
- **HDR Support**: Detects active HDR displays and adjusts Windows SDR content brightness (`DISPLAYCONFIG_SET_SDR_WHITE_LEVEL`), with per-monitor switching back to hardware DDC/CI.
- **Multi-Monitor Controls**: Per-display minimum/maximum brightness limits, monitor visibility toggles, linked brightness adjustment, and mouse-wheel control.
- **Time-of-Day Scheduling**: Automatic brightness rules with optional smooth transitions and startup catch-up.
- **Global Hotkeys**: Configurable keyboard shortcuts via Win32 `RegisterHotKey` (brightness up/down, toggle flyout, turn displays off).
- **Single Executable**: Standalone Windows `.exe` built with Rust and `windows-rs`, requiring no external runtime.

## Download

Download the latest standalone `luma.exe` from the [Releases](https://github.com/alexticker/luma/releases/latest) page (Windows 10/11 x64).

## Build

Requires Rust 1.85+ with the MSVC toolchain on Windows:

```powershell
cargo build --release
```

The executable is written to `target\release\luma.exe`.

## Configuration

Settings are saved automatically to `%APPDATA%\Luma\config.json`.

## Acknowledgements

Inspired by [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray).

## License

[MIT](LICENSE)
