//! Native UI Automation for windowless Direct2D controls.
//! COM callbacks read a snapshot. Only the owning UI thread touches live controls.
#![allow(non_snake_case, non_upper_case_globals)]
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};
use windows::Win32::{
    Foundation::*,
    Graphics::{
        Direct2D::Common::D2D_RECT_F,
        Gdi::{ClientToScreen, InvalidateRect, UpdateWindow},
    },
    System::{
        Com::SAFEARRAY,
        Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement},
        Variant::{VARIANT, VT_I4},
    },
    UI::{
        Accessibility::*,
        Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled, SetFocus},
        WindowsAndMessaging::*,
    },
};
use windows_core::{BOOL, Error, HRESULT, IUnknown, IUnknownImpl, Interface, Result, implement};

pub const ACTION: u32 = WM_APP + 90;
const EVENTS: u32 = WM_APP + 91;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    Menu,
    Choice(bool),
    Toggle(bool),
    Slider(i32, i32, i32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Activate,
    Focus,
    Scroll,
    Set(i32),
}

#[derive(Clone)]
pub struct Node {
    key: String,
    name: String,
    kind: Kind,
    rect: D2D_RECT_F,
    focus: bool,
    id: i32,
}
impl Node {
    pub fn new(
        key: String,
        name: impl Into<String>,
        kind: Kind,
        mut rect: D2D_RECT_F,
        clip_top: f32,
        focus: bool,
    ) -> Self {
        rect.top = rect.top.max(clip_top);
        Self {
            key,
            name: name.into(),
            kind,
            rect,
            focus,
            id: 0,
        }
    }
}
#[derive(Default)]
struct Snapshot {
    nodes: Vec<Node>,
    last_id: i32,
    dead: bool,
    previous: Option<Vec<Node>>,
    pending: VecDeque<(i32, Request)>,
}
impl Snapshot {
    fn publish(&mut self, mut next: Vec<Node>) -> bool {
        let ids: HashMap<_, _> = self.nodes.iter().map(|n| (n.key.as_str(), n.id)).collect();
        for n in &mut next {
            n.id = ids.get(n.key.as_str()).copied().unwrap_or_else(|| {
                self.last_id += 1;
                self.last_id
            });
        }
        let changed = next.len() != self.nodes.len()
            || next.iter().zip(&self.nodes).any(|(a, b)| {
                a.id != b.id || a.name != b.name || a.kind != b.kind || a.focus != b.focus
            });
        let old = std::mem::replace(&mut self.nodes, next);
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

// No nodes or events until an accessibility client first queries this window.
thread_local! {
    static TREES: RefCell<HashMap<isize, Tree>> = RefCell::default();
}

fn lookup(h: HWND) -> Option<Tree> {
    TREES.with_borrow(|m| m.get(&(h.0 as isize)).cloned())
}
pub fn publish(h: HWND, dpi: u32, build: impl FnOnce() -> Vec<Node>) {
    let Some(tree) = lookup(h) else { return };
    let mut nodes = build();
    let s = dpi as f32 / 96.;
    let active = unsafe { GetFocus() } == h;
    for n in &mut nodes {
        n.focus &= active;
        let r = &mut n.rect;
        r.left *= s;
        r.top *= s;
        r.right *= s;
        r.bottom *= s;
    }
    let changed = tree.data.lock().unwrap().publish(nodes);
    if changed {
        unsafe {
            let _ = PostMessageW(Some(h), EVENTS, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn take(h: HWND) -> Option<(usize, String, Request)> {
    let tree = lookup(h)?;
    let mut data = tree.data.lock().unwrap();
    let (id, req) = data.pending.pop_front()?;
    let index = data.nodes.iter().position(|n| n.id == id)?;
    if !unsafe { IsWindowVisible(h).as_bool() && IsWindowEnabled(h).as_bool() } {
        return None;
    }
    Some((index, data.nodes[index].key.clone(), req))
}
// Run before borrowing application state. UIA calls can pump nested messages.
pub fn message(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    unsafe {
        match msg {
            ACTION => {
                // A previous action can replace the page before WM_PAINT runs.
                // Refresh the hit list before resolving the pending runtime ID.
                let _ = UpdateWindow(h);
                None
            }
            WM_GETOBJECT if l.0 as i32 == UiaRootObjectId => {
                let tree = TREES.with_borrow_mut(|m| {
                    m.entry(h.0 as isize)
                        .or_insert_with(|| Tree {
                            hwnd: h.0 as isize,
                            data: Arc::default(),
                        })
                        .clone()
                });
                if tree.data.lock().unwrap().nodes.is_empty() {
                    let _ = InvalidateRect(Some(h), None, false);
                    let _ = UpdateWindow(h);
                }
                let provider: IRawElementProviderSimple = tree.root().into();
                Some(UiaReturnRawElementProvider(h, w, l, &provider))
            }
            EVENTS => {
                if let Some(tree) = lookup(h) {
                    tree.events();
                }
                Some(LRESULT(0))
            }
            WM_NCDESTROY => {
                if let Some(tree) = TREES.with_borrow_mut(|m| m.remove(&(h.0 as isize))) {
                    tree.data.lock().unwrap().dead = true;
                    UiaReturnRawElementProvider(h, WPARAM(0), LPARAM(0), None);
                }
                None
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                if lookup(h).is_some() {
                    let _ = InvalidateRect(Some(h), None, false);
                }
                None
            }
            _ => None,
        }
    }
}
fn unavailable() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}
fn invalid() -> Error {
    Error::from_hresult(E_INVALIDARG)
}
impl Tree {
    fn window(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }
    fn root(&self) -> Root {
        Root { tree: self.clone() }
    }
    fn child(&self, id: i32) -> Child {
        Child {
            tree: self.clone(),
            id,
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
                r.left.max(0.),
                r.top.max(0.),
                r.right.min(area.right as f32),
                r.bottom.min(area.bottom as f32),
            )
        } else {
            (0., 0., area.right as f32, area.bottom as f32)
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
    fn events(&self) {
        let (old, new) = {
            let mut data = self.data.lock().unwrap();
            let Some(old) = data.previous.take() else {
                return;
            };
            (old, data.nodes.clone())
        };
        if !unsafe { UiaClientsAreListening().as_bool() } {
            return;
        }
        if !old.iter().map(|n| n.id).eq(new.iter().map(|n| n.id)) {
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
            let prev = old.iter().find(|o| o.id == n.id);
            let p: IRawElementProviderSimple = self.child(n.id).into();
            if n.focus && !prev.is_some_and(|o| o.focus) {
                unsafe {
                    let _ = UiaRaiseAutomationEvent(&p, UIA_AutomationFocusChangedEventId);
                }
            }
            let Some(o) = prev else { continue };
            let changed = |id, from: VARIANT, to: VARIANT| unsafe {
                let _ = UiaRaiseAutomationPropertyChangedEvent(&p, id, &from, &to);
            };
            if o.name != n.name {
                changed(
                    UIA_NamePropertyId,
                    o.name.as_str().into(),
                    n.name.as_str().into(),
                );
            }
            if o.kind != n.kind {
                match (&o.kind, &n.kind) {
                    (Kind::Choice(a), Kind::Choice(b)) => changed(
                        UIA_SelectionItemIsSelectedPropertyId,
                        (*a).into(),
                        (*b).into(),
                    ),
                    (Kind::Toggle(a), Kind::Toggle(b)) => changed(
                        UIA_ToggleToggleStatePropertyId,
                        (*a as i32).into(),
                        (*b as i32).into(),
                    ),
                    (Kind::Slider(_, _, a), Kind::Slider(_, _, b)) => changed(
                        UIA_RangeValueValuePropertyId,
                        (*a as f64).into(),
                        (*b as f64).into(),
                    ),

                    _ => {}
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
    IRangeValueProvider,
    IScrollItemProvider,
    ISelectionItemProvider
)]
struct Child {
    tree: Tree,
    id: i32,
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.tree.window()) }
    }
    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(VARIANT::default())
    }
    // windows-rs writes a null interface and returns S_OK for Error::empty().
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(Error::empty())
    }
}
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let data = self.tree.data.lock().unwrap();
        if data.dead {
            return Err(unavailable());
        }
        let n = match d {
            NavigateDirection_FirstChild => data.nodes.first(),
            NavigateDirection_LastChild => data.nodes.last(),
            _ => None,
        };
        n.map(|n| self.tree.child(n.id).into())
            .ok_or_else(Error::empty)
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.tree.bounds(None)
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
        let nodes = self.tree.data.lock().unwrap().nodes.clone();
        for n in nodes.iter().rev() {
            let r = self.tree.bounds(Some(n.rect))?;
            if x >= r.left && x < r.left + r.width && y >= r.top && y < r.top + r.height {
                return Ok(self.tree.child(n.id).into());
            }
        }
        Ok(self.to_interface())
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let data = self.tree.data.lock().unwrap();
        data.nodes
            .iter()
            .find(|n| n.focus)
            .map(|n| self.tree.child(n.id).into())
            .ok_or_else(Error::empty)
    }
}

impl Child_Impl {
    fn node(&self) -> Result<Node> {
        let data = self.tree.data.lock().unwrap();
        if data.dead {
            return Err(unavailable());
        }
        data.nodes
            .iter()
            .find(|n| n.id == self.id)
            .cloned()
            .ok_or_else(unavailable)
    }
    fn queue(&self, req: Request) -> Result<()> {
        let h = self.tree.window();
        if !unsafe { IsWindowVisible(h).as_bool() && IsWindowEnabled(h).as_bool() } {
            return Err(unavailable());
        }
        let mut data = self.tree.data.lock().unwrap();
        if data.dead || !data.nodes.iter().any(|n| n.id == self.id) {
            return Err(unavailable());
        }
        data.pending.push_back((self.id, req));
        if let Err(e) = unsafe { PostMessageW(Some(h), ACTION, WPARAM(0), LPARAM(0)) } {
            data.pending.pop_back();
            return Err(e);
        }
        Ok(())
    }
    fn range(&self) -> Result<(i32, i32, i32)> {
        match self.node()?.kind {
            Kind::Slider(a, b, v) => Ok((a, b, v)),
            _ => Err(invalid()),
        }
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
        let kind = self.node()?.kind;
        let this: IRawElementProviderSimple = self.to_interface();
        match (id, kind) {
            (UIA_InvokePatternId, Kind::Button | Kind::Menu | Kind::Choice(_))
            | (UIA_SelectionItemPatternId, Kind::Choice(_))
            | (UIA_TogglePatternId, Kind::Toggle(_))
            | (UIA_RangeValuePatternId, Kind::Slider(..))
            | (UIA_ScrollItemPatternId, _) => this.cast(),
            _ => Err(Error::empty()),
        }
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let n = self.node()?;
        Ok(match id {
            UIA_ControlTypePropertyId => match n.kind {
                Kind::Choice(_) => UIA_RadioButtonControlTypeId,
                Kind::Button => UIA_ButtonControlTypeId,
                Kind::Menu => UIA_MenuItemControlTypeId,
                Kind::Toggle(_) => UIA_CheckBoxControlTypeId,
                Kind::Slider(..) => UIA_SliderControlTypeId,
            }
            .0
            .into(),
            UIA_NamePropertyId => n.name.as_str().into(),
            UIA_AutomationIdPropertyId => n.key.as_str().into(),
            UIA_IsControlElementPropertyId
            | UIA_IsContentElementPropertyId
            | UIA_IsKeyboardFocusablePropertyId => true.into(),
            UIA_IsEnabledPropertyId => {
                unsafe { IsWindowEnabled(self.tree.window()).as_bool() }.into()
            }
            UIA_IsOffscreenPropertyId => (self.tree.bounds(Some(n.rect))?.width == 0.).into(),
            UIA_HasKeyboardFocusPropertyId => n.focus.into(),
            _ => VARIANT::default(),
        })
    }
}
impl IRawElementProviderFragment_Impl for Child_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let data = self.tree.data.lock().unwrap();
        if data.dead {
            return Err(unavailable());
        }
        let idx = data
            .nodes
            .iter()
            .position(|n| n.id == self.id)
            .ok_or_else(unavailable)?;
        let n = match d {
            NavigateDirection_Parent => return Ok(self.tree.root().into()),
            NavigateDirection_NextSibling => data.nodes.get(idx + 1),
            NavigateDirection_PreviousSibling => idx.checked_sub(1).and_then(|i| data.nodes.get(i)),
            _ => None,
        };
        n.map(|n| self.tree.child(n.id).into())
            .ok_or_else(Error::empty)
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            if a.is_null() {
                return Err(Error::from_hresult(E_OUTOFMEMORY));
            }
            for (i, v) in [UiaAppendRuntimeId as i32, self.id].iter().enumerate() {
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
        self.tree.bounds(Some(self.node()?.rect))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        self.queue(Request::Focus)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.tree.root().into())
    }
}
impl IScrollItemProvider_Impl for Child_Impl {
    fn ScrollIntoView(&self) -> Result<()> {
        self.queue(Request::Scroll)
    }
}
impl IInvokeProvider_Impl for Child_Impl {
    fn Invoke(&self) -> Result<()> {
        self.queue(Request::Activate)
    }
}
impl ISelectionItemProvider_Impl for Child_Impl {
    fn Select(&self) -> Result<()> {
        self.queue(Request::Activate)
    }
    fn AddToSelection(&self) -> Result<()> {
        self.Select()
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32)))
    }
    fn IsSelected(&self) -> Result<BOOL> {
        match self.node()?.kind {
            Kind::Choice(v) => Ok(v.into()),
            _ => Err(invalid()),
        }
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}
impl IToggleProvider_Impl for Child_Impl {
    fn Toggle(&self) -> Result<()> {
        self.queue(Request::Activate)
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        match self.node()?.kind {
            Kind::Toggle(v) => Ok(ToggleState(v as i32)),
            _ => Err(invalid()),
        }
    }
}
impl IRangeValueProvider_Impl for Child_Impl {
    fn SetValue(&self, val: f64) -> Result<()> {
        let (lo, hi, _) = self.range()?;
        if !(lo as f64..=hi as f64).contains(&val) {
            return Err(invalid());
        }
        self.queue(Request::Set(val.round() as i32))
    }
    fn Value(&self) -> Result<f64> {
        Ok(self.range()?.2 as f64)
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
    fn Maximum(&self) -> Result<f64> {
        Ok(self.range()?.1 as f64)
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(self.range()?.0 as f64)
    }
    fn LargeChange(&self) -> Result<f64> {
        let (lo, hi, _) = self.range()?;
        Ok((hi - lo).min(10) as f64)
    }
    fn SmallChange(&self) -> Result<f64> {
        Ok(1.)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn button(id: &str) -> Node {
        Node::new(
            id.into(),
            id,
            Kind::Button,
            D2D_RECT_F::default(),
            0.,
            false,
        )
    }

    #[test]
    fn native_fragment_navigation_and_range_validation() -> Result<()> {
        let tree = Tree {
            hwnd: 0,
            data: Arc::default(),
        };
        let mut slider = button("level");
        slider.kind = Kind::Slider(0, 100, 52);
        tree.data
            .lock()
            .unwrap()
            .publish(vec![button("settings"), slider]);
        let root: IRawElementProviderFragment = tree.root().into();
        unsafe {
            let first = root.Navigate(NavigateDirection_FirstChild)?;
            let last = first.Navigate(NavigateDirection_NextSibling)?;
            let provider: IRawElementProviderSimple = last.cast()?;
            let range: IRangeValueProvider = provider
                .GetPatternProvider(UIA_RangeValuePatternId)?
                .cast()?;
            assert_eq!(
                (range.Minimum()?, range.Maximum()?, range.Value()?),
                (0., 100., 52.)
            );
            for value in [-1., 101., f64::NAN] {
                assert_eq!(range.SetValue(value).unwrap_err().code(), E_INVALIDARG);
            }
            tree.data.lock().unwrap().publish(vec![button("settings")]);
            assert_eq!(
                range.Value().unwrap_err().code().0 as u32,
                UIA_E_ELEMENTNOTAVAILABLE
            );
        }
        Ok(())
    }
    #[test]
    fn reordering_preserves_ids_but_replaced_controls_are_detached() {
        let mut s = Snapshot::default();
        s.publish(vec![button("a"), button("b")]);
        let first = s.nodes[0].id;
        s.publish(vec![button("b"), button("a")]);
        assert_eq!(first, s.nodes[1].id);
        s.publish(vec![button("b")]);
        s.publish(vec![button("a")]);
        assert_ne!(first, s.nodes[0].id);
    }
}
