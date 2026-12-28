//! What can stop the pointer at all? Does, one after the other, what one copy of the bar does while it goes and the next one while
//! it comes, holds each for a fifth of a second on purpose, and says how long the mouse was silent meanwhile.
//!
//! `freeze yes`, and keep the mouse moving in circles for the 25 seconds it takes. Only with the consent of whoever sits there:
//! the first two hold back the mouse and the keyboard of the whole desktop for that fifth of a second. No input is sent, no key is
//! written down, and all windows are its own, nearly all of them out of sight.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const HELD: Duration = Duration::from_millis(200);
/// When the mouse was heard last, in microseconds since the start, and what its longest silence was since this was set to 0.
static LAST: AtomicU64 = AtomicU64::new(0);
static LONGEST: AtomicU64 = AtomicU64::new(0);
static HEARD: AtomicU64 = AtomicU64::new(0);
static TIMES: Mutex<Vec<f64>> = Mutex::new(vec![]);
static SLOW: AtomicBool = AtomicBool::new(false);

fn us() -> u64 {
    static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T.get_or_init(Instant::now).elapsed().as_micros() as u64
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_APP {
        std::thread::sleep(HELD);
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if SLOW.swap(false, SeqCst) {
        std::thread::sleep(HELD);
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}
fn window(ex: WINDOW_EX_STYLE, r: (i32, i32, i32, i32)) -> HWND {
    unsafe {
        let me = GetModuleHandleW(None).unwrap();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: w!("FreezeWindow"), ..Default::default() });
        CreateWindowExW(ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("FreezeWindow"), w!(""), WS_POPUP, r.0, r.1, r.2, r.3, None, None, Some(me.into()), None).unwrap()
    }
}
fn listen() {
    std::thread::spawn(|| unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let h = window(Default::default(), (0, 0, 0, 0));
        RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: h }], size_of::<RAWINPUTDEVICE>() as u32).unwrap();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_INPUT {
                let t = us();
                LONGEST.fetch_max(t - LAST.swap(t, SeqCst), SeqCst);
                HEARD.fetch_add(1, SeqCst);
            }
            DispatchMessageW(&m);
        }
    });
}
fn pump(time: Duration) {
    let since = Instant::now();
    while since.elapsed() < time {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn screens() -> Vec<smooth_platform::util::Monitor> {
    smooth_platform::util::monitors()
}
fn with_hook(kind: WINDOWS_HOOK_ID, slow: bool, asleep: bool) {
    std::thread::spawn(move || unsafe {
        let h = SetWindowsHookExW(kind, Some(hook), None, 0).unwrap();
        SLOW.store(slow, SeqCst);
        if asleep {
            // It neither asks for messages nor takes the hook away.
            std::thread::sleep(HELD);
        } else {
            pump(HELD);
        }
        let _ = UnhookWindowsHookEx(h);
    })
    .join()
    .unwrap();
    SLOW.store(false, SeqCst);
}
fn copy(how: ROP_CODE) {
    for m in screens() {
        unsafe {
            let (s, h) = (GetDC(None), 60);
            let dc = CreateCompatibleDC(Some(s));
            let map = CreateCompatibleBitmap(s, m.w, h);
            let old = SelectObject(dc, map.into());
            let _ = BitBlt(dc, 0, 0, m.w, h, Some(s), m.x, m.y + m.h - h, how);
            SelectObject(dc, old);
            let _ = (DeleteObject(map.into()), DeleteDC(dc), ReleaseDC(None, s));
        }
    }
}
fn device(kind: D3D_DRIVER_TYPE) {
    let mut d = None;
    let _ = unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, None) };
}
/// Windows as large as each screen that nobody sees, as the bar has them.
fn overlays() -> Vec<HWND> {
    let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED;
    let all: Vec<HWND> = screens().iter().map(|m| window(ex, (m.x, m.y, m.w, m.h))).collect();
    for h in &all {
        unsafe {
            let _ = SetLayeredWindowAttributes(*h, COLORREF(0), 255, LWA_ALPHA);
            let _ = ShowWindow(*h, SW_SHOWNOACTIVATE);
        }
    }
    all
}
/// A window of a thread that does nothing for that long.
fn hung(then: impl FnOnce(HWND, u32)) {
    let (tx, rx) = channel();
    let t = std::thread::spawn(move || {
        let h = window(Default::default(), (-30000, -30000, 10, 10));
        let _ = tx.send((h.0 as isize, unsafe { GetCurrentThreadId() }));
        std::thread::sleep(HELD * 2);
        let _ = unsafe { DestroyWindow(h) };
    });
    let (h, id) = rx.recv().unwrap();
    then(HWND(h as _), id);
    let _ = t.join();
}

fn main() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if std::env::args().nth(1).as_deref() != Some("yes") {
        return eprintln!("This holds back the mouse and the keyboard twice, for 0.2 s. If that is all right: freeze yes");
    }
    us();
    listen();
    println!("keep the mouse moving in circles, without a pause");
    std::thread::sleep(Duration::from_secs(2));
    type Step = (&'static str, Box<dyn Fn()>);
    let steps: Vec<Step> = vec![
        ("nothing at all, to compare", Box::new(|| pump(HELD))),
        ("a hook for the MOUSE that takes 200 ms (this one must stop it)", Box::new(|| with_hook(WH_MOUSE_LL, true, false))),
        ("a hook for the mouse on a thread that asks for no messages", Box::new(|| with_hook(WH_MOUSE_LL, false, true))),
        ("a hook for the KEYS on a thread that asks for no messages, no key pressed", Box::new(|| with_hook(WH_KEYBOARD_LL, false, true))),
        (
            "a hook for the keys, set and taken away 50 times",
            Box::new(|| (0..50).for_each(|_| unsafe { UnhookWindowsHookEx(SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0).unwrap()).unwrap() })),
        ),
        ("the lower edge of all screens copied 10 times, with CAPTUREBLT", Box::new(|| (0..10).for_each(|_| copy(SRCCOPY | CAPTUREBLT)))),
        ("the same without CAPTUREBLT", Box::new(|| (0..10).for_each(|_| copy(SRCCOPY)))),
        (
            "a window over each screen comes and goes, 5 times",
            Box::new(|| {
                (0..5).for_each(|_| {
                    let all = overlays();
                    pump(HELD / 10);
                    all.into_iter().for_each(|h| unsafe { DestroyWindow(h).unwrap() });
                    pump(HELD / 10);
                })
            }),
        ),
        (
            "a thread with a window over each screen that does nothing",
            Box::new(|| {
                std::thread::spawn(|| {
                    let all = overlays();
                    std::thread::sleep(HELD);
                    all.into_iter().for_each(|h| unsafe { DestroyWindow(h).unwrap() });
                })
                .join()
                .unwrap()
            }),
        ),
        ("a message to a thread that does nothing", Box::new(|| hung(|h, _| _ = unsafe { SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_NORMAL, 200, None) }))),
        (
            "input shared with a thread that does nothing",
            Box::new(|| {
                hung(|_, id| unsafe {
                    let _ = AttachThreadInput(GetCurrentThreadId(), id, true);
                    std::thread::sleep(HELD);
                    let _ = AttachThreadInput(GetCurrentThreadId(), id, false);
                })
            }),
        ),
        (
            "a window that has the mouse captured goes, its thread does nothing",
            Box::new(|| {
                let h = window(Default::default(), (-30000, -30000, 10, 10));
                unsafe {
                    SetCapture(h);
                    std::thread::sleep(HELD);
                    let _ = (DestroyWindow(h), ReleaseCapture());
                }
            }),
        ),
        ("a graphics device on the processor, made 5 times", Box::new(|| (0..5).for_each(|_| device(D3D_DRIVER_TYPE_WARP)))),
        ("one on the graphics card, made 3 times", Box::new(|| (0..3).for_each(|_| device(D3D_DRIVER_TYPE_HARDWARE)))),
        (
            "an ordinary thread that computes on every processor, 200 ms",
            Box::new(|| {
                let n = std::thread::available_parallelism().map_or(8, |n| n.get());
                std::thread::scope(|s| {
                    // Not above the ordinary level: that is what the bar does at its start.
                    (0..n).for_each(|_| {
                        _ = s.spawn(|| {
                            let t = Instant::now();
                            while t.elapsed() < HELD {}
                        })
                    });
                })
            }),
        ),
    ];
    for (name, act) in steps {
        std::thread::sleep(Duration::from_millis(700));
        LONGEST.store(0, SeqCst);
        HEARD.store(0, SeqCst);
        let t = Instant::now();
        act();
        // What was held back comes now.
        std::thread::sleep(Duration::from_millis(30));
        let took = t.elapsed().as_secs_f64() * 1000.0;
        let silent = LONGEST.load(SeqCst).max(us() - LAST.load(SeqCst)) as f64 / 1000.0;
        let heard = HEARD.load(SeqCst);
        TIMES.lock().unwrap().push(silent);
        println!("silent for {silent:>6.1} ms at most, {heard:>4} reports in {took:>4.0} ms: {name}{}", if silent > 20.0 { "   <== STOPS IT" } else { "" });
    }
    let all = TIMES.lock().unwrap();
    if all[1] < 100.0 {
        println!("\nThe second one has to stop the pointer. It did not, so either the mouse was not moved or this does not hear it: all of it is worth nothing.");
    }
}
