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
                // As the interface asks. What a program does not hand over in time is no reason to stand still. Where it does, only what it hands
                // over counts, however busy this computer is.
                let (how, time) = match how.split_once(' ') {
                    Some((how, _)) => (how.to_string(), Duration::from_millis(400)),
                    None => (how.to_string(), Duration::from_secs(8)),
                };
                let read = move || match how.as_str() {
                    "text" => clipboard::read_text(h),
                    "any" => clipboard::read(h).map(|c| if let Clip::Text(t) = c { t } else { String::new() }),
                    _ => clipboard::paste_password(h),
                };
                let since = Instant::now();
                let got = patience::ask_or("paste", time, read, (), |_, _| ());
                assert!(since.elapsed() < time + Duration::from_millis(1600), "stood still for {:?}", since.elapsed());
                let Some(got) = got else {
                    say("no answer");
                    continue;
                };
                got.0
            }
        };
        // Never what it is, should it ever be somebody's own.
        say(got.map_or("nothing", |t| if t == "butter" { "butter" } else { "something else" }));
    }
}

struct Part(Child, Receiver<String>);
impl Part {
    fn new(part: &str, station: &str) -> Part {
        Part::of("a_promise_of_a_program_that_hangs_is_not_waited_for", part, station)
    }
    fn of(test: &str, part: &str, station: &str) -> Part {
        let mut c = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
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
    #[track_caller]
    fn ask(&mut self, what: &str, answer: &str) {
        self.tell(what);
        self.says(answer);
    }
    #[track_caller]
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
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let station = station();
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
        pastes.tell(&format!("{how} now"));
        pastes.says("no answer");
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
/// They have one station between them.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// A window station of our own, by its handle, which the parts inherit. Nobody else has it until this test is over.
fn station() -> String {
    // One without a name is the same one for everybody who is signed in here: whoever else runs this test has to be done with it.
    // The turn belongs to this thread, and Windows lets go of it when the test is over: so each test takes its own.
    let turn = unsafe { CreateMutexW(None, false, w!("ButterSmoothClipboardTest")) }.unwrap();
    let mine = unsafe { WaitForSingleObject(turn, 180_000) };
    assert!(mine == WAIT_OBJECT_0 || mine == WAIT_ABANDONED, "somebody else has had it for three minutes");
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
    (station.0 as usize).to_string()
}

/// What somebody has copied, in many ways at once; and whether it is there.
fn keeps() {
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    let h = alone();
    let own = |name| unsafe { RegisterClipboardFormatW(name) };
    let utf16 = |s: &str| s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let mut files = vec![0u8; 20];
    (files[0], files[16]) = (20, 1);
    files.extend(utf16("C:\\one.txt\0C:\\two.txt\0"));
    let mut dib = vec![0u8; 40 + 16];
    (dib[0], dib[4], dib[8], dib[12], dib[14]) = (40, 2, 2, 1, 32);
    dib[40..].copy_from_slice(&[9; 16]);
    let full: Vec<(u32, Vec<u8>)> = vec![
        (TEXT, utf16("what somebody has copied")),
        (own(w!("HTML Format")), b"Version:0.9 <b>what</b>\0".to_vec()),
        (own(w!("Rich Text Format")), b"{\\rtf1 what}\0".to_vec()),
        (8, dib),
        (own(w!("PNG")), vec![0x89, 1, 2, 3]),
        (15, files),
        (own(w!("Preferred DropEffect")), vec![2, 0, 0, 0]),
        (own(w!("Something of its own")), (0..200u8).collect()),
        (own(w!("ExcludeClipboardContentFromMonitorProcessing")), vec![0, 0, 0, 0]),
    ];
    say("here");
    let mut now: Vec<(u32, Vec<u8>)> = vec![];
    for l in answering() {
        match &*l {
            "nap" => {
                say("asleep");
                std::thread::sleep(Duration::from_millis(2500));
                say("awake");
            }
            "check" => {
                let is = unsafe {
                    while !OpenClipboard(h).as_bool() {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    let is = now.iter().all(|(f, b)| read(*f).is_some_and(|r| r.starts_with(b))) && (!now.is_empty() || read(TEXT).is_none());
                    let _ = CloseClipboard();
                    is
                };
                say(if is { "all there" } else { "something is missing" });
            }
            what => {
                now = match what {
                    "full" => full.clone(),
                    "another" => vec![(TEXT, utf16("something new"))],
                    // A handle only its program knows.
                    "own" => vec![(TEXT, utf16("with a handle")), (0x201, vec![1; 4])],
                    _ => vec![],
                };
                unsafe {
                    while !OpenClipboard(h).as_bool() {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    assert!(EmptyClipboard().as_bool());
                    now.iter().for_each(|(f, b)| _ = SetClipboardData(*f, memory(b)));
                    assert!(CloseClipboard().as_bool());
                }
                say("copied");
            }
        }
    }
}
/// What is told, and until then its window answers as any other does.
fn answering() -> impl Iterator<Item = String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || std::io::stdin().lines().map_while(|l| l.ok()).for_each(|l| _ = tx.send(l)));
    std::iter::from_fn(move || loop {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&m) };
        }
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(l) => return Some(l),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return None,
        }
    })
}
unsafe fn memory(b: &[u8]) -> HANDLE {
    use windows::Win32::System::Memory::*;
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, b.len()).unwrap();
        std::ptr::copy_nonoverlapping(b.as_ptr(), GlobalLock(g) as *mut u8, b.len());
        let _ = GlobalUnlock(g);
        HANDLE(g.0)
    }
}
unsafe fn read(f: u32) -> Option<Vec<u8>> {
    use windows::Win32::System::DataExchange::GetClipboardData;
    use windows::Win32::System::Memory::*;
    unsafe {
        let g = HGLOBAL(GetClipboardData(f).ok()?.0);
        let p = GlobalLock(g) as *const u8;
        let v = (!p.is_null()).then(|| std::slice::from_raw_parts(p, GlobalSize(g)).to_vec());
        let _ = GlobalUnlock(g);
        v
    }
}
/// Where Ctrl+V arrives, after everything else that waits.
const KEYS: u32 = WM_APP + 1;
/// Dictates: `lend <process> <window>` promises it, `press` waits until that has taken it, and `keys` tells the window to paste.
fn lends() {
    use smooth_platform::clipboard::lend::{self, Lent, Taken, Whom};
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    alone();
    say("here");
    let (mut lent, mut to) = (None, 0);
    for l in std::io::stdin().lines().map_while(|l| l.ok()) {
        let mut words = l.split(' ');
        match words.next().unwrap() {
            "lend" => {
                let mut n = || words.next().unwrap().parse::<isize>().unwrap();
                let pids = vec![n() as u32];
                to = n();
                lent = Lent::new("butter", Whom { pids, window: to, tells: true });
                say(if lent.is_some() { "ready" } else { "not touched" });
            }
            how @ ("press" | "keys" | "cancel") => {
                let stop = AtomicBool::new(false);
                let press = || {
                    if how == "press" {
                        say("pressed");
                    } else {
                        unsafe { PostMessageW(Some(HWND(to as _)), KEYS, WPARAM(0), LPARAM(0)) }.unwrap();
                        stop.store(how == "cancel", SeqCst);
                    }
                    true
                };
                say(match lent.take().unwrap().give(press, &stop) {
                    Taken::Whole => "taken",
                    Taken::Nothing => "not taken",
                    Taken::Open => "open",
                    Taken::CalledBack => "called back",
                });
            }
            what => {
                if what == "drop" {
                    lent = None;
                }
                lend::all_back(Duration::from_secs(5));
                say("back");
            }
        }
    }
}
/// Somebody else may have it for a moment.
unsafe fn opens(h: HWND) -> bool {
    (0..200).any(|_| {
        let done = unsafe { OpenClipboard(h) }.as_bool();
        if !done {
            std::thread::sleep(Duration::from_millis(5));
        }
        done
    })
}
/// An editor with a window that does one thing after the other.
fn edits() {
    let h = alone();
    say("here");
    let (tx, rx) = channel();
    std::thread::spawn(move || std::io::stdin().lines().map_while(|l| l.ok()).for_each(|l| _ = tx.send(l)));
    let (mut deaf, mut got) = (false, vec![]);
    loop {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            if m.message == KEYS && !deaf {
                got.push(unsafe {
                    if !opens(h) {
                        "shut"
                    } else {
                        let t = read(TEXT);
                        let _ = CloseClipboard();
                        let butter: Vec<u8> = "butter\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
                        t.map_or("nothing", |t| if t.starts_with(&butter) { "butter" } else { "something else" })
                    }
                });
            }
            unsafe { DispatchMessageW(&m) };
        }
        let l = match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(l) => l,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => return,
        };
        let ms = || Duration::from_millis(l.split(' ').nth(1).unwrap().parse().unwrap());
        match l.split(' ').next().unwrap() {
            "who" => say(&(h.0 as isize).to_string()),
            "stall" => {
                say("stalled");
                std::thread::sleep(ms());
                say("awake");
            }
            "hold" => unsafe {
                assert!(opens(h));
                say("held");
                std::thread::sleep(ms());
                assert!(CloseClipboard().as_bool());
                say("let go");
            },
            // Somebody asks for it in a moment when nothing can be put there.
            "wrong" => unsafe {
                let lends = windows::Win32::System::DataExchange::GetClipboardOwner().unwrap();
                SendMessageW(lends, WM_RENDERFORMAT, Some(WPARAM(TEXT as usize)), None);
                say("asked");
            },
            "deaf" => {
                deaf = !deaf;
                say("so be it");
            }
            _ => say(&if got.is_empty() { "none".into() } else { std::mem::take(&mut got).join(", ") }),
        }
    }
}
/// The parts of a test, and what the bar is told to lend the editor something.
fn parts<const N: usize>(test: &str, all: [&str; N]) -> [Part; N] {
    let station = station();
    all.map(|p| {
        let part = Part::of(test, p, &station);
        part.says("here");
        part
    })
}
fn lend_to(editor: &mut Part) -> String {
    editor.tell("who");
    format!("lend {} {}", editor.0.id(), editor.1.recv_timeout(Duration::from_secs(10)).unwrap())
}
#[test]
fn keys_that_wait_in_a_program_that_stalls_never_find_what_was_there_before() {
    match std::env::var(PART).as_deref() {
        Ok("keeps") => return keeps(),
        Ok("lends") => return lends(),
        Ok("edits") => return edits(),
        _ => {}
    }
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let [mut user, mut bar, mut editor] = parts("keys_that_wait_in_a_program_that_stalls_never_find_what_was_there_before", ["keeps", "lends", "edits"]);
    let lend = lend_to(&mut editor);
    user.ask("full", "copied");
    // Nobody says that it is not there, so nobody types it. When the program wakes up it gets the text, and once.
    bar.ask(&lend, "ready");
    editor.ask("stall 6500", "stalled");
    bar.ask("keys", "open");
    // A second one would be pasted by the keys of the first.
    bar.ask(&lend, "not touched");
    editor.says("awake");
    editor.ask("pasted", "butter");
    bar.ask("leave", "back");
    user.ask("check", "all there");
    // Called back: then it gets nothing, and not what was there before either.
    bar.ask(&lend, "ready");
    editor.ask("stall 3000", "stalled");
    bar.ask("cancel", "called back");
    editor.says("awake");
    editor.ask("pasted", "nothing");
    bar.ask("leave", "back");
    user.ask("check", "all there");
    // It has seen the keys and doesn't care for them: that is certain, and then it can be typed.
    editor.ask("deaf", "so be it");
    bar.ask(&lend, "ready");
    bar.ask("keys", "not taken");
    // It asks and gets nothing, as somebody else has the clipboard: then it isn't taken.
    bar.ask("leave", "back");
    bar.ask(&lend, "ready");
    bar.ask("press", "pressed");
    editor.ask("wrong", "asked");
    bar.says("not taken");
    bar.ask("leave", "back");
    user.ask("check", "all there");
}
#[test]
fn nobody_keeps_the_clipboard_for_long_and_it_comes_back_however_late() {
    match std::env::var(PART).as_deref() {
        Ok("keeps") => return keeps(),
        Ok("lends") => return lends(),
        Ok("edits") => return edits(),
        _ => {}
    }
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let [mut user, mut bar, mut editor, mut other] = parts("nobody_keeps_the_clipboard_for_long_and_it_comes_back_however_late", ["keeps", "lends", "edits", "edits"]);
    let lend = lend_to(&mut editor);
    user.ask("full", "copied");
    // Another program has it open for longer than anybody waits.
    bar.ask(&lend, "ready");
    bar.ask("keys", "taken");
    other.ask("hold 11500", "held");
    editor.ask("pasted", "butter");
    std::thread::sleep(Duration::from_secs(3));
    other.says("let go");
    std::thread::sleep(Duration::from_millis(600));
    user.ask("check", "all there");
    // It was promised, and whoever wanted to press the keys is held up, or the program ends.
    bar.ask(&lend, "ready");
    bar.ask("leave", "back");
    user.ask("check", "all there");
    bar.ask("drop", "back");
    bar.ask(&lend, "ready");
    std::thread::sleep(Duration::from_millis(1600));
    user.ask("check", "all there");
    bar.ask("keys", "not taken");
    editor.ask("pasted", "none");
    // Whoever has copied it does not answer, and Windows would wait for them with the clipboard open.
    user.ask("full", "copied");
    user.ask("nap", "asleep");
    let since = Instant::now();
    bar.ask(&lend, "not touched");
    assert!(since.elapsed() < Duration::from_secs(1), "{:?}", since.elapsed());
    user.says("awake");
    user.ask("check", "all there");
}
#[test]
fn a_text_is_lent_and_what_was_there_comes_back() {
    match std::env::var(PART).as_deref() {
        Ok("keeps") => return keeps(),
        Ok("lends") => return lends(),
        Ok("pastes") => return pastes(),
        _ => {}
    }
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let station = station();
    let part = |p| {
        let part = Part::of("a_text_is_lent_and_what_was_there_comes_back", p, &station);
        part.says("here");
        part
    };
    let (mut user, mut bar, mut editor, mut manager) = (part("keeps"), part("lends"), part("pastes"), part("pastes"));
    let lend = format!("lend {} 0", editor.0.id());
    for what in ["full", "nothing"] {
        user.ask(what, "copied");
        bar.ask(&lend, "ready");
        // Before the keys are pressed nobody gets it, and somebody who only collects never does.
        editor.ask("password", "nothing");
        manager.ask("password", "nothing");
        bar.ask("press", "pressed");
        manager.ask("password", "nothing");
        editor.ask("password", "butter");
        bar.says("taken");
        // An editor may look twice.
        editor.ask("password", "butter");
        bar.ask("leave", "back");
        user.ask("check", "all there");
    }
    // Nobody asks for it: whoever comes too late gets nothing, as it is typed by then.
    user.ask("full", "copied");
    bar.ask(&lend, "ready");
    bar.ask("press", "pressed");
    bar.says("not taken");
    editor.ask("password", "nothing");
    bar.ask("leave", "back");
    user.ask("check", "all there");
    // It was never pressed.
    bar.ask(&lend, "ready");
    bar.ask("drop", "back");
    user.ask("check", "all there");
    // Somebody copies something in the meantime: that stays.
    bar.ask(&lend, "ready");
    bar.ask("press", "pressed");
    editor.ask("password", "butter");
    bar.says("taken");
    user.ask("another", "copied");
    bar.ask("leave", "back");
    user.ask("check", "all there");
    // What could not be put back is not taken away.
    user.ask("own", "copied");
    bar.ask(&lend, "not touched");
    user.ask("check", "all there");
}
