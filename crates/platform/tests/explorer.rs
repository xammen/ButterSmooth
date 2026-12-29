//! Explorer goes and comes, and raises its taskbar, on a desktop of its own where nobody sees it. A copy of this test called
//! `explorer.exe` plays Explorer, another one is a program with an icon that crashes, and a third has our tray and the watcher.
use smooth_platform::explorer;
use smooth_platform::tray::{self, Event};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);

const PART: &str = "SMOOTH_EXPLORER_PART";

fn say(what: &str) {
    println!("\n>{what}");
    let _ = std::io::stdout().flush();
}
fn pump() {
    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.as_bool() {
        unsafe { DispatchMessageW(&m) };
    }
}
/// Do this in the thread of the window for every line.
fn for_lines(h: HWND) {
    let to = h.0 as isize;
    std::thread::spawn(move || std::io::stdin().lines().map_while(|l| l.ok()).for_each(|_| _ = unsafe { PostMessageW(Some(HWND(to as _)), WM_APP + 1, WPARAM(0), LPARAM(0)) }));
}
fn window(class: PCWSTR, f: WNDPROC) -> HWND {
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: f, lpszClassName: class, ..Default::default() });
        CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap()
    }
}

/// Explorer, with a taskbar that comes in front of ours when it is told to.
fn taskbar() {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if m == WM_APP + 1 {
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                say("raised");
            }
            DefWindowProcW(h, m, w, l)
        }
    }
    for_lines(window(w!("Shell_TrayWnd"), Some(proc)));
    say("there");
    pump();
}
/// A program with an icon.
fn owner() {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    let h = window(w!("Owner"), Some(proc));
    let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_TIP, ..Default::default() };
    d.szTip[0] = b'x' as u16;
    say(&format!("added {}", unsafe { Shell_NotifyIconW(NIM_ADD, &d) }.as_bool()));
    pump();
}
/// Our tray, and the event the guard waits for. For every line: whose taskbar is the first?
fn ours() {
    let event = unsafe { CreateEventW(None, false, false, None) }.unwrap();
    let e = event.0 as isize;
    std::thread::spawn(move || {
        while unsafe { WaitForSingleObject(HANDLE(e as _), INFINITE) } == WAIT_OBJECT_0 {
            say("explorer");
        }
    });
    explorer::wakes(event);
    tray::start(std::sync::Arc::new(|e| match e {
        Event::Icons(v) => say(&format!("icons {}", v.len())),
        Event::Here => say("here"),
        _ => {}
    }));
    for _ in std::io::stdin().lines().map_while(|l| l.ok()) {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(FindWindowW(w!("Shell_TrayWnd"), None).unwrap(), Some(&mut pid)) };
        say(if pid == std::process::id() { "ours" } else { "theirs" });
    }
}

struct Part(Child, Receiver<String>);
impl Part {
    fn new(exe: PathBuf, part: &str) -> Part {
        let mut c = Command::new(exe).args(["explorer_is_watched", "--nocapture", "--exact"]).env(PART, part).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (tx, rx) = channel();
        let out = BufReader::new(c.stdout.take().unwrap());
        std::thread::spawn(move || out.lines().map_while(|l| l.ok()).filter_map(|l| l.strip_prefix('>').map(String::from)).try_for_each(|l| tx.send(l)));
        Part(c, rx)
    }
    fn tell(&mut self) {
        writeln!(self.0.stdin.as_mut().unwrap()).unwrap();
    }
    fn until(&self, what: &str) -> Duration {
        let (since, mut all) = (Instant::now(), vec![]);
        while all.last().is_none_or(|l| l != what) {
            match self.1.recv_timeout(Duration::from_secs(12).saturating_sub(since.elapsed())) {
                Ok(l) => all.push(l),
                Err(_) => panic!("waited for {what:?}, and heard {all:?}"),
            }
        }
        since.elapsed()
    }
}
impl Drop for Part {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn story() {
    let me = std::env::current_exe().unwrap();
    let explorer = PathBuf::from(std::env::var("SMOOTH_HOME").unwrap()).join("explorer.exe");
    let mut ours = Part::new(me.clone(), "ours");
    ours.until("here");
    // Nobody asks for Explorer every second, and it is heard of all the same.
    let mut first = Part::new(explorer.clone(), "taskbar");
    first.until("there");
    let took = ours.until("explorer");
    assert!(took < Duration::from_secs(4), "{took:?}, as if only the timer had found it");

    // It comes in front, and does not stay there. Far below the half minute of the timer.
    for n in 0..3 {
        first.tell();
        first.until("raised");
        let since = Instant::now();
        loop {
            ours.tell();
            if ours.1.recv_timeout(Duration::from_secs(5)).unwrap() == "ours" {
                break;
            }
            assert!(since.elapsed() < Duration::from_secs(6), "time {n}: Explorer's taskbar stays in front");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    // A program that crashes takes its icon along.
    let owner = Part::new(me, "owner");
    owner.until("added true");
    ours.until("icons 1");
    // The look after a new icon is over by then.
    std::thread::sleep(Duration::from_millis(2500));
    drop(owner);
    let took = ours.until("icons 0");
    assert!(took < Duration::from_secs(1), "{took:?} for an icon that belongs to nobody");

    // Explorer crashes and comes back.
    drop(first);
    let again = Part::new(explorer, "taskbar");
    again.until("there");
    let took = ours.until("explorer");
    assert!(took < Duration::from_secs(4), "{took:?} after a crash");
}

#[test]
fn explorer_is_watched() {
    match std::env::var(PART).as_deref() {
        Ok("taskbar") => return taskbar(),
        Ok("owner") => return owner(),
        Ok("ours") => return ours(),
        Ok(_) => {
            let r = std::panic::catch_unwind(story);
            let text = r.as_ref().err().map(|e| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default());
            let _ = std::fs::write(std::env::var("SMOOTH_EXPLORER_SAYS").unwrap(), text.unwrap_or("well".into()));
            return;
        }
        Err(_) => {}
    }
    let home = std::env::temp_dir().join(format!("buttersmooth-explorer-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::copy(std::env::current_exe().unwrap(), home.join("explorer.exe")).unwrap();
    let says = home.join("says.txt");
    // Those started from here have these as well.
    unsafe {
        std::env::set_var("SMOOTH_HOME", &home);
        std::env::set_var("SMOOTH_EXPLORER_SAYS", &says);
        std::env::set_var(PART, "story");
        let mut name: Vec<u16> = format!("ButterSmoothExplorer{}\0", std::process::id()).encode_utf16().collect();
        let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, GENERIC_ALL.0, std::ptr::null());
        if desk.is_invalid() {
            return;
        }
        let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(name.as_mut_ptr()), ..Default::default() };
        let mut line: Vec<u16> = format!("\"{}\" explorer_is_watched --exact --nocapture\0", std::env::current_exe().unwrap().display()).encode_utf16().collect();
        let mut p = PROCESS_INFORMATION::default();
        CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &info, &mut p).unwrap();
        WaitForSingleObject(p.hProcess, 60_000);
        let _ = TerminateProcess(p.hProcess, 1);
        let _ = (CloseHandle(p.hThread), CloseHandle(p.hProcess), CloseHandle(desk));
    }
    let said = std::fs::read_to_string(&says).unwrap_or("it never came to an end".into());
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(said, "well");
}
