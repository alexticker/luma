use crate::config::Language;
use crate::i18n::{Locale, strings};
use crate::theme::ThemePalette;
use crate::tray::{
    CMD_DISPLAYS_OFF, CMD_EXIT, CMD_OPEN_FLYOUT, CMD_OPEN_SETTINGS, CMD_OPEN_UPDATE, CMD_REFRESH,
    CMD_TOGGLE_LINK,
};
use crate::ui::d2d::{
    ALIGN_LEFT, D2dCanvas, ICON_BRIGHTNESS, ICON_CHECKMARK, ICON_DOWNLOAD, ICON_LINK, ICON_MOON,
    ICON_POWER, ICON_REFRESH, ICON_SETTINGS, WEIGHT_NORMAL, apply_win11_backdrop, draw_fluent_icon,
    draw_text, fill_rect, fill_rounded_rect, hit_test, monitor_dpi, rect_f,
};
use crate::ui::vsync::{VsyncDriver, ease_out_fluent, exp_damp_factor, lerp};
use std::mem::size_of;
use std::time::Instant;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, HBRUSH, InvalidateRect, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromPoint, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetCursorPos, GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA, LoadCursorW, PostMessageW,
    RegisterClassExW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WA_INACTIVE, WM_ACTIVATE, WM_COMMAND, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCCREATE, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::w;

const WM_MENU_VSYNC: u32 = 0x8000 + 38;
const MENU_W_ZH_DIP: f32 = 212.0;
const MENU_W_EN_DIP: f32 = 228.0;
const PAD_V: f32 = 4.0;
const PAD_H: f32 = 4.0;
const ITEM_H: f32 = 34.0;
const SEP_H: f32 = 9.0;
const OPEN_SECS: f32 = 0.18;

fn apply_menu_border(hwnd: HWND, is_dark: bool) {
    // WinUI 3 MenuFlyout hairline surface stroke (COLORREF is 0x00BBGGRR)
    let border_col: u32 = if is_dark { 0x00454545 } else { 0x00E5E5E5 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_col as *const _ as *const _,
            size_of::<u32>() as u32,
        );
    }
}

#[derive(Clone)]
enum MenuEntry {
    Item {
        cmd: usize,
        icon: &'static str,
        label: String,
        accent_icon: bool,
    },
    Separator,
}

struct MenuHit {
    rect: D2D_RECT_F,
    item_idx: usize,
    cmd: usize,
}

struct ContextMenuState {
    owner_hwnd: HWND,
    canvas: D2dCanvas,
    palette: ThemePalette,
    entries: Vec<MenuEntry>,
    hit_boxes: Vec<MenuHit>,
    hover_idx: Option<usize>,
    pressed_idx: Option<usize>,
    hover_alphas: Vec<f32>,
    tracking_mouse: bool,
    visible: bool,
    vsync: Option<VsyncDriver>,
    animating_open: bool,
    anim_started: Instant,
    last_tick: Instant,
    anim_x: i32,
    anim_from_y: f32,
    anim_to_y: f32,
}

/// Native Windows 11 Fluent Acrylic `MenuFlyout` (matching TranslucentTB / Win11 shell menus).
pub struct FluentContextMenu {
    hwnd: HWND,
    state: *mut ContextMenuState,
}

impl FluentContextMenu {
    pub fn create(owner_hwnd: HWND, palette: ThemePalette) -> Option<Self> {
        let hinst = unsafe { GetModuleHandleW(None).ok()? };
        let class_name = w!("LumaFluentContextMenuClass");

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(menu_wnd_proc),
            hInstance: hinst.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            hbrBackground: HBRUSH::default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassExW(&wc);
        }

        let canvas = D2dCanvas::new().ok()?;
        let state = Box::into_raw(Box::new(ContextMenuState {
            owner_hwnd,
            canvas,
            palette,
            entries: Vec::new(),
            hit_boxes: Vec::new(),
            hover_idx: None,
            pressed_idx: None,
            hover_alphas: Vec::new(),
            tracking_mouse: false,
            visible: false,
            vsync: None,
            animating_open: false,
            anim_started: Instant::now(),
            last_tick: Instant::now(),
            anim_x: 0,
            anim_from_y: 0.0,
            anim_to_y: 0.0,
        }));

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                class_name,
                w!("LumaMenu"),
                WS_POPUP,
                0,
                0,
                212,
                240,
                Some(owner_hwnd),
                None,
                Some(hinst.into()),
                Some(state as *const _),
            )
            .ok()?
        };

        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            (*state).vsync = Some(VsyncDriver::spawn(hwnd, WM_MENU_VSYNC, "luma-menu-vsync"));
        }
        apply_win11_backdrop(hwnd, palette.is_dark, true);
        apply_menu_border(hwnd, palette.is_dark);
        Some(Self { hwnd, state })
    }

    pub fn show_at_cursor(
        &mut self,
        palette: ThemePalette,
        linked_sliders: bool,
        lang: Language,
        available_update: Option<&str>,
    ) {
        let st = unsafe { &mut *self.state };
        let theme_changed = st.palette.is_dark != palette.is_dark;
        st.palette = palette;
        if theme_changed {
            apply_win11_backdrop(self.hwnd, palette.is_dark, true);
            apply_menu_border(self.hwnd, palette.is_dark);
        }

        let s = strings(lang);
        let mut entries = vec![
            MenuEntry::Item {
                cmd: CMD_OPEN_FLYOUT,
                icon: ICON_BRIGHTNESS,
                label: s.menu_open_flyout.to_string(),
                accent_icon: false,
            },
            MenuEntry::Separator,
            MenuEntry::Item {
                cmd: CMD_TOGGLE_LINK,
                icon: if linked_sliders {
                    ICON_CHECKMARK
                } else {
                    ICON_LINK
                },
                label: s.menu_link_displays.to_string(),
                accent_icon: linked_sliders,
            },
            MenuEntry::Item {
                cmd: CMD_REFRESH,
                icon: ICON_REFRESH,
                label: s.menu_refresh.to_string(),
                accent_icon: false,
            },
            MenuEntry::Item {
                cmd: CMD_DISPLAYS_OFF,
                icon: ICON_MOON,
                label: s.menu_turn_off.to_string(),
                accent_icon: false,
            },
            MenuEntry::Separator,
        ];
        if let Some(ver) = available_update {
            entries.push(MenuEntry::Item {
                cmd: CMD_OPEN_UPDATE,
                icon: ICON_DOWNLOAD,
                label: s.menu_update_available(ver),
                accent_icon: true,
            });
        }
        entries.push(MenuEntry::Item {
            cmd: CMD_OPEN_SETTINGS,
            icon: ICON_SETTINGS,
            label: s.menu_settings.to_string(),
            accent_icon: false,
        });
        entries.push(MenuEntry::Item {
            cmd: CMD_EXIT,
            icon: ICON_POWER,
            label: s.menu_exit.to_string(),
            accent_icon: false,
        });
        st.entries = entries;
        st.hover_idx = None;
        st.pressed_idx = None;
        st.hover_alphas = vec![0.0; st.entries.len()];

        let dip_h: f32 = PAD_V * 2.0
            + st.entries
                .iter()
                .map(|e| match e {
                    MenuEntry::Item { .. } => ITEM_H,
                    MenuEntry::Separator => SEP_H,
                })
                .sum::<f32>();

        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let _ = GetMonitorInfoW(hmon, &mut mi);
        }
        let work = mi.rcWork;
        let dpi = monitor_dpi(hmon) as f32;
        let scale = dpi / 96.0;
        let menu_w = if s.locale == Locale::EnUs {
            if available_update.is_some() {
                248.0
            } else {
                MENU_W_EN_DIP
            }
        } else {
            MENU_W_ZH_DIP
        };
        let px_w = (menu_w * scale).round() as i32;
        let px_h = (dip_h * scale).round() as i32;
        let margin = (8.0 * scale).round() as i32;

        // Open upward if cursor is in bottom half (above taskbar/tray), downward otherwise
        let open_up = pt.y + px_h + margin > work.bottom;
        let target_x = if pt.x + px_w + margin > work.right {
            (pt.x - px_w).max(work.left + margin)
        } else {
            pt.x.max(work.left + margin)
        };
        let target_y = if open_up {
            (pt.y - px_h - (4.0 * scale).round() as i32).clamp(work.top + margin, work.bottom - px_h - margin)
        } else {
            (pt.y + (4.0 * scale).round() as i32).clamp(work.top + margin, work.bottom - px_h - margin)
        };

        let slide_px = (16.0 * scale) * if open_up { 1.0 } else { -1.0 };
        st.visible = true;
        st.animating_open = true;
        st.anim_started = Instant::now();
        st.last_tick = Instant::now();
        st.anim_x = target_x;
        st.anim_from_y = target_y as f32 + slide_px;
        st.anim_to_y = target_y as f32;

        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 1, LWA_ALPHA);
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                target_x,
                st.anim_from_y.round() as i32,
                px_w,
                px_h,
                SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        if let Some(ref vs) = st.vsync {
            vs.start();
        }
    }

    pub fn hide(&mut self) {
        let st = unsafe { &mut *self.state };
        hide_menu(self.hwnd, st);
    }
}

impl Drop for FluentContextMenu {
    fn drop(&mut self) {
        unsafe {
            if !self.state.is_null() {
                if let Some(ref vs) = (*self.state).vsync {
                    vs.stop();
                }
            }
            let _ = DestroyWindow(self.hwnd);
            if !self.state.is_null() {
                drop(Box::from_raw(self.state));
            }
        }
    }
}

fn hide_menu(hwnd: HWND, st: &mut ContextMenuState) {
    if !st.visible {
        return;
    }
    if let Some(ref vs) = st.vsync {
        vs.stop();
    }
    st.visible = false;
    st.animating_open = false;
    st.hover_idx = None;
    st.pressed_idx = None;
    st.canvas.release_bitmap();
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn tick_menu(hwnd: HWND, st: &mut ContextMenuState) {
    let now = Instant::now();
    let dt = (now - st.last_tick).as_secs_f32().clamp(0.001, 0.05);
    st.last_tick = now;

    let mut need_more = false;
    let mut need_paint = false;

    if st.animating_open {
        let t = (st.anim_started.elapsed().as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
        let ease = ease_out_fluent(t);
        let cur_y = lerp(st.anim_from_y, st.anim_to_y, ease);
        let alpha = ((t / 0.65).clamp(0.0, 1.0).powf(0.75) * 255.0).round() as u8;
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha.max(1), LWA_ALPHA);
            let _ = SetWindowPos(
                hwnd,
                None,
                st.anim_x,
                cur_y.round() as i32,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        if t >= 1.0 {
            st.animating_open = false;
        } else {
            need_more = true;
        }
    }

    let k = exp_damp_factor(24.0, dt);
    for (i, a) in st.hover_alphas.iter_mut().enumerate() {
        let target = if st.hover_idx == Some(i) { 1.0 } else { 0.0 };
        if (*a - target).abs() > 0.005 {
            *a = lerp(*a, target, k);
            need_more = true;
            need_paint = true;
        } else if *a != target {
            *a = target;
            need_paint = true;
        }
    }

    if need_paint {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
    if !need_more {
        if let Some(ref vs) = st.vsync {
            vs.stop();
        }
    }
}

fn paint_menu(hwnd: HWND, st: &mut ContextMenuState) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let px_w = (rc.right - rc.left).max(1);
    let px_h = (rc.bottom - rc.top).max(1);
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);

    let pal = st.palette;
    let entries = st.entries.clone();
    let hover_alphas = st.hover_alphas.clone();
    let pressed = st.pressed_idx;
    let mut hit_boxes = Vec::new();

    st.canvas.render(hdc, px_w, px_h, dpi, |rt, dwrite, _stroke, w, h| {
        // WinUI 3 AcrylicBackgroundFillColorDefaultBrush luminosity wash over DWMSBT_TRANSIENTWINDOW
        let wash = if pal.is_dark {
            D2D1_COLOR_F {
                r: 0.173,
                g: 0.173,
                b: 0.173,
                a: 0.44,
            }
        } else {
            D2D1_COLOR_F {
                r: 0.992,
                g: 0.992,
                b: 0.992,
                a: 0.62,
            }
        };
        fill_rect(rt, rect_f(0.0, 0.0, w, h), wash);

        let mut y = PAD_V;
        for (i, entry) in entries.iter().enumerate() {
            match entry {
                MenuEntry::Separator => {
                    fill_rect(rt, rect_f(0.0, y + 4.0, w, 1.0), pal.footer_edge);
                    y += SEP_H;
                }
                MenuEntry::Item {
                    cmd,
                    icon,
                    label,
                    accent_icon,
                } => {
                    let ir = rect_f(PAD_H, y, w - PAD_H * 2.0, ITEM_H);
                    let hov_a = hover_alphas.get(i).copied().unwrap_or(0.0);
                    let is_pressed = pressed == Some(i);

                    if is_pressed {
                        let mut bg = pal.subtle_hover;
                        bg.a = (bg.a * 1.45).min(0.18);
                        fill_rounded_rect(rt, ir, 4.0, bg);
                    } else if hov_a > 0.01 {
                        let mut bg = pal.subtle_hover;
                        bg.a *= hov_a;
                        fill_rounded_rect(rt, ir, 4.0, bg);
                    }

                    let fg = if is_pressed {
                        pal.text_secondary
                    } else {
                        pal.text_primary
                    };
                    let icon_col = if *accent_icon { pal.accent } else { fg };
                    draw_fluent_icon(
                        rt,
                        dwrite,
                        icon,
                        rect_f(ir.left + 10.0, y, 22.0, ITEM_H),
                        14.5,
                        icon_col,
                    );
                    draw_text(
                        rt,
                        dwrite,
                        label,
                        rect_f(ir.left + 40.0, y, ir.right - ir.left - 50.0, ITEM_H),
                        13.5,
                        WEIGHT_NORMAL,
                        fg,
                        ALIGN_LEFT,
                    );

                    hit_boxes.push(MenuHit {
                        rect: ir,
                        item_idx: i,
                        cmd: *cmd,
                    });
                    y += ITEM_H;
                }
            }
        }
    });

    st.hit_boxes = hit_boxes;
    crate::uia::publish(hwnd, dpi, || {
        st.hit_boxes
            .iter()
            .map(|hit| {
                let MenuEntry::Item { label, .. } = &st.entries[hit.item_idx] else {
                    unreachable!()
                };
                crate::uia::Node::new(
                    format!("Menu-{}", hit.cmd),
                    label.clone(),
                    crate::uia::Kind::Menu,
                    hit.rect,
                    0.,
                    st.hover_idx == Some(hit.item_idx),
                )
            })
            .collect()
    });
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}

fn mouse_dip(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let px_x = (lparam.0 & 0xFFFF) as i16 as f32;
    let px_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    (px_x / (dpi / 96.0), px_y / (dpi / 96.0))
}

fn fire_item(hwnd: HWND, st: &mut ContextMenuState, cmd: usize) {
    let owner = st.owner_hwnd;
    // Keep foreground lock alive until owner opens Settings/Flyout; owner hides the menu right after.
    if cmd != CMD_OPEN_SETTINGS && cmd != CMD_OPEN_FLYOUT && cmd != CMD_OPEN_UPDATE {
        hide_menu(hwnd, st);
    }
    unsafe {
        let _ = PostMessageW(Some(owner), WM_COMMAND, WPARAM(cmd), LPARAM(0));
    }
}

unsafe extern "system" fn menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(result) = crate::uia::message(hwnd, msg, wparam, lparam) {
        return result;
    }
    if msg == WM_NCCREATE {
        let cs = unsafe {
            &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
        };
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                cs.lpCreateParams as isize,
            );
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
    }

    let ptr = unsafe {
        GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA)
            as *mut ContextMenuState
    };
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let st = unsafe { &mut *ptr };

    match msg {
        crate::uia::ACTION => {
            if let Some((i, id, req)) = crate::uia::take(hwnd)
                && let Some(hit) = st.hit_boxes.get(i)
                && id == format!("Menu-{}", hit.cmd)
            {
                match req {
                    crate::uia::Request::Activate => fire_item(hwnd, st, hit.cmd),
                    crate::uia::Request::Focus => {
                        st.hover_idx = Some(hit.item_idx);
                        st.last_tick = Instant::now();
                        if let Some(vs) = &st.vsync {
                            vs.start();
                        }
                        unsafe {
                            let _ =
                                windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(hwnd));
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint_menu(hwnd, st);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MENU_VSYNC => {
            tick_menu(hwnd, st);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE && st.visible {
                hide_menu(hwnd, st);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !st.tracking_mouse {
                st.tracking_mouse = true;
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            let (mx, my) = mouse_dip(hwnd, lparam);
            let next = st
                .hit_boxes
                .iter()
                .find(|b| hit_test(b.rect, mx, my))
                .map(|b| b.item_idx);
            if next != st.hover_idx {
                st.hover_idx = next;
                st.last_tick = Instant::now();
                if let Some(ref vs) = st.vsync {
                    vs.start();
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            st.tracking_mouse = false;
            st.pressed_idx = None;
            if st.hover_idx.is_some() {
                st.hover_idx = None;
                st.last_tick = Instant::now();
                if let Some(ref vs) = st.vsync {
                    vs.start();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (mx, my) = mouse_dip(hwnd, lparam);
            st.pressed_idx = st
                .hit_boxes
                .iter()
                .find(|b| hit_test(b.rect, mx, my))
                .map(|b| b.item_idx);
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (mx, my) = mouse_dip(hwnd, lparam);
            let pressed = st.pressed_idx.take();
            if let Some(hit) = st.hit_boxes.iter().find(|b| hit_test(b.rect, mx, my)) {
                if pressed == Some(hit.item_idx) {
                    let cmd = hit.cmd;
                    fire_item(hwnd, st, cmd);
                    return LRESULT(0);
                }
            }
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                hide_menu(hwnd, st);
            } else if vk == VK_DOWN.0 || vk == VK_UP.0 {
                let item_indices: Vec<usize> = st.hit_boxes.iter().map(|b| b.item_idx).collect();
                if !item_indices.is_empty() {
                    let next = match st.hover_idx.and_then(|cur| {
                        item_indices.iter().position(|&idx| idx == cur)
                    }) {
                        Some(pos) if vk == VK_DOWN.0 => item_indices[(pos + 1) % item_indices.len()],
                        Some(pos) => item_indices[(pos + item_indices.len() - 1) % item_indices.len()],
                        None if vk == VK_DOWN.0 => item_indices[0],
                        None => *item_indices.last().unwrap(),
                    };
                    st.hover_idx = Some(next);
                    st.last_tick = Instant::now();
                    if let Some(ref vs) = st.vsync {
                        vs.start();
                    }
                }
            } else if vk == VK_RETURN.0 {
                if let Some(cur) = st.hover_idx {
                    if let Some(hit) = st.hit_boxes.iter().find(|b| b.item_idx == cur) {
                        let cmd = hit.cmd;
                        fire_item(hwnd, st, cmd);
                    }
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
