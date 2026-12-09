<p align="center">
  <img src="assets/luma.png" width="112" height="112" alt="Luma Icon" />
</p>

<h1 align="center">Luma</h1>

<p align="center">
  Native Windows 11 display brightness &amp; DDC/CI control built with <strong>Rust</strong> and <strong>windows-rs</strong>.
</p>

---

## Why Luma?

Inspired by [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray), **Luma** rewrites the entire stack natively in Rust + Win32 + Direct2D + DirectWrite + Windows 11 DWM Acrylic/Mica — eliminating Electron/Chromium runtime overhead completely.

- **Ultra-lightweight**: Single standalone `.exe`, ~4–10 MB RAM at rest (vs ~350 MB / 5 Electron processes), 0% idle CPU.
- **True Windows 11 Fluent UI**:
  - Native DWM **Acrylic** floating control panel & **Mica** settings window with native rounded corners (`DWMWCP_ROUND`).
  - Automatic Windows 11 Light/Dark theme & system Accent Color synchronization.
  - **Dynamic T1 Taskbar Icon**: Direct2D pixel-crisp monochrome sun/ring icon that adapts to taskbar light/dark theme, 4K Per-Monitor DPI V2, and reflects current brightness.
  - 160Hz silky sliders with Win11 thumb morphing and mouse-wheel brightness control.
- **Rock-solid Display Engine**:
  - **DDC/CI (`dxva2.dll`)** low-level VCP (`0x10` / `0x13` / `0x6B`) + high-level fallback, optional **Contrast (`0x12`)** & **Input Source (`0x60`)** quick switching.
  - **Coalescing Background Worker**: Last-value-wins + 45 ms rate-limiting + transient I²C error retry so dragging at 160Hz never stalls the UI or jams the monitor's I²C bus.
  - **HDR-Aware**: Detects `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO` and supports toggling between Windows **SDR Content Brightness** (`DISPLAYCONFIG_SET_SDR_WHITE_LEVEL`, 80–480 nits) and hardware DDC/CI right from the flyout.
  - **Laptop Internal Panels**: Native COM WMI (`root\WMI` `WmiMonitorBrightness` / `WmiMonitorBrightnessMethods`) with zero `wmic.exe` or PowerShell process spawning.
  - **Optional Software Gamma Fallback**: Linear `SetDeviceGammaRamp` (clamped ≥ 20%) for non-DDC displays.
  - **Zero-Hook Global Hotkeys**: Native Win32 `RegisterHotKey` — no global keyboard/mouse hooks, zero impact on gaming input latency.
  - **Time-of-Day Scheduling**: Automatic brightness schedules with cubic ease-in-out smooth transitions and startup catch-up.
  - **Sleep / Wake & Hotplug Resilience**: `WM_DISPLAYCHANGE` + `GUID_CONSOLE_DISPLAY_STATE` debounced handle re-enumeration.

## Build

Requires Rust 1.85+ (MSVC toolchain on Windows 10/11):

```powershell
cargo build --release
```

The standalone executable is output at `target\release\luma.exe`.

## Configuration

Settings are automatically persisted to `%APPDATA%\Luma\config.json`.
