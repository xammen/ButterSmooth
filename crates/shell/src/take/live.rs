// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A finished download is really dragged into a folder of Explorer, on a desktop nobody sees: OLE, the files and the folder are real. Only
//! the pointer is not, for such a desktop has none, so this process is told where it is and which button is down.
//! `cargo test -p smooth-shell take::live -- --ignored --nocapture`, alone: nothing else in this process finds the pointer meanwhile.
use super::*;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);

static AT: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];
static DOWN: AtomicBool = AtomicBool::new(true);
static SHIFT: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn where_is_it(p: *mut POINT) -> BOOL {
    unsafe { *p = POINT { x: AT[0].load(SeqCst), y: AT[1].load(SeqCst) } };
    true.into()
}
unsafe extern "system" fn is_down(key: i32) -> i16 {
    let button = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    let shift = [VK_SHIFT, VK_LSHIFT].iter().any(|k| k.0 as i32 == key) && SHIFT.load(SeqCst);
    if shift || key == button.0 as i32 && DOWN.load(SeqCst) {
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
/// The hand goes to `to` and lets go there.
fn hand(desk: isize, me: u32, to: i32) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || unsafe {
        SetThreadDesktop(HANDLE(desk as _)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let say = |what: u32, keys: usize| {
            let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            let _ = GetGUIThreadInfo(me, &mut i);
            let mut at = POINT { x: AT[0].load(SeqCst), y: AT[1].load(SeqCst) };
            let _ = ScreenToClient(i.hwndCapture, &mut at);
            let at = LPARAM(((at.y as u32) << 16 | at.x as u32 & 0xffff) as i32 as isize);
            let _ = PostMessageW(Some(i.hwndCapture).filter(|h| !h.is_invalid()), what, WPARAM(keys), at);
        };
        let shift = if SHIFT.load(SeqCst) { 4 } else { 0 };
        for i in 1..=20 {
            AT[0].store(20 + (to - 20) * i / 20, SeqCst);
            say(WM_MOUSEMOVE, 1 | shift);
            std::thread::sleep(Duration::from_millis(20));
        }
        DOWN.store(false, SeqCst);
        say(WM_LBUTTONUP, shift);
    })
}

#[test]
#[ignore = "needs a desktop; changes what this process knows of the pointer"]
fn into_a_folder_of_explorer() {
    let root = std::env::temp_dir().join(format!("buttersmooth-drag-{}", std::process::id()));
    let [from, to] = ["from", "to"].map(|d| root.join(d));
    [&from, &to].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
    let file = from.join("a photo.jpg");
    std::fs::write(&file, b"something").unwrap();
    std::fs::write(from.join("a photo.jpg:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothDrag"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        OleInitialize(None).unwrap();
        let win = CreateWindowExW(WS_EX_TOPMOST, w!("STATIC"), w!("a folder"), WS_POPUP | WS_VISIBLE | WINDOW_STYLE(0x100), 300, 0, 300, 300, None, None, None, None).unwrap();
        // The folder itself is what takes the files, as it does in its window.
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(to.as_os_str()), None).unwrap();
        let target: IDropTarget = folder.BindToHandler(None, &BHID_SFUIObject).unwrap();
        RegisterDragDrop(win, &target).unwrap();
        instead(s!("GetCursorPos"), where_is_it as *const () as usize);
        instead(s!("GetKeyState"), is_down as *const () as usize);
        instead(s!("GetAsyncKeyState"), is_down as *const () as usize);
        let me = GetCurrentThreadId();
        let load = Load::Own(vec![file.to_string_lossy().into_owned()]);
        let go = |x: i32, shift: bool| {
            AT.iter().for_each(|a| a.store(20, SeqCst));
            DOWN.store(true, SeqCst);
            SHIFT.store(shift, SeqCst);
            let h = hand(desk.0 as isize, me, x);
            let yes = drag(&load).unwrap();
            h.join().unwrap();
            // The folder may still be at it.
            let end = std::time::Instant::now() + Duration::from_millis(1500);
            while std::time::Instant::now() < end {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            yes
        };
        let there = || (file.exists(), std::fs::read_dir(&to).unwrap().count());
        assert!(!go(200, false) && there() == (true, 0), "over nothing it is not taken");
        assert!(go(400, false), "the folder takes it");
        assert_eq!(there(), (true, 1), "a copy, although it is the same drive, and the file stays");
        let mark = std::fs::read_to_string(to.join("a photo.jpg:Zone.Identifier")).unwrap();
        assert!(mark.contains("ZoneId=3"), "with the mark of the web on it");
        std::fs::remove_file(to.join("a photo.jpg")).unwrap();
        assert!(go(400, true), "whoever holds Shift moves it");
        assert_eq!(there(), (false, 1));
        RevokeDragDrop(win).unwrap();
    }
    let _ = std::fs::remove_dir_all(root);
}
