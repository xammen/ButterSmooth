// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What `ITaskbarList3` sends to the list of tasks, and what it carries: a window of ours plays the taskbar on a desktop nobody
//! sees, and all that arrives is printed. `cargo run -p smooth-platform --example progress`
use std::sync::mpsc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);

unsafe extern "system" fn hears(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_COPYDATA {
            let c = &*(l.0 as *const windows::Win32::System::DataExchange::COPYDATASTRUCT);
            println!("    WM_COPYDATA {} with {} bytes", c.dwData, c.cbData);
            return LRESULT(0);
        }
        if m < WM_USER {
            return DefWindowProcW(h, m, w, l);
        }
        println!("    WM_USER+{:<4} w {:#x}  l {:#x} = {:?}", m.wrapping_sub(WM_USER), w.0, l.0, l.0);
        LRESULT(0)
    }
}

fn main() {
    let desk = unsafe { CreateDesktopW(w!("ButterProgress"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null()) }.0 as usize;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        SetThreadDesktop(HANDLE(desk as _)).unwrap();
        let class = |name| _ = RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hears), lpszClassName: name, ..Default::default() });
        class(w!("Shell_TrayWnd"));
        class(w!("Tasks"));
        let window = |name| CreateWindowExW(Default::default(), name, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
        SetPropW(window(w!("Shell_TrayWnd")), w!("TaskbandHWND"), Some(HANDLE(window(w!("Tasks")).0))).unwrap();
        tx.send(()).unwrap();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    rx.recv().unwrap();
    // The other side, on a thread of its own as in another program.
    let done = std::thread::spawn(move || unsafe {
        SetThreadDesktop(HANDLE(desk as _)).unwrap();
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        let mine = CreateWindowExW(Default::default(), w!("Static"), w!("A copy"), WS_OVERLAPPEDWINDOW, 0, 0, 99, 99, None, None, None, None).unwrap();
        println!("window {:#x}", mine.0 as usize);
        let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).unwrap();
        println!("HrInit {:?}", list.HrInit());
        for (is, state) in [("busy", TBPF_INDETERMINATE), ("normal", TBPF_NORMAL), ("error", TBPF_ERROR), ("paused", TBPF_PAUSED), ("none", TBPF_NOPROGRESS), ("rubbish", TBPFLAG(0x77))] {
            println!("state {is} {:?}", list.SetProgressState(mine, state));
        }
        for (a, b) in [(0, 100), (1, 100), (50, 100), (100, 100), (1, 3), (150, 100), (5, 0), (0, 0), (u64::MAX / 2, u64::MAX), (6_000_000_000, 12_000_000_000), (999, 1000)] {
            println!("value {a} of {b} {:?}", list.SetProgressValue(mine, a, b));
        }
        println!("a window that is none {:?}", list.SetProgressValue(HWND(0x1234 as _), 1, 2));
        println!("overlay {:?}", list.SetOverlayIcon(mine, LoadIconW(None, IDI_WARNING).unwrap(), w!("three")));
    });
    done.join().unwrap();
}
