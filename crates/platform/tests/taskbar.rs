//! The taskbar of Windows is hidden and given back while Explorer is down or slow, on a desktop of its own where nobody sees it and with a
//! program that is called `explorer.exe` and has a taskbar. Nothing of the real one is touched: it is on another desktop.
use smooth_platform::{taskbar, tray};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::ffi::OsStrExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);

const PART: &str = "SMOOTH_TASKBAR_PART";
const HOME: &str = "SMOOTH_HOME";

/// Explorer takes its time to answer this.
const SLOW: u32 = WM_USER + 1;

/// It begins with the state somebody has chosen, or that it was told last: Explorer writes that down.
static STATE: AtomicIsize = AtomicIsize::new(0);
fn explorer(state: isize) {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if m == WM_COPYDATA {
                let c = &*(l.0 as *const COPYDATASTRUCT);
                let says = std::slice::from_raw_parts(c.lpData as *const u32, c.cbData as usize / 4);
                if c.dwData == 0 && says[10] == ABM_SETSTATE {
                    STATE.store(says[8] as isize, SeqCst);
                    println!("\n>{}", says[8]);
                    let _ = std::io::stdout().flush();
                }
                return LRESULT(if c.dwData == 0 && says[10] == ABM_GETSTATE { STATE.load(SeqCst) } else { 0 });
            }
            if m == SLOW {
                std::thread::sleep(Duration::from_millis(900));
            }
            DefWindowProcW(h, m, w, l)
        }
    }
    unsafe {
        STATE.store(state, SeqCst);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() });
        CreateWindowExW(WS_EX_TOOLWINDOW, w!("Shell_TrayWnd"), None, WS_POPUP | WS_VISIBLE, 0, 0, 400, 48, None, None, None, None).unwrap();
        println!("\n>there");
        let _ = std::io::stdout().flush();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

struct Explorer(Child, Receiver<String>);
impl Explorer {
    fn new(state: isize) -> Explorer {
        let exe = std::path::Path::new(&std::env::var_os(HOME).unwrap()).join("explorer.exe");
        if !exe.exists() {
            std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        }
        let mut c = Command::new(exe).args(["explorer_itself", "--nocapture", "--exact"]).env(PART, state.to_string()).stdout(Stdio::piped()).spawn().unwrap();
        let (tx, rx) = channel();
        let out = BufReader::new(c.stdout.take().unwrap());
        std::thread::spawn(move || out.lines().map_while(|l| l.ok()).filter_map(|l| l.strip_prefix('>').map(String::from)).try_for_each(|l| tx.send(l)));
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).as_deref(), Ok("there"));
        Explorer(c, rx)
    }
    /// The states it was told since somebody asked last.
    fn told(&self) -> Vec<String> {
        std::thread::sleep(Duration::from_millis(200));
        self.1.try_iter().collect()
    }
    /// Whether its taskbar comes to be in sight, or out of it. Nobody waits for Explorer when it is asked for that, so it may take a moment.
    fn is_seen(&self, yes: bool) -> bool {
        (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            taskbar::explorer_bars().iter().any(|h| unsafe { IsWindowVisible(*h) }.as_bool()) == yes
        })
    }
}
impl Drop for Explorer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// What the program does when it hears of a new taskbar.
fn hears_of_a_new_one() {
    taskbar::cover_again();
    assert!(taskbar::finish(Duration::from_secs(5)));
}
fn hide() {
    taskbar::hide(vec![], Duration::ZERO, || {});
    assert!(taskbar::finish(Duration::from_secs(5)));
}

fn story() {
    assert!(taskbar::explorer_bars().is_empty(), "a desktop of its own");
    let e = Explorer::new(0);
    hide();
    assert!(taskbar::hidden() && taskbar::is_ours() && e.is_seen(false));
    assert_eq!(e.told(), ["1"]);
    // The end of a game: nothing is hidden a second time, and Explorer is not told anything.
    hide();
    hears_of_a_new_one();
    assert_eq!((e.told(), taskbar::is_ours()), (vec![], true));
    // Somebody wants it back just while Explorer starts again. It comes up as it was told last.
    drop(e);
    taskbar::restore();
    assert!(!taskbar::is_ours());
    let e = Explorer::new(1);
    hears_of_a_new_one();
    assert_eq!(e.told(), ["0"], "it does not hide itself any more");
    assert!(e.is_seen(true) && !taskbar::hidden());

    // The program comes before Explorer, and somebody has a taskbar that hides itself.
    drop(e);
    hide();
    let e = Explorer::new(1);
    hears_of_a_new_one();
    assert!(taskbar::hidden() && e.is_seen(false));
    taskbar::restore();
    assert_eq!(e.told().last().map(String::as_str), Some("1"), "that is how it was");
    assert!(e.is_seen(true) && !taskbar::hidden());
}

/// Our tray is switched off and on again while its thread still waits for Explorer.
fn on_and_off() {
    let ours = || {
        let (mut n, mut after) = (0, None);
        while let Ok(h) = unsafe { FindWindowExW(None, after, w!("Shell_TrayWnd"), None) } {
            n += (smooth_platform::wins::pid(h) == std::process::id()) as u32;
            after = Some(h);
        }
        n
    };
    let _e = Explorer::new(0);
    let (tx, rx) = channel();
    let start = || {
        let tx = tx.clone();
        tray::start(std::sync::Arc::new(move |e| _ = matches!(e, tray::Event::Here).then(|| tx.send(()))));
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
    };
    start();
    unsafe { SendNotifyMessageW(FindWindowW(w!("Shell_TrayWnd"), None).unwrap(), SLOW, WPARAM(0), LPARAM(0)) }.unwrap();
    std::thread::sleep(Duration::from_millis(100));
    tray::stop();
    start();
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(ours(), 1, "the first one has gone");
    tray::stop();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(ours(), 0, "all programs would still give it their icons");
}

#[test]
fn while_explorer_is_down() {
    on_a_desktop("while_explorer_is_down", story);
}
#[test]
fn while_explorer_is_slow() {
    on_a_desktop("while_explorer_is_slow", on_and_off);
}
#[test]
fn explorer_itself() {
    if let Some(state) = std::env::var(PART).ok().and_then(|t| t.parse().ok()) {
        explorer(state);
    }
}

/// `story` in a process of its own, all of which is on a desktop of its own.
fn on_a_desktop(test: &str, story: fn()) {
    if std::env::var(PART).is_ok() {
        let r = std::panic::catch_unwind(story);
        let text = r.as_ref().err().map(|e| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default());
        let _ = std::fs::write(std::path::Path::new(&std::env::var_os(HOME).unwrap()).join("says.txt"), text.unwrap_or("well".into()));
        return;
    }
    let home = std::env::temp_dir().join(format!("buttersmooth-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    unsafe {
        let mut name: Vec<u16> = format!("ButterSmooth{test}{}\0", std::process::id()).encode_utf16().collect();
        let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, GENERIC_ALL.0, std::ptr::null());
        if desk.is_invalid() {
            return;
        }
        let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(name.as_mut_ptr()), ..Default::default() };
        let mut line: Vec<u16> = format!("\"{}\" {test} --exact --nocapture\0", std::env::current_exe().unwrap().display()).encode_utf16().collect();
        let mut all: Vec<u16> = vec![];
        for (k, v) in std::env::vars_os().filter(|(k, _)| k != HOME && k != PART).chain([(HOME.into(), home.clone().into_os_string()), (PART.into(), "story".into())]) {
            all.extend(k.encode_wide().chain([b'=' as u16]).chain(v.encode_wide()).chain([0]));
        }
        all.push(0);
        let mut p = PROCESS_INFORMATION::default();
        CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT, Some(all.as_ptr() as _), None, &info, &mut p).unwrap();
        WaitForSingleObject(p.hProcess, 40_000);
        let _ = TerminateProcess(p.hProcess, 1);
        let _ = (CloseHandle(p.hThread), CloseHandle(p.hProcess), CloseHandle(desk));
    }
    let said = std::fs::read_to_string(home.join("says.txt")).unwrap_or("it never came to an end".into());
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(said, "well");
}
