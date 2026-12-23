//! UI Automation provider. Exposes the toolkit's nodes to Narrator and other
//! assistive technology; actions are posted back to the interface thread.
#![allow(non_upper_case_globals)] // Names defined by the Windows SDK are matched on.
use crate::{gfx::R, ui::{Node, Role}, win::*};
use std::{cell::RefCell, collections::HashMap, sync::{Arc, Mutex}};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::ClientToScreen,
        System::{Com::SAFEARRAY, Ole::*, Variant::*},
        UI::Accessibility::*,
    },
};

#[derive(Default)]
pub struct Tree {
    nodes: Vec<Node>,
    scale: f32,
    name: String,
    focus: Option<u32>,
}

type Shared = Arc<Mutex<Tree>>;

thread_local! {
    static WINDOWS: RefCell<HashMap<isize, (Shared, IRawElementProviderFragmentRoot)>> = RefCell::default();
}

pub fn attach(h: HWND, name: &str) {
    let t: Shared = Arc::new(Mutex::new(Tree { name: name.into(), scale: 1.0, ..Default::default() }));
    let root: IRawElementProviderFragmentRoot = Root { h: h.0 as isize, t: t.clone() }.into();
    WINDOWS.with_borrow_mut(|w| w.insert(h.0 as isize, (t, root)));
}
pub fn detach(h: HWND) {
    if let Some((_, r)) = WINDOWS.with_borrow_mut(|w| w.remove(&(h.0 as isize))) {
        unsafe {
            if let Ok(s) = r.cast::<IRawElementProviderSimple>() {
                let _ = UiaDisconnectProvider(&s);
            }
        }
    }
}

/// Publishes a finished frame.
pub fn update(h: HWND, nodes: &[Node], scale: f32, focus: Option<u32>) {
    let Some((t, root)) = WINDOWS.with_borrow(|w| w.get(&(h.0 as isize)).cloned()) else { return };
    let (structure, moved) = {
        let Ok(mut t) = t.lock() else { return };
        let structure = t.nodes.len() != nodes.len() || t.nodes.iter().zip(nodes).any(|(a, b)| a.id != b.id || a.name != b.name);
        let moved = focus.is_some() && t.focus != focus;
        t.nodes = nodes.to_vec();
        t.scale = scale;
        t.focus = focus;
        (structure, moved)
    };
    unsafe {
        if !UiaClientsAreListening().as_bool() {
            return;
        }
        if structure {
            if let Ok(s) = root.cast::<IRawElementProviderSimple>() {
                let _ = UiaRaiseStructureChangedEvent(&s, StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0);
            }
        }
        if let Some(id) = focus.filter(|_| moved) {
            let e: IRawElementProviderSimple = Item { h: h.0 as isize, t, id, root }.into();
            let _ = UiaRaiseAutomationEvent(&e, UIA_AutomationFocusChangedEventId);
        }
    }
}

/// Spoken by screen readers without moving focus.
pub fn announce(h: HWND, text: &str) {
    let Some((_, root)) = WINDOWS.with_borrow(|w| w.get(&(h.0 as isize)).cloned()) else { return };
    unsafe {
        if UiaClientsAreListening().as_bool() {
            if let Ok(s) = root.cast::<IRawElementProviderSimple>() {
                let _ = UiaRaiseNotificationEvent(&s, NotificationKind_Other, NotificationProcessing_MostRecent, &BSTR::from(text), &BSTR::from("hub"));
            }
        }
    }
}

pub fn get_object(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if l.0 as i32 != UiaRootObjectId {
        return None;
    }
    let root = WINDOWS.with_borrow(|m| m.get(&(h.0 as isize)).map(|x| x.1.clone()))?;
    let s = root.cast::<IRawElementProviderSimple>().ok()?;
    Some(unsafe { UiaReturnRawElementProvider(h, w, l, &s) })
}

fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
fn none<T>() -> Result<T> {
    // A null interface with S_OK means "no such element".
    Err(Error::empty())
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root {
    h: isize,
    t: Shared,
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IToggleProvider, IRangeValueProvider, IValueProvider, ISelectionItemProvider)]
struct Item {
    h: isize,
    t: Shared,
    id: u32,
    root: IRawElementProviderFragmentRoot,
}

impl Root_Impl {
    fn item(&self, id: u32) -> Result<IRawElementProviderFragment> {
        // SAFETY of identity: the root COM object outlives its items through this reference.
        let root: IRawElementProviderFragmentRoot = self.to_interface();
        Ok(Item { h: self.h, t: self.t.clone(), id, root }.into())
    }
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let n = self.t.lock().map(|t| t.name.clone()).unwrap_or_default();
        Ok(match p {
            UIA_NamePropertyId => VARIANT::from(BSTR::from(n)),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_PaneControlTypeId.0),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(hwnd(self.h)) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let id = {
            let t = self.t.lock().map_err(|_| E_FAIL)?;
            match d {
                NavigateDirection_FirstChild => t.nodes.first().map(|n| n.id),
                NavigateDirection_LastChild => t.nodes.last().map(|n| n.id),
                _ => None,
            }
        };
        id.map_or_else(none, |i| self.item(i))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

fn to_screen(h: isize, scale: f32, q: R) -> UiaRect {
    let mut p = POINT::default();
    let _ = unsafe { ClientToScreen(hwnd(h), &mut p) };
    UiaRect {
        left: p.x as f64 + (q.x * scale) as f64,
        top: p.y as f64 + (q.y * scale) as f64,
        width: (q.w * scale) as f64,
        height: (q.h * scale) as f64,
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let id = {
            let t = self.t.lock().map_err(|_| E_FAIL)?;
            t.nodes
                .iter()
                .rev()
                .find(|n| {
                    let b = to_screen(self.h, t.scale, n.rect);
                    x >= b.left && y >= b.top && x < b.left + b.width && y < b.top + b.height
                })
                .map(|n| n.id)
        };
        id.map_or_else(|| Ok(self.to_interface()), |i| self.item(i))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let f = self.t.lock().map_err(|_| E_FAIL)?.focus;
        f.map_or_else(none, |i| self.item(i))
    }
}

impl Item_Impl {
    fn node(&self) -> Result<Node> {
        let t = self.t.lock().map_err(|_| E_FAIL)?;
        t.nodes.iter().find(|n| n.id == self.id).cloned().ok_or_else(|| Error::from(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)))
    }
    fn click(&self) -> Result<()> {
        if !self.node()?.enabled {
            return Err(HRESULT(UIA_E_ELEMENTNOTENABLED as i32).into());
        }
        post(self.h, WM_UIA_CLICK, self.id as usize, 0);
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        let r = self.node()?.role;
        let ok = match p {
            UIA_InvokePatternId => r == Role::Button,
            UIA_TogglePatternId => r == Role::Toggle,
            UIA_RangeValuePatternId => matches!(r, Role::Slider | Role::Progress),
            UIA_ValuePatternId => r == Role::Edit,
            UIA_SelectionItemPatternId => r == Role::Tab,
            _ => false,
        };
        if ok { self.to_interface::<IRawElementProviderSimple>().cast() } else { none() }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let n = self.node()?;
        let focusable = !matches!(n.role, Role::Text | Role::Progress);
        Ok(match p {
            UIA_NamePropertyId => VARIANT::from(BSTR::from(n.name)),
            UIA_AutomationIdPropertyId => VARIANT::from(BSTR::from(self.id.to_string())),
            UIA_ControlTypePropertyId => VARIANT::from(
                match n.role {
                    Role::Button => UIA_ButtonControlTypeId,
                    Role::Toggle => UIA_CheckBoxControlTypeId,
                    Role::Slider => UIA_SliderControlTypeId,
                    Role::Edit => UIA_EditControlTypeId,
                    Role::Tab => UIA_TabItemControlTypeId,
                    Role::Text => UIA_TextControlTypeId,
                    Role::Progress => UIA_ProgressBarControlTypeId,
                }
                .0,
            ),
            UIA_IsEnabledPropertyId => VARIANT::from(n.enabled),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(focusable && n.enabled),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(self.t.lock().is_ok_and(|t| t.focus == Some(self.id))),
            UIA_IsOffscreenPropertyId => VARIANT::from(n.rect.empty()),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IRawElementProviderFragment_Impl for Item_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if d == NavigateDirection_Parent {
            return self.root.cast();
        }
        let id = {
            let t = self.t.lock().map_err(|_| E_FAIL)?;
            let i = t.nodes.iter().position(|n| n.id == self.id);
            match d {
                NavigateDirection_NextSibling => i.and_then(|i| t.nodes.get(i + 1)),
                NavigateDirection_PreviousSibling => i.and_then(|i| t.nodes.get(i.checked_sub(1)?)),
                _ => None,
            }
            .map(|n| n.id)
        };
        id.map_or_else(none, |id| Ok(Item { h: self.h, t: self.t.clone(), id, root: self.root.clone() }.into()))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let v = [UiaAppendRuntimeId as i32, self.id as i32];
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, x) in v.iter().enumerate() {
                SafeArrayPutElement(a, &(i as i32), (x as *const i32).cast())?;
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let n = self.node()?;
        let k = self.t.lock().map_err(|_| E_FAIL)?.scale;
        Ok(to_screen(self.h, k, n.rect))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        post(self.h, WM_UIA_FOCUS, self.id as usize, 0);
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.root.clone())
    }
}

impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        self.click()
    }
}
impl IToggleProvider_Impl for Item_Impl {
    fn Toggle(&self) -> Result<()> {
        self.click()
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if self.node()?.checked { ToggleState_On } else { ToggleState_Off })
    }
}
impl ISelectionItemProvider_Impl for Item_Impl {
    fn Select(&self) -> Result<()> {
        self.click()
    }
    fn AddToSelection(&self) -> Result<()> {
        self.click()
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }
    fn IsSelected(&self) -> Result<BOOL> {
        Ok(self.node()?.checked.into())
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        self.root.cast()
    }
}
impl IRangeValueProvider_Impl for Item_Impl {
    fn SetValue(&self, v: f64) -> Result<()> {
        // A 32-bit float travels unharmed in the message parameter.
        post(self.h, WM_UIA_VALUE, self.id as usize, (v as f32).to_bits() as isize);
        Ok(())
    }
    fn Value(&self) -> Result<f64> {
        Ok(self.node()?.range.map_or(0.0, |r| r.2) as f64)
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok((self.node()?.role != Role::Slider).into())
    }
    fn Maximum(&self) -> Result<f64> {
        Ok(self.node()?.range.map_or(1.0, |r| r.1) as f64)
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(self.node()?.range.map_or(0.0, |r| r.0) as f64)
    }
    fn LargeChange(&self) -> Result<f64> {
        Ok(self.node()?.range.map_or(0.1, |r| (r.1 - r.0) / 10.0) as f64)
    }
    fn SmallChange(&self) -> Result<f64> {
        Ok(self.node()?.range.map_or(0.01, |r| (r.1 - r.0) / 100.0) as f64)
    }
}
impl IValueProvider_Impl for Item_Impl {
    fn SetValue(&self, _: &PCWSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Value(&self) -> Result<BSTR> {
        Ok(BSTR::from(self.node()?.value))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}
