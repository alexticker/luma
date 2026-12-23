//! Win32 popup lifecycle, automatic COM STA initialization, cascading submenus,
//! `SplitMenuFlyoutItem`, Right-to-Left mirroring, vertical `ScrollViewer`, UI Automation,
//! event-driven and blocking `popup()` single-threaded [`ContextMenu`], and thread-safe
//! `Send + Sync` [`ThreadedMenu`].

use crate::{
    CheckState, Density, Error, ErrorKind, FlowDirection, InternalItem, MenuEvent, MenuItem,
    Placement, Point, Result, ShowOptions, Theme,
    composition::{CompPipeline, HitTarget, HitZone},
    hooks::{
        ActiveHooks, MAX_CASCADE_DEPTH, WM_MENU_DISMISS, WM_MENU_KEY, modifier_key_down, set_chain,
        set_selection,
    },
    layout::{
        MIN_W, MenuLayout, RowKind, SPLIT_CHEVRON_W, SUBMENU_OVERLAP_DIP, ShadowPadding,
        content_top_inset, item_left_edge, layout_items, measure_menu_width, place_menu_px,
        place_submenu_px, place_taskbar_menu_px,
    },
    lower_items,
    render::{DrawParams, MenuRenderer},
    theme::{
        cursor_position, supports_host_backdrop, system_dark, system_high_contrast,
        system_menu_show_delay_ms, system_rtl, system_transparency_enabled,
    },
    uia::{self, ItemRole, UiaItem, UiaRequest, WM_MENU_UIA},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    mem::size_of,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
};
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, S_FALSE, S_OK, WPARAM},
    Graphics::{
        Direct2D::Common::D2D_RECT_F,
        Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute},
        Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
            ScreenToClient,
        },
    },
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoIncrementMTAUsage, CoInitializeEx, CoUninitialize},
        LibraryLoader::GetModuleHandleW,
    },
    UI::{
        Accessibility::NotifyWinEvent,
        Controls::WM_MOUSELEAVE,
        HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
            SetThreadDpiAwarenessContext,
        },
        Input::KeyboardAndMouse::{
            TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
            VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
        },
        WindowsAndMessaging::*,
    },
};
use windows_core::{BOOL, w};

const SUBMENU_OPEN_TIMER_ID: usize = 1;
const SUBMENU_CLOSE_TIMER_ID: usize = 2;
const WM_THREADED_CMD: u32 = WM_APP + 55;

type EventDispatch = Rc<dyn Fn(InternalEvent)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InternalEvent {
    Selected(usize),
    Hovered(Option<usize>),
    Dismissed,
}

struct ComStaGuard {
    should_uninit: bool,
}

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // Release all thread-local COM/WinRT objects BEFORE `CoUninitialize()` tears down the
            // apartment (TLS destructors run in registration order, so `THREAD_COM` would otherwise
            // uninitialize COM before `MENUS` and `THREAD_DQ` drop).
            let leftover = MENUS
                .try_with(|map| std::mem::take(&mut *map.borrow_mut()))
                .ok();
            drop(leftover);
            crate::composition::shutdown_thread_dispatcher_queue();
            unsafe { CoUninitialize() };
        }
    }
}

thread_local! {
    /// Automatically initializes COM STA once per UI thread and balances `CoUninitialize` on
    /// thread exit for every successful `CoInitializeEx` (`S_OK` or `S_FALSE`).
    static THREAD_COM: RefCell<Option<ComStaGuard>> = const { RefCell::new(None) };

    /// Per-HWND state map on the owning Win32 thread so multiple [`ContextMenu`] instances and
    /// nested submenu popups coexist safely without overwriting each other.
    static MENUS: RefCell<HashMap<isize, MenuState>> = RefCell::new(HashMap::new());

    /// Command handler installed on the dedicated `ThreadedMenu` STA thread so `WM_THREADED_CMD`
    /// is always processed inside `threaded_host_proc` even if a nested modal loop runs.
    static THREADED_CMD_HANDLER: RefCell<Option<Box<dyn FnMut()>>> = const { RefCell::new(None) };
}

fn ensure_com_sta() -> Result<()> {
    // Pin COM/WinRT runtime lifetime for the process via `CoIncrementMTAUsage` so that when a
    // transient STA thread (e.g. `ThreadedMenu` or a unit test worker) exits and calls
    // `CoUninitialize()`, Windows never unloads `wintypes.dll` / WinRT factories still held in
    // `windows-rs`'s process-global `FactoryCache`.
    static MTA_ANCHOR: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    MTA_ANCHOR.get_or_init(|| {
        let _ = unsafe { CoIncrementMTAUsage() };
    });

    THREAD_COM.with(|slot| {
        let mut guard = slot.borrow_mut();
        if guard.is_some() {
            return Ok(());
        }
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr == S_OK || hr == S_FALSE {
            *guard = Some(ComStaGuard {
                should_uninit: true,
            });
            Ok(())
        } else {
            Err(Error::from_win(
                ErrorKind::ComInit,
                windows_core::Error::from_hresult(hr),
            ))
        }
    })
}

struct MenuState {
    hwnd: HWND,
    parent_hwnd: Option<HWND>,
    child_hwnd: Option<HWND>,
    depth: usize,
    uia_gen: i32,
    renderer: MenuRenderer,
    comp: CompPipeline,
    dark: bool,
    high_contrast: bool,
    transparency: bool,
    rtl: bool,
    density: Density,
    max_width: f32,
    passive: bool,
    scale: f32,
    pad: ShadowPadding,
    card_x: i32,
    card_y: i32,
    card_pw: i32,
    card_ph: i32,
    dip_w: f32,
    scroll_y: f32,
    max_scroll_y: f32,
    items: Vec<InternalItem>,
    layout: MenuLayout,
    hover: Option<HitTarget>,
    /// Tracked on the root window of a cascade so out-of-order `WM_MOUSELEAVE` never clobbers
    /// hover transitions between parent and child popups.
    last_hovered_slot: Option<usize>,
    pressed: Option<HitTarget>,
    open_sub: Option<HitTarget>,
    pending_sub: Option<HitTarget>,
    aim_anchor: Option<POINT>,
    last_mouse_screen: Option<POINT>,
    tracking: bool,
    visible: bool,
    hooks: Option<ActiveHooks>,
    on_event: EventDispatch,
    popup_result: Option<Rc<RefCell<Option<Option<usize>>>>>,
}

fn with_menu<R>(hwnd: HWND, f: impl FnOnce(&MenuState) -> R) -> Option<R> {
    MENUS.with(|map| map.borrow().get(&(hwnd.0 as isize)).map(f))
}

fn with_menu_mut<R>(hwnd: HWND, f: impl FnOnce(&mut MenuState) -> R) -> Option<R> {
    MENUS.with(|map| map.borrow_mut().get_mut(&(hwnd.0 as isize)).map(f))
}

type SelectCallback<Id> = Rc<dyn Fn(Id)>;
type EventCallback<Id> = Rc<dyn Fn(MenuEvent<Id>)>;
type DismissCallback = Rc<dyn Fn()>;

/// Builder for single-threaded [`ContextMenu`].
pub struct ContextMenuBuilder<Id = String> {
    owner_hwnd: Option<isize>,
    on_select: Option<SelectCallback<Id>>,
    on_dismiss: Option<DismissCallback>,
    on_event: Option<EventCallback<Id>>,
}

impl<Id> Default for ContextMenuBuilder<Id> {
    fn default() -> Self {
        Self {
            owner_hwnd: None,
            on_select: None,
            on_dismiss: None,
            on_event: None,
        }
    }
}

impl<Id: Clone + 'static> ContextMenuBuilder<Id> {
    /// Associates the popup with an owning Win32 window handle (`HWND` cast to `isize`).
    pub fn owner_hwnd(mut self, hwnd: isize) -> Self {
        self.owner_hwnd = (hwnd != 0).then_some(hwnd);
        self
    }

    /// Associates the popup with any window implementing [`raw_window_handle::HasWindowHandle`]
    /// (`winit`, `tao`, `tauri`, `egui`, etc.).
    #[cfg(feature = "raw-window-handle")]
    pub fn owner_window<W: raw_window_handle::HasWindowHandle>(mut self, window: &W) -> Self {
        if let Ok(handle) = window.window_handle()
            && let raw_window_handle::RawWindowHandle::Win32(win32) = handle.as_raw()
        {
            self.owner_hwnd = Some(win32.hwnd.get());
        }
        self
    }

    /// Registers the handler called with the owned `Id` when the user activates an item
    /// (including inside nested submenus).
    pub fn on_select(mut self, f: impl Fn(Id) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Registers the handler called whenever the menu closes without selecting an item (click
    /// outside, `Esc`, focus loss, or [`ContextMenu::hide`]).
    pub fn on_dismiss(mut self, f: impl Fn() + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }

    /// Registers a unified [`MenuEvent`] handler receiving `Selected`, `Hovered`, and `Dismissed`.
    pub fn on_event(mut self, f: impl Fn(MenuEvent<Id>) + 'static) -> Self {
        self.on_event = Some(Rc::new(f));
        self
    }

    /// Initializes COM STA (if not already initialized), the Win32 popup, and Direct2D / Windows
    /// Composition resources on the calling thread.
    pub fn build(self) -> Result<ContextMenu<Id>> {
        ensure_com_sta()?;

        let active_ids: Rc<RefCell<Vec<Id>>> = Rc::new(RefCell::new(Vec::new()));
        let ids_ref = Rc::clone(&active_ids);
        let select_cb = self.on_select;
        let dismiss_cb = self.on_dismiss;
        let event_cb = self.on_event;

        let dispatch: EventDispatch = Rc::new(move |ev| match ev {
            InternalEvent::Selected(slot) => {
                let id = ids_ref.borrow().get(slot).cloned();
                if let Some(id) = id {
                    if let Some(cb) = event_cb.as_ref() {
                        cb(MenuEvent::Selected(id.clone()));
                    }
                    if let Some(cb) = select_cb.as_ref() {
                        cb(id);
                    }
                }
            }
            InternalEvent::Hovered(slot) => {
                if let Some(cb) = event_cb.as_ref() {
                    let id = slot.and_then(|s| ids_ref.borrow().get(s).cloned());
                    cb(MenuEvent::Hovered(id));
                }
            }
            InternalEvent::Dismissed => {
                if let Some(cb) = event_cb.as_ref() {
                    cb(MenuEvent::Dismissed);
                }
                if let Some(cb) = dismiss_cb.as_ref() {
                    cb();
                }
            }
        });

        let owner = self.owner_hwnd.map(|raw| HWND(raw as *mut _));
        let hwnd = create_menu_window(owner, None, 0, dispatch)?;
        Ok(ContextMenu { hwnd, active_ids })
    }
}

/// Standalone WinUI 3 `DesktopAcrylic` context menu bound to the calling Win32 thread.
///
/// Generic over item ID type `Id` (defaults to `String`, or use any custom `Clone + 'static`
/// enum for zero-string-matching dispatch). For a `Send + Sync` handle callable from any thread
/// without running your own Win32 message loop, see [`ThreadedMenu`].
pub struct ContextMenu<Id = String> {
    hwnd: HWND,
    active_ids: Rc<RefCell<Vec<Id>>>,
}

impl<Id: Clone + 'static> ContextMenu<Id> {
    /// Starts configuring a [`ContextMenu`] with owner window and event callbacks.
    pub fn builder() -> ContextMenuBuilder<Id> {
        ContextMenuBuilder::default()
    }

    /// Shorthand for `ContextMenu::builder().on_select(on_select).build()`.
    pub fn new(on_select: impl Fn(Id) + 'static) -> Result<Self> {
        Self::builder().on_select(on_select).build()
    }

    /// Returns `true` while this menu is currently visible on screen.
    pub fn is_visible(&self) -> bool {
        with_menu(self.hwnd, |m| m.visible).unwrap_or(false)
    }

    /// Shows `items` anchored at `pos` (`(x, y)` or [`Point`]) with the given [`ShowOptions`].
    pub fn show(&self, pos: impl Into<Point>, items: &[MenuItem<Id>], opts: ShowOptions) {
        if items.is_empty() {
            return;
        }
        let (lowered, ids) = lower_items(items);
        *self.active_ids.borrow_mut() = ids;
        let p = pos.into();
        show_internal(self.hwnd, POINT { x: p.x, y: p.y }, lowered, opts);
    }

    /// Shows `items` at the current cursor position (`GetCursorPos`), requiring zero `windows`
    /// crate dependency in caller code.
    pub fn show_at_cursor(&self, items: &[MenuItem<Id>], opts: ShowOptions) {
        if let Some(pos) = cursor_position() {
            self.show(pos, items, opts);
        }
    }

    /// Shows `items` modally like Win32 `TrackPopupMenuEx(TPM_RETURNCMD)`, pumping messages on the
    /// current thread until the user selects an item or dismisses the menu, returning `Option<Id>`.
    ///
    /// Registered `on_event` / `on_select` / `on_dismiss` callbacks (if any) still fire normally.
    /// Any `WM_QUIT` encountered while pumping is re-posted to the thread's queue before returning.
    pub fn popup(
        &self,
        pos: impl Into<Point>,
        items: &[MenuItem<Id>],
        opts: ShowOptions,
    ) -> Option<Id> {
        if items.is_empty() {
            return None;
        }
        let (lowered, ids) = lower_items(items);
        let local_ids = ids.clone();
        *self.active_ids.borrow_mut() = ids;

        let capture: Rc<RefCell<Option<Option<usize>>>> = Rc::new(RefCell::new(None));
        with_menu_mut(self.hwnd, |m| {
            m.popup_result = Some(Rc::clone(&capture));
        });
        let p = pos.into();
        show_internal(self.hwnd, POINT { x: p.x, y: p.y }, lowered, opts);

        let mut msg = MSG::default();
        while self.is_visible() {
            let ret = unsafe { GetMessageW(&mut msg, None, 0, 0).0 };
            if ret == 0 {
                // Preserve WM_QUIT for the caller's outer message loop.
                hide_cascade(self.hwnd, None);
                unsafe { PostQuitMessage(msg.wParam.0 as i32) };
                break;
            } else if ret < 0 {
                hide_cascade(self.hwnd, None);
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        with_menu_mut(self.hwnd, |m| {
            m.popup_result = None;
        });

        let slot = capture.borrow_mut().take().flatten()?;
        local_ids.get(slot).cloned()
    }

    /// Blocking modal popup anchored at the current cursor position.
    pub fn popup_at_cursor(&self, items: &[MenuItem<Id>], opts: ShowOptions) -> Option<Id> {
        let pos = cursor_position()?;
        self.popup(pos, items, opts)
    }

    /// Hides the menu (and any open submenus). Fires `Dismissed` if the menu was visible.
    pub fn hide(&self) {
        hide_cascade(self.hwnd, None);
    }
}

impl<Id> Drop for ContextMenu<Id> {
    fn drop(&mut self) {
        destroy_cascade(self.hwnd);
    }
}

enum ThreadedCmd<Id> {
    Show {
        pos: Option<Point>,
        items: Vec<MenuItem<Id>>,
        opts: ShowOptions,
    },
    Popup {
        pos: Option<Point>,
        items: Vec<MenuItem<Id>>,
        opts: ShowOptions,
        reply: mpsc::Sender<Option<Id>>,
    },
    Hide,
    Shutdown,
}

/// Thread-safe (`Send + Sync`) WinUI 3 context menu backed by a dedicated lightweight Win32 STA
/// message-pump thread.
///
/// Ideal for `tokio`, `tray-icon`, `global-hotkey`, or CLI/service applications that do not run
/// their own Win32 `GetMessageW` loop. Shuts down and joins its thread cleanly on [`Drop`].
pub struct ThreadedMenu<Id = String> {
    host_hwnd: isize,
    alive: Arc<AtomicBool>,
    queue: Arc<Mutex<Vec<ThreadedCmd<Id>>>>,
    thread: Option<JoinHandle<()>>,
}

struct ThreadExitGuard<Id> {
    alive: Arc<AtomicBool>,
    queue: Arc<Mutex<Vec<ThreadedCmd<Id>>>>,
    pending_reply: Rc<RefCell<Option<mpsc::Sender<Option<Id>>>>>,
    host: HWND,
}

impl<Id> Drop for ThreadExitGuard<Id> {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        THREADED_CMD_HANDLER.with(|slot| *slot.borrow_mut() = None);
        if let Some(reply) = self.pending_reply.borrow_mut().take() {
            let _ = reply.send(None);
        }
        if let Ok(mut q) = self.queue.lock() {
            for cmd in q.drain(..) {
                if let ThreadedCmd::Popup { reply, .. } = cmd {
                    let _ = reply.send(None);
                }
            }
        }
        let _ = unsafe { DestroyWindow(self.host) };
    }
}

impl<Id: Clone + Send + 'static> ThreadedMenu<Id> {
    /// Spawns a dedicated STA UI thread hosting a [`ContextMenu`] and delivers selected IDs to
    /// `on_select`.
    pub fn spawn(on_select: impl Fn(Id) + Send + 'static) -> Result<Self> {
        Self::spawn_with_events(move |ev| {
            if let MenuEvent::Selected(id) = ev {
                on_select(id);
            }
        })
    }

    /// Spawns a dedicated STA UI thread hosting a [`ContextMenu`] and delivers all [`MenuEvent`]s
    /// (`Selected`, `Hovered`, `Dismissed`) to `on_event`.
    pub fn spawn_with_events(on_event: impl Fn(MenuEvent<Id>) + Send + 'static) -> Result<Self> {
        let queue: Arc<Mutex<Vec<ThreadedCmd<Id>>>> = Arc::new(Mutex::new(Vec::new()));
        let alive = Arc::new(AtomicBool::new(true));
        let queue_bg = Arc::clone(&queue);
        let alive_bg = Arc::clone(&alive);
        let (tx, rx) = mpsc::channel::<Result<isize>>();

        let handle = std::thread::Builder::new()
            .name("fluent-tray-ui".into())
            .spawn(move || {
                let _ = unsafe {
                    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
                };

                let pending_reply: Rc<RefCell<Option<mpsc::Sender<Option<Id>>>>> =
                    Rc::new(RefCell::new(None));
                let reply_cb = Rc::clone(&pending_reply);

                let res: Result<(HWND, ContextMenu<Id>)> = (|| {
                    ensure_com_sta()?;
                    let host = create_threaded_host_window()?;
                    let menu = ContextMenu::<Id>::builder()
                        .owner_hwnd(host.0 as isize)
                        .on_event(move |ev| {
                            match &ev {
                                MenuEvent::Selected(id) => {
                                    if let Some(reply) = reply_cb.borrow_mut().take() {
                                        let _ = reply.send(Some(id.clone()));
                                    }
                                }
                                MenuEvent::Dismissed => {
                                    if let Some(reply) = reply_cb.borrow_mut().take() {
                                        let _ = reply.send(None);
                                    }
                                }
                                _ => {}
                            }
                            on_event(ev);
                        })
                        .build()?;
                    Ok((host, menu))
                })();

                let (host, menu) = match res {
                    Ok(pair) => {
                        let _ = tx.send(Ok(pair.0.0 as isize));
                        pair
                    }
                    Err(err) => {
                        alive_bg.store(false, Ordering::Release);
                        let _ = tx.send(Err(err));
                        return;
                    }
                };

                let _exit_guard = ThreadExitGuard {
                    alive: Arc::clone(&alive_bg),
                    queue: Arc::clone(&queue_bg),
                    pending_reply: Rc::clone(&pending_reply),
                    host,
                };

                let handler_queue = Arc::clone(&queue_bg);
                let handler_reply = Rc::clone(&pending_reply);
                THREADED_CMD_HANDLER.with(|slot| {
                    *slot.borrow_mut() = Some(Box::new(move || {
                        let cmds: Vec<ThreadedCmd<Id>> = handler_queue
                            .lock()
                            .map(|mut q| std::mem::take(&mut *q))
                            .unwrap_or_default();
                        for cmd in cmds {
                            match cmd {
                                ThreadedCmd::Show { pos, items, opts } => {
                                    if let Some(old) = handler_reply.borrow_mut().take() {
                                        let _ = old.send(None);
                                    }
                                    if let Some(p) = pos {
                                        menu.show(p, &items, opts);
                                    } else {
                                        menu.show_at_cursor(&items, opts);
                                    }
                                }
                                ThreadedCmd::Popup {
                                    pos,
                                    items,
                                    opts,
                                    reply,
                                } => {
                                    if let Some(old) = handler_reply.borrow_mut().replace(reply) {
                                        let _ = old.send(None);
                                    }
                                    let resolved = pos.or_else(cursor_position);
                                    if items.is_empty() || resolved.is_none() {
                                        if let Some(r) = handler_reply.borrow_mut().take() {
                                            let _ = r.send(None);
                                        }
                                    } else if let Some(p) = resolved {
                                        menu.show(p, &items, opts);
                                        if !menu.is_visible()
                                            && let Some(r) = handler_reply.borrow_mut().take()
                                        {
                                            let _ = r.send(None);
                                        }
                                    }
                                }
                                ThreadedCmd::Hide => menu.hide(),
                                ThreadedCmd::Shutdown => {
                                    menu.hide();
                                    if let Some(old) = handler_reply.borrow_mut().take() {
                                        let _ = old.send(None);
                                    }
                                    unsafe { PostQuitMessage(0) };
                                }
                            }
                        }
                    }));
                });

                let mut msg = MSG::default();
                while unsafe { GetMessageW(&mut msg, None, 0, 0).0 } > 0 {
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .map_err(|e| {
                Error::custom(ErrorKind::Other, format!("failed to spawn UI thread: {e}"))
            })?;

        match rx.recv() {
            Ok(Ok(host_hwnd)) => Ok(Self {
                host_hwnd,
                alive,
                queue,
                thread: Some(handle),
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err(Error::custom(
                    ErrorKind::Other,
                    "fluent-tray UI thread terminated during startup",
                ))
            }
        }
    }

    /// Shows `items` anchored at `pos` (`(x, y)` or [`Point`]) from any thread.
    pub fn show(&self, pos: impl Into<Point>, items: &[MenuItem<Id>], opts: ShowOptions) {
        let _ = self.enqueue(ThreadedCmd::Show {
            pos: Some(pos.into()),
            items: items.to_vec(),
            opts,
        });
    }

    /// Shows `items` at the current cursor position from any thread.
    pub fn show_at_cursor(&self, items: &[MenuItem<Id>], opts: ShowOptions) {
        let _ = self.enqueue(ThreadedCmd::Show {
            pos: None,
            items: items.to_vec(),
            opts,
        });
    }

    /// Shows `items` and blocks the calling thread until the user selects an item or dismisses
    /// the menu, returning `Option<Id>`.
    pub fn popup(
        &self,
        pos: impl Into<Point>,
        items: &[MenuItem<Id>],
        opts: ShowOptions,
    ) -> Option<Id> {
        if items.is_empty() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        if !self.enqueue(ThreadedCmd::Popup {
            pos: Some(pos.into()),
            items: items.to_vec(),
            opts,
            reply: tx,
        }) {
            return None;
        }
        rx.recv().ok().flatten()
    }

    /// Blocking popup at the current cursor position, callable from any thread.
    pub fn popup_at_cursor(&self, items: &[MenuItem<Id>], opts: ShowOptions) -> Option<Id> {
        if items.is_empty() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        if !self.enqueue(ThreadedCmd::Popup {
            pos: None,
            items: items.to_vec(),
            opts,
            reply: tx,
        }) {
            return None;
        }
        rx.recv().ok().flatten()
    }

    /// Hides the menu (and any open submenus) from any thread.
    pub fn hide(&self) {
        let _ = self.enqueue(ThreadedCmd::Hide);
    }

    fn enqueue(&self, cmd: ThreadedCmd<Id>) -> bool {
        if !self.alive.load(Ordering::Acquire) {
            return false;
        }
        if let Ok(mut q) = self.queue.lock() {
            if !self.alive.load(Ordering::Acquire) {
                return false;
            }
            q.push(cmd);
        } else {
            return false;
        }
        let posted = unsafe {
            PostMessageW(
                Some(HWND(self.host_hwnd as *mut _)),
                WM_THREADED_CMD,
                WPARAM(0),
                LPARAM(0),
            )
        }
        .is_ok();
        if !posted {
            if let Ok(mut q) = self.queue.lock() {
                q.clear();
            }
            return false;
        }
        true
    }
}

impl<Id> Drop for ThreadedMenu<Id> {
    fn drop(&mut self) {
        if self.alive.load(Ordering::Acquire) {
            if let Ok(mut q) = self.queue.lock() {
                q.push(ThreadedCmd::Shutdown);
            }
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(self.host_hwnd as *mut _)),
                    WM_THREADED_CMD,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
        if let Some(handle) = self.thread.take()
            && handle.thread().id() != std::thread::current().id()
        {
            let _ = handle.join();
        }
    }
}

unsafe extern "system" fn threaded_host_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if msg == WM_THREADED_CMD {
        let handler = THREADED_CMD_HANDLER.with(|slot| slot.borrow_mut().take());
        if let Some(mut f) = handler {
            f();
            THREADED_CMD_HANDLER.with(|slot| {
                if slot.borrow().is_none() {
                    *slot.borrow_mut() = Some(f);
                }
            });
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn create_threaded_host_window() -> Result<HWND> {
    let instance: HINSTANCE = unsafe { GetModuleHandleW(None) }
        .map_err(|e| Error::from_win(ErrorKind::WindowCreation, e))?
        .into();
    let class = w!("FluentTray.ThreadedHost");
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(threaded_host_proc),
        hInstance: instance,
        lpszClassName: class,
        ..Default::default()
    };
    unsafe { RegisterClassExW(&wc) };
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("FluentTrayHost"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
    .map_err(|e| Error::from_win(ErrorKind::WindowCreation, e))
}

fn show_internal(hwnd: HWND, cursor: POINT, items: Vec<InternalItem>, opts: ShowOptions) {
    close_child_cascade(hwnd);

    let plan = with_menu_mut(hwnd, |m| {
        let high_contrast = system_high_contrast();
        let dark = match opts.theme_value() {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => system_dark(),
        };
        let transparency = supports_host_backdrop()
            && opts
                .transparency_override()
                .unwrap_or_else(system_transparency_enabled)
            && !high_contrast;
        let rtl = match opts.flow_direction_value() {
            FlowDirection::LeftToRight => false,
            FlowDirection::RightToLeft => true,
            FlowDirection::System => system_rtl(),
        };
        let density = opts.density_value();
        let max_width = opts.max_width_dip();
        let passive = opts.is_passive();

        m.dark = dark;
        m.high_contrast = high_contrast;
        m.transparency = transparency;
        m.rtl = rtl;
        m.density = density;
        m.max_width = max_width;
        m.passive = passive;

        let layout = layout_items(&items, density);
        let dip_w = measure_menu_width(
            &m.renderer.dwrite,
            &m.renderer.body,
            &m.renderer.accel,
            &items,
            &layout,
            max_width,
        );

        let (mon, work, scale) = monitor_metrics_at(cursor);
        let pad = ShadowPadding::for_scale(scale);
        let margin = (12.0 * scale).round() as i32;
        let avail_h_px = match opts.placement_value() {
            Placement::Taskbar => (work.3 - work.1 - margin * 2).max(120),
            Placement::Cursor => (mon.3 - mon.1 - margin * 2).max(120),
        };
        let content_ph = (layout.dip_h * scale).round() as i32;
        let card_pw = (dip_w * scale).round() as i32;
        let card_ph = content_ph.min(avail_h_px).max(1);
        let viewport_dip_h = card_ph as f32 / scale.max(0.5);
        let max_scroll_y = (layout.dip_h - viewport_dip_h).max(0.0);

        m.dip_w = dip_w;
        m.items = items;
        m.layout = layout;
        m.uia_gen = uia::next_generation();
        m.scroll_y = 0.0;
        m.max_scroll_y = max_scroll_y;
        m.hover = None;
        m.last_hovered_slot = None;
        m.pressed = None;
        m.open_sub = None;
        m.pending_sub = None;
        m.aim_anchor = None;
        m.last_mouse_screen = None;
        m.tracking = false;
        set_selection(false);

        let (card_x, card_y, open_up) = match opts.placement_value() {
            Placement::Cursor => {
                place_menu_px((cursor.x, cursor.y), (card_pw, card_ph), mon, margin)
            }
            Placement::Taskbar => {
                place_taskbar_menu_px((cursor.x, cursor.y), (card_pw, card_ph), mon, work, margin)
            }
        };

        m.scale = scale;
        m.pad = pad;
        m.card_x = card_x;
        m.card_y = card_y;
        m.card_pw = card_pw;
        m.card_ph = card_ph;
        m.visible = true;

        if m.prepare_frame(open_up).is_err() && m.comp.recover_device().is_ok() {
            m.renderer.reset_device_resources();
            let _ = m.prepare_frame(open_up);
        }

        (
            m.hwnd,
            passive,
            pad.as_tuple(),
            card_x - pad.x,
            card_y - pad.top,
            card_pw + pad.x * 2,
            card_ph + pad.top + pad.bottom,
            m.hooks.take(),
        )
    });

    if let Some((hwnd, passive, pad, win_x, win_y, win_w, win_h, old_hooks)) = plan {
        drop(old_hooks);
        cancel_timers(hwnd);
        set_noactivate(hwnd, passive);
        let mut need_hooks = passive;
        unsafe {
            if !passive {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
            }
            let swp_flags = if passive {
                SWP_SHOWWINDOW | SWP_NOACTIVATE
            } else {
                SWP_SHOWWINDOW
            };
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                win_x,
                win_y,
                win_w,
                win_h,
                swp_flags,
            );
            let _ = ShowWindow(hwnd, if passive { SW_SHOWNOACTIVATE } else { SW_SHOW });
            if !passive {
                let _ = SetForegroundWindow(hwnd);
                if GetForegroundWindow() != hwnd {
                    need_hooks = true;
                }
            }
            NotifyWinEvent(
                EVENT_SYSTEM_MENUPOPUPSTART,
                hwnd,
                OBJID_WINDOW.0,
                CHILDID_SELF as i32,
            );
        }
        publish_uia(hwnd);
        if need_hooks {
            let hooks = ActiveHooks::install(hwnd, pad);
            with_menu_mut(hwnd, |m| {
                if m.visible {
                    m.hooks = Some(hooks);
                } else {
                    drop(hooks);
                }
            });
        }
    }
}

fn create_menu_window(
    owner: Option<HWND>,
    parent_hwnd: Option<HWND>,
    depth: usize,
    on_event: EventDispatch,
) -> Result<HWND> {
    let instance: HINSTANCE = unsafe { GetModuleHandleW(None) }
        .map_err(|e| Error::from_win(ErrorKind::WindowCreation, e))?
        .into();
    let class = w!("FluentTray.MenuFlyout");
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(menu_proc),
        hInstance: instance,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        hbrBackground: Default::default(),
        lpszClassName: class,
        ..Default::default()
    };
    unsafe { RegisterClassExW(&wc) };

    let mut ex_style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
    if parent_hwnd.is_some() {
        ex_style |= WS_EX_NOACTIVATE;
    }

    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class,
            w!("FluentTrayMenu"),
            WS_POPUP,
            0,
            0,
            200,
            100,
            owner,
            None,
            Some(instance),
            None,
        )
    }
    .map_err(|e| Error::from_win(ErrorKind::WindowCreation, e))?;

    if supports_host_backdrop() {
        let enable_backdrop = BOOL::from(true);
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                (&raw const enable_backdrop).cast(),
                size_of::<BOOL>() as u32,
            )
        };
    }

    match create_state(hwnd, parent_hwnd, depth, on_event) {
        Ok(state) => {
            MENUS.with(|map| {
                map.borrow_mut().insert(hwnd.0 as isize, state);
            });
            Ok(hwnd)
        }
        Err(err) => {
            let _ = unsafe { DestroyWindow(hwnd) };
            Err(Error::from_win(ErrorKind::Graphics, err))
        }
    }
}

fn destroy_cascade(hwnd: HWND) {
    let child = with_menu_mut(hwnd, |m| m.child_hwnd.take()).flatten();
    if let Some(ch) = child {
        destroy_cascade(ch);
    }
    let removed = MENUS.with(|map| map.borrow_mut().remove(&(hwnd.0 as isize)));
    if let Some(mut m) = removed {
        cancel_timers(m.hwnd);
        drop(m.hooks.take());
        unsafe {
            let _ = DestroyWindow(m.hwnd);
        }
    }
}

fn create_state(
    hwnd: HWND,
    parent_hwnd: Option<HWND>,
    depth: usize,
    on_event: EventDispatch,
) -> windows_core::Result<MenuState> {
    let comp = CompPipeline::create(hwnd)?;
    let renderer = MenuRenderer::create(comp.d2d_factory()?)?;
    Ok(MenuState {
        hwnd,
        parent_hwnd,
        child_hwnd: None,
        depth,
        uia_gen: uia::next_generation(),
        renderer,
        comp,
        dark: system_dark(),
        high_contrast: false,
        transparency: supports_host_backdrop(),
        rtl: false,
        density: Density::Compact,
        max_width: crate::layout::MAX_W,
        passive: parent_hwnd.is_some(),
        scale: 1.0,
        pad: ShadowPadding::for_scale(1.0),
        card_x: 0,
        card_y: 0,
        card_pw: 200,
        card_ph: 100,
        dip_w: MIN_W,
        scroll_y: 0.0,
        max_scroll_y: 0.0,
        items: Vec::new(),
        layout: layout_items(&[], Density::Compact),
        hover: None,
        last_hovered_slot: None,
        pressed: None,
        open_sub: None,
        pending_sub: None,
        aim_anchor: None,
        last_mouse_screen: None,
        tracking: false,
        visible: false,
        hooks: None,
        on_event,
        popup_result: None,
    })
}

impl MenuState {
    fn prepare_frame(&mut self, open_up: bool) -> windows_core::Result<()> {
        self.comp
            .ensure_surfaces(self.card_pw, self.card_ph, self.scale)?;
        self.comp.sync_row_highlights(
            &self.layout.rows,
            self.layout.item_h,
            self.dip_w,
            self.scroll_y,
            self.scale,
            self.dark,
            self.high_contrast,
            self.rtl,
        )?;
        self.redraw_content()?;
        self.comp.layout_and_animate(
            self.card_pw,
            self.card_ph,
            self.pad,
            self.scale,
            self.dark,
            self.high_contrast,
            self.transparency,
            open_up,
        )
    }

    fn redraw_content(&mut self) -> windows_core::Result<()> {
        let Some(surf) = self.comp.content_surface().cloned() else {
            return Ok(());
        };
        self.renderer.draw(
            &surf,
            &DrawParams {
                items: &self.items,
                layout: &self.layout,
                dip_w: self.dip_w,
                card_pw: self.card_pw,
                card_ph: self.card_ph,
                scroll_y: self.scroll_y,
                max_scroll_y: self.max_scroll_y,
                scale: self.scale,
                dark: self.dark,
                high_contrast: self.high_contrast,
                rtl: self.rtl,
            },
        )
    }

    fn scroll_to(&mut self, next_y: f32) -> bool {
        if self.max_scroll_y <= 0.5 {
            return false;
        }
        let clamped = next_y.clamp(0.0, self.max_scroll_y);
        if (clamped - self.scroll_y).abs() > 0.05 {
            self.scroll_y = clamped;
            let _ = self.comp.set_scroll_offset(self.scroll_y, self.scale);
            let _ = self.redraw_content();
            true
        } else {
            false
        }
    }

    fn ensure_row_visible(&mut self, row_idx: usize) {
        if self.max_scroll_y <= 0.5 {
            return;
        }
        let Some(row) = self.layout.rows.get(row_idx) else {
            return;
        };
        let viewport_dip_h = self.card_ph as f32 / self.scale.max(0.5);
        let pad = content_top_inset();
        let row_top = row.top - pad;
        let row_bot = row.top + self.layout.item_h + pad;
        if row_top < self.scroll_y {
            let _ = self.scroll_to(row_top);
        } else if row_bot > self.scroll_y + viewport_dip_h {
            let _ = self.scroll_to(row_bot - viewport_dip_h);
        }
    }

    fn hovered_slot(&self) -> Option<usize> {
        self.hover.and_then(|t| row_slot_id(self, t.row))
    }

    fn default_target_for_row(&self, row_idx: usize) -> HitTarget {
        let zone = match self.layout.rows.get(row_idx).map(|r| r.kind) {
            Some(RowKind::Split) => HitZone::Primary,
            _ => HitZone::Full,
        };
        HitTarget { row: row_idx, zone }
    }

    fn submenu_target_for_row(&self, row_idx: usize) -> HitTarget {
        let zone = match self.layout.rows.get(row_idx).map(|r| r.kind) {
            Some(RowKind::Split) => HitZone::Secondary,
            _ => HitZone::Full,
        };
        HitTarget { row: row_idx, zone }
    }

    fn build_uia_snapshot(&self, visible_child: Option<HWND>) -> (D2D_RECT_F, Vec<UiaItem>) {
        let left_edge = item_left_edge();
        let item_x0 = self.pad.x as f32 + left_edge * self.scale;
        let item_x1 = self.pad.x as f32 + (self.dip_w - left_edge) * self.scale;
        let card_top = self.pad.top as f32;
        let card_bot = (self.pad.top + self.card_ph) as f32;
        let card_rect = D2D_RECT_F {
            left: self.pad.x as f32,
            top: card_top,
            right: (self.pad.x + self.card_pw) as f32,
            bottom: card_bot,
        };

        let items = self
            .layout
            .rows
            .iter()
            .enumerate()
            .filter_map(|(row_idx, row)| {
                let item = self.items.get(row.entry_idx)?;
                let is_expanded = self.open_sub.is_some_and(|t| t.row == row_idx);
                let (name, accelerator, role, controlled) = match item {
                    InternalItem::Action {
                        label,
                        shortcut,
                        check,
                        ..
                    } => {
                        let role = match check {
                            CheckState::Checked => ItemRole::Toggle(true),
                            CheckState::Unchecked => ItemRole::Toggle(false),
                            CheckState::RadioSelected => ItemRole::Radio(true),
                            CheckState::RadioUnselected => ItemRole::Radio(false),
                            CheckState::None => ItemRole::Action,
                        };
                        (label.clone(), shortcut.clone(), role, None)
                    }
                    InternalItem::Submenu { label, .. } => (
                        label.clone(),
                        None,
                        ItemRole::Submenu {
                            expanded: is_expanded,
                        },
                        is_expanded.then_some(visible_child).flatten(),
                    ),
                    InternalItem::Split { label, .. } => (
                        label.clone(),
                        None,
                        ItemRole::Split {
                            expanded: is_expanded,
                        },
                        is_expanded.then_some(visible_child).flatten(),
                    ),
                    InternalItem::Separator => return None,
                };
                let y0 =
                    (card_top + (row.top - self.scroll_y) * self.scale).clamp(card_top, card_bot);
                let y1 = (card_top + (row.top + self.layout.item_h - self.scroll_y) * self.scale)
                    .clamp(card_top, card_bot);
                let rect_px = D2D_RECT_F {
                    left: item_x0,
                    top: y0,
                    right: item_x1,
                    bottom: y1,
                };
                Some(
                    UiaItem::new(
                        row_idx,
                        name,
                        accelerator,
                        role,
                        row.enabled,
                        self.hover.is_some_and(|t| t.row == row_idx),
                        rect_px,
                        self.uia_gen,
                    )
                    .with_controlled(controlled),
                )
            })
            .collect();
        (card_rect, items)
    }
}

fn visible_child_hwnd(hwnd: HWND) -> Option<HWND> {
    let ch = with_menu(hwnd, |m| m.child_hwnd).flatten()?;
    with_menu(ch, |c| c.visible).unwrap_or(false).then_some(ch)
}

fn build_uia_snapshot_for(hwnd: HWND) -> (D2D_RECT_F, Vec<UiaItem>) {
    let child = visible_child_hwnd(hwnd);
    with_menu(hwnd, |m| m.build_uia_snapshot(child)).unwrap_or_default()
}

fn publish_uia(hwnd: HWND) {
    uia::publish(hwnd, || build_uia_snapshot_for(hwnd));
}

fn emit_hover_if_changed(any_hwnd: HWND, next_slot: Option<usize>) {
    let root = root_of(any_hwnd);
    let cb = with_menu_mut(root, |r| {
        if next_slot != r.last_hovered_slot {
            r.last_hovered_slot = next_slot;
            Some(Rc::clone(&r.on_event))
        } else {
            None
        }
    })
    .flatten();
    if let Some(cb) = cb {
        cb(InternalEvent::Hovered(next_slot));
    }
}

fn any_cascade_hovered(any_hwnd: HWND) -> bool {
    let mut cur = Some(root_of(any_hwnd));
    for _ in 0..MAX_CASCADE_DEPTH {
        let Some(h) = cur else { break };
        let info = with_menu(h, |m| (m.visible, m.hover.is_some(), m.child_hwnd));
        let Some((visible, hovered, child)) = info else {
            break;
        };
        if !visible {
            break;
        }
        if hovered {
            return true;
        }
        cur = child;
    }
    false
}

fn sync_selection_flag(any_hwnd: HWND) {
    let active = deepest_visible(root_of(any_hwnd));
    let has_sel = with_menu(active, |m| m.visible && m.hover.is_some()).unwrap_or(false);
    set_selection(has_sel);
}

type RectTuple = (i32, i32, i32, i32);

fn monitor_metrics_at(cursor: POINT) -> (RectTuple, RectTuple, f32) {
    let hmon = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mon, work) = if unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        (
            (
                mi.rcMonitor.left,
                mi.rcMonitor.top,
                mi.rcMonitor.right,
                mi.rcMonitor.bottom,
            ),
            (
                mi.rcWork.left,
                mi.rcWork.top,
                mi.rcWork.right,
                mi.rcWork.bottom,
            ),
        )
    } else {
        ((0, 0, 1920, 1080), (0, 0, 1920, 1040))
    };
    let (mut dx, mut dy) = (96u32, 96u32);
    let scale = if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) }.is_ok()
        && dx >= 96
    {
        dx as f32 / 96.0
    } else {
        1.0
    };
    (mon, work, scale)
}

fn set_noactivate(hwnd: HWND, passive: bool) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let bit = WS_EX_NOACTIVATE.0 as isize;
        let next = if passive { style | bit } else { style & !bit };
        if next != style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

fn cancel_timers(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), SUBMENU_OPEN_TIMER_ID);
        let _ = KillTimer(Some(hwnd), SUBMENU_CLOSE_TIMER_ID);
    }
}

fn root_of(mut hwnd: HWND) -> HWND {
    for _ in 0..MAX_CASCADE_DEPTH {
        let Some(parent) = with_menu(hwnd, |m| m.parent_hwnd).flatten() else {
            break;
        };
        hwnd = parent;
    }
    hwnd
}

fn deepest_visible(mut hwnd: HWND) -> HWND {
    for _ in 0..MAX_CASCADE_DEPTH {
        let next = with_menu(hwnd, |m| {
            m.child_hwnd
                .filter(|&ch| with_menu(ch, |c| c.visible).unwrap_or(false))
        })
        .flatten();
        match next {
            Some(ch) => hwnd = ch,
            None => break,
        }
    }
    hwnd
}

fn sync_hook_chain(any_hwnd: HWND) {
    let root = root_of(any_hwnd);
    let mut entries = Vec::with_capacity(MAX_CASCADE_DEPTH);
    let mut cur = Some(root);
    while let Some(h) = cur
        && entries.len() < MAX_CASCADE_DEPTH
    {
        let info = with_menu(h, |m| (m.visible, m.pad.as_tuple(), m.child_hwnd));
        let Some((visible, pad, child)) = info else {
            break;
        };
        if !visible {
            break;
        }
        entries.push((h, pad));
        cur = child;
    }
    set_chain(root, &entries);
}

fn hit_target_client(client_x: i32, client_y: i32, m: &MenuState) -> Option<HitTarget> {
    let cx = client_x - m.pad.x;
    let cy = client_y - m.pad.top;
    if cx < 0 || cy < 0 || cx >= m.card_pw || cy >= m.card_ph {
        return None;
    }
    let scale = m.scale.max(0.5);
    let x = cx as f32 / scale;
    let y = cy as f32 / scale + m.scroll_y;
    let left_edge = item_left_edge();
    let right_edge = m.dip_w - left_edge;
    if !(left_edge..=right_edge).contains(&x) {
        return None;
    }
    let item_h = m.layout.item_h;
    let row_idx = m
        .layout
        .rows
        .iter()
        .position(|r| r.enabled && y >= r.top && y <= r.top + item_h)?;
    let zone = if m.layout.rows[row_idx].kind.is_split() {
        let in_secondary = if m.rtl {
            x <= left_edge + SPLIT_CHEVRON_W
        } else {
            x >= right_edge - SPLIT_CHEVRON_W
        };
        if in_secondary {
            HitZone::Secondary
        } else {
            HitZone::Primary
        }
    } else {
        HitZone::Full
    };
    Some(HitTarget { row: row_idx, zone })
}

fn hit_target(lp: LPARAM, m: &MenuState) -> Option<HitTarget> {
    let client_x = (lp.0 & 0xFFFF) as i16 as i32;
    let client_y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
    hit_target_client(client_x, client_y, m)
}

fn row_slot_id(m: &MenuState, row_idx: usize) -> Option<usize> {
    match m.items.get(m.layout.rows.get(row_idx)?.entry_idx)? {
        InternalItem::Action {
            slot_id,
            enabled: true,
            ..
        }
        | InternalItem::Split {
            slot_id,
            enabled: true,
            ..
        } => Some(*slot_id),
        _ => None,
    }
}

fn row_label(m: &MenuState, row_idx: usize) -> Option<&str> {
    match m.items.get(m.layout.rows.get(row_idx)?.entry_idx)? {
        InternalItem::Action { label, .. }
        | InternalItem::Submenu { label, .. }
        | InternalItem::Split { label, .. } => Some(label.as_str()),
        InternalItem::Separator => None,
    }
}

fn target_triggers_submenu(m: &MenuState, t: HitTarget) -> bool {
    let Some(row) = m.layout.rows.get(t.row) else {
        return false;
    };
    if !row.enabled {
        return false;
    }
    match row.kind {
        RowKind::Submenu => true,
        RowKind::Split => t.zone == HitZone::Secondary,
        RowKind::Action => false,
    }
}

fn close_child_cascade(parent_hwnd: HWND) {
    let info = with_menu_mut(parent_hwnd, |m| {
        let prev_sub = m.open_sub.take();
        m.pending_sub = None;
        m.aim_anchor = None;
        if let Some(t) = prev_sub
            && m.hover != Some(t)
        {
            let _ = m.comp.clear_target_highlight(t);
        }
        m.child_hwnd
    });
    if let Some(Some(child)) = info {
        close_child_cascade(child);
        uia::clear_pending(child);
        with_menu_mut(child, |c| {
            c.visible = false;
            c.hover = None;
            c.pressed = None;
            c.aim_anchor = None;
            c.last_mouse_screen = None;
            c.tracking = false;
        });
        cancel_timers(child);
        unsafe {
            let _ = ShowWindow(child, SW_HIDE);
        }
        sync_hook_chain(parent_hwnd);
        sync_selection_flag(parent_hwnd);
        publish_uia(parent_hwnd);
    }
}

fn open_submenu_for_row(parent_hwnd: HWND, row_idx: usize, select_first: bool) {
    let ctx = with_menu(parent_hwnd, |m| {
        if !m.visible || m.depth + 1 >= MAX_CASCADE_DEPTH {
            return None;
        }
        let row = *m.layout.rows.get(row_idx)?;
        if !row.enabled || !row.kind.has_submenu() {
            return None;
        }
        let sub_items = match m.items.get(row.entry_idx)? {
            InternalItem::Submenu {
                items,
                enabled: true,
                ..
            }
            | InternalItem::Split {
                items,
                enabled: true,
                ..
            } if !items.is_empty() => items.clone(),
            _ => return None,
        };
        Some((
            sub_items,
            m.submenu_target_for_row(row_idx),
            m.child_hwnd,
            m.depth + 1,
            m.dark,
            m.high_contrast,
            m.transparency,
            m.rtl,
            m.density,
            m.max_width,
            m.scale,
            (
                m.card_x,
                m.card_y,
                m.card_x + m.card_pw,
                m.card_y + m.card_ph,
            ),
            ((row.top - m.scroll_y) * m.scale).round() as i32,
            Rc::clone(&m.on_event),
        ))
    })
    .flatten();

    let Some((
        sub_items,
        sub_target,
        existing_child,
        child_depth,
        dark,
        high_contrast,
        transparency,
        rtl,
        density,
        max_width,
        scale,
        parent_card,
        row_top_px,
        on_event,
    )) = ctx
    else {
        return;
    };

    let child_hwnd = match existing_child {
        Some(ch) => ch,
        None => {
            match create_menu_window(Some(parent_hwnd), Some(parent_hwnd), child_depth, on_event) {
                Ok(ch) => {
                    with_menu_mut(parent_hwnd, |m| {
                        m.child_hwnd = Some(ch);
                    });
                    ch
                }
                Err(_) => return,
            }
        }
    };

    close_child_cascade(child_hwnd);

    with_menu_mut(parent_hwnd, |m| {
        if let Some(old) = m.open_sub
            && old != sub_target
            && m.hover != Some(old)
        {
            let _ = m.comp.clear_target_highlight(old);
        }
        m.open_sub = Some(sub_target);
        m.pending_sub = None;
        m.aim_anchor = m.last_mouse_screen.or_else(|| {
            let mut pt = POINT::default();
            unsafe { GetCursorPos(&mut pt) }.ok().map(|()| pt)
        });
        let _ = m.comp.update_highlight(
            m.hover.or(Some(sub_target)),
            m.hover,
            m.pressed,
            m.open_sub,
            m.dark,
            m.high_contrast,
        );
    });

    let mut hover_slot = None;
    let child_plan = with_menu_mut(child_hwnd, |c| {
        c.dark = dark;
        c.high_contrast = high_contrast;
        c.transparency = transparency;
        c.rtl = rtl;
        c.density = density;
        c.max_width = max_width;
        c.passive = true;

        let layout = layout_items(&sub_items, density);
        let dip_w = measure_menu_width(
            &c.renderer.dwrite,
            &c.renderer.body,
            &c.renderer.accel,
            &sub_items,
            &layout,
            max_width,
        );
        let first_row_top_px = ((content_top_inset() + 2.0) * scale).round() as i32;
        let anchor = POINT {
            x: (parent_card.0 + parent_card.2) / 2,
            y: parent_card.1 + row_top_px,
        };
        let (mon, _, _) = monitor_metrics_at(anchor);
        let margin = (12.0 * scale).round() as i32;
        let avail_h_px = (mon.3 - mon.1 - margin * 2).max(120);
        let card_pw = (dip_w * scale).round() as i32;
        let card_ph = ((layout.dip_h * scale).round() as i32)
            .min(avail_h_px)
            .max(1);
        let viewport_dip_h = card_ph as f32 / scale.max(0.5);
        let max_scroll_y = (layout.dip_h - viewport_dip_h).max(0.0);
        let pad = ShadowPadding::for_scale(scale);
        let overlap_px = (SUBMENU_OVERLAP_DIP * scale).round() as i32;
        let (card_x, card_y, open_up) = place_submenu_px(
            parent_card,
            row_top_px,
            first_row_top_px,
            (card_pw, card_ph),
            mon,
            margin,
            overlap_px,
            rtl,
        );

        c.dip_w = dip_w;
        c.items = sub_items;
        c.layout = layout;
        c.uia_gen = uia::next_generation();
        c.scale = scale;
        c.pad = pad;
        c.card_x = card_x;
        c.card_y = card_y;
        c.card_pw = card_pw;
        c.card_ph = card_ph;
        c.scroll_y = 0.0;
        c.max_scroll_y = max_scroll_y;
        c.hover = if select_first {
            c.layout
                .rows
                .iter()
                .position(|r| r.enabled)
                .map(|idx| c.default_target_for_row(idx))
        } else {
            None
        };
        c.pressed = None;
        c.open_sub = None;
        c.pending_sub = None;
        c.aim_anchor = None;
        c.last_mouse_screen = None;
        c.tracking = false;
        c.visible = true;

        if c.prepare_frame(open_up).is_err() && c.comp.recover_device().is_ok() {
            c.renderer.reset_device_resources();
            let _ = c.prepare_frame(open_up);
        }
        if let Some(first) = c.hover {
            let _ = c
                .comp
                .update_highlight(None, Some(first), None, None, c.dark, c.high_contrast);
            hover_slot = Some(c.hovered_slot());
        }

        (
            card_x - pad.x,
            card_y - pad.top,
            card_pw + pad.x * 2,
            card_ph + pad.top + pad.bottom,
        )
    });

    if let Some((win_x, win_y, win_w, win_h)) = child_plan {
        cancel_timers(child_hwnd);
        unsafe {
            let _ = SetWindowPos(
                child_hwnd,
                Some(HWND_TOPMOST),
                win_x,
                win_y,
                win_w,
                win_h,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            let _ = ShowWindow(child_hwnd, SW_SHOWNOACTIVATE);
        }
        sync_hook_chain(parent_hwnd);
        sync_selection_flag(child_hwnd);
        publish_uia(parent_hwnd);
        publish_uia(child_hwnd);
        if let Some(slot) = hover_slot {
            emit_hover_if_changed(child_hwnd, slot);
        }
    }
}

fn hide_cascade(any_hwnd: HWND, selected_slot: Option<usize>) {
    let root = root_of(any_hwnd);
    close_child_cascade(root);
    cancel_timers(root);
    uia::clear_pending(root);

    let pending = with_menu_mut(root, |m| {
        if !m.visible && selected_slot.is_none() {
            return None;
        }
        m.visible = false;
        m.hover = None;
        m.last_hovered_slot = None;
        m.pressed = None;
        m.open_sub = None;
        m.pending_sub = None;
        m.aim_anchor = None;
        m.last_mouse_screen = None;
        m.tracking = false;
        set_selection(false);
        if let Some(cell) = m.popup_result.as_ref() {
            *cell.borrow_mut() = Some(selected_slot);
        }
        Some((m.hwnd, m.hooks.take(), Rc::clone(&m.on_event)))
    })
    .flatten();

    if let Some((hwnd, hooks, on_event)) = pending {
        drop(hooks);
        unsafe {
            if selected_slot.is_some() {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
            NotifyWinEvent(
                EVENT_SYSTEM_MENUPOPUPEND,
                hwnd,
                OBJID_WINDOW.0,
                CHILDID_SELF as i32,
            );
        }
        match selected_slot {
            Some(slot) => on_event(InternalEvent::Selected(slot)),
            None => on_event(InternalEvent::Dismissed),
        }
    }
}

fn nav_step(hwnd: HWND, mode: NavMode) {
    let hover_slot = with_menu_mut(hwnd, |m| {
        if !m.visible {
            return None;
        }
        let enabled: Vec<usize> = m
            .layout
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.enabled)
            .map(|(i, _)| i)
            .collect();
        if enabled.is_empty() {
            return None;
        }
        let prev = m.hover.or(m.open_sub);
        let cur_row = m.hover.map(|t| t.row);
        let next_row = match mode {
            NavMode::Down => match cur_row.and_then(|c| enabled.iter().position(|&i| i == c)) {
                Some(p) => enabled[(p + 1) % enabled.len()],
                None => enabled[0],
            },
            NavMode::Up => match cur_row.and_then(|c| enabled.iter().position(|&i| i == c)) {
                Some(p) => enabled[(p + enabled.len() - 1) % enabled.len()],
                None => *enabled.last().unwrap(),
            },
            NavMode::Home => enabled[0],
            NavMode::End => *enabled.last().unwrap(),
            NavMode::Mnemonic(ch) => {
                let target = ch.to_ascii_lowercase();
                let start = cur_row
                    .and_then(|c| enabled.iter().position(|&i| i == c))
                    .map_or(0, |p| p + 1);
                let found = (0..enabled.len()).find_map(|offset| {
                    let idx = enabled[(start + offset) % enabled.len()];
                    let first = row_label(m, idx)?.chars().next()?.to_ascii_lowercase();
                    (first == target).then_some(idx)
                });
                found?
            }
        };
        m.pressed = None;
        m.hover = Some(m.default_target_for_row(next_row));
        m.ensure_row_visible(next_row);
        let _ = m.comp.update_highlight(
            prev,
            m.hover,
            m.pressed,
            m.open_sub,
            m.dark,
            m.high_contrast,
        );
        Some(m.hovered_slot())
    })
    .flatten();

    sync_selection_flag(hwnd);
    publish_uia(hwnd);
    if let Some(slot) = hover_slot {
        emit_hover_if_changed(hwnd, slot);
    }
}

fn close_submenu_and_restore_parent_focus(parent: HWND) {
    let prev_sub = with_menu(parent, |p| p.open_sub).flatten();
    close_child_cascade(parent);
    let hover_slot = with_menu_mut(parent, |p| {
        if p.hover.is_none()
            && let Some(sub) = prev_sub
        {
            p.hover = Some(p.default_target_for_row(sub.row));
            let _ = p
                .comp
                .update_highlight(None, p.hover, None, None, p.dark, p.high_contrast);
        }
        p.hovered_slot()
    });
    sync_selection_flag(parent);
    publish_uia(parent);
    if let Some(slot) = hover_slot {
        emit_hover_if_changed(parent, slot);
    }
}

#[derive(Clone, Copy)]
enum NavMode {
    Down,
    Up,
    Home,
    End,
    Mnemonic(char),
}

fn handle_key(root_hwnd: HWND, vk: u16) {
    let active = deepest_visible(root_hwnd);
    let rtl = with_menu(active, |m| m.rtl).unwrap_or(false);
    let open_key = if rtl { VK_LEFT.0 } else { VK_RIGHT.0 };
    let close_key = if rtl { VK_RIGHT.0 } else { VK_LEFT.0 };

    if vk == VK_ESCAPE.0 {
        if let Some(parent) = with_menu(active, |m| m.parent_hwnd).flatten() {
            close_submenu_and_restore_parent_focus(parent);
        } else {
            hide_cascade(root_hwnd, None);
        }
    } else if vk == VK_DOWN.0 {
        nav_step(active, NavMode::Down);
    } else if vk == VK_UP.0 {
        nav_step(active, NavMode::Up);
    } else if vk == VK_HOME.0 {
        nav_step(active, NavMode::Home);
    } else if vk == VK_END.0 {
        nav_step(active, NavMode::End);
    } else if vk == close_key {
        if let Some(parent) = with_menu(active, |m| m.parent_hwnd).flatten() {
            close_submenu_and_restore_parent_focus(parent);
        }
    } else if vk == open_key {
        if let Some(row_idx) = with_menu(active, |m| {
            m.hover.map(|t| t.row).filter(|&r| {
                m.layout
                    .rows
                    .get(r)
                    .is_some_and(|row| row.kind.has_submenu() && row.enabled)
            })
        })
        .flatten()
        {
            open_submenu_for_row(active, row_idx, true);
        }
    } else if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
        let action = with_menu(active, |m| {
            if !m.visible {
                return None;
            }
            let t = m.hover?;
            let row = m.layout.rows.get(t.row)?;
            if !row.enabled {
                return None;
            }
            match row.kind {
                RowKind::Submenu => Some(AcceptResult::OpenSubmenu(t.row)),
                RowKind::Split if t.zone == HitZone::Secondary => {
                    Some(AcceptResult::OpenSubmenu(t.row))
                }
                RowKind::Action | RowKind::Split => row_slot_id(m, t.row).map(AcceptResult::Select),
            }
        })
        .flatten();
        match action {
            Some(AcceptResult::OpenSubmenu(r)) => open_submenu_for_row(active, r, true),
            Some(AcceptResult::Select(slot)) => hide_cascade(active, Some(slot)),
            None => {}
        }
    } else if matches!(vk, 0x30..=0x39 | 0x41..=0x5A) {
        nav_step(active, NavMode::Mnemonic(vk as u8 as char));
    }
}

fn handle_uia_requests(hwnd: HWND) {
    while let Some((row_idx, req)) = uia::take_request(hwnd) {
        match req {
            UiaRequest::Invoke => {
                let slot = with_menu(hwnd, |m| row_slot_id(m, row_idx)).flatten();
                if let Some(s) = slot {
                    hide_cascade(hwnd, Some(s));
                    return;
                }
            }
            UiaRequest::Focus => {
                let hover_slot = with_menu_mut(hwnd, |m| {
                    if !m.visible || !m.layout.rows.get(row_idx).is_some_and(|r| r.enabled) {
                        return None;
                    }
                    let prev = m.hover.or(m.open_sub);
                    m.hover = Some(m.default_target_for_row(row_idx));
                    m.ensure_row_visible(row_idx);
                    let _ = m.comp.update_highlight(
                        prev,
                        m.hover,
                        None,
                        m.open_sub,
                        m.dark,
                        m.high_contrast,
                    );
                    Some(m.hovered_slot())
                })
                .flatten();
                sync_selection_flag(hwnd);
                publish_uia(hwnd);
                if let Some(slot) = hover_slot {
                    emit_hover_if_changed(hwnd, slot);
                }
            }
            UiaRequest::Expand => open_submenu_for_row(hwnd, row_idx, true),
            UiaRequest::Collapse => {
                if with_menu(hwnd, |m| m.open_sub.is_some_and(|t| t.row == row_idx))
                    .unwrap_or(false)
                {
                    close_child_cascade(hwnd);
                }
            }
            UiaRequest::ScrollIntoView => {
                with_menu_mut(hwnd, |m| m.ensure_row_visible(row_idx));
                publish_uia(hwnd);
            }
        }
    }
}

enum AcceptResult {
    OpenSubmenu(usize),
    Select(usize),
}

/// Returns `true` when pointer motion from `prev` to `cur` stays inside the aiming triangle from
/// `anchor` to the near vertical edge of `child_card` and is not retreating away from the submenu.
fn point_in_aim_triangle(
    anchor: POINT,
    prev: POINT,
    cur: POINT,
    child_card: (i32, i32, i32, i32),
) -> bool {
    let (cx0, cy0, cx1, cy1) = child_card;
    if cx1 <= cx0 || cy1 <= cy0 {
        return false;
    }
    let (edge_x, advancing, dx_from_anchor) = if anchor.x < cx0 {
        (cx0, cur.x >= prev.x - 1, cur.x - anchor.x)
    } else if anchor.x > cx1 {
        (cx1, cur.x <= prev.x + 1, anchor.x - cur.x)
    } else {
        return false;
    };
    if !advancing || dx_from_anchor < 2 {
        return false;
    }
    let total_dx = (edge_x - anchor.x).abs();
    if total_dx <= 0 || dx_from_anchor > total_dx {
        return false;
    }
    let t = dx_from_anchor as f64 / total_dx as f64;
    let margin = 4.0;
    let y_top = anchor.y as f64 + ((cy0 as f64 - margin) - anchor.y as f64) * t;
    let y_bot = anchor.y as f64 + ((cy1 as f64 + margin) - anchor.y as f64) * t;
    let cy = cur.y as f64;
    cy >= y_top.min(y_bot) && cy <= y_top.max(y_bot)
}

unsafe extern "system" fn menu_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(res) = uia::handle_message(hwnd, msg, wp, lp, || build_uia_snapshot_for(hwnd)) {
        if msg == WM_GETOBJECT
            && let Some(ch) = visible_child_hwnd(hwnd)
        {
            publish_uia(ch);
        }
        return res;
    }

    match msg {
        WM_NCDESTROY => {
            if let Some(mut m) = MENUS.with(|map| map.borrow_mut().remove(&(hwnd.0 as isize))) {
                cancel_timers(m.hwnd);
                drop(m.hooks.take());
                if let Some(parent) = m.parent_hwnd {
                    with_menu_mut(parent, |p| {
                        if p.child_hwnd == Some(hwnd) {
                            p.child_hwnd = None;
                            p.open_sub = None;
                        }
                    });
                }
                if let Some(cell) = m.popup_result.take() {
                    let mut slot = cell.borrow_mut();
                    if slot.is_none() {
                        *slot = Some(None);
                    }
                }
                if let Some(child) = m.child_hwnd.take() {
                    destroy_cascade(child);
                }
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lp.0 & 0xFFFF) as i16 as i32,
                y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = unsafe { ScreenToClient(hwnd, &mut pt) };
            let inside = with_menu(hwnd, |m| {
                pt.x >= m.pad.x
                    && pt.y >= m.pad.top
                    && pt.x < m.pad.x + m.card_pw
                    && pt.y < m.pad.top + m.card_ph
            })
            .unwrap_or(false);
            return LRESULT(if inside {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            });
        }
        WM_MOUSEACTIVATE => {
            if with_menu(hwnd, |m| m.passive).unwrap_or(false) {
                return LRESULT(MA_NOACTIVATE as isize);
            }
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE {
                let should_hide =
                    with_menu(hwnd, |m| m.visible && !m.passive && m.parent_hwnd.is_none())
                        .unwrap_or(false);
                if should_hide {
                    hide_cascade(hwnd, None);
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if !modifier_key_down() {
                handle_key(root_of(hwnd), wp.0 as u16);
                return LRESULT(0);
            }
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
            let scrolled = with_menu_mut(hwnd, |m| {
                if m.max_scroll_y > 0.5 {
                    let step = -(delta / 120.0) * (m.layout.item_h + 4.0) * 2.0;
                    m.scroll_to(m.scroll_y + step)
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if scrolled {
                close_child_cascade(hwnd);
                let mut pt = POINT::default();
                let hover_slot = if unsafe { GetCursorPos(&mut pt) }.is_ok()
                    && unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool()
                {
                    with_menu_mut(hwnd, |m| {
                        let next = hit_target_client(pt.x, pt.y, m);
                        if next != m.hover {
                            let prev = m.hover.or(m.open_sub);
                            m.hover = next;
                            let _ = m.comp.update_highlight(
                                prev,
                                m.hover,
                                m.pressed,
                                m.open_sub,
                                m.dark,
                                m.high_contrast,
                            );
                            Some(m.hovered_slot())
                        } else {
                            None
                        }
                    })
                    .flatten()
                } else {
                    None
                };
                sync_selection_flag(hwnd);
                publish_uia(hwnd);
                if let Some(slot) = hover_slot {
                    emit_hover_if_changed(hwnd, slot);
                }
            }
            return LRESULT(0);
        }
        WM_CLOSE => {
            hide_cascade(hwnd, None);
            return LRESULT(0);
        }
        WM_MENU_DISMISS => {
            hide_cascade(hwnd, None);
            return LRESULT(0);
        }
        WM_MENU_KEY => {
            handle_key(root_of(hwnd), wp.0 as u16);
            return LRESULT(0);
        }
        WM_MENU_UIA => {
            handle_uia_requests(hwnd);
            return LRESULT(0);
        }
        WM_TIMER => {
            if wp.0 == SUBMENU_OPEN_TIMER_ID {
                let _ = unsafe { KillTimer(Some(hwnd), SUBMENU_OPEN_TIMER_ID) };
                let target = with_menu_mut(hwnd, |m| m.pending_sub.take()).flatten();
                if let Some(t) = target {
                    open_submenu_for_row(hwnd, t.row, false);
                }
                return LRESULT(0);
            } else if wp.0 == SUBMENU_CLOSE_TIMER_ID {
                let _ = unsafe { KillTimer(Some(hwnd), SUBMENU_CLOSE_TIMER_ID) };
                close_child_cascade(hwnd);
                // If the cursor was waiting inside the aiming triangle on a sibling row, apply
                // hover (and submenu open delay if applicable) to the row under the cursor now.
                let mut pt = POINT::default();
                if unsafe { GetCursorPos(&mut pt) }.is_ok()
                    && unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool()
                {
                    let res = with_menu_mut(hwnd, |m| {
                        if !m.visible {
                            return None;
                        }
                        let next = hit_target_client(pt.x, pt.y, m);
                        if next == m.hover {
                            return None;
                        }
                        let prev = m.hover.or(m.open_sub);
                        m.hover = next;
                        let _ = m.comp.update_highlight(
                            prev,
                            m.hover,
                            m.pressed,
                            m.open_sub,
                            m.dark,
                            m.high_contrast,
                        );
                        let open_next = next.is_some_and(|t| target_triggers_submenu(m, t));
                        if open_next {
                            m.pending_sub = next;
                        }
                        Some((m.hovered_slot(), open_next))
                    })
                    .flatten();
                    if let Some((slot, open_next)) = res {
                        if open_next {
                            let delay = system_menu_show_delay_ms();
                            unsafe {
                                let _ = SetTimer(Some(hwnd), SUBMENU_OPEN_TIMER_ID, delay, None);
                            }
                        }
                        sync_selection_flag(hwnd);
                        publish_uia(hwnd);
                        emit_hover_if_changed(hwnd, slot);
                    }
                }
                return LRESULT(0);
            }
        }
        WM_MOUSEMOVE => {
            if let Some(parent) = with_menu(hwnd, |m| m.parent_hwnd).flatten() {
                let _ = unsafe { KillTimer(Some(parent), SUBMENU_CLOSE_TIMER_ID) };
            }
            let child_card = visible_child_hwnd(hwnd).and_then(|ch| {
                with_menu(ch, |c| {
                    (
                        c.card_x,
                        c.card_y,
                        c.card_x + c.card_pw,
                        c.card_y + c.card_ph,
                    )
                })
            });

            let move_act = with_menu_mut(hwnd, |m| {
                let track = !std::mem::replace(&mut m.tracking, true);
                let client_x = (lp.0 & 0xFFFF) as i16 as i32;
                let client_y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
                let cur_screen = POINT {
                    x: m.card_x - m.pad.x + client_x,
                    y: m.card_y - m.pad.top + client_y,
                };
                let prev_screen = m.last_mouse_screen.replace(cur_screen);
                let next = hit_target_client(client_x, client_y, m);
                let mut timer_action = TimerAction::None;
                let mut hover_changed = None;

                if m.open_sub.is_some() && next == m.open_sub {
                    m.aim_anchor = Some(cur_screen);
                }

                // Aiming triangle: while sliding diagonally toward the open child submenu, keep
                // the submenu open and suppress premature hover switching onto intermediate rows.
                let aiming_at_child = m.open_sub.is_some()
                    && next != m.open_sub
                    && child_card.zip(m.aim_anchor).zip(prev_screen).is_some_and(
                        |((card, anchor), prev)| {
                            point_in_aim_triangle(anchor, prev, cur_screen, card)
                        },
                    );

                if aiming_at_child {
                    timer_action = TimerAction::ScheduleClose;
                } else {
                    if next != m.open_sub {
                        m.aim_anchor = None;
                    }
                    if next != m.hover {
                        let prev = m.hover.or(m.open_sub);
                        m.hover = next;
                        let _ = m.comp.update_highlight(
                            prev,
                            m.hover,
                            m.pressed,
                            m.open_sub,
                            m.dark,
                            m.high_contrast,
                        );
                        hover_changed = Some(m.hovered_slot());
                        if let Some(t) = next
                            && target_triggers_submenu(m, t)
                        {
                            if m.open_sub != Some(t) {
                                m.pending_sub = Some(t);
                                timer_action = TimerAction::ScheduleOpen;
                            } else {
                                timer_action = TimerAction::CancelAll;
                            }
                        } else {
                            m.pending_sub = None;
                            if m.open_sub.is_some() {
                                timer_action = TimerAction::ScheduleClose;
                            } else {
                                timer_action = TimerAction::CancelAll;
                            }
                        }
                    }
                }
                (track, timer_action, hover_changed)
            });

            if let Some((track, timer_action, hover_changed)) = move_act {
                if track {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = unsafe { TrackMouseEvent(&mut tme) };
                }
                match timer_action {
                    TimerAction::ScheduleOpen => {
                        let delay = system_menu_show_delay_ms();
                        unsafe {
                            let _ = KillTimer(Some(hwnd), SUBMENU_CLOSE_TIMER_ID);
                            let _ = SetTimer(Some(hwnd), SUBMENU_OPEN_TIMER_ID, delay, None);
                        }
                    }
                    TimerAction::ScheduleClose => {
                        let delay = system_menu_show_delay_ms();
                        unsafe {
                            let _ = KillTimer(Some(hwnd), SUBMENU_OPEN_TIMER_ID);
                            let _ = SetTimer(Some(hwnd), SUBMENU_CLOSE_TIMER_ID, delay, None);
                        }
                    }
                    TimerAction::CancelAll => cancel_timers(hwnd),
                    TimerAction::None => {}
                }
                if let Some(slot) = hover_changed {
                    sync_selection_flag(hwnd);
                    publish_uia(hwnd);
                    emit_hover_if_changed(hwnd, slot);
                }
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            let _ = unsafe { KillTimer(Some(hwnd), SUBMENU_OPEN_TIMER_ID) };
            let had_hover = with_menu_mut(hwnd, |m| {
                m.tracking = false;
                m.pending_sub = None;
                m.aim_anchor = None;
                m.last_mouse_screen = None;
                let prev = m.hover.take();
                m.pressed = None;
                if prev.is_some() {
                    let _ = m.comp.update_highlight(
                        prev,
                        None,
                        None,
                        m.open_sub,
                        m.dark,
                        m.high_contrast,
                    );
                }
                prev.is_some()
            })
            .unwrap_or(false);
            sync_selection_flag(hwnd);
            if had_hover {
                publish_uia(hwnd);
                if !any_cascade_hovered(hwnd) {
                    emit_hover_if_changed(hwnd, None);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            with_menu_mut(hwnd, |m| {
                let prev = m.hover.or(m.open_sub);
                let hit = hit_target(lp, m);
                m.pressed = hit;
                m.hover = hit;
                let _ = m.comp.update_highlight(
                    prev,
                    m.hover,
                    m.pressed,
                    m.open_sub,
                    m.dark,
                    m.high_contrast,
                );
            });
            sync_selection_flag(hwnd);
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let outcome = with_menu_mut(hwnd, |m| {
                let prev_press = m.pressed.take();
                let hit = hit_target(lp, m).filter(|&h| prev_press == Some(h))?;
                let row = m.layout.rows.get(hit.row)?;
                if !row.enabled {
                    return None;
                }
                match row.kind {
                    RowKind::Submenu => Some(AcceptResult::OpenSubmenu(hit.row)),
                    RowKind::Split if hit.zone == HitZone::Secondary => {
                        Some(AcceptResult::OpenSubmenu(hit.row))
                    }
                    RowKind::Action | RowKind::Split => {
                        row_slot_id(m, hit.row).map(AcceptResult::Select)
                    }
                }
            })
            .flatten();

            match outcome {
                Some(AcceptResult::OpenSubmenu(r)) => {
                    cancel_timers(hwnd);
                    open_submenu_for_row(hwnd, r, false);
                }
                Some(AcceptResult::Select(slot)) => hide_cascade(hwnd, Some(slot)),
                None => {
                    with_menu_mut(hwnd, |m| {
                        let _ = m.comp.update_highlight(
                            m.hover.or(m.open_sub),
                            m.hover,
                            None,
                            m.open_sub,
                            m.dark,
                            m.high_contrast,
                        );
                    });
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

enum TimerAction {
    None,
    ScheduleOpen,
    ScheduleClose,
    CancelAll,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Menu, RgbaIcon, SvgIcon};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TestAction {
        Alpha,
        Disabled,
        SplitPrimary,
        SplitSub,
        SubOne,
        SubTwo,
        Zeta,
    }

    fn gui_test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn two_context_menus_coexist_on_same_thread_with_auto_com_sta() {
        let _guard = gui_test_lock();
        let a = ContextMenu::<String>::new(|_| {}).expect("first ContextMenu");
        let b = ContextMenu::<TestAction>::new(|_| {}).expect("second ContextMenu on same thread");
        let hwnd_b = b.hwnd;
        assert_ne!(a.hwnd, b.hwnd);

        drop(a);
        assert!(with_menu(hwnd_b, |_| ()).is_some());

        drop(b);
        assert!(with_menu(hwnd_b, |_| ()).is_none());
    }

    #[test]
    fn renders_all_winui3_items_split_rtl_rgba_densities_scroll_and_gpu_recovery() {
        let _guard = gui_test_lock();
        let menu = ContextMenu::<String>::new(|_| {}).expect("ContextMenu");
        let rgba_dot = RgbaIcon::new(4, 4, [0x30, 0xA0, 0xFF, 0xFF].repeat(16)).unwrap();
        let items = Menu::new()
            .with(
                MenuItem::action("a", "Glyph row")
                    .icon('\u{E706}')
                    .shortcut("Ctrl+O"),
            )
            .with(
                MenuItem::action("b", "SVG auto-fit")
                    .icon(SvgIcon::fill("M12 2L22 12L12 22L2 12Z")),
            )
            .with(
                MenuItem::action("c", "SVG even-odd").icon(
                    SvgIcon::fill("M2 2H22V22H2ZM6 6H18V18H6Z")
                        .even_odd()
                        .viewbox(24.0),
                ),
            )
            .with(
                MenuItem::action("d", "SVG stroke")
                    .icon(SvgIcon::stroke("M12 2v10M6.4 6.6a8 8 0 1 0 11.2 0", 1.75)),
            )
            .with(MenuItem::action("rgba", "Full-color RGBA bitmap").icon(rgba_dot))
            .with_separator()
            .with(MenuItem::toggle("t1", "Checked toggle", true).icon('\u{E713}'))
            .with(MenuItem::toggle("t2", "Unchecked toggle", false))
            .with(MenuItem::radio("r1", "Radio selected", true))
            .with(MenuItem::radio("r2", "Radio unselected", false))
            .with(
                MenuItem::split(
                    "share",
                    "Share",
                    Menu::new().with(MenuItem::action("copy_link", "Copy link")),
                )
                .icon('\u{E72D}'),
            )
            .with(
                MenuItem::submenu(
                    "More options",
                    Menu::new()
                        .with(MenuItem::action("sub_a", "Sub item A").icon('\u{E72C}'))
                        .with(MenuItem::action("sub_b", "Sub item B").enabled(false)),
                )
                .icon('\u{E712}'),
            );

        let (lowered, ids) = lower_items(&items);
        *menu.active_ids.borrow_mut() = ids;
        with_menu_mut(menu.hwnd, |m| {
            for (density, rtl) in [(Density::Compact, false), (Density::Comfortable, true)] {
                let layout = layout_items(&lowered, density);
                assert!(layout.has_checks && layout.has_icons && layout.has_submenus);
                m.dip_w = 240.0;
                m.items = lowered.clone();
                m.layout = layout;
                m.rtl = rtl;
                m.scale = 1.5;
                m.pad = ShadowPadding::for_scale(1.5);
                m.card_pw = (m.dip_w * 1.5).round() as i32;
                m.card_ph = 180;
                m.max_scroll_y = (m.layout.dip_h - 120.0).max(0.0);
                m.scroll_y = 0.0;
                m.transparency = true;
                m.high_contrast = false;
                m.prepare_frame(true).expect("scrollable acrylic frame");

                m.ensure_row_visible(m.layout.rows.len() - 1);
                assert!(m.scroll_y > 0.0);
            }

            m.transparency = false;
            m.prepare_frame(false).expect("solid fallback frame");

            m.high_contrast = true;
            m.prepare_frame(false).expect("high contrast frame");

            m.transparency = true;
            m.high_contrast = false;
            m.comp.recover_device().expect("GPU device recovery");
            m.renderer.reset_device_resources();
            m.prepare_frame(true).expect("post-recovery frame");
        })
        .expect("menu state present");
    }

    #[test]
    fn unified_events_split_item_rtl_keyboard_and_dismiss() {
        let _guard = gui_test_lock();
        let events = Rc::new(RefCell::new(Vec::<MenuEvent<TestAction>>::new()));
        let ev_clone = Rc::clone(&events);

        let menu = ContextMenu::<TestAction>::builder()
            .on_event(move |ev| ev_clone.borrow_mut().push(ev))
            .build()
            .expect("ContextMenu");

        let items = Menu::new()
            .with(MenuItem::action(TestAction::Alpha, "Alpha"))
            .with(MenuItem::action(TestAction::Disabled, "Disabled").enabled(false))
            .with(MenuItem::split(
                TestAction::SplitPrimary,
                "Share",
                Menu::new().with(MenuItem::action(TestAction::SplitSub, "Copy link")),
            ))
            .with(MenuItem::submenu(
                "More",
                Menu::new()
                    .with(MenuItem::action(TestAction::SubOne, "One"))
                    .with(MenuItem::action(TestAction::SubTwo, "Two")),
            ))
            .with(MenuItem::action(TestAction::Zeta, "Zeta"));

        let populate = |rtl: bool| {
            let (lowered, ids) = lower_items(&items);
            *menu.active_ids.borrow_mut() = ids;
            with_menu_mut(menu.hwnd, |m| {
                m.layout = layout_items(&lowered, Density::Compact);
                m.items = lowered;
                m.rtl = rtl;
                m.dip_w = 200.0;
                m.card_pw = 200;
                m.card_ph = m.layout.dip_h.round() as i32;
                m.scroll_y = 0.0;
                m.max_scroll_y = 0.0;
                m.visible = true;
                m.hover = None;
                m.last_hovered_slot = None;
                m.open_sub = None;
                m.prepare_frame(false).expect("frame");
            });
        };

        // 1. Enter on Split item activates primary action (`SplitPrimary`).
        populate(false);
        handle_key(menu.hwnd, b'S' as u16);
        handle_key(menu.hwnd, VK_RETURN.0);
        assert_eq!(
            events.borrow().last(),
            Some(&MenuEvent::Selected(TestAction::SplitPrimary))
        );

        // 2. Right on Split item opens its submenu and Enter selects `SplitSub`.
        events.borrow_mut().clear();
        populate(false);
        handle_key(menu.hwnd, b'S' as u16);
        handle_key(menu.hwnd, VK_RIGHT.0);
        handle_key(menu.hwnd, VK_RETURN.0);
        assert_eq!(
            events.borrow().last(),
            Some(&MenuEvent::Selected(TestAction::SplitSub))
        );

        // 3. In RTL mode, VK_LEFT opens submenu and VK_RIGHT closes it.
        events.borrow_mut().clear();
        populate(true);
        handle_key(menu.hwnd, b'M' as u16);
        handle_key(menu.hwnd, VK_LEFT.0);
        let child_hwnd = with_menu(menu.hwnd, |m| m.child_hwnd)
            .flatten()
            .expect("child submenu");
        assert_eq!(with_menu(child_hwnd, |c| c.visible), Some(true));
        handle_key(menu.hwnd, VK_RIGHT.0);
        assert_eq!(with_menu(child_hwnd, |c| c.visible), Some(false));
        assert!(menu.is_visible());

        // 4. Esc at root dismisses and fires Dismissed.
        handle_key(menu.hwnd, VK_ESCAPE.0);
        assert!(!menu.is_visible());
        assert_eq!(events.borrow().last(), Some(&MenuEvent::Dismissed));
    }

    #[test]
    fn external_window_destruction_cleans_up_menu_state_and_resolves_popup() {
        let _guard = gui_test_lock();
        let menu = ContextMenu::<String>::new(|_| {}).expect("ContextMenu");
        let hwnd = menu.hwnd;
        let capture: Rc<RefCell<Option<Option<usize>>>> = Rc::new(RefCell::new(None));
        with_menu_mut(hwnd, |m| {
            m.popup_result = Some(Rc::clone(&capture));
        });

        // Simulate owner destruction tearing down the owned popup HWND via WM_NCDESTROY.
        let _ = unsafe { DestroyWindow(hwnd) };
        assert!(with_menu(hwnd, |_| ()).is_none());
        assert_eq!(*capture.borrow(), Some(None));
        // Dropping ContextMenu afterward must be a clean no-op.
        drop(menu);
    }

    #[test]
    fn closing_mouse_opened_submenu_with_keyboard_restores_parent_focus() {
        let _guard = gui_test_lock();
        let menu = ContextMenu::<TestAction>::new(|_| {}).expect("ContextMenu");
        let items = Menu::new()
            .with(MenuItem::action(TestAction::Alpha, "Alpha"))
            .with(MenuItem::submenu(
                "More",
                Menu::new().with(MenuItem::action(TestAction::SubOne, "One")),
            ));
        let (lowered, ids) = lower_items(&items);
        *menu.active_ids.borrow_mut() = ids;
        with_menu_mut(menu.hwnd, |m| {
            m.layout = layout_items(&lowered, Density::Compact);
            m.items = lowered;
            m.dip_w = 200.0;
            m.card_pw = 200;
            m.card_ph = m.layout.dip_h.round() as i32;
            m.visible = true;
            m.prepare_frame(false).expect("frame");
        });

        // Open submenu without parent.hover (simulating mouse moved from parent into child).
        open_submenu_for_row(menu.hwnd, 1, false);
        with_menu_mut(menu.hwnd, |m| m.hover = None);
        assert_eq!(with_menu(menu.hwnd, |m| m.hover), Some(None));

        // Pressing Left closes the child and restores parent.hover to row 1.
        handle_key(menu.hwnd, VK_LEFT.0);
        assert_eq!(
            with_menu(menu.hwnd, |m| m.hover),
            Some(Some(HitTarget {
                row: 1,
                zone: HitZone::Full
            }))
        );
    }

    #[test]
    fn aim_triangle_protects_diagonal_submenu_entry_for_ltr_and_rtl() {
        // LTR: child submenu opens to the right of parent.
        let child_right = (200, 80, 360, 300);
        let anchor = POINT { x: 100, y: 100 };

        // Diagonal slide toward submenu is protected.
        assert!(point_in_aim_triangle(
            anchor,
            POINT { x: 110, y: 115 },
            POINT { x: 125, y: 135 },
            child_right
        ));
        // Straight vertical movement to sibling row is NOT protected.
        assert!(!point_in_aim_triangle(
            anchor,
            POINT { x: 100, y: 100 },
            POINT { x: 100, y: 140 },
            child_right
        ));
        // Steep downward movement outside the cone is NOT protected.
        assert!(!point_in_aim_triangle(
            anchor,
            POINT { x: 100, y: 100 },
            POINT { x: 102, y: 145 },
            child_right
        ));
        // Retreating away from the submenu cancels protection immediately.
        assert!(!point_in_aim_triangle(
            anchor,
            POINT { x: 135, y: 130 },
            POINT { x: 120, y: 135 },
            child_right
        ));

        // RTL / right-edge flip: child submenu opens to the left of parent.
        let child_left = (40, 80, 200, 300);
        let anchor_rtl = POINT { x: 300, y: 100 };
        assert!(point_in_aim_triangle(
            anchor_rtl,
            POINT { x: 285, y: 115 },
            POINT { x: 270, y: 135 },
            child_left
        ));
        assert!(!point_in_aim_triangle(
            anchor_rtl,
            POINT { x: 270, y: 130 },
            POINT { x: 285, y: 135 },
            child_left
        ));
    }

    #[test]
    fn threaded_menu_spawns_and_shuts_down_cleanly() {
        let _guard = gui_test_lock();
        let menu = ThreadedMenu::<String>::spawn(|_| {}).expect("ThreadedMenu::spawn");
        assert_eq!(menu.popup((0, 0), &[], ShowOptions::cursor()), None);
        menu.hide();
        drop(menu);
    }
}
