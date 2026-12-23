//! OLE drag and drop: files onto the hub, and shelf items back out.
use crate::{clip, win::*};
use std::cell::RefCell;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Ole::*, SystemServices::*},
        UI::Shell::{Common::ITEMIDLIST, *},
    },
};

pub enum DropEvent {
    Enter,
    Leave,
    Files(Vec<String>),
}

#[implement(IDropTarget)]
struct Target {
    f: Box<dyn Fn(DropEvent)>,
    ok: RefCell<bool>,
}

fn format() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

impl Target_Impl {
    /// The shelf stores references, so the source must never treat this as a move.
    fn effect(&self, e: *mut DROPEFFECT) {
        unsafe {
            if let Some(e) = e.as_mut() {
                let ok = *self.ok.borrow();
                *e = if ok && e.contains(DROPEFFECT_LINK) {
                    DROPEFFECT_LINK
                } else if ok && e.contains(DROPEFFECT_COPY) {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let ok = d.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&format()) }.is_ok());
        *self.ok.borrow_mut() = ok;
        self.effect(e);
        if ok {
            (self.f)(DropEvent::Enter);
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        self.effect(e);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        (self.f)(DropEvent::Leave);
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        self.effect(e);
        let paths = d.as_ref().and_then(|d| unsafe {
            let mut m = d.GetData(&format()).ok()?;
            let p = clip::drop_paths(HDROP(m.u.hGlobal.0));
            ReleaseStgMedium(&mut m);
            Some(p)
        });
        (self.f)(paths.map_or(DropEvent::Leave, DropEvent::Files));
        Ok(())
    }
}

pub fn register(h: HWND, f: impl Fn(DropEvent) + 'static) {
    let t: IDropTarget = Target { f: Box::new(f), ok: RefCell::new(false) }.into();
    unsafe { RegisterDragDrop(h, &t) }.report("drop", "registration");
}

#[implement(IDropSource)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if esc.as_bool() {
            DRAGDROP_S_CANCEL
        } else if !keys.contains(MK_LBUTTON) {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Runs a modal drag loop; the caller must not hold the application borrowed.
pub fn drag_out(paths: &[String]) {
    unsafe {
        let ids: Vec<*const ITEMIDLIST> =
            paths.iter().map(|p| ILCreateFromPathW(&HSTRING::from(p.as_str())) as *const ITEMIDLIST).filter(|p| !p.is_null()).collect();
        let go = || -> Result<()> {
            let a = SHCreateShellItemArrayFromIDLists(&ids)?;
            let d: IDataObject = a.BindToHandler(None, &BHID_DataObject)?;
            let s: IDropSource = Source.into();
            let mut e = DROPEFFECT_NONE;
            // Moving is left to Explorer's own tools; the shelf only offers copies and links.
            let _ = DoDragDrop(&d, &s, DROPEFFECT_COPY | DROPEFFECT_LINK, &mut e);
            Ok(())
        };
        if !ids.is_empty() {
            go().report("drop", "drag out");
        }
        for i in ids {
            ILFree(Some(i));
        }
    }
}
