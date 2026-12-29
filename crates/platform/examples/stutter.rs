//! What makes the pointer stutter while the bar starts? Watches for some seconds and names every gap. It only reads: no input
//! is sent, nothing is hooked into other programs, no titles and no keys are written down.
//!
//! `stutter [seconds=20] [out=file] [of=ButterSmooth] [still] [hooks] [-- command to run after three seconds]`
//!
//! Move the mouse in circles all the time. What is watched, each on a thread of its own:
//! - every report of the mouse (raw input) and where the pointer is by then: a pause between two reports of a hand that moves
//!   before and after it is a stutter, for certain if the reports held back arrive all at once;
//! - with `hooks`, and only then, how long other programs that listen to every step of the mouse have the pointer wait;
//!   that also gives every single step of the mouse, and so the best answer there is. Not beside a game or something against cheating;
//! - the clock of the compositor and the frames it made. A dot of 2 x 2 pixels in the corner of the main screen changes all the
//!   time so that there is a frame to make; `still` goes without;
//! - how long the lock is kept that all windows of the session share, and the pointer with them;
//! - how late ordinary threads wake up, which is what every other program feels;
//! - processor time by program, and for the threads of `of` how long each runs without a break;
//! - the room for windows on each screen, taskbars of Windows in sight, windows that got another size, and broadcasts.
use smooth_platform::util::{self, id};
use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("ntdll.dll" "system" fn NtQuerySystemInformation(class: i32, into: *mut u8, size: u32, needed: *mut u32) -> i32);
windows_core::link!("kernel32.dll" "system" fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> BOOL);
windows_core::link!("kernel32.dll" "system" fn QueryPerformanceCounter(count: *mut i64) -> BOOL);
windows_core::link!("kernel32.dll" "system" fn QueryPerformanceFrequency(count: *mut i64) -> BOOL);

static BEGAN: OnceLock<(Instant, u64)> = OnceLock::new();
static OVER: AtomicBool = AtomicBool::new(false);

fn system_time() -> u64 {
    let f = unsafe { GetSystemTimePreciseAsFileTime() };
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}
/// Milliseconds since the recording began.
fn now() -> f64 {
    BEGAN.get().unwrap().0.elapsed().as_secs_f64() * 1000.0
}
/// The same for a moment in the time of Windows.
fn at(filetime: u64) -> f64 {
    (filetime as i64 - BEGAN.get().unwrap().1 as i64) as f64 / 10_000.0
}
fn on() -> bool {
    !OVER.load(Relaxed)
}

/// A clock that is precise to half a millisecond without asking the whole system for it.
struct Nap(HANDLE);
impl Nap {
    fn new() -> Nap {
        Nap(unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.expect("a timer"))
    }
    fn take(&self, us: i64) {
        unsafe {
            let _ = SetWaitableTimer(self.0, &(-us * 10), 0, None, None, false);
            WaitForSingleObject(self.0, 1000);
        }
    }
}

#[derive(Default)]
struct Seen {
    /// When, how far the mouse says it went, where the pointer is.
    hand: Vec<(f64, i32, (i32, i32))>,
    /// Ticks of the compositor.
    ticks: Vec<f64>,
    /// Frames it made: begun, period.
    frames: Vec<(f64, f64)>,
    /// When a thread woke up, and how much too late.
    woke: Vec<(f64, f64)>,
    /// How long all other programs that listen to every step of the mouse took over one: the pointer waits for them.
    listeners: Vec<(f64, f64)>,
    /// How long a small question about a window took, when that was longer than it should.
    doors: Vec<(f64, f64)>,
    /// Since the look before: the time, and what each program used of the processor, in milliseconds.
    used: Vec<(f64, HashMap<u32, f64>)>,
    /// Name, begin and end of each process that was seen.
    who: HashMap<u32, (String, f64, Option<f64>)>,
    /// Threads of ours that ran without a break: when, for how long, process, name, priority.
    runs: Vec<(f64, f64, u32, String, i32)>,
    /// Everything that can be said in a line.
    notes: Vec<(f64, String)>,
    /// Windows that got another size: when, program.
    sized: Vec<(f64, String)>,
    /// Broadcasts.
    heard: Vec<(f64, String)>,
}
type All = Arc<Mutex<Seen>>;

/// How urgent Windows takes it to be: 8 is any program, less gives way to those.
fn urgency(pid: u32, thread: HANDLE) -> i32 {
    let class = unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 8 };
        let c = GetPriorityClass(p);
        let _ = CloseHandle(p);
        PROCESS_CREATION_FLAGS(c)
    };
    let base = match class {
        IDLE_PRIORITY_CLASS => 4,
        BELOW_NORMAL_PRIORITY_CLASS => 6,
        ABOVE_NORMAL_PRIORITY_CLASS => 10,
        HIGH_PRIORITY_CLASS => 13,
        _ => 8,
    };
    match unsafe { GetThreadPriority(thread) } {
        n if n >= 15 => 15,
        n if n <= -15 => 1,
        n => base + n,
    }
}
fn thread(priority: THREAD_PRIORITY, f: impl FnOnce() + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), priority) };
        f()
    })
}

// The hand.

fn hand(all: All) {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    let mut mine = Vec::with_capacity(200_000);
    unsafe {
        let me = GetModuleHandleW(None).unwrap();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: w!("StutterHand"), ..Default::default() });
        let h = CreateWindowExW(Default::default(), w!("StutterHand"), w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(me.into()), None).unwrap();
        let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: h };
        if RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32).is_err() {
            all.lock().unwrap().notes.push((now(), "the mouse cannot be heard".into()));
        }
        SetTimer(Some(h), 1, 100, None);
        let mut m = MSG::default();
        while on() && GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_INPUT {
                let t = now();
                let (mut r, mut n) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
                let got = GetRawInputData(HRAWINPUT(m.lParam.0 as _), RID_INPUT, Some(&mut r as *mut _ as *mut c_void), &mut n, size_of::<RAWINPUTHEADER>() as u32);
                if got != u32::MAX && r.header.dwType == RIM_TYPEMOUSE.0 {
                    let d = r.data.mouse;
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    mine.push((t, d.lLastX.abs() + d.lLastY.abs(), (p.x, p.y)));
                }
            }
            DispatchMessageW(&m);
        }
    }
    all.lock().unwrap().hand = mine;
}

// The compositor.

fn dot() -> Option<HWND> {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    unsafe {
        let me = GetModuleHandleW(None).ok()?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: w!("StutterDot"), ..Default::default() });
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let h = CreateWindowExW(ex, w!("StutterDot"), w!(""), WS_POPUP, 0, 0, 2, 2, None, None, Some(me.into()), None).ok()?;
        SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).ok()?;
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        Some(h)
    }
}
fn clock(all: All, still: bool) {
    let mut ticks = Vec::with_capacity(20_000);
    let mut frames: Vec<(f64, f64)> = Vec::with_capacity(20_000);
    let window = if still { None } else { dot() };
    let mut last = unsafe { DCompositionGetFrameId(COMPOSITION_FRAME_ID_COMPLETED) }.unwrap_or(0);
    let (mut q, mut f) = (0, 0);
    let _ = unsafe { QueryPerformanceFrequency(&mut f) };
    // The counter against our own time.
    let zero = {
        let _ = unsafe { QueryPerformanceCounter(&mut q) };
        q as f64 / f as f64 * 1000.0 - now()
    };
    let ms = |q: u64| q as f64 / f as f64 * 1000.0;
    while on() {
        if unsafe { DCompositionWaitForCompositorClock(None, 200) } == WAIT_TIMEOUT.0 {
            continue;
        }
        ticks.push(now());
        unsafe {
            if let Some(h) = window {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, Some(h), 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                let dc = GetDC(Some(h));
                let c = CreateSolidBrush(COLORREF(if ticks.len() % 2 == 0 { 0x101010 } else { 0x111111 }));
                FillRect(dc, &RECT { left: 0, top: 0, right: 2, bottom: 2 }, c);
                let _ = DeleteObject(c.into());
                ReleaseDC(Some(h), dc);
            }
            let done = DCompositionGetFrameId(COMPOSITION_FRAME_ID_COMPLETED).unwrap_or(last);
            for id in (last + 1..=done).take(64) {
                let mut s = COMPOSITION_FRAME_STATS::default();
                if DCompositionGetStatistics(id, &mut s, 0, None, None).is_ok() && s.startTime != 0 {
                    frames.push((ms(s.startTime) - zero, ms(s.framePeriod)));
                }
            }
            last = done.max(last);
        }
    }
    let mut a = all.lock().unwrap();
    (a.ticks, a.frames) = (ticks, if still { vec![] } else { frames });
}

// The processor.

fn awake(all: All) {
    let nap = Nap::new();
    let mut mine = Vec::with_capacity(40_000);
    while on() {
        let t = now();
        nap.take(1000);
        let late = now() - t - 1.0;
        mine.push((t + 1.0, late.max(0.0)));
    }
    all.lock().unwrap().woke.extend(mine);
}

/// Programs that see to it that nobody cheats in a game. They look at everything that listens to the mouse, and somebody could lose an
/// account over a measurement.
const WARDENS: [&str; 7] = ["vgc.exe", "vgtray.exe", "easyanticheat", "beservice", "faceit", "eaanticheat", "esea"];
fn is_warden(name: &str) -> bool {
    let name = name.to_lowercase();
    WARDENS.iter().any(|w| name.starts_with(w))
}
/// A game, or whatever else fills a screen: it takes most of the processor and of the graphics, and the pointer is its own.
fn full() -> bool {
    smooth_platform::wins::game_running() || smooth_platform::wins::fullscreen(id(unsafe { GetForegroundWindow() })).is_some()
}
/// One of them has come: nobody may listen to the mouse any more.
static HANDS_OFF: AtomicBool = AtomicBool::new(false);

/// Only when asked for (`hooks`): listens to the mouse as other programs do, and passes everything on at once. What it takes until that
/// comes back is the time of all that listened before.
fn listeners(all: All) {
    thread_local!(static MINE: std::cell::RefCell<Vec<(f64, f64)>> = const { std::cell::RefCell::new(vec![]) });
    unsafe extern "system" fn step(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let t = now();
        let r = unsafe { CallNextHookEx(None, code, w, l) };
        MINE.with_borrow_mut(|m| m.push((t, now() - t)));
        r
    }
    unsafe {
        let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(step), None, 0) else { return };
        SetTimer(None, 0, 100, None);
        let mut m = MSG::default();
        while on() && !HANDS_OFF.load(Relaxed) && GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        let _ = UnhookWindowsHookEx(h);
    }
    all.lock().unwrap().listeners = MINE.take();
}

/// All windows of a session have one lock, and the pointer needs it too. Whoever keeps it stops the pointer, and nothing else is
/// late: so this one knocks a thousand times a second.
fn doors(all: All) {
    let nap = Nap::new();
    let mut mine = vec![];
    unsafe {
        let me = GetModuleHandleW(None).unwrap();
        let h = CreateWindowExW(Default::default(), w!("Static"), w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(me.into()), None).unwrap();
        while on() {
            let t = now();
            let _ = SetPropW(h, w!("StutterDoor"), Some(HANDLE(1 as _)));
            let _ = RemovePropW(h, w!("StutterDoor"));
            let long = now() - t;
            if long > 1.0 {
                mine.push((t, long));
            }
            nap.take(1000);
        }
        let _ = DestroyWindow(h);
    }
    all.lock().unwrap().doors = mine;
}

struct Process {
    pid: u32,
    name: String,
    born: u64,
    cycles: u64,
    threads: Vec<u32>,
}
fn processes(b: &mut Vec<u8>) -> Vec<Process> {
    loop {
        let mut n = 0;
        let r = unsafe { NtQuerySystemInformation(5, b.as_mut_ptr(), b.len() as u32, &mut n) };
        if r == 0 {
            break;
        }
        if r as u32 != 0xC000_0004 {
            return vec![];
        }
        b.resize(n as usize + 262_144, 0);
    }
    let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    let (mut out, mut i) = (vec![], 0);
    loop {
        let chars = u16::from_le_bytes([b[i + 56], b[i + 57]]) as usize / 2;
        let (start, end) = (u64_at(i + 64) as usize, b.as_ptr() as usize + b.len());
        // The name lies in the same piece of memory.
        let name = if start >= b.as_ptr() as usize && start + 2 * chars <= end { String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(start as *const u16, chars) }) } else { String::new() };
        let threads = (0..u32_at(i + 4) as usize).map(|t| u64_at(i + 256 + 80 * t + 48) as u32).collect();
        let pid = u64_at(i + 80) as u32;
        let name = if pid == 0 { "(idle)".into() } else { name };
        out.push(Process { pid, name, born: u64_at(i + 32), cycles: u64_at(i + 24), threads });
        match u32_at(i) {
            0 => return out,
            next => i += next as usize,
        }
    }
}
/// How many cycles a processor counts in a millisecond.
fn cycles() -> f64 {
    let me = unsafe { GetCurrentThread() };
    let look = || {
        let mut c = 0u64;
        let _ = unsafe { QueryThreadCycleTime(me, &mut c) };
        c
    };
    // Whoever interrupts this makes it smaller, never larger.
    (0..5)
        .map(|_| {
            let (t, c) = (Instant::now(), look());
            while t.elapsed() < Duration::from_millis(5) {}
            (look() - c) as f64 / t.elapsed().as_secs_f64() / 1000.0
        })
        .fold(0.0, f64::max)
}
/// `ButterSmooth.exe`, and what an update makes of it, but not the tests of somebody who works on it.
fn ours_by_name(name: &str, of: &str) -> bool {
    name.to_lowercase().strip_prefix(of).is_some_and(|rest| rest.starts_with('.'))
}
type Threads = Arc<Mutex<Vec<(u32, u32)>>>;
fn processor(all: All, of: String, threads: Threads, per_ms: f64) {
    let nap = Nap::new();
    let mut b = vec![0; 4_000_000];
    let mut before: HashMap<u32, (u64, u64)> = HashMap::new();
    let mut who: HashMap<u32, (String, f64, Option<f64>)> = HashMap::new();
    let mut used = vec![];
    while on() {
        let list = processes(&mut b);
        let t = now();
        let mut step = HashMap::new();
        if !HANDS_OFF.load(Relaxed) && list.iter().any(|p| is_warden(&p.name)) {
            HANDS_OFF.store(true, Relaxed);
        }
        for p in &list {
            let was = before.insert(p.pid, (p.born, p.cycles)).filter(|w| w.0 == p.born).map_or(if at(p.born) > 0.0 { 0 } else { p.cycles }, |w| w.1);
            if p.cycles > was && p.pid != 0 {
                step.insert(p.pid, (p.cycles - was) as f64 / per_ms);
            }
            if who.get(&p.pid).is_none_or(|w| (w.1 - at(p.born)).abs() > 1.0) {
                who.insert(p.pid, (p.name.clone(), at(p.born), None));
            }
        }
        for (pid, w) in who.iter_mut().filter(|w| w.1 .2.is_none()) {
            if !list.iter().any(|p| p.pid == *pid) {
                w.2 = Some(t);
            }
        }
        *threads.lock().unwrap() = list.iter().filter(|p| ours_by_name(&p.name, &of)).flat_map(|p| p.threads.iter().map(|t| (p.pid, *t))).collect();
        used.push((t, step));
        nap.take(10_000);
    }
    let mut a = all.lock().unwrap();
    (a.used, a.who) = (used, who);
}
/// A thread without a name is called after the file its first function is in, such as `d3d10warp.dll`.
fn origin(pid: u32, tid: u32) -> Option<String> {
    windows_core::link!("ntdll.dll" "system" fn NtQueryInformationThread(thread: HANDLE, class: i32, into: *mut usize, size: u32, needed: *mut u32) -> i32);
    windows_core::link!("kernel32.dll" "system" fn K32GetMappedFileNameW(process: HANDLE, at: usize, name: *mut u16, size: u32) -> u32);
    unsafe {
        let t = OpenThread(THREAD_QUERY_INFORMATION, false, tid).ok()?;
        let mut at = 0usize;
        let known = NtQueryInformationThread(t, 9, &mut at, size_of::<usize>() as u32, std::ptr::null_mut()) == 0;
        let _ = CloseHandle(t);
        let p = OpenProcess(PROCESS_QUERY_INFORMATION, false, pid).ok()?;
        let mut name = [0u16; 512];
        let n = K32GetMappedFileNameW(p, at, name.as_mut_ptr(), 512) as usize;
        let _ = CloseHandle(p);
        (known && n > 0).then(|| String::from_utf16_lossy(&name[..n]).rsplit('\\').next().unwrap_or_default().to_string())
    }
}
/// Look at each of our threads a thousand times a second: does it do anything else than run?
fn runs(all: All, threads: Threads, per_ms: f64) {
    struct One {
        h: HANDLE,
        pid: u32,
        cycles: u64,
        since: Option<f64>,
        from: String,
    }
    let nap = Nap::new();
    let mut open: HashMap<u32, One> = HashMap::new();
    let mut out: Vec<(f64, f64, u32, String, i32)> = vec![];
    let mut last = now();
    let mut end = |tid: u32, o: &mut One, t: f64| {
        let Some(s) = o.since.take().filter(|s| t - s >= 3.0) else { return };
        let name = unsafe { GetThreadDescription(o.h) }
            .map(util::take)
            .ok()
            .filter(|n| !n.is_empty())
            .or_else(|| Some(o.from.clone()).filter(|n| !n.is_empty()).map(|n| format!("{n} {tid}")))
            .unwrap_or(format!("thread {tid}"));
        out.push((s, t - s, o.pid, name, urgency(o.pid, o.h)));
    };
    while on() {
        let now_there = threads.lock().unwrap().clone();
        for (pid, tid) in &now_there {
            if !open.contains_key(tid) {
                if let Ok(h) = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, *tid) } {
                    open.insert(*tid, One { h, pid: *pid, cycles: 0, since: None, from: origin(*pid, *tid).unwrap_or_default() });
                }
            }
        }
        let t = now();
        for (tid, o) in open.iter_mut() {
            let mut c = 0u64;
            if !unsafe { QueryThreadCycleTime(o.h, &mut c) }.as_bool() {
                continue;
            }
            let ran = c.saturating_sub(std::mem::replace(&mut o.cycles, c)) as f64 / per_ms;
            if ran > (t - last) * 0.85 {
                o.since.get_or_insert(last);
            } else {
                end(*tid, o, last);
            }
        }
        open.retain(|tid, o| {
            let there = now_there.iter().any(|x| x.1 == *tid);
            if !there {
                end(*tid, o, t);
                let _ = unsafe { CloseHandle(o.h) };
            }
            there
        });
        last = t;
        nap.take(1000);
    }
    all.lock().unwrap().runs = out;
}

// The screens.

fn screens(all: All) {
    let nap = Nap::new();
    let mut was = String::new();
    let mut mine = vec![];
    while on() {
        let room: Vec<String> = util::monitors()
            .iter()
            .map(|m| {
                let (a, b) = util::margins(m.id).unwrap_or_default();
                if a > 0 {
                    format!("{a} above")
                } else {
                    b.to_string()
                }
            })
            .collect();
        let mut bars = 0;
        for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let mut after = None;
            while let Ok(h) = unsafe { FindWindowExW(None, after, class, None) } {
                let mut a = 255u8;
                let mut r = RECT::default();
                let clear = unsafe { GetLayeredWindowAttributes(h, None, Some(&mut a), None) }.is_ok() && a == 0;
                let tall = unsafe { GetWindowRect(h, &mut r) }.is_ok() && r.bottom - r.top > 4 && r.right - r.left > 4;
                let below = unsafe { MonitorFromRect(&RECT { bottom: r.bottom - 4, ..r }, MONITOR_DEFAULTTONULL) }.is_invalid();
                bars += (unsafe { IsWindowVisible(h) }.as_bool() && !clear && tall && !below) as i32;
                after = Some(h);
            }
        }
        let is = format!("room {} px, taskbars of Windows in sight: {bars}", room.join(" / "));
        if is != was {
            mine.push((now(), is.clone()));
            was = is;
        }
        nap.take(2000);
    }
    all.lock().unwrap().notes.extend(mine);
}

static EARS: Mutex<Option<Ears>> = Mutex::new(None);
#[derive(Default)]
struct Ears {
    heard: Vec<(f64, String)>,
    sized: Vec<(f64, String)>,
    sizes: HashMap<isize, (i32, i32)>,
}
/// Hears what is told to all windows, and which windows get another size.
fn ears(all: All) {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        static CREATED: OnceLock<u32> = OnceLock::new();
        let created = *CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        let what = match m {
            WM_SETTINGCHANGE => format!("WM_SETTINGCHANGE {:#x}", w.0),
            WM_DISPLAYCHANGE => "WM_DISPLAYCHANGE".into(),
            WM_THEMECHANGED => "WM_THEMECHANGED".into(),
            _ if m == created => "TaskbarCreated".into(),
            _ => return unsafe { DefWindowProcW(h, m, w, l) },
        };
        if let Some(e) = &mut *EARS.lock().unwrap() {
            e.heard.push((now(), what));
        }
        LRESULT(0)
    }
    unsafe extern "system" fn moved(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
        if object != OBJID_WINDOW.0 || child != 0 || unsafe { GetAncestor(h, GA_ROOT) } != h {
            return;
        }
        if let Some(e) = &mut *EARS.lock().unwrap() {
            measure(h, e);
        }
    }
    fn measure(h: HWND, e: &mut Ears) {
        let mut r = RECT::default();
        let style = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32;
        let big = style & WS_VISIBLE.0 != 0 && style & (WS_CAPTION.0 | WS_MAXIMIZE.0) != 0;
        if !big || unsafe { IsIconic(h) }.as_bool() || unsafe { GetWindowRect(h, &mut r) }.is_err() {
            return;
        }
        let size = (r.right - r.left, r.bottom - r.top);
        if e.sizes.insert(h.0 as isize, size).is_some_and(|s| s != size) {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            let name = util::process_path(pid).map_or("?".into(), |p| util::file_stem(&p));
            e.sized.push((now(), format!("{name}{}", if style & WS_MAXIMIZE.0 != 0 { " (maximised)" } else { "" })));
        }
    }
    unsafe extern "system" fn first(h: HWND, _: LPARAM) -> BOOL {
        if let Some(e) = &mut *EARS.lock().unwrap() {
            measure(h, e);
        }
        true.into()
    }
    *EARS.lock().unwrap() = Some(Ears::default());
    unsafe {
        let me = GetModuleHandleW(None).unwrap();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: w!("StutterEars"), ..Default::default() });
        // Never shown, but a window of the desktop, or it would not be told.
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("StutterEars"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(me.into()), None).unwrap();
        let _ = EnumWindows(Some(first), LPARAM(0));
        let hook = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(moved), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        SetTimer(Some(h), 1, 100, None);
        let mut m = MSG::default();
        while on() && GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        let _ = UnhookWinEvent(hook);
    }
    let e = EARS.lock().unwrap().take().unwrap();
    let mut a = all.lock().unwrap();
    (a.heard, a.sized) = (e.heard, e.sized);
}

// What it comes to.

#[derive(Clone, Debug, PartialEq)]
struct Gap {
    at: f64,
    long: f64,
    what: &'static str,
}
/// Pauses in the reports of a mouse that moves before and after.
fn hand_gaps(h: &[(f64, i32, (i32, i32))], frame: f64) -> Vec<Gap> {
    let mut out = vec![];
    // How often this mouse reports as a rule.
    let mut steps: Vec<f64> = h.windows(2).map(|w| w[1].0 - w[0].0).filter(|d| *d < 20.0).collect();
    steps.sort_by(f64::total_cmp);
    let usual = steps.get(steps.len() / 2).copied().unwrap_or(1.0);
    let least = frame.max(usual * 3.0);
    for i in 1..h.len() {
        let long = h[i].0 - h[i - 1].0;
        // A hand that rests for longer than this rests on purpose.
        if long <= least || long > 400.0 {
            continue;
        }
        let quick = |from: usize, to: usize| h[from..to].iter().map(|x| x.1).sum::<i32>();
        let (before, after) = (h[..i].iter().rev().take_while(|x| h[i - 1].0 - x.0 < 15.0).count(), h[i..].iter().take_while(|x| x.0 - h[i].0 < 15.0).count());
        if before < 4 || after < 4 || quick(i - before, i) < 8 || quick(i, i + after) < 8 {
            continue;
        }
        // Reports that were held back come all at once, or as one that is far larger than the others.
        let at_once = h[i..].iter().take_while(|x| x.0 - h[i].0 < 0.3).count() as f64 > 2.0 + 0.6 / usual;
        let far = h[i].1 as f64 > 3.0 * quick(i - before, i) as f64 / before as f64 + 4.0;
        out.push(Gap { at: h[i - 1].0, long, what: if at_once || far { "POINTER held back" } else { "pointer pauses, or the hand did" } });
    }
    // The mouse reports, and the pointer stays where it is.
    let (mut since, mut way) = (0, 0);
    for i in 1..h.len() {
        if h[i].2 != h[i - 1].2 || h[i].0 - h[i - 1].0 > 20.0 {
            since = i;
            way = 0;
        } else {
            way += h[i].1;
            let long = h[i].0 - h[since].0;
            let ends = h.get(i + 1).is_some_and(|n| n.2 != h[i].2);
            if ends && way > 24 && long > least {
                out.push(Gap { at: h[since].0, long, what: "POINTER stays although the mouse moves (or at an edge)" });
            }
        }
    }
    out
}
/// When the mouse said nothing for longer than this, somebody wants to know why.
const STILL: f64 = 20.0;
/// A time without any report of the mouse.
#[derive(Clone, Debug, PartialEq)]
struct Still {
    at: f64,
    long: f64,
    /// How fast it went in the last 10 ms before, against the 60 ms before that; and in the first 10 ms after, against the 60 after.
    out: f64,
    back: f64,
    /// Reports that came within 1 ms after it.
    at_once: usize,
    /// How far the pointer had gone meanwhile, in pixels: it is asked for with every report.
    jump: i32,
}
impl Still {
    /// A hand slows down before it stops, and starts slowly. Reports that are held back stop and go on at full speed.
    fn verdict(&self) -> &'static str {
        match (self.out > 0.6, self.back > 0.6) {
            _ if self.at_once >= 6 => "HELD BACK: what was kept came all at once",
            (true, true) => "HELD BACK, as it seems: it breaks off and goes on at full speed",
            (true, false) => "breaks off at full speed, and starts slowly",
            (false, true) => "slows down, and goes on at full speed",
            (false, false) => "the hand, as it seems: it slows down, and starts slowly",
        }
    }
}
fn stills(h: &[(f64, i32, (i32, i32))]) -> Vec<Still> {
    let speed = |from: f64, to: f64| h[h.partition_point(|x| x.0 < from)..h.partition_point(|x| x.0 < to)].iter().map(|x| x.1 as f64).sum::<f64>() / (to - from);
    let mut out = vec![];
    for w in h.windows(2).filter(|w| w[1].0 - w[0].0 >= STILL) {
        // The last report itself belongs to what was before.
        let (a, b) = (w[0].0 + 0.001, w[1].0);
        let share = |near: f64, far: f64| if far > 0.0 { near / far } else { 0.0 };
        out.push(Still {
            at: w[0].0,
            long: b - w[0].0,
            out: share(speed(a - 10.0, a), speed(a - 70.0, a - 10.0)),
            back: share(speed(b, b + 10.0), speed(b + 10.0, b + 70.0)),
            at_once: h[h.partition_point(|x| x.0 < b)..].iter().take_while(|x| x.0 < b + 1.0).count(),
            jump: (w[1].2 .0 - w[0].2 .0).abs() + (w[1].2 .1 - w[0].2 .1).abs(),
        });
    }
    out
}
/// Each step of the mouse in the midst of a fast movement: when, and how long after the one before. A mouse makes some hundred steps a second,
/// so a hand that slows down makes no gap here, and whoever holds it up does. Raw input will not do for that: Windows gives it to a
/// program in the background only every 8 ms.
fn fast_steps(t: &[f64]) -> Vec<(f64, f64)> {
    const NEAR: f64 = 30.0;
    const MANY: usize = 15;
    let count = |from: f64, to: f64| t.partition_point(|x| *x <= to) - t.partition_point(|x| *x < from);
    t.windows(2).filter(|w| count(w[0] - NEAR, w[0]) > MANY && count(w[1], w[1] + NEAR) > MANY).map(|w| (w[0], w[1] - w[0])).collect()
}
fn tick_gaps(t: &[f64], frame: f64, what: &'static str) -> Vec<Gap> {
    t.windows(2).filter(|w| w[1] - w[0] > frame * 1.6).map(|w| Gap { at: w[0], long: w[1] - w[0], what }).collect()
}
/// Ordinary threads that woke up late, those that overlap taken together.
fn late_gaps(w: &[(f64, f64)]) -> Vec<Gap> {
    let mut all: Vec<_> = w.iter().filter(|w| w.1 > 3.0).copied().collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Gap> = vec![];
    for (at, long) in all {
        match out.last_mut().filter(|g| g.at + g.long >= at) {
            Some(g) => g.long = g.long.max(at + long - g.at),
            None => out.push(Gap { at, long, what: "ordinary threads wake up late" }),
        }
    }
    out
}

/// The tables of the starts that began meanwhile: when, in our time, and its lines.
type Table = (f64, String, Vec<(f64, String)>);
fn tables(text: &str, starts: &[(f64, i64)]) -> Vec<Table> {
    let mut out: Vec<Table> = vec![];
    let mut in_one = false;
    for l in text.lines() {
        if let Some((_, rest)) = l.split_once(" started ") {
            let when = rest.split(',').next().unwrap_or("");
            // It says only which second it was; the process itself knows better.
            let born = starts.iter().find(|s| smooth_core::date::stamp(s.1) == when);
            in_one = born.is_some();
            if let Some(b) = born {
                out.push((b.0, l.to_string(), vec![]));
            }
        } else if let (true, Some((ms, what))) = (in_one, l.split_once(" ms ")) {
            if let (Ok(ms), Some(t)) = (ms.trim().parse::<f64>(), out.last_mut()) {
                t.2.push((t.0 + ms, what.trim_start().split_once(' ').map_or(what, |w| w.1).trim().to_string()));
            }
        }
    }
    out
}
/// How often each of these comes, the most frequent first.
fn counted<'a>(all: impl Iterator<Item = &'a str>, most: usize) -> String {
    let mut n: Vec<(&str, usize)> = vec![];
    for x in all {
        match n.iter_mut().find(|y| y.0 == x) {
            Some(y) => y.1 += 1,
            None => n.push((x, 1)),
        }
    }
    n.sort_by_key(|x| std::cmp::Reverse(x.1));
    n.iter().take(most).map(|(x, n)| if *n > 1 { format!("{x} x{n}") } else { x.to_string() }).collect::<Vec<_>>().join(", ")
}

fn report(s: &Seen, of: &str, seconds: f64, log: &str, screens: &str, around: &[String]) -> String {
    let mut o = String::new();
    let mut p: Vec<f64> = s.frames.iter().map(|f| f.1).filter(|p| *p > 0.5).collect();
    p.sort_by(f64::total_cmp);
    let ticks = {
        let mut d: Vec<f64> = s.ticks.windows(2).map(|w| w[1] - w[0]).collect();
        d.sort_by(f64::total_cmp);
        d.get(d.len() / 2).copied().unwrap_or(16.7)
    };
    let frame = p.get(p.len() / 2).copied().unwrap_or(ticks);
    let began = util::to_local((BEGAN.get().unwrap().1 / 10_000_000) as i64 - 11_644_473_600);
    let _ = writeln!(o, "stutter: {seconds:.0} s from {}, screens {screens}, a frame is {frame:.2} ms", smooth_core::date::stamp(began));
    if !around.is_empty() {
        let _ = writeln!(o, "NOT A QUIET COMPUTER, do not compare these numbers with others: {}", counted(around.iter().map(|a| a.as_str()), 8));
    }

    let mut ours: Vec<_> = s.who.iter().filter(|w| ours_by_name(&w.1 .0, of)).collect();
    ours.sort_by(|a, b| a.1 .1.total_cmp(&b.1 .1));
    let whole = |pid: &u32| s.used.iter().filter_map(|u| u.1.get(pid)).sum::<f64>();
    let _ = writeln!(o, "\nOur processes");
    for (pid, (name, born, end)) in &ours {
        let was = if *born < 0.0 { "there before".into() } else { format!("begins {born:.0}") };
        let _ = writeln!(o, "  {pid:>6} {name:<18} {was:<14} {:<12} used {:.0} ms", end.map_or("stays".into(), |e| format!("ends {e:.0}")), whole(pid));
    }
    // The copy that does the work among those of the same second.
    let mut starts: Vec<(f64, i64, f64)> = vec![];
    for (pid, (_, born, _)) in ours.iter().filter(|w| w.1 .1 > 0.0) {
        let filetime = BEGAN.get().unwrap().1 + (born * 10_000.0) as u64;
        let second = util::to_local((filetime / 10_000_000) as i64 - 11_644_473_600);
        let used = whole(pid);
        match starts.iter_mut().find(|s| s.1 == second) {
            Some(s) if s.2 < used => *s = (*born, second, used),
            Some(_) => {}
            None => starts.push((*born, second, used)),
        }
    }
    let first = starts.iter().filter(|s| s.2 > 60.0).map(|s| s.0).next_back();
    let tables = tables(log, &starts.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>());

    let mut gaps = hand_gaps(&s.hand, frame);
    gaps.extend(tick_gaps(&s.ticks, frame.max(ticks), "clock of the compositor is late"));
    gaps.extend(tick_gaps(&s.frames.iter().map(|f| f.0).collect::<Vec<_>>(), frame, "FRAMES missing"));
    gaps.extend(late_gaps(&s.woke));
    gaps.extend(s.doors.iter().filter(|d| d.1 >= 3.0).map(|d| Gap { at: d.0, long: d.1, what: "the lock of all windows is kept" }));
    gaps.extend(s.listeners.iter().filter(|d| d.1 >= 3.0).map(|d| Gap { at: d.0, long: d.1, what: "another program that listens to the mouse has it wait" }));
    gaps.sort_by(|a, b| a.at.total_cmp(&b.at));

    // What it is like without us, to compare.
    let zero = first.unwrap_or(0.0);
    let leaving = ours.iter().filter_map(|w| w.1 .2).filter(|e| *e < zero).fold(zero, f64::min) - 300.0;
    let end = seconds * 1000.0;
    let phases = if first.is_some() {
        vec![
            ("before", 0.0, leaving),
            ("the old one leaves", leaving, zero),
            ("0 to 0.5 s", zero, zero + 500.0),
            ("0.5 to 1.5 s", zero + 500.0, zero + 1500.0),
            ("1.5 to 4 s", zero + 1500.0, zero + 4000.0),
            ("later", zero + 4000.0, end),
        ]
    } else {
        vec![("all of it", 0.0, end)]
    };
    let kinds = [("pointer", "ointer"), ("POINTER", "POINTER"), ("lock", "lock"), ("listeners", "listens"), ("frames", "FRAMES"), ("clock", "clock"), ("threads", "ordinary")];
    let _ = writeln!(o, "\nGaps by phase, how many a second and the longest in ms; the pointer in capitals is certain, the rest may be the hand");
    let _ = writeln!(o, "{:<20}{:>9}{}{:>12}", "", "moving %", kinds.map(|k| format!("{:>14}", k.0)).concat(), "ours, cores");
    for (name, from, to) in phases.iter().filter(|p| p.2 > p.1) {
        let moving = s.hand.windows(2).filter(|w| w[0].0 >= *from && w[0].0 < *to && w[1].0 - w[0].0 < 20.0).map(|w| w[1].0 - w[0].0).fold(0.0, |a, b| a + b) / (to - from) * 100.0;
        let _ = write!(o, "{name:<20}{moving:>9.0}");
        for (_, key) in kinds {
            let these: Vec<f64> = gaps.iter().filter(|g| g.at >= *from && g.at < *to && g.what.contains(key)).map(|g| g.long).collect();
            let _ = write!(o, "{:>14}", if these.is_empty() { "-".into() } else { format!("{:.1}/s {:.1}", these.len() as f64 * 1000.0 / (to - from), these.iter().copied().fold(0.0, f64::max)) });
        }
        let busy: f64 = s.used.iter().filter(|u| u.0 >= *from && u.0 < *to).map(|u| ours.iter().filter_map(|w| u.1.get(w.0)).sum::<f64>()).sum();
        let _ = writeln!(o, "{:>12.2}", busy / (to - from));
    }

    let of_log = |from: f64, to: f64| -> Vec<&(f64, String)> { tables.iter().flat_map(|t| &t.2).filter(|l| l.0 >= from && l.0 <= to).collect() };
    if !s.listeners.is_empty() {
        let steps = fast_steps(&s.listeners.iter().map(|x| x.0).collect::<Vec<_>>());
        let _ = writeln!(o, "\nSteps of the mouse in the midst of a fast movement, where the hand cannot be the reason. This is what tells whether the pointer was held up");
        for (name, from, to) in phases.iter().filter(|p| p.2 > p.1) {
            let these: Vec<&(f64, f64)> = steps.iter().filter(|x| x.0 >= *from && x.0 < *to).collect();
            let over = |ms: f64| these.iter().filter(|x| x.1 > ms).count();
            let worst = these.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or("-".into(), |x| format!("{:.1} ms at start {:+.0}", x.1, x.0 - zero));
            let _ = writeln!(o, "{name:<20}{:>7} steps, over 4 ms {:>3}, over 8 ms {:>3}, over 20 ms {:>3}, longest {worst}", these.len(), over(4.0), over(8.0), over(20.0));
        }
    }
    let still = stills(&s.hand);
    let _ = writeln!(o, "\nWhen the mouse said nothing for {STILL:.0} ms or longer. \"out\" and \"back\": how fast it went right before and right after, against its speed around that");
    for x in still.iter().take(60) {
        let _ = writeln!(
            o,
            "{:>8.1} ms  start {:>+8.1}  long {:>7.1}  out {:>4.2}  back {:>4.2}  at once {:>2}  jump {:>4} px  {}",
            x.at,
            x.at - zero,
            x.long,
            x.out,
            x.back,
            x.at_once,
            x.jump,
            x.verdict()
        );
        let inside = of_log(x.at - 10.0, x.at + x.long + 5.0);
        let ends = |l: Option<&&(f64, String)>| l.map_or(String::new(), |l| format!("{:+.0} {}", l.0 - zero, l.1));
        if !inside.is_empty() {
            let _ = writeln!(o, "{:>12}start.log: from \"{}\" to \"{}\"", "", ends(inside.first()), ends(inside.last()));
        }
    }
    if still.is_empty() {
        let _ = writeln!(o, "  never{}", if s.hand.is_empty() { ": it was not moved at all" } else { "" });
    }

    let _ = writeln!(o, "\nThe longest gaps{}", if first.is_some() { ", \"start\" counts from the birth of the new copy" } else { "" });
    let mut worst = gaps.clone();
    // Certain ones first, then by length.
    worst.sort_by(|a, b| b.what.starts_with("POINTER").cmp(&a.what.starts_with("POINTER")).then(b.long.total_cmp(&a.long)));
    worst.truncate(40);
    worst.sort_by(|a, b| a.at.total_cmp(&b.at));
    for g in &worst {
        let (from, to) = (g.at, g.at + g.long);
        let _ = writeln!(o, "{:>8.1} ms  start {:>+8.1}  long {:>6.1}  {}", g.at, g.at - zero, g.long, g.what);
        let mut busy: HashMap<&str, f64> = HashMap::new();
        for u in s.used.iter().filter(|u| u.0 >= from && u.0 <= to + 11.0) {
            for (pid, ms) in &u.1 {
                *busy.entry(s.who.get(pid).map_or("?", |w| &w.0)).or_default() += ms;
            }
        }
        let mut busy: Vec<_> = busy.into_iter().filter(|b| b.1 > 1.0).collect();
        busy.sort_by(|a, b| b.1.total_cmp(&a.1));
        let list = busy.iter().take(6).map(|(n, ms)| format!("{n} {ms:.0}")).collect::<Vec<_>>().join(", ");
        let _ = writeln!(o, "{:>12}processor, ms: {list}", "");
        let long: Vec<&str> = s.runs.iter().filter(|r| r.0 < to && r.0 + r.1 > from).map(|r| r.3.as_str()).collect();
        let other = [
            ("ours at a stretch", counted(long.into_iter(), 5)),
            ("other size", counted(s.sized.iter().filter(|x| x.0 >= from - 5.0 && x.0 <= to + 5.0).map(|x| x.1.as_str()), 5)),
            ("told to all", counted(s.heard.iter().filter(|x| x.0 >= from - 5.0 && x.0 <= to + 5.0).map(|x| x.1.as_str()), 5)),
            ("start.log", counted(of_log(from - 15.0, to + 5.0).into_iter().map(|l| l.1.as_str()), 8)),
        ];
        for (name, text) in other.iter().filter(|x| !x.1.is_empty()) {
            let _ = writeln!(o, "{:>12}{name}: {text}", "");
        }
    }

    let _ = writeln!(o, "\nThreads of ours that ran for 8 ms or longer at a stretch");
    for (t, long, pid, name, prio) in s.runs.iter().filter(|r| r.1 >= 8.0) {
        let _ = writeln!(o, "{t:>8.1} ms  start {:>+8.1}  long {long:>6.1}  {pid} {name}, {}", t - zero, if *prio < 8 { format!("gives way ({prio})") } else { format!("PRIORITY {prio}") });
    }
    let _ = writeln!(o, "\nThe screens and the windows on them");
    let mut notes = s.notes.clone();
    let near = |list: &[(f64, String)], what: &str| {
        // What comes in a flood is one line.
        let mut out: Vec<(f64, Vec<&str>, f64)> = vec![];
        for (t, x) in list {
            match out.last_mut().filter(|g| t - g.2 < 60.0) {
                Some(g) => {
                    g.1.push(x);
                    g.2 = *t;
                }
                None => out.push((*t, vec![x], *t)),
            }
        }
        out.into_iter().map(|(t, x, end)| (t, format!("{what} until {end:.0}: {}", counted(x.into_iter(), 8)))).collect::<Vec<_>>()
    };
    notes.extend(near(&s.sized, "other size"));
    notes.extend(near(&s.heard, "told to all"));
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (t, what) in &notes {
        let _ = writeln!(o, "{t:>8.1} ms  start {:>+8.1}  {what}", t - zero);
    }
    if first.is_some() {
        let _ = writeln!(o, "\nProcessor by program in the first 4 s, ms");
        let mut all: HashMap<&str, f64> = HashMap::new();
        for u in s.used.iter().filter(|u| u.0 >= leaving && u.0 < zero + 4000.0) {
            for (pid, ms) in &u.1 {
                *all.entry(s.who.get(pid).map_or("?", |w| &w.0)).or_default() += ms;
            }
        }
        let mut all: Vec<_> = all.into_iter().collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (n, ms) in all.iter().take(15) {
            let _ = writeln!(o, "  {n:<32}{ms:>8.0}");
        }
    }
    for t in &tables {
        let _ = writeln!(o, "\nIts own table is in start.log: {}", t.1);
    }
    if tables.is_empty() && first.is_some() {
        let _ = writeln!(o, "\nNo table of this start in start.log: it is written 12 s after the start, if that file exists.");
    }
    o
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cut = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let named = |k: &str| args[..cut].iter().find_map(|a| a.strip_prefix(k)).map(String::from);
    let seconds: f64 = args[..cut].iter().find_map(|a| a.parse().ok()).unwrap_or(20.0);
    let still = args[..cut].iter().any(|a| a == "still");
    let of = named("of=").unwrap_or("buttersmooth".into()).to_lowercase();
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let _ = unsafe { SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS) };
    let log = util::data_dir().join("start.log");
    let had = std::fs::metadata(&log).map_or(0, |m| m.len());
    let per_ms = cycles();
    let _ = BEGAN.set((Instant::now(), system_time()));
    let all: All = Default::default();
    let threads: Threads = Default::default();
    let share = || all.clone();
    let mut team = vec![];
    let began_full = full();
    team.push(thread(THREAD_PRIORITY_TIME_CRITICAL, {
        let a = share();
        move || hand(a)
    }));
    let wardens: Vec<String> = processes(&mut vec![0; 4_000_000]).into_iter().map(|p| p.name).filter(|n| is_warden(n)).collect();
    if args[..cut].iter().any(|a| a == "hooks") && (full() || !wardens.is_empty()) {
        eprintln!("a game or something against cheating is there, so nobody listens to the mouse: hooks is left out");
        all.lock().unwrap().notes.push((now(), "hooks was asked for and left out, because of a game or something against cheating".into()));
    } else if args[..cut].iter().any(|a| a == "hooks") {
        team.push(thread(THREAD_PRIORITY_TIME_CRITICAL, {
            let a = share();
            move || listeners(a)
        }));
    }
    team.push(thread(THREAD_PRIORITY_TIME_CRITICAL, {
        let a = share();
        move || doors(a)
    }));
    team.push(thread(THREAD_PRIORITY_TIME_CRITICAL, {
        let a = share();
        move || clock(a, still)
    }));
    team.push(thread(THREAD_PRIORITY_HIGHEST, {
        let (a, of, t) = (share(), of.clone(), threads.clone());
        move || processor(a, of, t, per_ms)
    }));
    team.push(thread(THREAD_PRIORITY_HIGHEST, {
        let (a, t) = (share(), threads.clone());
        move || runs(a, t, per_ms)
    }));
    team.push(thread(THREAD_PRIORITY_ABOVE_NORMAL, {
        let a = share();
        move || screens(a)
    }));
    team.push(thread(THREAD_PRIORITY_HIGHEST, {
        let a = share();
        move || ears(a)
    }));
    // This program is a step above all others, so these are at the level of an ordinary one.
    (0..3).for_each(|_| {
        team.push(thread(THREAD_PRIORITY(-4), {
            let a = share();
            move || awake(a)
        }))
    });
    eprintln!("recording {seconds:.0} s, please keep the mouse moving in circles");
    let run = &args[(cut + 1).min(args.len())..];
    let mut left = seconds;
    if let Some((program, rest)) = run.split_first() {
        std::thread::sleep(Duration::from_secs(3));
        left -= 3.0;
        all.lock().unwrap().notes.push((now(), "the command is run".into()));
        if let Err(e) = std::process::Command::new(program).args(rest).stdout(std::process::Stdio::null()).spawn() {
            eprintln!("{program}: {e}");
        }
    }
    std::thread::sleep(Duration::from_secs_f64(left.max(0.0)));
    OVER.store(true, Relaxed);
    for t in team {
        let _ = t.join();
    }
    let text = std::fs::read(&log).unwrap_or_default();
    let new = String::from_utf8_lossy(&text[if text.len() as u64 >= had { had as usize } else { 0 }..]).into_owned();
    let screens = util::monitors().iter().map(|m| format!("{}x{}", m.w, m.h)).collect::<Vec<_>>().join(" ");
    let mut around = wardens;
    around.extend((began_full || full()).then(|| "something that fills the screen, such as a game".into()));
    let mut s = all.lock().unwrap();
    s.notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let out = report(&s, &of, seconds, &new, &screens, &around);
    println!("{out}");
    let to = named("out=").unwrap_or("stutter.txt".into());
    // What it was worked out from, for a second look: only times and distances.
    let mut raw = String::from("ms,what,value\n");
    s.hand.iter().for_each(|x| _ = writeln!(raw, "{:.3},mouse,{}", x.0, x.1));
    s.listeners.iter().for_each(|x| _ = writeln!(raw, "{:.3},listeners,{:.3}", x.0, x.1));
    s.doors.iter().for_each(|x| _ = writeln!(raw, "{:.3},lock,{:.3}", x.0, x.1));
    s.ticks.iter().for_each(|x| _ = writeln!(raw, "{x:.3},clock,"));
    s.frames.iter().for_each(|x| _ = writeln!(raw, "{:.3},frame,{:.3}", x.0, x.1));
    let _ = std::fs::write(format!("{to}.csv"), raw);
    match std::fs::write(&to, &out) {
        Ok(()) => eprintln!("written to {to}"),
        Err(e) => eprintln!("{to}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_gap_in_a_fast_movement_counts() {
        // Fast, held up for 40 ms, fast; then a hand that slows down, rests and starts slowly.
        let fast = |from: f64| (0..60).map(move |i| from + i as f64);
        let slow = [160.0, 165.0, 175.0, 190.0, 215.0, 390.0, 410.0, 422.0, 430.0];
        let t: Vec<f64> = fast(0.0).chain(fast(99.0)).chain(slow).chain(fast(431.0)).collect();
        let worst: Vec<_> = fast_steps(&t).into_iter().filter(|x| x.1 > 4.0).collect();
        assert_eq!(worst, [(59.0, 40.0)]);
        assert!(fast_steps(&[]).is_empty());
    }
    #[test]
    fn nobody_listens_beside_something_against_cheating() {
        assert!(["vgc.exe", "VGTRAY.EXE", "EasyAntiCheat_EOS.exe", "BEService_x64.exe"].iter().all(|n| is_warden(n)));
        assert!(!["ButterSmooth.exe", "recorder.exe", "explorer.exe", ""].iter().any(|n| is_warden(n)));
    }
    /// A mouse that reports every millisecond, and is not heard between these two moments.
    fn hand(from: f64, to: f64, burst: bool) -> Vec<(f64, i32, (i32, i32))> {
        let held = |t: f64| t > from && t < to;
        (0..200).map(|i| i as f64).filter(|t| burst || !held(*t)).map(|t| (if held(t) { to } else { t }, 5, (t as i32, 0))).collect()
    }
    #[test]
    fn a_pointer_that_was_held_back_is_told_from_a_hand_that_rests() {
        let held = hand_gaps(&hand(50.0, 70.0, true), 2.8);
        assert_eq!((held.len(), held[0].what), (1, "POINTER held back"));
        assert!((held[0].long - 20.0).abs() < 1.1 && (held[0].at - 50.0).abs() < 0.1);
        assert!(hand_gaps(&hand(50.0, 70.0, false), 2.8)[0].what.starts_with("pointer pauses"));
        assert!(hand_gaps(&hand(0.0, 0.0, true), 2.8).is_empty());
    }
    #[test]
    fn a_silence_is_described() {
        // A hand that slows down, rests and starts slowly.
        let slow: Vec<_> = (0..100).map(|i| (i as f64, 10 - i / 10, (0, 0))).chain((0..100).map(|i| (600.0 + i as f64, 1 + i / 10, (0, 0)))).collect();
        let s = stills(&slow);
        assert!(s.len() == 1 && s[0].long == 501.0 && s[0].verdict().starts_with("the hand"), "{s:?}");
        // One that goes on as if nothing had been.
        let h: Vec<_> = (0..100).chain(800..900).map(|i| (i as f64, 5, (i, 0))).collect();
        assert!(stills(&h)[0].verdict().starts_with("HELD BACK, as") && stills(&h)[0].jump == 701);
        let h: Vec<_> = (0..100).map(|i| (i as f64, 5, (i, 0))).chain((0..20).map(|_| (150.0, 5, (0, 0)))).collect();
        assert!(stills(&h)[0].verdict().contains("at once"));
    }
    #[test]
    fn a_pointer_that_does_not_follow() {
        let mut h = hand(0.0, 0.0, true);
        h[80..100].iter_mut().for_each(|x| x.2 = (80, 0));
        let g = hand_gaps(&h, 2.8);
        assert!(g.len() == 1 && g[0].what.starts_with("POINTER stays"), "{g:?}");
    }
    #[test]
    fn lines_of_the_start_are_put_in_our_time() {
        let second = 1_000_000;
        let log = format!("\n0.6.0 started {}, second 40: smooth ()\n     49.2 ms    +49.2  our first line\n    186.8 ms     +0.0    the bar comes\n", smooth_core::date::stamp(second));
        let t = tables(&log, &[(3000.5, second)]);
        assert_eq!(t[0].2, [(3049.7, "our first line".to_string()), (3187.3, "the bar comes".to_string())]);
        assert!(tables(&log, &[(3000.5, second + 1)]).is_empty());
    }
}
