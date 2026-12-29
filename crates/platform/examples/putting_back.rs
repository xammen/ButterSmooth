//! Puts windows back for real, but only its own: copies of itself with different habits, on a desktop nobody sees.
//! `cargo run -p smooth-platform --example putting_back`
use smooth_core::places::{area, fit_all, Place, Stands};
use smooth_core::putback::{Do, Open, Putting};
use smooth_core::resume::{words, Noted};
use smooth_platform::places;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn GetThreadDesktop(thread: u32) -> HANDLE);
windows_core::link!("user32.dll" "system" fn GetUserObjectInformationW(object: HANDLE, what: i32, into: *mut u16, size: u32, needed: *mut u32) -> BOOL);

const DESK: &str = "ButterSmoothPuttingBack";
/// Each is a program of its own: a copy with that name.
const HABITS: [&str; 8] = ["plain", "splash", "late", "hands", "large", "small", "pair", "refuses"];

fn habit() -> String {
    std::env::current_exe().ok().and_then(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).unwrap_or_default()
}
/// The desktop this thread is on.
fn desk() -> String {
    let mut name = [0u16; 64];
    unsafe {
        /// What it is called.
        const NAME: i32 = 2;
        let mut n = 0;
        let _ = GetUserObjectInformationW(GetThreadDesktop(GetCurrentThreadId()), NAME, name.as_mut_ptr(), 128, &mut n);
    }
    String::from_utf16_lossy(&name).trim_end_matches('\0').into()
}

extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match (m, habit().as_str()) {
            (WM_TIMER, "splash") => {
                let _ = KillTimer(Some(h), 1);
                window("Splash main", WS_OVERLAPPEDWINDOW, 300, 300);
                let _ = DestroyWindow(h);
            }
            // As programs do that remember their place themselves, and only look it up once they are there.
            (WM_TIMER, "late") => {
                let _ = KillTimer(Some(h), 1);
                let _ = SetWindowPos(h, None, 77, 88, 520, 360, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
unsafe fn window(title: &str, style: WINDOW_STYLE, x: i32, y: i32) -> HWND {
    CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_APPWINDOW, w!("Habit"), &HSTRING::from(title), style | WS_VISIBLE, x, y, 640, 420, None, None, None, None).unwrap()
}
fn behave() {
    // Nothing of this is ever to be seen, and nothing is left over.
    if desk() != DESK {
        std::process::exit(7);
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(50));
        std::process::exit(9);
    });
    let habit = habit();
    match habit.as_str() {
        "refuses" => return,
        "hands" if std::env::args().len() == 1 => {
            let _ = Command::new(std::env::current_exe().unwrap()).arg("on").spawn();
            return;
        }
        _ => {}
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: w!("Habit"), ..Default::default() });
        std::thread::sleep(Duration::from_millis(250));
        match habit.as_str() {
            "splash" => _ = SetTimer(Some(window("Splash", WS_POPUP, 500, 400)), 1, 900, None),
            "late" => _ = SetTimer(Some(window("Late", WS_OVERLAPPEDWINDOW, 200, 200)), 1, 700, None),
            "pair" => {
                window("Pair letters", WS_OVERLAPPEDWINDOW, 100, 100);
                window("Pair numbers", WS_OVERLAPPEDWINDOW, 100, 100);
            }
            h => _ = window(h, WS_OVERLAPPEDWINDOW, 100, 100),
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

/// The windows on this desktop, front to back, and whose they are.
fn open(all: &[smooth_core::places::Screen]) -> Vec<Open> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let mut class = [0u16; 16];
        let n = GetClassNameW(h, &mut class) as usize;
        if IsWindowVisible(h).as_bool() && String::from_utf16_lossy(&class[..n]) == "Habit" {
            (*(l.0 as *mut Vec<HWND>)).push(h);
        }
        true.into()
    }
    let mut found: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut _ as _));
    }
    let one = |h: HWND| {
        let look = places::look(h.0 as isize, all)?;
        Some(Open { hwnd: h.0 as isize, app: program(h)?.1, words: words(&smooth_platform::wins::title(h.0 as isize)), folder: None, fixed: look.fixed, goal: look.goal, held: false })
    };
    found.into_iter().filter_map(one).collect()
}
fn program(h: HWND) -> Option<(u32, String)> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut name, mut n) = ([0u16; 512], 512);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        ok.then(|| (pid, String::from_utf16_lossy(&name[..n as usize])))
    }
}

fn direct(dir: &Path) {
    assert_eq!(desk(), DESK, "this must never happen in front of anybody");
    let all = places::screens();
    println!("{} screens: {}", all.len(), all.iter().map(|s| format!("{}x{} at {},{} x{}", s.all.w, s.all.h, s.all.x, s.all.y, s.scale)).collect::<Vec<_>>().join("; "));
    let last = all.len() - 1;
    let path = |name: &str| dir.join(format!("{name}.exe")).to_string_lossy().into_owned();
    let noted = |name: &str, title: &str, screen: usize, stands| Noted {
        app: path(name),
        name: name.into(),
        exe: path(name),
        words: words(title),
        place: Some(Place { screen, at: area(113, 97, 803, 611), stands, ..Default::default() }),
        ..Default::default()
    };
    let list = vec![
        noted("plain", "plain", 0, Stands::Normal),
        noted("splash", "Splash main", last, Stands::Normal),
        noted("late", "Late", last.min(1), Stands::Normal),
        noted("hands", "hands", 0, Stands::Normal),
        noted("large", "large", last, Stands::Maximised),
        noted("small", "small", 0, Stands::Minimised),
        Noted { place: Some(Place { screen: 0, at: area(900, 200, 700, 500), ..Default::default() }), ..noted("pair", "Pair numbers", 0, Stands::Normal) },
        noted("pair", "Pair letters", last, Stands::Normal),
        noted("refuses", "refuses", 0, Stands::Normal),
        noted("gone", "gone", 0, Stands::Normal),
    ];
    let at: Vec<_> = list.iter().map(|w| w.place).collect();
    let goals = fit_all(&at, &all, &all);
    let mut put = Putting::new(list.clone(), goals.clone(), &open(&all));
    let (began, mut moves, mut said) = (Instant::now(), 0, String::new());
    let (tell, told) = std::sync::mpsc::channel();
    while put.busy() && began.elapsed() < Duration::from_secs(55) {
        told.try_iter().for_each(|(i, why)| put.failed(i, why));
        for d in put.step(began.elapsed().as_secs_f32(), &open(&all)) {
            match d {
                Do::Start(i) => {
                    let (n, tell) = (put.noted()[i].clone(), tell.clone());
                    std::thread::spawn(move || {
                        if let Err(why) = places::start(&n) {
                            let _ = tell.send((i, why));
                        }
                    });
                }
                Do::Put(h, g) => {
                    moves += 1;
                    places::put(h, &g, &all);
                }
            }
        }
        let p = put.progress();
        let now = format!("{} of {}, opening {:?}", p.done, p.of, p.opening.and_then(|n| put.apps().nth(n)).map(|n| n.name.clone()));
        if now != said {
            println!("{:5.2} s  {now}", began.elapsed().as_secs_f32());
            said = now;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    println!("{:5.2} s  {:?}, {moves} moves", began.elapsed().as_secs_f32(), put.end());
    let mut wrong = 0;
    for (i, n) in list.iter().enumerate() {
        let is = put.window(i).and_then(|h| places::look(h, &all));
        let goal = goals[i].unwrap();
        let ok = match (&is, n.name.as_str()) {
            (None, "refuses" | "gone") => true,
            (Some(l), _) => {
                l.goal.stands == goal.stands
                    && l.goal.screen == goal.screen
                    && (l.goal.at == goal.at || goal.stands != Stands::Normal)
                    && put.window(i).is_some_and(|h| words(&smooth_platform::wins::title(h)) == n.words)
            }
            _ => false,
        };
        wrong += !ok as i32;
        println!("{} {:8} {:?}", if ok { "ok   " } else { "WRONG" }, n.name, is.map(|l| l.goal).unwrap_or(goal));
        if let Some(h) = put.window(i) {
            // Only what this has started.
            if let Some((pid, exe)) = program(HWND(h as _)) {
                if Path::new(&exe).starts_with(dir) {
                    unsafe {
                        if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                            let _ = TerminateProcess(p, 0);
                            let _ = CloseHandle(p);
                        }
                    }
                }
            }
        }
    }
    std::process::exit(wrong);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if HABITS.contains(&habit().as_str()) {
        return behave();
    }
    if args.get(1).is_some_and(|a| a == "direct") {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        return direct(&PathBuf::from(&args[2]));
    }
    // The desktop goes when the last program on it has ended.
    let me = std::env::current_exe().unwrap();
    let dir = me.with_file_name("putting_back_habits");
    std::fs::create_dir_all(&dir).unwrap();
    for h in HABITS {
        std::fs::copy(&me, dir.join(format!("{h}.exe"))).unwrap();
    }
    let name = HSTRING::from(DESK);
    let code = unsafe {
        let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, GENERIC_ALL.0, std::ptr::null());
        assert!(!desk.is_invalid());
        let mut desk: Vec<u16> = DESK.encode_utf16().chain([0]).collect();
        let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desk.as_mut_ptr()), ..Default::default() };
        let mut line: Vec<u16> = format!("\"{}\" direct \"{}\"", me.display(), dir.display()).encode_utf16().chain([0]).collect();
        let mut p = PROCESS_INFORMATION::default();
        CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, true, Default::default(), None, None, &info, &mut p).unwrap();
        WaitForSingleObject(p.hProcess, 60_000);
        let mut code = 0;
        GetExitCodeProcess(p.hProcess, &mut code).unwrap();
        code
    };
    std::thread::sleep(Duration::from_millis(300));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "windows that are not where they belong");
}
