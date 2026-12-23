<p align="center">
  <img src="assets/luma.png" width="96" height="96" alt="Luma" />
</p>

<h1 align="center">Luma</h1>

<p align="center">
  原生 Windows 11 显示器亮度与 DDC/CI 控制工具。
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong>
</p>

<p align="center">
  <a href="https://github.com/alexticker/luma/releases/latest">下载</a> ·
  <a href="#界面预览">界面预览</a> ·
  <a href="#主要功能">主要功能</a> ·
  <a href="#从源码构建">从源码构建</a>
</p>

---

## 界面预览

<table>
  <tr>
    <td align="center" width="58%">
      <img src="assets/screenshots/flyout.png" alt="亮度调节浮窗" width="440" /><br />
      <sub>亮度浮窗（亚克力）</sub>
    </td>
    <td align="center" width="42%">
      <img src="assets/screenshots/context-menu.png" alt="托盘右键菜单" width="235" /><br />
      <sub>Fluent 托盘右键菜单（WinUI 3 DesktopAcrylic）</sub>
    </td>
  </tr>
</table>

<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/screenshots/settings-light.png" alt="设置界面 - 浅色模式" /><br />
      <sub>设置（浅色 · Mica）</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/screenshots/settings-dark.png" alt="设置界面 - 深色模式" /><br />
      <sub>设置（深色 · Mica）</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="assets/screenshots/settings-schedule.png" alt="定时调光" width="680" /><br />
  <sub>定时调光</sub>
</p>

## 主要功能

- **原生 Windows 11 Fluent 界面**：基于 [NSH](https://nsh.dev) 与 WinUI 3 控件库（`fluent-ui`）构建，提供紧凑型亚克力亮度浮窗、像素级对齐 WinUI 3 的 `DesktopAcrylic` + `ThemeShadow` 托盘右键菜单（`fluent-tray`）、Mica 设置窗口、自动跟随系统深浅色与强调色以及动态托盘图标。
- **多后端硬件调光**：外接显示器通过 DDC/CI（`dxva2.dll`）调节硬件亮度（可选对比度滑块、当前输入源标签如 `DP2` / `HDMI1` 以及单屏关闭显示器），笔记本内屏通过原生 WMI 调节，并支持可选的软件 Gamma 兜底。
- **HDR 开关与感知**：支持在亮度浮窗内按显示器一键开关 Windows HDR（优先 `DISPLAYCONFIG_SET_HDR_STATE` 并兼容 `SET_ADVANCED_COLOR_STATE`），HDR 开启时自动调节 Windows SDR 内容亮度（`DISPLAYCONFIG_SET_SDR_WHITE_LEVEL`）。
- **多显示器管理**：支持每台显示器独立设置最低/最高亮度范围、显示隐藏开关、多屏亮度联动、单屏关屏以及滚轮步进调节。
- **定时调光**：按时间段自动调整亮度，支持平滑渐变过渡与开机自动应用当前时段亮度。
- **全局快捷键**：基于 Win32 `RegisterHotKey` 实现，支持自定义亮度增减、呼出/隐藏面板及关闭显示器快捷键。
- **无障碍支持**：设置窗口、亮度浮窗和托盘菜单支持 Windows UI Automation，并提供完整键盘导航（`Tab` / `Shift + Tab`、`Enter` / 空格键与方向键）。
- **单文件与内置更新**：使用 Rust 与 `windows-rs` 编译为独立 `.exe`，原生支持 **Windows x64** 与 **Windows ARM64**，支持应用内 SHA-256 校验自更新，有新版本时在浮窗顶栏直接显示更新提示。

## 下载使用

前往 [Releases](https://github.com/alexticker/luma/releases/latest) 页面下载对应架构的独立可执行文件（`luma-x64.exe` 或 `luma-arm64.exe`，支持 Windows 10/11 x64 与 ARM64），双击即可运行。

## 从源码构建

需要 Windows、Rust 1.97+（MSVC 工具链）、Visual Studio C++ 构建工具和 Windows SDK：

```powershell
cargo build -p luma --release --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

编译产物位于 `target\release\luma.exe`。

### 目录结构

- `src/`：Win32 后台宿主、DDC/CI 与 WMI 显示器控制、定时调光、全局快捷键、WinHTTP + Windows CNG 更新器及 NSH 界面。
- [`crates/fluent-ui`](crates/fluent-ui)：基于 [NSH](https://nsh.dev) 实现的 WinUI 3 组件与动效。
- [`crates/fluent-tray`](crates/fluent-tray)：独立的 Windows 11 原生 `DesktopAcrylic` + `ThemeShadow` 托盘右键菜单。

## 配置文件

应用设置会自动保存至 `%APPDATA%\Luma\config.json`。

## 致谢

项目灵感与功能参考自 [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray)。

## 许可证

[MIT](LICENSE)
