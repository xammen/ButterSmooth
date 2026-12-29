//! The icons of the notification area go from one copy of the program to the next, on a desktop of its own where nobody sees it
//! and where Explorer has no taskbar. Three programs take part: two copies with nothing but their tray, and one with two icons.
use smooth_platform::tray::{self, Event};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);

const PART: &str = "SMOOTH_TRAY_PART";

fn say(what: &str) {
    println!("\n>{what}");
    let _ = std::io::stdout().flush();
}
fn lines() -> impl Iterator<Item = String> {
    std::io::stdin().lines().map_while(|l| l.ok())
}

/// A copy of the program.
fn copy() {
    tray::start(std::sync::Arc::new(|e| match e {
        Event::Icons(v) => say(&format!("icons {}", v.iter().map(|i| format!("{}={}{}", i.uid, i.tip, if i.image.is_some() { "*" } else { "" })).collect::<Vec<_>>().join(","))),
        Event::Here => say("here"),
        _ => {}
    }));
    for l in lines() {
        if l == "stop" {
            tray::stop();
            say("stopped");
        }
    }
}

thread_local!(static TIPS: RefCell<[&'static str; 2]> = const { RefCell::new(["one", "two"]) });
fn icon(h: HWND, n: usize, what: NOTIFY_ICON_MESSAGE) -> bool {
    let tip = TIPS.with_borrow(|t| t[n]);
    let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: n as u32 + 1, uFlags: NIF_TIP | NIF_ICON | NIF_MESSAGE, uCallbackMessage: WM_APP, ..Default::default() };
    d.hIcon = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap();
    d.szTip.iter_mut().zip(tip.encode_utf16()).for_each(|(a, b)| *a = b);
    unsafe { Shell_NotifyIconW(what, &d) }.as_bool()
}
/// The program with the icons. It gives them again when it is asked to, as all do.
fn owner() {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if m == RegisterWindowMessageW(w!("TaskbarCreated")) {
                say("asked");
                (0..2).for_each(|n| _ = icon(h, n, NIM_ADD));
            }
            if m == WM_APP + 1 {
                TIPS.with_borrow_mut(|t| t[0] = "other");
                say(&format!("changed {}", icon(h, 0, NIM_MODIFY)));
            }
            DefWindowProcW(h, m, w, l)
        }
    }
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("Owner"), ..Default::default() });
        let h = CreateWindowExW(Default::default(), w!("Owner"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
        say(&format!("added {}", (0..2).all(|n| icon(h, n, NIM_ADD))));
        let to = h.0 as isize;
        std::thread::spawn(move || {
            for _ in lines() {
                let _ = PostMessageW(Some(HWND(to as _)), WM_APP + 1, WPARAM(0), LPARAM(0));
            }
        });
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

struct Part(Child, Receiver<String>);
impl Part {
    fn new(part: &str) -> Part {
        let mut c = Command::new(std::env::current_exe().unwrap()).args(["the_icons", "--nocapture", "--exact"]).env(PART, part).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (tx, rx) = channel();
        let out = BufReader::new(c.stdout.take().unwrap());
        std::thread::spawn(move || out.lines().map_while(|l| l.ok()).filter_map(|l| l.strip_prefix('>').map(String::from)).try_for_each(|l| tx.send(l)));
        Part(c, rx)
    }
    fn tell(&mut self, what: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{what}").unwrap();
    }
    /// What it said up to and with this.
    fn until(&self, what: &str) -> Vec<String> {
        let (since, mut all) = (Instant::now(), vec![]);
        while all.last().is_none_or(|l| l != what) {
            match self.1.recv_timeout(Duration::from_secs(6).saturating_sub(since.elapsed())) {
                Ok(l) => all.push(l),
                Err(_) => panic!("waited for {what:?}, and heard {all:?}"),
            }
        }
        all
    }
    fn said(&self) -> Vec<String> {
        std::thread::sleep(Duration::from_millis(300));
        self.1.try_iter().collect()
    }
}
impl Drop for Part {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn story() {
    let mut first = Part::new("copy");
    first.until("here");
    let mut owner = Part::new("owner");
    owner.until("added true");
    first.until("icons 1=one*,2=two*");
    owner.said();

    // The next copy has all of it, and nobody is asked for anything.
    let mut second = Part::new("copy");
    assert_eq!(second.until("here"), ["icons 1=one*,2=two*", "here"]);
    owner.tell("change");
    owner.until("changed true");
    second.until("icons 1=other*,2=two*");
    assert!(first.said().is_empty(), "that was not for the first one");
    assert!(owner.said().is_empty(), "and nobody was asked");

    // It dies before the first one has gone. That one takes everything back, and asks to be sure.
    second.0.kill().unwrap();
    owner.until("asked");
    first.until("icons 1=other*,2=two*");

    // Another try, and this time all goes well.
    let third = Part::new("copy");
    assert_eq!(third.until("here"), ["icons 1=other*,2=two*", "here"]);
    first.tell("stop");
    first.until("stopped");
    owner.said();
    drop(first);
    owner.tell("change");
    owner.until("changed true");
    assert!(owner.said().is_empty());
}

#[test]
fn the_icons() {
    match std::env::var(PART).as_deref() {
        Ok("copy") => return copy(),
        Ok("owner") => return owner(),
        Ok(_) => {
            let r = std::panic::catch_unwind(story);
            let text = r.as_ref().err().map(|e| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default());
            let _ = std::fs::write(std::env::var("SMOOTH_TRAY_SAYS").unwrap(), text.unwrap_or("well".into()));
            return;
        }
        Err(_) => {}
    }
    let home = std::env::temp_dir().join(format!("buttersmooth-tray-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let says = home.join("says.txt");
    // Those started from here have these as well.
    unsafe {
        std::env::set_var("SMOOTH_HOME", &home);
        std::env::set_var("SMOOTH_TRAY_SAYS", &says);
        std::env::set_var(PART, "story");
        let mut name: Vec<u16> = format!("ButterSmoothTray{}\0", std::process::id()).encode_utf16().collect();
        let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, GENERIC_ALL.0, std::ptr::null());
        if desk.is_invalid() {
            return;
        }
        let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(name.as_mut_ptr()), ..Default::default() };
        let mut line: Vec<u16> = format!("\"{}\" the_icons --exact --nocapture\0", std::env::current_exe().unwrap().display()).encode_utf16().collect();
        let mut p = PROCESS_INFORMATION::default();
        CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &info, &mut p).unwrap();
        WaitForSingleObject(p.hProcess, 40_000);
        let _ = TerminateProcess(p.hProcess, 1);
        let _ = (CloseHandle(p.hThread), CloseHandle(p.hProcess), CloseHandle(desk));
    }
    let said = std::fs::read_to_string(&says).unwrap_or("it never came to an end".into());
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(said, "well");
}
