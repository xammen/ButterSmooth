// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Pasting what a program has only promised, on a clipboard of our own: each window station has one, and nobody sees this one.
use smooth_platform::clipboard::{self, Clip};
use smooth_platform::patience;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn CreateWindowStationW(name: PCWSTR, flags: u32, access: u32, security: *const SECURITY_ATTRIBUTES) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetProcessWindowStation(station: HANDLE) -> BOOL);
windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);
windows_core::link!("user32.dll" "system" fn GetProcessWindowStation() -> HANDLE);
windows_core::link!("user32.dll" "system" fn GetOpenClipboardWindow() -> HWND);
windows_core::link!("user32.dll" "system" fn OpenClipboard(owner: HWND) -> BOOL);
windows_core::link!("user32.dll" "system" fn EmptyClipboard() -> BOOL);
windows_core::link!("user32.dll" "system" fn CloseClipboard() -> BOOL);
windows_core::link!("user32.dll" "system" fn SetClipboardData(format: u32, data: HANDLE) -> HANDLE);

const PART: &str = "SMOOTH_CLIPBOARD_PART";
const STATION: &str = "SMOOTH_CLIPBOARD_STATION";
const TEXT: u32 = 13;
const ALL: u32 = 0x1000_0000;

fn say(what: &str) {
    println!("\n>{what}");
    let _ = std::io::stdout().flush();
}
/// Nothing of this process has anything to do with the clipboard of whoever works here, from before it has a window.
fn alone() -> HWND {
    let s = HANDLE(std::env::var(STATION).unwrap().parse::<usize>().unwrap() as _);
    unsafe {
        assert!(SetProcessWindowStation(s).as_bool(), "not on the station: {}", Error::from_thread());
        let d = CreateDesktopW(w!("Paste"), PCWSTR::null(), std::ptr::null(), 0, ALL, std::ptr::null());
        assert!(!d.is_invalid() && SetThreadDesktop(d).as_bool(), "no desktop there: {}", Error::from_thread());
        CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap()
    }
}
/// Copies something and goes on living, or promises it and hangs.
fn copies() {
    let h = alone();
    assert!(clipboard::write(h.0 as isize, Clip::Text("butter".into())).soon());
    say("copied");
    let mut l = String::new();
    std::io::stdin().read_line(&mut l).unwrap();
    unsafe {
        assert!(OpenClipboard(h).as_bool() && EmptyClipboard().as_bool());
        SetClipboardData(TEXT, HANDLE::default());
        assert!(CloseClipboard().as_bool());
    }
    say("promised");
    std::thread::sleep(Duration::from_secs(60));
}
/// Pastes each time it is told to, or copies something.
fn pastes() {
    let h = alone().0 as isize;
    say("here");
    let mut on_its_way = None;
    for l in std::io::stdin().lines().map_while(|l| l.ok()) {
        let got = match l.as_str() {
            "copy" => {
                let since = Instant::now();
                assert!(clipboard::write(h, Clip::Text("not this".into())).soon());
                on_its_way = Some(clipboard::write(h, Clip::Text("butter".into())));
                // The other program is told, and has not answered yet.
                say(if since.elapsed() < Duration::from_secs(1) && on_its_way.as_ref().unwrap().done().is_none() { "at once" } else { "late" });
                continue;
            }
            "wait" => {
                say(if on_its_way.take().unwrap().wait() { "copied" } else { "failed" });
                continue;
            }
            // What is there now is our own, and our own window is told.
            "copy again" => {
                let since = Instant::now();
                let done = (0..20).all(|_| clipboard::write(h, Clip::Text("butter".into())).soon());
                say(if done && since.elapsed() < Duration::from_secs(1) { "copied" } else { "late" });
                continue;
            }
            how => {
                let how = how.to_string();
                let read = move || match how.as_str() {
                    "text" => clipboard::read_text(h),
                    "any" => clipboard::read(h).map(|c| if let Clip::Text(t) = c { t } else { String::new() }),
                    _ => clipboard::paste_password(h),
                };
                // As the interface asks. What a program does not hand over in time is no reason to stand still.
                let since = Instant::now();
                let got = patience::ask_or("paste", Duration::from_millis(400), read, (), |_, _| ());
                assert!(since.elapsed() < Duration::from_secs(2), "stood still for {:?}", since.elapsed());
                got.and_then(|g| g.0)
            }
        };
        // Never what it is, should it ever be somebody's own.
        say(got.map_or("nothing", |t| if t == "butter" { "butter" } else { "something else" }));
    }
}

struct Part(Child, Receiver<String>);
impl Part {
    fn new(part: &str, station: &str) -> Part {
        let mut c = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_promise_of_a_program_that_hangs_is_not_waited_for", "--nocapture"])
            .envs([(PART, part), (STATION, station)])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, rx) = channel();
        let out = BufReader::new(c.stdout.take().unwrap());
        std::thread::spawn(move || out.lines().map_while(|l| l.ok()).filter_map(|l| l.strip_prefix('>').map(String::from)).for_each(|l| _ = tx.send(l)));
        Part(c, rx)
    }
    fn tell(&mut self, what: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{what}").unwrap();
    }
    fn says(&self, what: &str) {
        assert_eq!(self.1.recv_timeout(Duration::from_secs(10)).as_deref(), Ok(what));
    }
}
impl Drop for Part {
    fn drop(&mut self) {
        let _ = (self.0.kill(), self.0.wait());
    }
}

#[test]
fn a_promise_of_a_program_that_hangs_is_not_waited_for() {
    match std::env::var(PART).as_deref() {
        Ok("copies") => return copies(),
        Ok("pastes") => return pastes(),
        _ => {}
    }
    // One without a name is the same one for everybody who is signed in here: whoever else runs this test has to be done with it.
    // Windows lets go of the turn when this process ends.
    let turn = unsafe { CreateMutexW(None, false, w!("ButterSmoothClipboardTest")) }.unwrap();
    let mine = unsafe { WaitForSingleObject(turn, 120_000) };
    assert!(mine == WAIT_OBJECT_0 || mine == WAIT_ABANDONED, "somebody else has had it for two minutes");
    // Without a name, which only an administrator may give, so the parts inherit it.
    let inherit = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    let station = unsafe { CreateWindowStationW(PCWSTR::null(), 0, ALL, &inherit) };
    assert!(!station.is_invalid(), "no station of our own: {}", Error::from_thread());
    // Whoever does not know of taking turns may still have it open.
    unsafe {
        let before = GetProcessWindowStation();
        assert!(SetProcessWindowStation(station).as_bool());
        for _ in 0..600 {
            if GetOpenClipboardWindow().is_invalid() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(SetProcessWindowStation(before).as_bool());
    }
    let station = (station.0 as usize).to_string();
    let mut copies = Part::new("copies", &station);
    copies.says("copied");
    let mut pastes = Part::new("pastes", &station);
    pastes.says("here");
    for how in ["text", "any", "password"] {
        pastes.tell(how);
        pastes.says("butter");
    }
    copies.tell("promise");
    copies.says("promised");
    for how in ["text", "any", "password"] {
        pastes.tell(how);
        pastes.says("nothing");
    }
    // Windows tells it that what it has copied goes, and waits for it.
    pastes.tell("copy");
    pastes.says("at once");
    pastes.tell("wait");
    pastes.says("copied");
    pastes.tell("text");
    pastes.says("butter");
    pastes.tell("copy again");
    pastes.says("copied");
    drop((copies, pastes));
}
