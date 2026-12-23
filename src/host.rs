//! Native Win32 background host thread for Luma.
//!
//! Runs a dedicated message loop (`luma-host`) owning:
//! - Hidden `LumaControllerHostClass` HWND (single-instance wakeup, power/display events)
//! - Native dynamic-brightness sun `TrayIcon` (`Shell_NotifyIconW`, `NOTIFYICON_VERSION_4`)
//! - `MonitorManager` (DDC/CI, WMI, HDR SDR, Software Gamma)
//! - `HotkeyManager`, `BrightnessScheduler`, `UpdateManager`
//! - Argus-style on-demand passive popup dismissal hooks (`SetWinEventHook` + `WH_MOUSE_LL`),
//!   active ONLY while a non-activating tray popup is visible, so Windows 11's `^` overflow tray
//!   panel never collapses while interacting with Luma's tray menu or flyout.
//! - Native Windows 11 Acrylic material styling (`ACCENT_ENABLE_ACRYLICBLURBEHIND` + `DWMWCP_ROUND`)
//!   for the pre-warmed NSH brightness flyout so it matches `fluent-tray`'s frosted glass.

use crate::config::{AppConfig, HotkeyAction, ThemeMode};
use crate::hotkeys::HotkeyManager;
use crate::i18n;
use crate::monitor::{MonitorCommand, MonitorManager, MonitorSnapshot, WM_LUMA_MONITORS_UPDATED};
use crate::scheduler::BrightnessScheduler;
use crate::tray::{TrayIcon, WM_LUMA_TRAY, monitor_dpi, system_taskbar_light_theme};
use fluent_tray::{ContextMenu, Menu, MenuItem, ShowOptions, Theme as TrayTheme};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::mem::size_of;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR,
    DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    DISPLAY_DEVICEW, EnumDisplayDevicesW, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromPoint, MonitorFromRect,
    PtInRect,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    HPOWERNOTIFY, RegisterPowerSettingNotification, UnregisterPowerSettingNotification,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{NIN_POPUPOPEN, NIN_SELECT};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, CallNextHookEx, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, EDD_GET_DEVICE_INTERFACE_NAME, EnumWindows,
    EVENT_SYSTEM_FOREGROUND, FindWindowW, GA_ROOT, GWL_STYLE, GetAncestor, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, GWLP_USERDATA, HHOOK, IsWindowVisible, KillTimer,
    MSG, MSLLHOOKSTRUCT, PostMessageW, PostQuitMessage, REGISTER_NOTIFICATION_FLAGS,
    RegisterClassExW, RegisterWindowMessageW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WM_APP,
    WM_CONTEXTMENU, WM_DESTROY, WM_DEVICECHANGE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_NCCREATE, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN,
    WM_POWERBROADCAST, WM_RBUTTONDOWN, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_CAPTION,
    WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WindowFromPoint,
};
use windows_core::{BOOL, PCWSTR, w};

const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const TIMER_SCHEDULE: usize = 10;
const TIMER_TRANSITION: usize = 11;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
const PBT_POWERSETTINGCHANGE: usize = 0x8013;

const WM_HOST_CMD: u32 = WM_APP + 50;
const WM_HOST_DISMISS_POPUP: u32 = WM_APP + 51;
const WM_HOST_QUIT: u32 = WM_APP + 52;

pub const TRAY_POPUP_TITLE: &str = "LumaTrayPopup";

static HOST_GLOBAL: OnceLock<HostService> = OnceLock::new();

thread_local! {
    /// Native WinUI 3 `DesktopAcrylic` context menu owned by the `luma-host` thread, kept outside
    /// `HostState` and wrapped in `Rc` so Win32 callbacks from `show`/`hide`/`drop` never alias
    /// `&mut HostState` or re-entrantly borrow `HOST_MENU`.
    static HOST_MENU: RefCell<Option<Rc<ContextMenu>>> = const { RefCell::new(None) };
}

fn hide_host_menu() {
    let menu = HOST_MENU.with(|slot| slot.borrow().clone());
    if let Some(menu) = menu {
        menu.hide();
    }
}

fn show_host_menu(
    owner: HWND,
    events: Arc<Mutex<EventQueue>>,
    pt: POINT,
    items: &[MenuItem],
    theme: TrayTheme,
    from_overflow: bool,
) {
    let mut menu = HOST_MENU.with(|slot| slot.borrow().clone());
    if menu.is_none() {
        match ContextMenu::builder()
            .owner_hwnd(owner.0 as isize)
            .on_select(move |id: String| {
                push_event(&events, HostEvent::MenuAction(id));
            })
            .build()
        {
            Ok(built) => {
                let rc = Rc::new(built);
                HOST_MENU.with(|slot| *slot.borrow_mut() = Some(rc.clone()));
                menu = Some(rc);
            }
            Err(err) => {
                eprintln!("fluent-tray ContextMenu build failed: {err}");
                return;
            }
        }
    }
    if let Some(menu) = menu {
        let opts = if from_overflow {
            ShowOptions::overflow_tray()
        } else {
            ShowOptions::taskbar()
        }
        .theme(theme);
        menu.show((pt.x, pt.y), items, opts);
    }
}

#[derive(Default)]
struct PassiveHookState {
    host_hwnd: isize,
    popup_hwnd: isize,
    opener_hwnd: isize,
    win_event_hook: isize,
    mouse_hook: isize,
}

static PASSIVE_HOOK: OnceLock<Mutex<PassiveHookState>> = OnceLock::new();

fn passive_hook_lock() -> &'static Mutex<PassiveHookState> {
    PASSIVE_HOOK.get_or_init(|| Mutex::new(PassiveHookState::default()))
}

/// Physical-pixel placement & overflow context for the shared tray popup window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayPopupAnchor {
    pub tray_rect: Option<(i32, i32, i32, i32)>,
    pub opener_rect: Option<(i32, i32, i32, i32)>,
    pub opener_is_xaml_island: bool,
    pub cursor: (i32, i32),
    pub monitor_origin: (i32, i32),
    pub work_area: (i32, i32, i32, i32),
    pub dpi: u32,
    pub display_id: Option<nsh_core::desktop::DisplayId>,
    pub from_overflow: bool,
    pub opener_hwnd: isize,
}

/// Anchor computation helper exposed for `MenuAction("open_flyout")`.
impl HostService {
    pub fn request_show_flyout(&self) {
        let raw = self.hwnd.load(Ordering::Acquire);
        if raw != 0 {
            let msg = unsafe { RegisterWindowMessageW(w!("LumaShowFlyoutSingleInstance")) };
            unsafe {
                let _ = PostMessageW(Some(HWND(raw as *mut _)), msg, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Fixed gap above the Windows taskbar edge.
const TASKBAR_FLYOUT_GAP_DIP: f32 = 8.0;
/// Fixed gap above the visible top edge of the `^` overflow tray card (matches Win11 overflow
/// icon tooltips).
const OVERFLOW_FLYOUT_GAP_DIP: f32 = 8.0;
/// Windows 11's `TopLevelWindowForOverflowXamlIsland` reserves a 12 DIP invisible outer margin
/// around its visible rounded Acrylic card on all 4 sides.
const WIN11_OVERFLOW_XAML_INSET_DIP: f32 = 12.0;

impl TrayPopupAnchor {
    pub fn scale(self) -> f32 {
        (self.dpi.max(96) as f32) / 96.0
    }

    /// Places the brightness flyout in NSH logical points `(x, y)` on a monitor whose NSH display
    /// origin is `display_origin_dip`:
    /// - Inside the `^` overflow tray: Y is always locked to `overflow_visible_top - 8 DIP - h`
    ///   (regardless of which row inside the overflow panel the icon sits on).
    /// - On the taskbar: Y is always locked to `taskbar_top - 8 DIP - h` (or `work_t + 8 DIP`
    ///   when the taskbar is at the top).
    pub fn place_flyout_on_display(
        self,
        width_dip: f32,
        height_dip: f32,
        display_origin_dip: (f32, f32),
    ) -> (f32, f32) {
        let scale = self.scale();
        let (mon_l, mon_t) = self.monitor_origin;
        let (disp_x, disp_y) = display_origin_dip;
        let to_x = |px: i32| disp_x + (px - mon_l) as f32 / scale;
        let to_y = |px: i32| disp_y + (px - mon_t) as f32 / scale;

        let (wl, wt, wr, wb) = self.work_area;
        let work_l = to_x(wl);
        let work_t = to_y(wt);
        let work_r = to_x(wr);
        let work_b = to_y(wb);
        let gap = TASKBAR_FLYOUT_GAP_DIP;

        let x = if let Some((tl, _, tr, _)) = self.tray_rect {
            let icon_cx = disp_x + ((tl + tr) as f32 * 0.5 - mon_l as f32) / scale;
            (icon_cx - width_dip * 0.5)
                .clamp(work_l + gap, (work_r - width_dip - gap).max(work_l + gap))
        } else {
            (work_r - width_dip - gap).max(work_l + gap)
        };

        let min_y = work_t + gap;
        let max_y = (work_b - height_dip - gap).max(min_y);

        let y = if self.from_overflow {
            let visible_overflow_top = if let Some((_, ot, _, _)) = self.opener_rect {
                let inset = if self.opener_is_xaml_island {
                    WIN11_OVERFLOW_XAML_INSET_DIP
                } else {
                    0.0
                };
                to_y(ot) + inset
            } else if let Some((_, tt, _, _)) = self.tray_rect {
                to_y(tt) - 5.0
            } else {
                work_b
            };
            (visible_overflow_top - height_dip - OVERFLOW_FLYOUT_GAP_DIP).clamp(min_y, max_y)
        } else if let Some((_, _, _, tb)) = self.tray_rect {
            if to_y(tb) <= work_t + 8.0 {
                min_y
            } else {
                max_y
            }
        } else {
            max_y
        };
        (x.round(), y.round())
    }

    /// Places the brightness flyout assuming the monitor's logical origin matches `monitor_origin / scale`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn place_flyout(self, width_dip: f32, height_dip: f32) -> (f32, f32) {
        let scale = self.scale();
        let origin = (
            self.monitor_origin.0 as f32 / scale,
            self.monitor_origin.1 as f32 / scale,
        );
        self.place_flyout_on_display(width_dip, height_dip, origin)
    }
}

/// Events delivered from the native Win32 host thread into NSH's async executor.
#[derive(Debug, Clone)]
pub enum HostEvent {
    MonitorsUpdated(Vec<MonitorSnapshot>),
    WarmPopup,
    ShowFlyout(TrayPopupAnchor),
    ToggleFlyout(TrayPopupAnchor),
    DismissPopup,
    LinkedToggled(bool),
    MenuAction(String),
}

/// Commands sent from the NSH UI to the native Win32 host thread.
#[derive(Debug, Clone)]
pub enum HostCommand {
    SetBrightness {
        key: String,
        percent: u32,
    },
    SetContrast {
        key: String,
        percent: u32,
    },
    ToggleHdr {
        key: String,
    },
    UpdateConfig(AppConfig),
    SetHotkeysPaused(bool),
    SetAvailableUpdate(Option<String>),
    RefreshMonitors,
    TurnOffDisplays,
    TurnOffMonitor {
        key: String,
    },
    SetPassiveDismiss {
        active: bool,
        opener_hwnd: isize,
        popup_hwnd: isize,
    },
}

struct EventQueue {
    items: VecDeque<HostEvent>,
    closed: bool,
    waker: Option<Waker>,
}

/// Zero-polling async event receiver awaited on NSH's UI executor.
pub struct HostRx {
    inner: Arc<Mutex<EventQueue>>,
}

impl HostRx {
    pub fn recv(&self) -> NextHostEvent<'_> {
        NextHostEvent { inner: &self.inner }
    }
}

pub struct NextHostEvent<'a> {
    inner: &'a Arc<Mutex<EventQueue>>,
}

impl Future for NextHostEvent<'_> {
    type Output = Option<HostEvent>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut q = self.inner.lock().unwrap();
        if let Some(ev) = q.items.pop_front() {
            return Poll::Ready(Some(ev));
        }
        if q.closed {
            return Poll::Ready(None);
        }
        q.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

fn push_event(queue: &Arc<Mutex<EventQueue>>, ev: HostEvent) {
    let waker = {
        let mut q = queue.lock().unwrap();
        q.items.push_back(ev);
        q.waker.take()
    };
    if let Some(w) = waker {
        w.wake();
    }
}

fn close_events(queue: &Arc<Mutex<EventQueue>>) {
    let waker = {
        let mut q = queue.lock().unwrap();
        q.closed = true;
        q.waker.take()
    };
    if let Some(w) = waker {
        w.wake();
    }
}

/// Queries whether Windows apps are currently using Dark mode (`AppsUseLightTheme == 0`).
pub fn system_apps_dark_theme() -> bool {
    let mut val: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut _),
            Some(&mut size),
        )
        .is_ok()
    };
    ok && val == 0
}

pub fn effective_is_dark(mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => system_apps_dark_theme(),
    }
}

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut std::ffi::c_void,
    cb_data: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

fn set_window_acrylic_accent(hwnd: HWND, enable: bool, is_dark: bool) {
    type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> i32;
    let user32 = unsafe { GetModuleHandleW(w!("user32.dll")) };
    let Ok(hmod) = user32 else {
        return;
    };
    let proc = unsafe {
        windows::Win32::System::LibraryLoader::GetProcAddress(
            hmod,
            windows_core::s!("SetWindowCompositionAttribute"),
        )
    };
    let Some(raw_fn) = proc else {
        return;
    };
    let set_wca: SetWcaFn = unsafe { std::mem::transmute(raw_fn) };
    // WinUI 3 DesktopAcrylic tint in ABGR (0xAABBGGRR):
    // Matches `fluent-tray`'s bright frosted DesktopAcrylic in both Light (`#FCFCFC` @ 80%)
    // and Dark (`#2C2C2C` @ 82%), and never drops to DWM's `#D3D3D3` inactive gray fallback.
    let mut policy = if enable {
        AccentPolicy {
            accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            accent_flags: 0x2,
            gradient_color: if is_dark { 0xD02C2C2C } else { 0xCCFCFCFC },
            animation_id: 0,
        }
    } else {
        AccentPolicy {
            accent_state: ACCENT_DISABLED,
            accent_flags: 0,
            gradient_color: 0,
            animation_id: 0,
        }
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: (&mut policy as *mut AccentPolicy).cast(),
        cb_data: size_of::<AccentPolicy>(),
    };
    unsafe {
        let _ = set_wca(hwnd, &mut data);
    }
}

static LAST_POPUP_MATERIAL: OnceLock<Mutex<Option<(isize, bool, bool)>>> = OnceLock::new();

/// Applies native Windows 11 Acrylic, 8px rounded corners (`DWMWCP_ROUND`), hairline surface
/// stroke (`DWMWA_BORDER_COLOR`), and full-sheet glass (`MARGINS { -1, -1, -1, -1 }`) to the
/// shared tray popup HWND while keeping pure `WS_POPUP` (no `WS_CAPTION`/`WS_SYSMENU` so DWM
/// never draws a classic `[X]` close button).
///
/// - Active popups (`passive = false`) use official `DWMSBT_TRANSIENTWINDOW` (3).
/// - Non-activating overflow popups (`passive = true`, `WS_EX_NOACTIVATE`) use
///   `ACCENT_ENABLE_ACRYLICBLURBEHIND` so Windows 11 keeps live translucent Acrylic instead of
///   falling back to inactive flat gray.
pub fn apply_popup_win11_material(is_dark: bool, passive: bool) {
    let raw = find_own_window_by_title(TRAY_POPUP_TITLE);
    if raw == 0 {
        return;
    }
    let hwnd = HWND(raw as *mut _);
    let mut cache = LAST_POPUP_MATERIAL
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap();
    let changed = *cache != Some((raw, is_dark, passive));

    unsafe {
        // Strip WS_CAPTION | WS_SYSMENU | WS_THICKFRAME so DWM never paints a native `[X]` button
        // when extending glass across the entire client area (`MARGINS = -1`).
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let strip_mask = (WS_CAPTION.0 | WS_SYSMENU.0 | WS_THICKFRAME.0) as isize;
        let clean_style = (style & !strip_mask) | (WS_POPUP.0 as isize);
        let style_changed = clean_style != style;
        if style_changed {
            SetWindowLongPtrW(hwnd, GWL_STYLE, clean_style);
        }

        let dark_val = BOOL::from(is_dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const _ as *const _,
            size_of::<BOOL>() as u32,
        );

        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        // Disable DWMWA_SYSTEMBACKDROP_TYPE (`1 = None`) and use `ACCENT_ENABLE_ACRYLICBLURBEHIND`
        // for both active and passive popups so the flyout always keeps bright frosted
        // `DesktopAcrylic` parity with `fluent-tray` instead of DWM's darker `#D3D3D3` tint.
        let none = DWM_SYSTEMBACKDROP_TYPE(1);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &none as *const _ as *const _,
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
        if changed || style_changed {
            set_window_acrylic_accent(hwnd, true, is_dark);
        }

        // Suppress DWM's thick opaque window frame border (`DWMWA_COLOR_NONE`) so our 1px
        // `SurfaceStrokeColorFlyout` border inside NSH renders with authentic WinUI 3 softness.
        let caption_none: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption_none as *const _ as *const _,
            size_of::<u32>() as u32,
        );
        let border_col: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_col as *const _ as *const _,
            size_of::<u32>() as u32,
        );

        if style_changed {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
    *cache = Some((raw, is_dark, passive));
}

#[derive(Clone)]
pub struct HostService {
    hwnd: Arc<AtomicIsize>,
    cmds: Arc<Mutex<VecDeque<HostCommand>>>,
    done_rx: Arc<Mutex<Option<mpsc::Receiver<()>>>>,
}

impl HostService {
    pub fn start(initial_cfg: AppConfig) -> (Self, HostRx) {
        let hwnd = Arc::new(AtomicIsize::new(0));
        let cmds = Arc::new(Mutex::new(VecDeque::new()));
        let events = Arc::new(Mutex::new(EventQueue {
            items: VecDeque::new(),
            closed: false,
            waker: None,
        }));
        let (ready_tx, ready_rx) = mpsc::channel::<isize>();
        let (done_tx, done_rx) = mpsc::channel::<()>();

        let t_hwnd = hwnd.clone();
        let t_cmds = cmds.clone();
        let t_events = events.clone();

        thread::Builder::new()
            .name("luma-host".into())
            .spawn(move || {
                host_thread_main(initial_cfg, t_hwnd, t_cmds, t_events, ready_tx, done_tx);
            })
            .expect("Failed to spawn luma-host thread");

        let _ = ready_rx.recv();

        let svc = Self {
            hwnd,
            cmds,
            done_rx: Arc::new(Mutex::new(Some(done_rx))),
        };
        let _ = HOST_GLOBAL.set(svc.clone());
        (svc, HostRx { inner: events })
    }

    pub fn global() -> Option<&'static Self> {
        HOST_GLOBAL.get()
    }

    pub fn send(&self, cmd: HostCommand) {
        if let Ok(mut q) = self.cmds.lock() {
            q.push_back(cmd);
        }
        let raw = self.hwnd.load(Ordering::Acquire);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(raw as *mut _)), WM_HOST_CMD, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn stop(&self) {
        let raw = self.hwnd.load(Ordering::Acquire);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(raw as *mut _)), WM_HOST_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Ok(mut slot) = self.done_rx.lock()
            && let Some(rx) = slot.take()
        {
            let _ = rx.recv_timeout(Duration::from_secs(2));
        }
    }
}

struct HostState {
    hwnd: HWND,
    cfg: AppConfig,
    available_update: Option<String>,
    monitors: MonitorManager,
    tray: TrayIcon,
    hotkeys: HotkeyManager,
    scheduler: BrightnessScheduler,
    startup_schedule_checked: bool,
    msg_show_flyout: u32,
    power_notify: Option<HPOWERNOTIFY>,
    cmds: Arc<Mutex<VecDeque<HostCommand>>>,
    events: Arc<Mutex<EventQueue>>,
}

impl HostState {
    fn tray_dpi(&self) -> u32 {
        let hmon = unsafe {
            if let Some(rc) = self.tray.icon_rect() {
                MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST)
            } else {
                MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
            }
        };
        monitor_dpi(hmon)
    }

    fn update_tray(&mut self) {
        let vis = self.monitors.visible_snapshots();
        let primary_b = self.monitors.primary_brightness();
        let dpi = self.tray_dpi();
        let s = i18n::strings(self.cfg.language);
        let tip = if let Some(first) = vis.first() {
            if vis.len() == 1 {
                format!("Luma · {} ({}%)", first.display_name, first.brightness)
            } else {
                s.tray_multi_display_tip(vis.len(), primary_b)
            }
        } else {
            format!("Luma · {}%", primary_b)
        };
        self.tray
            .update(primary_b, system_taskbar_light_theme(), dpi, &tip);
    }

    fn emit_monitors(&mut self) {
        let all = self.monitors.snapshots();
        self.update_tray();
        push_event(&self.events, HostEvent::MonitorsUpdated(all));
    }

    fn apply_brightness_to_all(&mut self, target: u32) {
        let vis = self.monitors.visible_snapshots();
        for m in &vis {
            self.monitors.set_brightness_optimistic(&m.key, target, false);
        }
        self.emit_monitors();
    }

    fn compute_popup_anchor(&self, explicit_pt: Option<POINT>) -> TrayPopupAnchor {
        let tray_rc = self.tray.icon_rect();
        let cursor = explicit_pt.unwrap_or_else(|| {
            let mut pt = POINT::default();
            let _ = unsafe { GetCursorPos(&mut pt) };
            pt
        });
        let hmon = unsafe {
            if let Some(rc) = tray_rc {
                MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST)
            } else {
                MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY)
            }
        };
        let dpi = monitor_dpi(hmon);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let (work, monitor_origin, display_id) =
            if unsafe { GetMonitorInfoW(hmon, &mut mi as *mut _ as *mut MONITORINFO).as_bool() } {
                let dev_name = PCWSTR(mi.szDevice.as_ptr());
                let mut dev = DISPLAY_DEVICEW {
                    cb: size_of::<DISPLAY_DEVICEW>() as u32,
                    ..Default::default()
                };
                let stable = if unsafe {
                    EnumDisplayDevicesW(dev_name, 0, &mut dev, EDD_GET_DEVICE_INTERFACE_NAME)
                        .as_bool()
                } && dev.DeviceID[0] != 0
                {
                    let end = dev
                        .DeviceID
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(dev.DeviceID.len());
                    String::from_utf16_lossy(&dev.DeviceID[..end])
                } else {
                    let end = mi
                        .szDevice
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(mi.szDevice.len());
                    String::from_utf16_lossy(&mi.szDevice[..end])
                };
                let rc = mi.monitorInfo.rcMonitor;
                (
                    mi.monitorInfo.rcWork,
                    (rc.left, rc.top),
                    Some(nsh_core::desktop::DisplayId::from_name(stable.as_bytes())),
                )
            } else {
                (
                    RECT {
                        left: 0,
                        top: 0,
                        right: 1920,
                        bottom: 1040,
                    },
                    (0, 0),
                    None,
                )
            };

        let fg = unsafe { GetForegroundWindow() };
        let pt_hwnd = unsafe { WindowFromPoint(cursor) };
        let from_overflow = if is_overflow_window(pt_hwnd) {
            true
        } else if is_taskbar_window(pt_hwnd) {
            false
        } else {
            is_overflow_window(fg)
                || tray_rc.is_some_and(|rc| {
                    rc.bottom < work.bottom - 4
                        && rc.top > work.top + 4
                        && rc.right < work.right - 4
                        && rc.left > work.left + 4
                })
        };

        let opener_hwnd = if is_overflow_window(pt_hwnd) {
            root_hwnd(pt_hwnd).0 as isize
        } else if from_overflow && is_overflow_window(fg) {
            root_hwnd(fg).0 as isize
        } else if from_overflow {
            find_visible_overflow_window().0 as isize
        } else {
            0
        };

        let opener_is_xaml_island = opener_hwnd != 0
            && window_class_name(HWND(opener_hwnd as *mut _))
                .as_deref()
                .is_some_and(|c| c == "TopLevelWindowForOverflowXamlIsland");

        let opener_rect = if opener_hwnd != 0 {
            let mut rc = RECT::default();
            unsafe { GetWindowRect(HWND(opener_hwnd as *mut _), &mut rc) }
                .ok()
                .map(|()| (rc.left, rc.top, rc.right, rc.bottom))
        } else {
            None
        };

        TrayPopupAnchor {
            tray_rect: tray_rc.map(|r| (r.left, r.top, r.right, r.bottom)),
            opener_rect,
            opener_is_xaml_island,
            cursor: (cursor.x, cursor.y),
            monitor_origin,
            work_area: (work.left, work.top, work.right, work.bottom),
            dpi,
            display_id,
            from_overflow,
            opener_hwnd,
        }
    }

    fn arm_passive_dismiss(&self, active: bool, opener_hwnd: isize, popup_hwnd: isize) {
        let mut st = passive_hook_lock().lock().unwrap();
        if st.win_event_hook != 0 {
            unsafe {
                let _ = UnhookWinEvent(HWINEVENTHOOK(st.win_event_hook as *mut _));
            }
            st.win_event_hook = 0;
        }
        if st.mouse_hook != 0 {
            unsafe {
                let _ = UnhookWindowsHookEx(HHOOK(st.mouse_hook as *mut _));
            }
            st.mouse_hook = 0;
        }

        if !active {
            st.popup_hwnd = 0;
            st.opener_hwnd = 0;
            return;
        }

        st.host_hwnd = self.hwnd.0 as isize;
        st.popup_hwnd = popup_hwnd;
        st.opener_hwnd = opener_hwnd;

        let ev_hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(passive_foreground_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if !ev_hook.is_invalid() {
            st.win_event_hook = ev_hook.0 as isize;
        }

        if let Ok(m_hook) =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(passive_mouse_proc), None, 0) }
            && !m_hook.is_invalid()
        {
            st.mouse_hook = m_hook.0 as isize;
        }
    }

    fn drain_commands(&mut self) {
        let drained: Vec<HostCommand> = self
            .cmds
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();
        for cmd in drained {
            match cmd {
                HostCommand::SetBrightness { key, percent } => {
                    self.scheduler.cancel_transition();
                    self.monitors
                        .set_brightness_optimistic(&key, percent, self.cfg.linked_sliders);
                    self.update_tray();
                }
                HostCommand::SetContrast { key, percent } => {
                    self.monitors.set_contrast_optimistic(&key, percent);
                }
                HostCommand::ToggleHdr { key } => {
                    self.monitors.send(MonitorCommand::ToggleHdr { key });
                }
                HostCommand::UpdateConfig(cfg) => {
                    self.cfg = cfg;
                    self.hotkeys.sync(self.hwnd, &self.cfg);
                    self.monitors
                        .send(MonitorCommand::UpdateConfig(self.cfg.clone()));
                    self.update_tray();
                }
                HostCommand::SetHotkeysPaused(paused) => {
                    if paused {
                        self.hotkeys.unregister_all(self.hwnd);
                    } else {
                        self.hotkeys.sync(self.hwnd, &self.cfg);
                    }
                }
                HostCommand::SetAvailableUpdate(ver) => {
                    self.available_update = ver;
                }
                HostCommand::RefreshMonitors => {
                    self.monitors.send(MonitorCommand::Refresh);
                }
                HostCommand::TurnOffDisplays => {
                    self.monitors.send(MonitorCommand::TurnOffDisplays);
                }
                HostCommand::TurnOffMonitor { key } => {
                    self.monitors.send(MonitorCommand::TurnOffMonitor { key });
                }
                HostCommand::SetPassiveDismiss {
                    active,
                    opener_hwnd,
                    popup_hwnd,
                } => {
                    self.arm_passive_dismiss(active, opener_hwnd, popup_hwnd);
                }
            }
        }
    }
}

fn root_hwnd(hwnd: HWND) -> HWND {
    if hwnd.0.is_null() {
        return hwnd;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if root.0.is_null() { hwnd } else { root }
}

fn window_class_name(hwnd: HWND) -> Option<String> {
    if hwnd.0.is_null() {
        return None;
    }
    let root = root_hwnd(hwnd);
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(root, &mut buf) };
    if n <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n as usize]))
}

fn is_overflow_window(hwnd: HWND) -> bool {
    window_class_name(hwnd).as_deref().is_some_and(|cls| {
        cls == "TopLevelWindowForOverflowXamlIsland" || cls == "NotifyIconOverflowWindow"
    })
}

fn is_taskbar_window(hwnd: HWND) -> bool {
    window_class_name(hwnd)
        .as_deref()
        .is_some_and(|cls| cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd")
}

/// Resolves the tray popup HWND on the NSH UI thread (same-thread `GetWindowTextW` avoids
/// cross-thread `WM_GETTEXT` deadlock with `HostService::stop()`).
pub fn find_popup_hwnd() -> isize {
    find_own_window_by_title(TRAY_POPUP_TITLE)
}

fn find_visible_overflow_window() -> HWND {
    for cls in [
        w!("TopLevelWindowForOverflowXamlIsland"),
        w!("NotifyIconOverflowWindow"),
    ] {
        if let Ok(h) = unsafe { FindWindowW(cls, PCWSTR::null()) }
            && !h.0.is_null()
            && unsafe { IsWindowVisible(h).as_bool() }
        {
            return h;
        }
    }
    HWND::default()
}

fn find_own_window_by_title(expected: &str) -> isize {
    struct Search<'a> {
        pid: u32,
        expected: &'a str,
        found: isize,
    }
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut Search<'_>) };
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == ctx.pid {
            let mut buf = [0u16; 128];
            let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
            if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == ctx.expected {
                ctx.found = hwnd.0 as isize;
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    let mut search = Search {
        pid: unsafe { GetCurrentProcessId() },
        expected,
        found: 0,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut search as *mut _ as isize));
    }
    search.found
}

unsafe extern "system" fn passive_foreground_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _time: u32,
) {
    let (host, popup, opener) = {
        let Ok(st) = passive_hook_lock().try_lock() else {
            return;
        };
        if st.win_event_hook == 0 {
            return;
        }
        (st.host_hwnd, st.popup_hwnd, st.opener_hwnd)
    };
    let root = root_hwnd(hwnd).0 as isize;
    if root != 0 && root != popup && (opener == 0 || root != opener) && host != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(host as *mut _)),
                WM_HOST_DISMISS_POPUP,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

unsafe extern "system" fn passive_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if matches!(
            msg,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN
        ) && let Ok(st) = passive_hook_lock().try_lock()
            && st.mouse_hook != 0
            && st.host_hwnd != 0
        {
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            let inside_popup = if st.popup_hwnd != 0 {
                let phwnd = HWND(st.popup_hwnd as *mut _);
                let mut rc = RECT::default();
                unsafe {
                    IsWindowVisible(phwnd).as_bool()
                        && GetWindowRect(phwnd, &mut rc).is_ok()
                        && PtInRect(&rc, info.pt).as_bool()
                }
            } else {
                false
            };
            if !inside_popup {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(st.host_hwnd as *mut _)),
                        WM_HOST_DISMISS_POPUP,
                        WPARAM(1),
                        LPARAM(0),
                    );
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn host_thread_main(
    initial_cfg: AppConfig,
    hwnd_atom: Arc<AtomicIsize>,
    cmds: Arc<Mutex<VecDeque<HostCommand>>>,
    events: Arc<Mutex<EventQueue>>,
    ready_tx: mpsc::Sender<isize>,
    done_tx: mpsc::Sender<()>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let msg_show_flyout = unsafe { RegisterWindowMessageW(w!("LumaShowFlyoutSingleInstance")) };
    let hinst = unsafe { GetModuleHandleW(None).expect("GetModuleHandleW failed") };
    let class_name = w!("LumaControllerHostClass");
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(host_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            w!("LumaHost"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("Failed to create Luma host window")
    };

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let monitors = MonitorManager::spawn(hwnd, initial_cfg.clone());
    let tray = TrayIcon::new(hwnd, 75, system_taskbar_light_theme(), dpi);
    let mut hotkeys = HotkeyManager::new();
    hotkeys.sync(hwnd, &initial_cfg);

    let power_notify = unsafe {
        RegisterPowerSettingNotification(
            windows::Win32::Foundation::HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            REGISTER_NOTIFICATION_FLAGS(0),
        )
        .ok()
    };

    let state = Box::into_raw(Box::new(HostState {
        hwnd,
        cfg: initial_cfg,
        available_update: None,
        monitors,
        tray,
        hotkeys,
        scheduler: BrightnessScheduler::new(),
        startup_schedule_checked: false,
        msg_show_flyout,
        power_notify,
        cmds,
        events: events.clone(),
    }));

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);
        SetTimer(Some(hwnd), TIMER_SCHEDULE, 15_000, None);
    }

    hwnd_atom.store(hwnd.0 as isize, Ordering::Release);
    let _ = ready_tx.send(hwnd.0 as isize);

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    hwnd_atom.store(0, Ordering::Release);
    let menu = HOST_MENU.with(|slot| slot.borrow_mut().take());
    drop(menu);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let mut boxed = Box::from_raw(state);
        boxed.arm_passive_dismiss(false, 0, 0);
        boxed.hotkeys.unregister_all(hwnd);
        if let Some(pn) = boxed.power_notify.take() {
            let _ = UnregisterPowerSettingNotification(pn);
        }
        boxed.monitors.send(MonitorCommand::Shutdown);
        drop(boxed);
        let _ = DestroyWindow(hwnd);
        CoUninitialize();
    }
    close_events(&events);
    let _ = done_tx.send(());
}

unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HostState };
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let app = unsafe { &mut *ptr };

    if msg == app.tray.msg_taskbar_created && app.tray.msg_taskbar_created != 0 {
        let dpi = app.tray_dpi();
        app.tray.add(
            app.monitors.primary_brightness(),
            system_taskbar_light_theme(),
            dpi,
        );
        return LRESULT(0);
    }

    if msg == app.msg_show_flyout && app.msg_show_flyout != 0 {
        let (anchor, events) = (app.compute_popup_anchor(None), app.events.clone());
        let _ = app;
        hide_host_menu();
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        push_event(&events, HostEvent::ShowFlyout(anchor));
        return LRESULT(0);
    }

    match msg {
        WM_HOST_CMD => {
            app.drain_commands();
            LRESULT(0)
        }
        WM_HOST_DISMISS_POPUP => {
            app.arm_passive_dismiss(false, 0, 0);
            push_event(&app.events, HostEvent::DismissPopup);
            LRESULT(0)
        }
        WM_HOST_QUIT => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_LUMA_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                NIN_POPUPOPEN => {
                    push_event(&app.events, HostEvent::WarmPopup);
                }
                NIN_SELECT | NIN_KEYSELECT => {
                    let pt = POINT {
                        x: (wparam.0 as u32 & 0xFFFF) as i16 as i32,
                        y: ((wparam.0 as u32 >> 16) & 0xFFFF) as i16 as i32,
                    };
                    let explicit = (pt.x != 0 || pt.y != 0).then_some(pt);
                    let (anchor, events) =
                        (app.compute_popup_anchor(explicit), app.events.clone());
                    let _ = app;
                    hide_host_menu();
                    unsafe {
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                    }
                    push_event(&events, HostEvent::ToggleFlyout(anchor));
                }
                WM_MBUTTONUP => {
                    app.cfg.linked_sliders = !app.cfg.linked_sliders;
                    app.cfg.save();
                    push_event(&app.events, HostEvent::LinkedToggled(app.cfg.linked_sliders));
                }
                WM_CONTEXTMENU => {
                    app.arm_passive_dismiss(false, 0, 0);
                    push_event(&app.events, HostEvent::DismissPopup);
                    let wp_pt = POINT {
                        x: (wparam.0 as u32 & 0xFFFF) as i16 as i32,
                        y: ((wparam.0 as u32 >> 16) & 0xFFFF) as i16 as i32,
                    };
                    let pt = if wp_pt.x != 0 || wp_pt.y != 0 {
                        wp_pt
                    } else {
                        let mut cur = POINT::default();
                        let _ = unsafe { GetCursorPos(&mut cur) };
                        cur
                    };
                    let anchor = app.compute_popup_anchor(Some(pt));
                    let items =
                        build_tray_menu_items(&app.cfg, app.available_update.as_deref());
                    let theme = match app.cfg.theme_mode {
                        ThemeMode::System => TrayTheme::System,
                        ThemeMode::Dark => TrayTheme::Dark,
                        ThemeMode::Light => TrayTheme::Light,
                    };
                    let events = app.events.clone();
                    let _ = app;
                    show_host_menu(hwnd, events, pt, &items, theme, anchor.from_overflow);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_LUMA_MONITORS_UPDATED => {
            app.emit_monitors();
            if !app.startup_schedule_checked {
                app.startup_schedule_checked = true;
                if app.cfg.apply_schedule_on_startup {
                    let cur = app.monitors.primary_brightness();
                    if let Some(target) = app.scheduler.check_schedule(&app.cfg, cur, true) {
                        app.apply_brightness_to_all(target);
                    }
                }
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            if let Some(act) = app.hotkeys.action_for_id(id) {
                match act {
                    HotkeyAction::BrightnessUp => {
                        app.scheduler.cancel_transition();
                        let _ = app
                            .monitors
                            .offset_all_optimistic(app.cfg.hotkey_step.max(1));
                        app.emit_monitors();
                    }
                    HotkeyAction::BrightnessDown => {
                        app.scheduler.cancel_transition();
                        let _ = app
                            .monitors
                            .offset_all_optimistic(-app.cfg.hotkey_step.max(1));
                        app.emit_monitors();
                    }
                    HotkeyAction::ToggleFlyout => {
                        let (anchor, events) =
                            (app.compute_popup_anchor(None), app.events.clone());
                        let _ = app;
                        hide_host_menu();
                        unsafe {
                            let _ = AllowSetForegroundWindow(ASFW_ANY);
                        }
                        push_event(&events, HostEvent::ToggleFlyout(anchor));
                    }
                    HotkeyAction::DisplaysOff => {
                        app.monitors.send(MonitorCommand::TurnOffDisplays);
                    }
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SCHEDULE {
                let cur = app.monitors.primary_brightness();
                if let Some(target) = app.scheduler.check_schedule(&app.cfg, cur, false) {
                    app.apply_brightness_to_all(target);
                    if app.scheduler.has_active_transition() {
                        unsafe {
                            SetTimer(Some(hwnd), TIMER_TRANSITION, 150, None);
                        }
                    }
                }
            } else if wparam.0 == TIMER_TRANSITION {
                if let Some(step_val) = app.scheduler.tick_transition() {
                    app.apply_brightness_to_all(step_val);
                }
                if !app.scheduler.has_active_transition() {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_TRANSITION);
                    }
                }
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DPICHANGED => {
            app.update_tray();
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DEVICECHANGE => {
            app.update_tray();
            app.monitors.send(MonitorCommand::RefreshDebounced(900));
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wparam.0 == PBT_APMRESUMEAUTOMATIC || wparam.0 == PBT_POWERSETTINGCHANGE {
                app.monitors.send(MonitorCommand::RefreshDebounced(1100));
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn build_tray_menu_items(cfg: &AppConfig, available_update: Option<&str>) -> Menu {
    let s = i18n::strings(cfg.language);
    // Exact Windows 11 `Segoe Fluent Icons` glyphs matching native WinUI 3 `MenuFlyout`
    // (`\uE706` Brightness, `\uE71B` Link, `\uE73E` CheckMark, `\uE72C` Refresh, `\uE708` QuietHours,
    // `\uE896` Download, `\uE713` Settings, `\uE7E8` PowerButton).
    let mut items = Menu::new()
        .with(MenuItem::action("open_flyout", s.menu_open_flyout).icon('\u{E706}'))
        .with_separator()
        .with(
            MenuItem::action("toggle_link", s.menu_link_displays)
                .icon(if cfg.linked_sliders {
                    '\u{E73E}'
                } else {
                    '\u{E71B}'
                })
                .accent(cfg.linked_sliders),
        )
        .with(MenuItem::action("refresh", s.menu_refresh).icon('\u{E72C}'))
        .with(MenuItem::action("turn_off", s.menu_turn_off).icon('\u{E708}'))
        .with_separator();
    if let Some(ver) = available_update {
        items.push(
            MenuItem::action("open_update", s.menu_update_available(ver))
                .icon('\u{E896}')
                .accent(true),
        );
    }
    items
        .push(MenuItem::action("settings", s.menu_settings).icon('\u{E713}'))
        .push(MenuItem::action("exit", s.menu_exit).icon('\u{E7E8}'));
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_flyout_y_is_fixed_above_visible_overflow_top_regardless_of_row() {
        // Real 3840x2160 @ 216 DPI (2.25x) Windows 11 overflow measurements:
        // work_area bottom = 2052px (912 DIP), TopLevelWindowForOverflowXamlIsland top = 1795px (797.8 DIP).
        // Visible overflow card top = 797.8 + 12.0 = 809.8 DIP.
        // Flyout (h = 117 DIP) placed 8 DIP above visible top => y = round(809.8 - 117 - 8) = 685 DIP.
        let base = TrayPopupAnchor {
            tray_rect: Some((2723, 1833, 2813, 1923)), // Row 1
            opener_rect: Some((2685, 1795, 3212, 2052)),
            opener_is_xaml_island: true,
            cursor: (2768, 1878),
            monitor_origin: (0, 0),
            work_area: (0, 0, 3840, 2052),
            dpi: 216,
            display_id: None,
            from_overflow: true,
            opener_hwnd: 1,
        };
        let (_, y_row1) = base.place_flyout(344.0, 117.0);

        let row2 = TrayPopupAnchor {
            tray_rect: Some((2723, 1923, 2813, 2013)), // Row 2
            cursor: (2768, 1968),
            ..base
        };
        let (_, y_row2) = row2.place_flyout(344.0, 117.0);

        assert_eq!(y_row1, 685.0);
        assert_eq!(y_row2, y_row1);
    }

    #[test]
    fn taskbar_flyout_y_is_fixed_above_taskbar_edge() {
        // 3840x2160 @ 216 DPI (2.25x): work_b = 2052px = 912 DIP.
        // Flyout (h = 117 DIP) placed 8 DIP above taskbar => y = 912 - 117 - 8 = 787 DIP.
        let a1 = TrayPopupAnchor {
            tray_rect: Some((3100, 2060, 3172, 2152)),
            opener_rect: None,
            opener_is_xaml_island: false,
            cursor: (3136, 2100),
            monitor_origin: (0, 0),
            work_area: (0, 0, 3840, 2052),
            dpi: 216,
            display_id: None,
            from_overflow: false,
            opener_hwnd: 0,
        };
        let a2 = TrayPopupAnchor {
            tray_rect: Some((3200, 2080, 3272, 2160)),
            cursor: (3236, 2130),
            ..a1
        };
        assert_eq!(a1.place_flyout(344.0, 117.0).1, 787.0);
        assert_eq!(a2.place_flyout(344.0, 117.0).1, 787.0);
    }

    #[test]
    fn mixed_dpi_secondary_monitor_uses_nsh_display_origin() {
        // Primary: 3840x2160 @ 200% (NSH logical span 0..1920).
        // Secondary to its right: physical x = 3840..5760, 1920x1080 @ 100% -> NSH display origin = (1920, 0).
        let anchor = TrayPopupAnchor {
            tray_rect: Some((5500, 1044, 5532, 1076)),
            opener_rect: None,
            opener_is_xaml_island: false,
            cursor: (5516, 1060),
            monitor_origin: (3840, 0),
            work_area: (3840, 0, 5760, 1040),
            dpi: 96,
            display_id: None,
            from_overflow: false,
            opener_hwnd: 0,
        };
        let (x, y) = anchor.place_flyout_on_display(344.0, 117.0, (1920.0, 0.0));
        // Secondary NSH logical span is 1920..3840; icon_cx = 1920 + (5516 - 3840) = 3596;
        // centered x = 3596 - 172 = 3424 (within max right edge 3840 - 344 - 8 = 3488).
        assert_eq!(x, 3424.0);
        assert_eq!(y, 915.0);

        let near_edge = TrayPopupAnchor {
            tray_rect: Some((5700, 1044, 5732, 1076)),
            ..anchor
        };
        assert_eq!(
            near_edge
                .place_flyout_on_display(344.0, 117.0, (1920.0, 0.0))
                .0,
            3488.0
        );
    }
}
