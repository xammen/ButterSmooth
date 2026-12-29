//! Dragging something from the stash into another program. Windows runs such a drag in a loop of its
//! own until the button is let go. That happens on another thread, so that ours goes on living and
//! can move the picture: Windows itself draws one only over programs that ask for it.
use crate::jobs::{Link, Msg};
use smooth_platform::util::{cursor, thread};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_MBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

#[cfg(test)]
mod live;

/// What is being dragged.
pub enum Load {
    Files(Vec<String>),
    /// The same, but they belong to nobody else: a program that asks for it may move them. A copy stays what is usual.
    Own(Vec<String>),
    Text(String),
}

/// One of ours is under way, so our own windows do not want it.
pub static OURS: AtomicBool = AtomicBool::new(false);

#[implement(IDropSource)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        // With the buttons swapped, these are swapped too.
        if esc.as_bool() || keys.contains(MK_RBUTTON) || keys.contains(MK_MBUTTON) {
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

/// Begin, while the button is down. The answer is `Msg::Taken`; `false` if there will be none.
pub fn start(link: &Link, load: Load) -> bool {
    let link = link.clone();
    let ui = unsafe { GetCurrentThreadId() };
    OURS.store(true, Relaxed);
    let eyes = link.clone();
    let run = move || unsafe {
        let ole = OleInitialize(None);
        let me = GetCurrentThreadId();
        // The button went down in one of our windows. Sharing the state of the input with that
        // thread lets this one take over the pointer.
        let shared = AttachThreadInput(me, ui, true).as_bool();
        let done = drag(&load);
        if shared {
            let _ = AttachThreadInput(me, ui, false);
        }
        OURS.store(false, Relaxed);
        link.send(Msg::Taken(done.unwrap_or(false)));
        if ole.is_ok() {
            OleUninitialize();
        }
    };
    let ok = std::thread::Builder::new().name("drag".into()).spawn(run).is_ok();
    if ok {
        thread("pointer", move || watch(&eyes));
    } else {
        OURS.store(false, Relaxed);
    }
    ok
}

/// Tell about the pointer once in every picture on the screen, for as long as something is dragged.
/// The loop of Windows speaks up only over programs that take such things.
fn watch(link: &Link) {
    let mut was = None;
    while OURS.load(Relaxed) {
        if unsafe { DwmFlush() }.is_err() {
            std::thread::sleep(Duration::from_millis(8));
        }
        let at = Some(cursor());
        if at != was {
            was = at;
            link.send(Msg::Dragged);
        }
    }
}

unsafe fn drag(load: &Load) -> Result<bool> {
    unsafe {
        let data = match load {
            Load::Files(f) => files(f)?,
            Load::Own(f) => own(f)?,
            Load::Text(t) => text(t)?,
        };
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        if GetAsyncKeyState(button.0 as i32) >= 0 {
            return Ok(false);
        }
        let source: IDropSource = Source.into();
        let mut effect = DROPEFFECT_NONE;
        // Of the stash only ever a copy: the picture belongs to it, and what was copied stays where it is.
        let may = if matches!(load, Load::Own(_)) { DROPEFFECT_COPY | DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
        let r = DoDragDrop(&data, &source, may, &mut effect);
        // Whoever has moved a file by itself says that nothing is left to do, which looks like nothing done.
        Ok(r == DRAGDROP_S_DROP && (effect != DROPEFFECT_NONE || matches!(load, Load::Own(f) if moved(&data, f))))
    }
}

/// The same object Explorer would drag, so that every program knows what to do with it.
unsafe fn files(f: &[String]) -> Result<IDataObject> {
    unsafe {
        // The shell takes no path with slashes the other way round.
        let id = |p: &String| ILCreateFromPathW(&HSTRING::from(p.replace('/', "\\"))) as *const Common::ITEMIDLIST;
        let ids: Vec<_> = f.iter().map(id).filter(|p| !p.is_null()).collect();
        if ids.is_empty() {
            return Err(E_FAIL.into());
        }
        let all = SHCreateShellItemArrayFromIDLists(&ids);
        ids.iter().for_each(|p| ILFree(Some(*p)));
        all?.BindToHandler(None, &BHID_DataObject)
    }
}
/// Files a program may also move. Explorer would do that on the same drive without being asked, so it is told what is preferred.
unsafe fn own(f: &[String]) -> Result<IDataObject> {
    unsafe {
        let data = files(f)?;
        let g = GlobalAlloc(GMEM_MOVEABLE, size_of::<u32>())?;
        let p = GlobalLock(g) as *mut u32;
        if p.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        *p = DROPEFFECT_COPY.0;
        let _ = GlobalUnlock(g);
        let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: g }, ..Default::default() };
        data.SetData(&says(CFSTR_PREFERREDDROPEFFECT), &medium, true)?;
        Ok(data)
    }
}
fn says(name: PCWSTR) -> FORMATETC {
    let id = unsafe { RegisterClipboardFormatW(name) } as u16;
    FORMATETC { cfFormat: id, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
/// Has somebody moved them without saying so in the usual way?
unsafe fn moved(data: &IDataObject, f: &[String]) -> bool {
    let told = |name| unsafe {
        let Ok(mut m) = data.GetData(&says(name)) else { return false };
        let p = GlobalLock(m.u.hGlobal) as *const u32;
        let yes = !p.is_null() && *p != 0;
        let _ = GlobalUnlock(m.u.hGlobal);
        ReleaseStgMedium(&mut m);
        yes
    };
    told(CFSTR_PERFORMEDDROPEFFECT) || told(CFSTR_LOGICALPERFORMEDDROPEFFECT) || f.iter().any(|f| !std::path::Path::new(f).exists())
}
unsafe fn text(t: &str) -> Result<IDataObject> {
    unsafe {
        let data: IDataObject = SHCreateDataObject(None, None, None)?;
        let b: Vec<u16> = t.encode_utf16().chain([0]).collect();
        let g = GlobalAlloc(GMEM_MOVEABLE, b.len() * 2)?;
        let p = GlobalLock(g) as *mut u16;
        if p.is_null() {
            let _ = GlobalFree(Some(g));
            return Err(E_OUTOFMEMORY.into());
        }
        std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
        let _ = GlobalUnlock(g);
        let format = FORMATETC { cfFormat: CF_UNICODETEXT.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: g }, ..Default::default() };
        // The object owns the memory from here on, unless it refuses.
        data.SetData(&format, &medium, true).inspect_err(|_| {
            let _ = GlobalFree(Some(g));
        })?;
        Ok(data)
    }
}
