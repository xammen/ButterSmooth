//! Drags a folder onto a window of a browser on a desktop nobody sees, the way ButterSmooth does it, and says what came of it:
//! `onto_a_page <desktop> <folder> <x> <y> [title]`. `extension/test/drag.mjs` starts the browser and looks at what it has loaded.
//!
//! OLE, the folder and the browser are real. Only the pointer is not: a desktop that is not shown has none. So this process, and no
//! other, is told where it is and that its button is down.
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::SeqCst};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn OpenDesktopW(name: PCWSTR, flags: u32, inherit: BOOL, access: u32) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);

static X: AtomicI32 = AtomicI32::new(0);
static Y: AtomicI32 = AtomicI32::new(0);
static DOWN: AtomicBool = AtomicBool::new(true);

unsafe extern "system" fn where_is_it(p: *mut POINT) -> BOOL {
    unsafe { *p = POINT { x: X.load(SeqCst), y: Y.load(SeqCst) } };
    true.into()
}
unsafe extern "system" fn is_down(key: i32) -> i16 {
    if key == 1 && DOWN.load(SeqCst) {
        i16::MIN
    } else {
        0
    }
}
/// In this process the function is another one from now on.
unsafe fn instead(name: PCSTR, f: usize) {
    unsafe {
        let at = GetProcAddress(GetModuleHandleW(w!("user32.dll")).unwrap(), name).unwrap() as *mut u8;
        let mut was = PAGE_PROTECTION_FLAGS(0);
        VirtualProtect(at as _, 12, PAGE_EXECUTE_READWRITE, &mut was).unwrap();
        let mut code = [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0];
        code[2..10].copy_from_slice(&f.to_le_bytes());
        std::ptr::copy_nonoverlapping(code.as_ptr(), at, 12);
        VirtualProtect(at as _, 12, was, &mut was).unwrap();
    }
}

#[implement(IDropSource)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, _: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if keys.contains(MK_LBUTTON) {
            S_OK
        } else {
            DRAGDROP_S_DROP
        }
    }
    fn GiveFeedback(&self, e: DROPEFFECT) -> HRESULT {
        static LAST: AtomicI32 = AtomicI32::new(-1);
        if LAST.swap(e.0 as i32, SeqCst) != e.0 as i32 {
            println!("at {},{} the window underneath says {}", X.load(SeqCst), Y.load(SeqCst), e.0 & 7);
        }
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

unsafe extern "system" fn find(w: HWND, out: LPARAM) -> BOOL {
    unsafe {
        let (mut c, mut t) = ([0u16; 64], [0u16; 256]);
        let (n, m) = (GetClassNameW(w, &mut c) as usize, GetWindowTextW(w, &mut t) as usize);
        let (all, title) = (&mut *(out.0 as *mut Vec<(HWND, String)>), String::from_utf16_lossy(&t[..m]));
        if IsWindowVisible(w).as_bool() && String::from_utf16_lossy(&c[..n]).starts_with("Chrome_WidgetWin") && !title.is_empty() {
            all.push((w, title));
        }
        true.into()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let desk = OpenDesktopW(PCWSTR(HSTRING::from(&a[0]).as_ptr()), 0, false.into(), 0x1000_0000);
        assert!(!desk.is_invalid(), "no such desktop");
        SetThreadDesktop(desk).unwrap();
        let mut all: Vec<(HWND, String)> = vec![];
        let _ = EnumWindows(Some(find), LPARAM(&raw mut all as isize));
        println!("windows: {:?}", all.iter().map(|w| &w.1).collect::<Vec<_>>());
        let (w, _) = all.into_iter().find(|w| a.get(4).is_none_or(|t| w.1.contains(t.as_str()))).expect("no window of a browser");
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).unwrap();
        let to = (r.left + a[2].parse::<i32>().unwrap(), r.top + a[3].parse::<i32>().unwrap());
        X.store(to.0 - 200, SeqCst);
        Y.store(to.1, SeqCst);
        instead(s!("GetCursorPos"), where_is_it as *const () as usize);
        instead(s!("GetKeyState"), is_down as *const () as usize);
        instead(s!("GetAsyncKeyState"), is_down as *const () as usize);

        OleInitialize(None).unwrap();
        let id = ILCreateFromPathW(&HSTRING::from(a[1].replace('/', "\\"))) as *const Common::ITEMIDLIST;
        let data: IDataObject = SHCreateShellItemArrayFromIDLists(&[id]).unwrap().BindToHandler(None, &BHID_DataObject).unwrap();
        let me = GetCurrentThreadId();
        let desk = desk.0 as isize;
        std::thread::spawn(move || {
            SetThreadDesktop(HANDLE(desk as _)).unwrap();
            std::thread::sleep(Duration::from_millis(400));
            let say = |what: u32, keys: usize| {
                let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
                let _ = GetGUIThreadInfo(me, &mut i);
                let mut at = POINT { x: X.load(SeqCst), y: Y.load(SeqCst) };
                let _ = ScreenToClient(i.hwndCapture, &mut at);
                let at = LPARAM(((at.y as u32) << 16 | at.x as u32 & 0xffff) as i32 as isize);
                let _ = PostMessageW(Some(i.hwndCapture).filter(|h| !h.is_invalid()), what, WPARAM(keys), at);
                if i.hwndCapture.is_invalid() {
                    let _ = PostThreadMessageW(me, what, WPARAM(keys), LPARAM(0));
                }
            };
            for i in 0..30 {
                X.store(to.0 - 200 + i * 7, SeqCst);
                say(WM_MOUSEMOVE, 1);
                std::thread::sleep(Duration::from_millis(30));
            }
            DOWN.store(false, SeqCst);
            say(WM_LBUTTONUP, 0);
            std::thread::sleep(Duration::from_secs(4));
            println!("the drag never ended");
            std::process::exit(2);
        });
        let source: IDropSource = Source.into();
        let mut effect = DROPEFFECT_NONE;
        let r = DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect);
        println!("{r:?} dropped: {}, taken: {}", r == DRAGDROP_S_DROP, effect.0 & 7);
    }
}
