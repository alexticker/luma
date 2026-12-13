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
      <sub>Fluent 托盘右键菜单</sub>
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

- **Windows 11 Fluent 界面**：原生亚克力亮度浮窗与托盘右键菜单、Mica 设置窗口、自动跟随系统深浅色与强调色、动态托盘图标以及垂直同步动画。
- **多后端硬件调光**：外接显示器通过 DDC/CI（`dxva2.dll`）调节硬件亮度（可选显示对比度与输入源切换），笔记本内屏通过原生 WMI 调节，并支持可选的软件 Gamma 兜底。
- **HDR 感知**：自动识别处于 HDR 模式的显示器并调节 Windows SDR 内容亮度（`DISPLAYCONFIG_SET_SDR_WHITE_LEVEL`），支持按显示器切换回硬件 DDC/CI。
- **多显示器管理**：支持每台显示器独立设置最低/最高亮度范围、显示隐藏开关、多屏亮度联动以及滚轮步进调节。
- **定时调光**：按时间段自动调整亮度，支持平滑渐变过渡与开机自动应用当前时段亮度。
- **全局快捷键**：基于 Win32 `RegisterHotKey` 实现，支持自定义亮度增减、呼出/隐藏面板及关闭显示器快捷键。
- **无障碍支持**。设置窗口、亮度浮窗和托盘菜单支持 Windows UI Automation。在设置窗口和亮度浮窗中，可用 **Tab** 或 **Shift + Tab** 切换焦点，按 **Enter** 或空格键操作按钮，用方向键调整滑块。
- **单文件与内置更新**：使用 Rust 与 `windows-rs` 编译为独立 `.exe`，原生支持 **Windows x64** 与 **Windows ARM64**，支持应用内 SHA-256 校验自更新。

## 下载使用

前往 [Releases](https://github.com/alexticker/luma/releases/latest) 页面下载对应架构的独立可执行文件（`luma-x64.exe` 或 `luma-arm64.exe`，支持 Windows 10/11 x64 与 ARM64），双击即可运行。

## 从源码构建

需要 Windows 环境下的 Rust 1.85+（MSVC 工具链）：

```powershell
cargo build --release
```

编译产物位于 `target\release\luma.exe`。

## 配置文件

应用设置会自动保存至 `%APPDATA%\Luma\config.json`。

## 致谢

项目灵感与功能参考自 [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray)。

## 许可证

[MIT](LICENSE)
