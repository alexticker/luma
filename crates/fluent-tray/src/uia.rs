//! Lightweight native Windows UI Automation provider for `fluent-tray` popups.
//!
//! Lazily initialized on the first `WM_GETOBJECT(UiaRootObjectId)` query so there is zero
//! overhead when no screen reader or UI Automation client is attached. COM callbacks only read a
//! lock-guarded immutable snapshot and post `WM_MENU_UIA` back to the owning Win32 thread,
//! preventing cross-thread or re-entrant borrows of `MenuState`.

#![allow(non_snake_case, non_upper_case_globals)]

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicI32, Ordering},
    },
};
use windows::Win32::{
    Foundation::*,
    Graphics::{Direct2D::Common::D2D_RECT_F, Gdi::ClientToScreen},
    System::{
        Com::SAFEARRAY,
        Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement},
        Variant::{VARENUM, VARIANT, VT_ARRAY, VT_I4, VT_UNKNOWN},
    },
    UI::{
        Accessibility::*,
        Input::KeyboardAndMouse::{IsWindowEnabled, SetFocus},
        WindowsAndMessaging::*,
    },
};
use windows_core::{BOOL, Error, HRESULT, IUnknown, IUnknownImpl, Interface, Result, implement};

pub(crate) const WM_MENU_UIA: u32 = WM_APP + 60;
const WM_MENU_UIA_EVENTS: u32 = WM_APP + 61;

static NEXT_GENERATION: AtomicI32 = AtomicI32::new(0);

/// Allocates a fresh runtime-ID base for each menu show so reused popup HWNDs never collide with
/// stale client-cached item providers and `StructureChangeType_ChildrenInvalidated` fires reliably.
pub(crate) fn next_generation() -> i32 {
    let g = NEXT_GENERATION
        .fetch_add(1, Ordering::Relaxed)
        .rem_euclid(2_000_000);
    g * 1024
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemRole {
    Action,
    Toggle(bool),
    Radio(bool),
    Submenu { expanded: bool },
    Split { expanded: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiaRequest {
    Invoke,
    Focus,
    Expand,
    Collapse,
    ScrollIntoView,
}

#[derive(Clone)]
pub(crate) struct UiaItem {
    pub(crate) row_idx: usize,
    pub(crate) name: String,
    pub(crate) accelerator: Option<String>,
    pub(crate) role: ItemRole,
    pub(crate) enabled: bool,
    pub(crate) focused: bool,
    /// Client-pixel rectangle inside the popup window (already scaled + scrolled).
    pub(crate) rect_px: D2D_RECT_F,
    runtime_id: i32,
    controlled_hwnd: Option<isize>,
    controlled: Option<Tree>,
}

impl UiaItem {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        row_idx: usize,
        name: String,
        accelerator: Option<String>,
        role: ItemRole,
        enabled: bool,
        focused: bool,
        rect_px: D2D_RECT_F,
        runtime_id_base: i32,
    ) -> Self {
        Self {
            row_idx,
            name,
            accelerator,
            role,
            enabled,
            focused,
            rect_px,
            runtime_id: runtime_id_base.saturating_add((row_idx as i32) + 1),
            controlled_hwnd: None,
            controlled: None,
        }
    }

    /// Associates an expanded submenu/split item with its open child popup HWND for
    /// `UIA_ControllerForPropertyId`.
    pub(crate) fn with_controlled(mut self, hwnd: Option<HWND>) -> Self {
        self.controlled_hwnd = hwnd.map(|h| h.0 as isize);
        self
    }
}

#[derive(Default)]
struct Snapshot {
    card_rect_px: Option<D2D_RECT_F>,
    items: Vec<UiaItem>,
    previous: Option<Vec<UiaItem>>,
    pending: VecDeque<(usize, UiaRequest)>,
    dead: bool,
}

impl Snapshot {
    fn publish(&mut self, card_rect_px: D2D_RECT_F, next: Vec<UiaItem>) -> bool {
        self.card_rect_px = Some(card_rect_px);
        let changed = next.len() != self.items.len()
            || next.iter().zip(&self.items).any(|(a, b)| {
                a.runtime_id != b.runtime_id
                    || a.row_idx != b.row_idx
                    || a.name != b.name
                    || a.role != b.role
                    || a.enabled != b.enabled
                    || a.focused != b.focused
                    || a.controlled_hwnd != b.controlled_hwnd
            });
        let old = std::mem::replace(&mut self.items, next);
        if changed && self.previous.is_none() {
            self.previous = Some(old);
            true
        } else {
            false
        }
    }
}

#[derive(Clone)]
struct Tree {
    hwnd: isize,
    data: Arc<Mutex<Snapshot>>,
}

thread_local! {
    static TREES: RefCell<HashMap<isize, Tree>> = RefCell::default();
}

fn lookup(hwnd: HWND) -> Option<Tree> {
    TREES.with(|m| m.borrow().get(&(hwnd.0 as isize)).cloned())
}

fn ensure_tree(hwnd_raw: isize) -> Tree {
    TREES.with(|m| {
        m.borrow_mut()
            .entry(hwnd_raw)
            .or_insert_with(|| Tree {
                hwnd: hwnd_raw,
                data: Arc::default(),
            })
            .clone()
    })
}

fn resolve_controlled(items: &mut [UiaItem]) {
    for item in items {
        item.controlled = item.controlled_hwnd.map(ensure_tree);
    }
}

/// Updates the UIA snapshot for `hwnd` only if an accessibility client has previously queried it.
pub(crate) fn publish(hwnd: HWND, build: impl FnOnce() -> (D2D_RECT_F, Vec<UiaItem>)) {
    let Some(tree) = lookup(hwnd) else { return };
    let (card_rect_px, mut items) = build();
    resolve_controlled(&mut items);
    let changed = tree
        .data
        .lock()
        .map(|mut s| s.publish(card_rect_px, items))
        .unwrap_or(false);
    if changed {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_MENU_UIA_EVENTS, WPARAM(0), LPARAM(0));
        }
    }
}

/// Discards any queued UIA actions for `hwnd` (called when a menu or submenu hides).
pub(crate) fn clear_pending(hwnd: HWND) {
    if let Some(tree) = lookup(hwnd)
        && let Ok(mut data) = tree.data.lock()
    {
        data.pending.clear();
    }
}

/// Pops the next queued UIA request for `hwnd` on the owning Win32 thread.
pub(crate) fn take_request(hwnd: HWND) -> Option<(usize, UiaRequest)> {
    let tree = lookup(hwnd)?;
    let mut data = tree.data.lock().ok()?;
    if !unsafe { IsWindowVisible(hwnd).as_bool() && IsWindowEnabled(hwnd).as_bool() } {
        data.pending.clear();
        return None;
    }
    data.pending.pop_front()
}

/// Handles `WM_GETOBJECT`, `WM_MENU_UIA_EVENTS`, and `WM_NCDESTROY` before borrowing `MenuState`.
pub(crate) fn handle_message(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    seed: impl FnOnce() -> (D2D_RECT_F, Vec<UiaItem>),
) -> Option<LRESULT> {
    match msg {
        WM_GETOBJECT if lp.0 as i32 == UiaRootObjectId => {
            let tree = TREES.with(|m| {
                m.borrow_mut()
                    .entry(hwnd.0 as isize)
                    .or_insert_with(|| Tree {
                        hwnd: hwnd.0 as isize,
                        data: Arc::default(),
                    })
                    .clone()
            });
            let needs_seed = tree
                .data
                .lock()
                .map(|s| s.items.is_empty())
                .unwrap_or(false);
            if needs_seed {
                let (card_rect_px, mut items) = seed();
                resolve_controlled(&mut items);
                if let Ok(mut s) = tree.data.lock() {
                    s.card_rect_px = Some(card_rect_px);
                    s.items = items;
                }
            }
            let provider: IRawElementProviderSimple = tree.root().into();
            Some(unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, &provider) })
        }
        WM_MENU_UIA_EVENTS => {
            if let Some(tree) = lookup(hwnd) {
                tree.raise_events();
            }
            Some(LRESULT(0))
        }
        WM_NCDESTROY => {
            if let Some(tree) = TREES.with(|m| m.borrow_mut().remove(&(hwnd.0 as isize))) {
                if let Ok(mut s) = tree.data.lock() {
                    s.dead = true;
                    s.pending.clear();
                }
                unsafe {
                    let _ = UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
                }
            }
            None
        }
        _ => None,
    }
}

fn unavailable() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

fn invalid_arg() -> Error {
    Error::from_hresult(E_INVALIDARG)
}

fn variant_from_unknown_array(provider: &IUnknown) -> Result<VARIANT> {
    unsafe {
        let arr = SafeArrayCreateVector(VT_UNKNOWN, 0, 1);
        if arr.is_null() {
            return Err(Error::from_hresult(E_OUTOFMEMORY));
        }
        let idx = 0i32;
        if let Err(err) = SafeArrayPutElement(arr, &idx, provider.as_raw()) {
            let _ = SafeArrayDestroy(arr);
            return Err(err);
        }
        let mut var = VARIANT::default();
        (*var.Anonymous.Anonymous).vt = VARENUM(VT_ARRAY.0 | VT_UNKNOWN.0);
        (*var.Anonymous.Anonymous).Anonymous.parray = arr;
        Ok(var)
    }
}

impl Tree {
    fn window(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    fn root(&self) -> Root {
        Root { tree: self.clone() }
    }

    fn child(&self, runtime_id: i32) -> Child {
        Child {
            tree: self.clone(),
            runtime_id,
        }
    }

    fn bounds(&self, rect: Option<D2D_RECT_F>) -> Result<UiaRect> {
        let h = self.window();
        let mut area = RECT::default();
        let mut origin = POINT::default();
        unsafe {
            GetClientRect(h, &mut area)?;
            ClientToScreen(h, &mut origin).ok()?;
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                return Ok(UiaRect::default());
            }
        }
        let (left, top, right, bottom) = if let Some(r) = rect {
            (
                r.left.max(0.0),
                r.top.max(0.0),
                r.right.min(area.right as f32),
                r.bottom.min(area.bottom as f32),
            )
        } else {
            (0.0, 0.0, area.right as f32, area.bottom as f32)
        };
        if right <= left || bottom <= top {
            return Ok(UiaRect::default());
        }
        Ok(UiaRect {
            left: origin.x as f64 + left as f64,
            top: origin.y as f64 + top as f64,
            width: (right - left) as f64,
            height: (bottom - top) as f64,
        })
    }

    fn raise_events(&self) {
        let (old, new) = {
            let Ok(mut data) = self.data.lock() else {
                return;
            };
            if data.dead {
                return;
            }
            let Some(old) = data.previous.take() else {
                return;
            };
            (old, data.items.clone())
        };
        if !unsafe { UiaClientsAreListening().as_bool() } {
            return;
        }
        if !old
            .iter()
            .map(|n| n.runtime_id)
            .eq(new.iter().map(|n| n.runtime_id))
        {
            let p: IRawElementProviderSimple = self.root().into();
            unsafe {
                let _ = UiaRaiseStructureChangedEvent(
                    &p,
                    StructureChangeType_ChildrenInvalidated,
                    std::ptr::null_mut(),
                    0,
                );
            }
        }
        for n in new {
            let prev = old.iter().find(|o| o.runtime_id == n.runtime_id);
            let p: IRawElementProviderSimple = self.child(n.runtime_id).into();
            if n.focused && !prev.is_some_and(|o| o.focused) {
                unsafe {
                    let _ = UiaRaiseAutomationEvent(&p, UIA_AutomationFocusChangedEventId);
                }
            }
            if let Some(o) = prev
                && o.role != n.role
                && let (
                    ItemRole::Submenu { expanded: a } | ItemRole::Split { expanded: a },
                    ItemRole::Submenu { expanded: b } | ItemRole::Split { expanded: b },
                ) = (o.role, n.role)
            {
                let from = VARIANT::from(if a {
                    ExpandCollapseState_Expanded.0
                } else {
                    ExpandCollapseState_Collapsed.0
                });
                let to = VARIANT::from(if b {
                    ExpandCollapseState_Expanded.0
                } else {
                    ExpandCollapseState_Collapsed.0
                });
                unsafe {
                    let _ = UiaRaiseAutomationPropertyChangedEvent(
                        &p,
                        UIA_ExpandCollapseExpandCollapseStatePropertyId,
                        &from,
                        &to,
                    );
                }
            }
        }
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot
)]
struct Root {
    tree: Tree,
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IInvokeProvider,
    IToggleProvider,
    ISelectionItemProvider,
    IExpandCollapseProvider,
    IScrollItemProvider
)]
struct Child {
    tree: Tree,
    runtime_id: i32,
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.tree.window()) }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match id {
            UIA_ControlTypePropertyId => UIA_MenuControlTypeId.0.into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            UIA_NamePropertyId => "Context".into(),
            _ => VARIANT::default(),
        })
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(Error::empty())
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let data = self.tree.data.lock().map_err(|_| unavailable())?;
        if data.dead {
            return Err(unavailable());
        }
        let item = match d {
            NavigateDirection_FirstChild => data.items.first(),
            NavigateDirection_LastChild => data.items.last(),
            _ => None,
        };
        item.map(|n| self.tree.child(n.runtime_id).into())
            .ok_or_else(Error::empty)
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let card = {
            let data = self.tree.data.lock().map_err(|_| unavailable())?;
            if data.dead {
                return Err(unavailable());
            }
            data.card_rect_px
        };
        self.tree.bounds(card)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        unsafe {
            let _ = SetFocus(Some(self.tree.window()));
        }
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let items = {
            let data = self.tree.data.lock().map_err(|_| unavailable())?;
            if data.dead {
                return Err(unavailable());
            }
            data.items.clone()
        };
        for item in items.iter().rev() {
            let r = self.tree.bounds(Some(item.rect_px))?;
            if x >= r.left && x < r.left + r.width && y >= r.top && y < r.top + r.height {
                return Ok(self.tree.child(item.runtime_id).into());
            }
        }
        Ok(self.to_interface())
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let data = self.tree.data.lock().map_err(|_| unavailable())?;
        if data.dead {
            return Err(unavailable());
        }
        data.items
            .iter()
            .find(|n| n.focused)
            .map(|n| self.tree.child(n.runtime_id).into())
            .ok_or_else(Error::empty)
    }
}

impl Child_Impl {
    fn item(&self) -> Result<UiaItem> {
        let data = self.tree.data.lock().map_err(|_| unavailable())?;
        if data.dead {
            return Err(unavailable());
        }
        data.items
            .iter()
            .find(|n| n.runtime_id == self.runtime_id)
            .cloned()
            .ok_or_else(unavailable)
    }

    fn queue(&self, req: UiaRequest) -> Result<()> {
        let h = self.tree.window();
        if !unsafe { IsWindowVisible(h).as_bool() && IsWindowEnabled(h).as_bool() } {
            return Err(unavailable());
        }
        let mut data = self.tree.data.lock().map_err(|_| unavailable())?;
        if data.dead {
            return Err(unavailable());
        }
        let row_idx = data
            .items
            .iter()
            .find(|n| n.runtime_id == self.runtime_id)
            .ok_or_else(unavailable)?
            .row_idx;
        data.pending.push_back((row_idx, req));
        if let Err(err) = unsafe { PostMessageW(Some(h), WM_MENU_UIA, WPARAM(0), LPARAM(0)) } {
            data.pending.pop_back();
            return Err(err);
        }
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for Child_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }

    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let role = self.item()?.role;
        let this: IRawElementProviderSimple = self.to_interface();
        match (id, role) {
            (
                UIA_InvokePatternId,
                ItemRole::Action | ItemRole::Radio(_) | ItemRole::Split { .. },
            )
            | (UIA_TogglePatternId, ItemRole::Toggle(_))
            | (UIA_SelectionItemPatternId, ItemRole::Radio(_))
            | (UIA_ExpandCollapsePatternId, ItemRole::Submenu { .. } | ItemRole::Split { .. })
            | (UIA_ScrollItemPatternId, _) => this.cast(),
            _ => Err(Error::empty()),
        }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let item = self.item()?;
        if id == UIA_ControllerForPropertyId {
            if let Some(child_tree) = item.controlled.as_ref() {
                let alive = child_tree.data.lock().map(|d| !d.dead).unwrap_or(false);
                if alive {
                    let root: IUnknown = child_tree.root().into();
                    return variant_from_unknown_array(&root);
                }
            }
            return Ok(VARIANT::default());
        }
        Ok(match id {
            UIA_ControlTypePropertyId => UIA_MenuItemControlTypeId.0.into(),
            UIA_NamePropertyId => item.name.as_str().into(),
            UIA_AcceleratorKeyPropertyId => item
                .accelerator
                .as_deref()
                .map(VARIANT::from)
                .unwrap_or_default(),
            UIA_IsEnabledPropertyId => item.enabled.into(),
            UIA_IsKeyboardFocusablePropertyId => item.enabled.into(),
            UIA_HasKeyboardFocusPropertyId => item.focused.into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            _ => VARIANT::default(),
        })
    }
}

impl IRawElementProviderFragment_Impl for Child_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let data = self.tree.data.lock().map_err(|_| unavailable())?;
        if data.dead {
            return Err(unavailable());
        }
        let pos = data
            .items
            .iter()
            .position(|n| n.runtime_id == self.runtime_id)
            .ok_or_else(unavailable)?;
        match d {
            NavigateDirection_Parent => Ok(self.tree.root().into()),
            NavigateDirection_PreviousSibling => pos
                .checked_sub(1)
                .and_then(|i| data.items.get(i))
                .map(|n| self.tree.child(n.runtime_id).into())
                .ok_or_else(Error::empty),
            NavigateDirection_NextSibling => data
                .items
                .get(pos + 1)
                .map(|n| self.tree.child(n.runtime_id).into())
                .ok_or_else(Error::empty),
            _ => Err(Error::empty()),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            if a.is_null() {
                return Err(Error::from_hresult(E_OUTOFMEMORY));
            }
            for (i, v) in [UiaAppendRuntimeId as i32, self.runtime_id]
                .iter()
                .enumerate()
            {
                if let Err(err) = SafeArrayPutElement(a, &(i as i32), std::ptr::from_ref(v).cast())
                {
                    let _ = SafeArrayDestroy(a);
                    return Err(err);
                }
            }
            Ok(a)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.tree.bounds(Some(self.item()?.rect_px))
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        self.queue(UiaRequest::Focus)
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.tree.root().into())
    }
}

impl IInvokeProvider_Impl for Child_Impl {
    fn Invoke(&self) -> Result<()> {
        if !self.item()?.enabled {
            return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTENABLED as i32)));
        }
        self.queue(UiaRequest::Invoke)
    }
}

impl IToggleProvider_Impl for Child_Impl {
    fn Toggle(&self) -> Result<()> {
        if !self.item()?.enabled {
            return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTENABLED as i32)));
        }
        self.queue(UiaRequest::Invoke)
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        match self.item()?.role {
            ItemRole::Toggle(checked) => Ok(if checked {
                ToggleState_On
            } else {
                ToggleState_Off
            }),
            _ => Err(invalid_arg()),
        }
    }
}

impl ISelectionItemProvider_Impl for Child_Impl {
    fn Select(&self) -> Result<()> {
        if !self.item()?.enabled {
            return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTENABLED as i32)));
        }
        self.queue(UiaRequest::Invoke)
    }

    fn AddToSelection(&self) -> Result<()> {
        self.Select()
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32)))
    }

    fn IsSelected(&self) -> Result<BOOL> {
        match self.item()?.role {
            ItemRole::Radio(sel) => Ok(sel.into()),
            _ => Err(invalid_arg()),
        }
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}

impl IExpandCollapseProvider_Impl for Child_Impl {
    fn Expand(&self) -> Result<()> {
        if !self.item()?.enabled {
            return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTENABLED as i32)));
        }
        self.queue(UiaRequest::Expand)
    }

    fn Collapse(&self) -> Result<()> {
        self.queue(UiaRequest::Collapse)
    }

    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        match self.item()?.role {
            ItemRole::Submenu { expanded } | ItemRole::Split { expanded } => Ok(if expanded {
                ExpandCollapseState_Expanded
            } else {
                ExpandCollapseState_Collapsed
            }),
            _ => Err(invalid_arg()),
        }
    }
}

impl IScrollItemProvider_Impl for Child_Impl {
    fn ScrollIntoView(&self) -> Result<()> {
        self.queue(UiaRequest::ScrollIntoView)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uia_tree_exposes_menu_items_toggle_radio_and_submenu_patterns() -> Result<()> {
        let tree = Tree {
            hwnd: 0,
            data: Arc::default(),
        };
        let gen1 = next_generation();
        let card = D2D_RECT_F {
            left: 32.0,
            top: 24.0,
            right: 232.0,
            bottom: 160.0,
        };
        let items = vec![
            UiaItem::new(
                0,
                "Auto-start".into(),
                None,
                ItemRole::Toggle(true),
                true,
                false,
                D2D_RECT_F::default(),
                gen1,
            ),
            UiaItem::new(
                1,
                "Dark".into(),
                None,
                ItemRole::Radio(true),
                true,
                true,
                D2D_RECT_F::default(),
                gen1,
            ),
            UiaItem::new(
                2,
                "Share".into(),
                None,
                ItemRole::Split { expanded: false },
                true,
                false,
                D2D_RECT_F::default(),
                gen1,
            ),
        ];
        tree.data.lock().unwrap().publish(card, items);

        let root_frag: IRawElementProviderFragment = tree.root().into();
        let root_root: IRawElementProviderFragmentRoot = root_frag.cast()?;
        unsafe {
            let first = root_frag.Navigate(NavigateDirection_FirstChild)?;
            let second = first.Navigate(NavigateDirection_NextSibling)?;
            let third = second.Navigate(NavigateDirection_NextSibling)?;
            assert!(third.Navigate(NavigateDirection_NextSibling).is_err());

            // First item supports TogglePattern (On)
            let p1: IRawElementProviderSimple = first.cast()?;
            let toggle: IToggleProvider = p1.GetPatternProvider(UIA_TogglePatternId)?.cast()?;
            assert_eq!(toggle.ToggleState()?, ToggleState_On);

            // Second item is focused and supports SelectionItemPattern (Selected)
            let focused = root_root.GetFocus()?;
            let p2: IRawElementProviderSimple = focused.cast()?;
            let sel: ISelectionItemProvider =
                p2.GetPatternProvider(UIA_SelectionItemPatternId)?.cast()?;
            assert!(sel.IsSelected()?.as_bool());

            // Third item (Split) supports BOTH InvokePattern and ExpandCollapsePattern (Collapsed)
            let p3: IRawElementProviderSimple = third.cast()?;
            let _invoke: IInvokeProvider = p3.GetPatternProvider(UIA_InvokePatternId)?.cast()?;
            let exp: IExpandCollapseProvider =
                p3.GetPatternProvider(UIA_ExpandCollapsePatternId)?.cast()?;
            assert_eq!(exp.ExpandCollapseState()?, ExpandCollapseState_Collapsed);

            // Republishing with a new generation invalidates stale child providers and schedules
            // a structure-changed event even after previous events have been drained.
            tree.data.lock().unwrap().previous = None;
            let gen2 = next_generation();
            assert_ne!(gen1, gen2);
            let next_items = vec![UiaItem::new(
                0,
                "Auto-start".into(),
                None,
                ItemRole::Toggle(true),
                true,
                false,
                D2D_RECT_F::default(),
                gen2,
            )];
            assert!(tree.data.lock().unwrap().publish(card, next_items));
            assert_eq!(
                toggle.ToggleState().unwrap_err().code().0 as u32,
                UIA_E_ELEMENTNOTAVAILABLE
            );

            // Detaching marks root GetFocus and ElementProviderFromPoint unavailable
            tree.data.lock().unwrap().dead = true;
            assert_eq!(
                root_root.GetFocus().unwrap_err().code().0 as u32,
                UIA_E_ELEMENTNOTAVAILABLE
            );
            assert_eq!(
                root_root
                    .ElementProviderFromPoint(0.0, 0.0)
                    .unwrap_err()
                    .code()
                    .0 as u32,
                UIA_E_ELEMENTNOTAVAILABLE
            );
        }
        Ok(())
    }

    #[test]
    fn uia_controller_for_links_expanded_submenu_to_child_tree() -> Result<()> {
        let parent_tree = Tree {
            hwnd: 1001,
            data: Arc::default(),
        };
        let child_tree = Tree {
            hwnd: 1002,
            data: Arc::default(),
        };
        let card = D2D_RECT_F::default();
        child_tree.data.lock().unwrap().publish(
            card,
            vec![UiaItem::new(
                0,
                "Sub item A".into(),
                None,
                ItemRole::Action,
                true,
                false,
                D2D_RECT_F::default(),
                next_generation(),
            )],
        );

        let mut parent_item = UiaItem::new(
            0,
            "More".into(),
            None,
            ItemRole::Submenu { expanded: true },
            true,
            true,
            D2D_RECT_F::default(),
            next_generation(),
        );
        parent_item.controlled_hwnd = Some(1002);
        parent_item.controlled = Some(child_tree);
        parent_tree
            .data
            .lock()
            .unwrap()
            .publish(card, vec![parent_item]);

        let parent_root: IRawElementProviderFragment = parent_tree.root().into();
        unsafe {
            let sub_header = parent_root.Navigate(NavigateDirection_FirstChild)?;
            let simple: IRawElementProviderSimple = sub_header.cast()?;
            let var = simple.GetPropertyValue(UIA_ControllerForPropertyId)?;
            assert_eq!(
                (*var.Anonymous.Anonymous).vt,
                VARENUM(VT_ARRAY.0 | VT_UNKNOWN.0)
            );
            let arr = (*var.Anonymous.Anonymous).Anonymous.parray;
            assert!(!arr.is_null());

            let mut raw_unk: *mut std::ffi::c_void = std::ptr::null_mut();
            let idx = 0i32;
            windows::Win32::System::Ole::SafeArrayGetElement(arr, &idx, (&raw mut raw_unk).cast())?;
            let child_unk = IUnknown::from_raw(raw_unk);
            let child_frag: IRawElementProviderFragment = child_unk.cast()?;
            let first_sub_item = child_frag.Navigate(NavigateDirection_FirstChild)?;
            let first_sub_simple: IRawElementProviderSimple = first_sub_item.cast()?;
            let name = first_sub_simple.GetPropertyValue(UIA_NamePropertyId)?;
            assert_eq!(
                (*name.Anonymous.Anonymous).Anonymous.bstrVal.to_string(),
                "Sub item A"
            );
        }
        Ok(())
    }
}
