// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What arranging the widgets costs, and what the bar costs while nobody does anything with it.
//!
//! It is the whole program, with its own main loop, on three pretended screens far off the desktop. A mouse that reports
//! a thousand times a second moves a widget, and only this thread's own work is timed: what the compositor does with it is
//! its own business, and goes on without us. Takes about a minute:
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_arranging_costs -- --ignored --nocapture`.
use crate::app::{file, App, Run, Tick};
use crate::jobs::Msg;
use crate::overlay::Slot;
use crate::state::Act;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use smooth_compose::tally::{self, KINDS};
use smooth_core::config::{Config, Face, Glass, Island, Width};
use smooth_platform::audio::LOOK;
use smooth_platform::util::Monitor;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::{PeekMessageW, PostThreadMessageW, MSG, PM_REMOVE, WM_NULL};

thread_local!(
    /// The screens the next `App` finds instead of the real ones.
    pub static SCREENS: RefCell<Vec<Monitor>> = const { RefCell::new(vec![]) };
    /// The window in front instead of the real one, which no other desktop than the one on show has. 0 is none.
    pub static FRONT: std::cell::Cell<Option<isize>> = const { std::cell::Cell::new(None) };
);

/// For a test that needs a program of its own, as all of those on a pretended desktop do: files, windows and what the process knows
/// are there only once. Starts this test once more in another process with a new folder, one at a time, and says no here. There it says yes.
/// `path`: `module_path!()`, `name`: that of the test.
pub fn alone(path: &str, name: &str) -> bool {
    std::env::var_os("SMOOTH_HOME").is_some_and(|home| apart(home.as_ref(), path, name))
}
/// The same for a test of every day that changes what all others look at, like the language.
pub fn aside(path: &str, name: &str) -> bool {
    let home = std::env::temp_dir().join(format!("smooth-aside-{}", std::process::id()));
    let here = apart(&home, path, name);
    // Only what this made: the other process has another number.
    let _ = std::fs::remove_dir_all(home);
    here
}
fn apart(home: &std::path::Path, path: &str, name: &str) -> bool {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let all = format!("{}::{name}", path.split_once("::").map_or(path, |p| p.1));
    if std::env::var("SMOOTH_ALONE").is_ok_and(|a| a == all) {
        return true;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let home = home.join(name);
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let mut c = std::process::Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", &all, "--include-ignored", "--nocapture"]).env("SMOOTH_HOME", &home).env("SMOOTH_GUEST", "1").env("SMOOTH_ALONE", &all);
    let done = c.output().unwrap();
    println!("{}", String::from_utf8_lossy(&done.stdout));
    assert!(done.status.success() && String::from_utf8_lossy(&done.stdout).contains("1 passed"), "{all}\n{}", String::from_utf8_lossy(&done.stderr));
    false
}

/// As Windows does it: however often the mouse reports, there is never more than one message waiting.
static WAITING: AtomicBool = AtomicBool::new(false);
static MOUSE: AtomicBool = AtomicBool::new(false);
fn mouse() {
    let me = unsafe { GetCurrentThreadId() };
    std::thread::spawn(move || unsafe {
        let timer = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).unwrap();
        loop {
            while !MOUSE.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            SetWaitableTimer(timer, &-10_000, 0, None, None, false).unwrap();
            WaitForSingleObject(timer, INFINITE);
            if MOUSE.load(SeqCst) && !WAITING.swap(true, SeqCst) && PostThreadMessageW(me, WM_NULL, WPARAM(0), LPARAM(0)).is_err() {
                return;
            }
        }
    });
}

/// Milliseconds of processor this process, and this thread, have used.
/// Counted in cycles: the times Windows keeps are guessed from who is running when the clock ticks, sixty-four times a
/// second, and miss whoever is quicker.
pub fn used() -> [f64; 2] {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
    }
    let mut all = 0;
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut all) };
    [all as f64 / per_ms(), of_thread() / per_ms()]
}
fn of_thread() -> f64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
    }
    let mut n = 0;
    unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n) };
    n as f64
}
/// How many cycles a millisecond has.
pub fn per_ms() -> f64 {
    static PER_MS: OnceLock<f64> = OnceLock::new();
    *PER_MS.get_or_init(|| {
        // The best of some goes is one nobody interrupted.
        let go = |_| {
            let (n, t) = (of_thread(), Instant::now());
            while t.elapsed() < Duration::from_millis(5) {}
            (of_thread() - n) / (t.elapsed().as_secs_f64() * 1000.0)
        };
        (0..10).map(go).fold(0.0, f64::max)
    })
}

const RATES: [f64; 5] = [120.0, 165.0, 240.0, 360.0, 480.0];
/// Everything that is measured of one part.
struct Part {
    name: &'static str,
    seconds: f64,
    /// Milliseconds: each time the thread was awake, and all of that in each picture of a screen with 240 of them a second.
    steps: Vec<f64>,
    frames: Vec<f64>,
    sums: [u64; KINDS],
    used: [f64; 2],
}
impl Part {
    /// The numbers of a line, so that several runs can be put together.
    fn row(&self) -> Vec<f64> {
        let of = |v: &[f64], q: f64| v.get(((v.len() as f64 * q) as usize).min(v.len().max(1) - 1)).copied().unwrap_or(0.0);
        let sorted = |v: &[f64]| {
            let mut v: Vec<f64> = v.iter().copied().filter(|x| *x > 0.0).collect();
            v.sort_by(f64::total_cmp);
            v
        };
        let (s, f) = (sorted(&self.steps), sorted(&self.frames));
        let missed = |hz: f64| self.steps.iter().map(|ms| (ms * hz / 1000.0).floor()).sum::<f64>();
        let mut out = vec![s.len() as f64 / self.seconds, of(&s, 0.5), of(&s, 0.95), of(&s, 1.0), of(&f, 0.5), of(&f, 0.95), of(&f, 1.0)];
        out.extend(RATES.map(missed));
        out.extend(self.sums.map(|n| n as f64));
        out.extend(self.used.map(|ms| ms / self.seconds));
        out
    }
}

struct Bench {
    a: App,
    parts: Vec<Part>,
}
type Way<'a> = Option<&'a dyn Fn(f32) -> (i32, i32)>;
impl Bench {
    /// Go on as the main loop does. `way`: where the pointer is after so many seconds.
    fn go(&mut self, name: &'static str, ms: u64, way: Way) {
        let (a, begin) = (&mut self.a, Instant::now());
        let end = begin + Duration::from_millis(ms);
        let input = a.screens.own.as_ref().map_or(a.screens[0].input, |s| s.input);
        let (sums, was) = (tally::sums(), used());
        let mut p = Part { name, seconds: ms as f64 / 1000.0, steps: vec![], frames: vec![0.0; ms as usize * 240 / 1000 + 1], sums: [0; KINDS], used: [0.0; 2] };
        MOUSE.store(way.is_some(), SeqCst);
        let (mut woke, mut told) = (begin, begin);
        loop {
            let next = a.settle();
            let (now, busy) = (Instant::now(), woke.elapsed().as_secs_f64() * 1000.0);
            p.steps.push(busy);
            let slot = ((woke - begin).as_secs_f64() * 240.0) as usize;
            if let Some(f) = p.frames.get_mut(slot) {
                *f += busy;
            }
            if now >= end {
                break;
            }
            // Windows would keep the pointer to itself until somebody asks.
            MOUSE.store(way.is_some() && !a.patient(), SeqCst);
            woke = a.wait(Some(next.map_or(end, |n| n.min(end))));
            if let Some(way) = way.filter(|_| WAITING.swap(false, SeqCst) || a.patient() && told.elapsed() > Duration::from_millis(1)) {
                let (x, y) = way(begin.elapsed().as_secs_f32());
                win::push(Ev::Move(input, x, y));
                told = Instant::now();
                // It would have come with the others, and what it calls for has been called for.
                unsafe { while PeekMessageW(&mut MSG::default(), None, WM_NULL, WM_NULL, PM_REMOVE).as_bool() {} }
            }
            a.turn();
        }
        MOUSE.store(false, SeqCst);
        WAITING.store(false, SeqCst);
        (p.sums, p.used) = (std::array::from_fn(|i| tally::sums()[i] - sums[i]), std::array::from_fn(|i| used()[i] - was[i]));
        self.parts.push(p);
    }
    /// The middle of a widget, in pixels of the desktop.
    fn at(&self, i: Island) -> (i32, i32) {
        let s = &self.a.screens[0];
        let r = s.island(i).expect("it is not there");
        (s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
    }
    fn press(&self, (x, y): (i32, i32)) {
        win::push(Ev::Press(self.a.screens[0].input, Button::Left, x, y));
    }
    fn release(&self, (x, y): (i32, i32)) {
        win::push(Ev::Release(self.a.screens[0].input, Button::Left, x, y));
    }
    fn arranging(&self) -> bool {
        self.a.st.arranging.is_some()
    }

    fn once(&mut self) {
        // Held until all of them can be moved.
        let from = self.at(Island::Memory);
        self.press(from);
        self.go("hold and enter", 1100, None);
        assert!(self.arranging());
        // Along the whole bar and back, a little faster than most would.
        let s = &self.a.screens[0];
        let (left, right) = s.bar.iter().filter(|b| b.0 != Island::Tools).fold((f32::MAX, 0.0f32), |e, b| (e.0.min(b.1.rect.x), e.1.max(b.1.rect.right())));
        let (left, right) = (s.m.x as f32 + left * s.scale, s.m.x as f32 + right * s.scale);
        // Not from where it is at once: a hand moves there.
        let along = move |t: f32| {
            let x = (left + right) / 2.0 + (right - left) / 2.0 * (t * 2.2).sin();
            (from.0 as f32 + (x - from.0 as f32) * (t * 2.0).min(1.0), from.1)
        };
        self.go("drag along the bar", 4000, Some(&|t| (along(t).0 as i32, along(t).1)));
        // On to the next one, where it stays.
        let (x, y) = along(4.0);
        let goal = self.at(Island::Cpu);
        let near = move |t: f32| ((x + (goal.0 as f32 - x) * (t / 0.3).min(1.0)) as i32 + (t * 6.0).sin() as i32, y);
        self.go("over another, to join", 1200, Some(&near));
        self.release(near(1.2));
        self.go("let go", 700, None);
        // The button that changes the size, pulled to both sides.
        let s = &self.a.screens[0];
        let pull = s.surface(Slot::Bar(Island::Network)).unwrap().page.order().into_iter().find_map(|p| s.spot(Slot::Bar(Island::Network), p).filter(|(s, _)| matches!(s.act, Act::Resize(_))));
        let r = pull.expect("no button for its size").1;
        let grip = (s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32);
        self.press(grip);
        let wide = 130.0 * s.scale;
        let sized = move |t: f32| (grip.0 + (wide * (t * 3.1).sin()) as i32, grip.1);
        self.go("resize", 2000, Some(&sized));
        self.release(sized(2.0));
        self.go("let go of the size", 600, None);
        self.go("rest while arranging", 2000, None);
        self.a.end_arrange(true);
        self.go("leave", 700, None);
        self.a.st.cfg.bar.joined.clear();
        self.a.dirty |= topic::ALL;
        self.a.run_for(500);
        self.rest("rest", false);
        self.rest("rest with music", true);
        // As it was.
        self.a.st.track = None;
        self.a.set(|c| c.bar = config().bar);
        self.a.run_for(600);
    }
    fn rest(&mut self, name: &'static str, music: bool) {
        self.a.st.track = music.then(|| crate::render::demo(true, None, None).track).flatten().map(|mut t| {
            (t.playing, t.position, t.duration, t.at) = (true, 60.0, 240.0, Instant::now());
            t
        });
        self.a.dirty |= topic::MEDIA;
        self.a.run_for(700);
        if !music {
            return self.go(name, 4000, None);
        }
        // What a song does to the waves, whatever is playing on this computer.
        let link = self.a.link.post(Msg::Levels);
        let done = std::sync::Arc::new(AtomicBool::new(false));
        let over = done.clone();
        let song = std::thread::spawn(move || {
            let mut t = 0.0f32;
            while !over.load(SeqCst) {
                let look = |t: f32| std::array::from_fn(|i| ((t * (3.0 + i as f32 * 1.7)).sin() * 0.5 + 0.5).powi(2));
                link([look(t), look(t + 0.033)]);
                t += 0.066;
                std::thread::sleep(LOOK * 2);
            }
        });
        self.go(name, 4000, None);
        done.store(true, SeqCst);
        song.join().unwrap();
    }
}

fn config() -> Config {
    use Island::*;
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("en".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass) = (false, false, Glass::Solid);
    c.bar.order = vec![Apps, Memory, Cpu, Network, Disk, Music, System, Status];
    c.bar.sizes.insert(Music, Width::Wide);
    c
}

pub fn stage() -> windows::System::DispatcherQueueController {
    let queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let screen = |n: i32, w: i32, h: i32, scale: f32| Monitor { id: n as isize, name: String::new(), x: -30000 + n * 5000, y: -20000, w, h, scale, primary: n == 1 };
    SCREENS.set(vec![screen(1, 2560, 1440, 1.25), screen(2, 1920, 1080, 1.0), screen(3, 3840, 2160, 1.5)]);
    config().save(&file("config.toml")).unwrap();
    queue
}

#[test]
#[ignore = "needs a desktop; measures"]
fn what_arranging_costs() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    // Nothing that asks the network or reads what belongs to other programs.
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    assert_eq!(a.screens.len(), 3);
    a.run_for(2500);
    let runs = std::env::var("SMOOTH_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(3);
    mouse();
    let mut b = Bench { a, parts: vec![] };
    let mut all: Vec<(&str, Vec<Vec<f64>>)> = vec![];
    for _ in 0..runs {
        b.once();
        for p in b.parts.drain(..) {
            match all.iter_mut().find(|a| a.0 == p.name) {
                Some(a) => a.1.push(p.row()),
                None => all.push((p.name, vec![p.row()])),
            }
        }
    }
    // The middle one of all runs, number by number.
    println!("\n{:<22}|  steps/s   med   p95  worst | frame med   p95  worst | missed at 120 165 240 360 480 | paint  Mpx surf text layout refresh  move | cpu ms/s all  ours", "");
    for (name, rows) in all {
        let m: Vec<f64> = (0..rows[0].len())
            .map(|i| {
                let mut v: Vec<f64> = rows.iter().map(|r| r[i]).collect();
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            })
            .collect();
        println!(
            "{name:<22}| {:>8.0} {:>5.2} {:>5.2} {:>6.2} | {:>9.2} {:>5.2} {:>6.2} | {:>12.0} {:>3.0} {:>3.0} {:>3.0} {:>3.0} | {:>5.0} {:>4.1} {:>4.0} {:>4.0} {:>6.0} {:>7.0} {:>5.0} | {:>12.1} {:>5.1}",
            m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11], m[12], m[13] / 1e6, m[14], m[15], m[16], m[17], m[18], m[19], m[20]
        );
    }
}

/// A session that runs while nobody looks: once a second the digits, and nothing else.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_a_session_costs -- --ignored --nocapture`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_a_session_costs() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    // Nothing that changes by itself beside it.
    let mut c = config();
    c.bar.order = vec![Island::Apps, Island::Music, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    a.run_for(2500);
    let mut b = Bench { a, parts: vec![] };
    for _ in 0..3 {
        for (name, on) in [("no session", false), ("a session runs", true)] {
            b.a.st.timer = on.then(|| crate::state::Timer::new(1500, Duration::from_millis(1_112_500), true, 0));
            b.a.dirty |= topic::TIMER;
            b.a.run_for(1200);
            b.go(name, 6000, None);
        }
    }
    println!("\n{:<16}| paint/s   kpx/s  text/s layout/s refresh/s move/s | cpu ms/s all  ours", "");
    for p in &b.parts {
        let s = p.sums.map(|n| n as f64 / p.seconds);
        println!("{:<16}| {:>7.1} {:>7.1} {:>7.1} {:>8.1} {:>9.1} {:>6.1} | {:>12.2} {:>5.2}", p.name, s[0], s[1] / 1e3, s[3], s[4], s[5], s[6], p.used[0] / p.seconds, p.used[1] / p.seconds);
    }
}

/// What an app costs that says how far it is. A hundred reports a second become four in the thread of the tray (`platform/tray.rs`,
/// `progress_is_heard_now_and_then_and_passed_on_always`), and those are what arrives here.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_progress_costs -- --ignored --nocapture`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_progress_costs() {
    use smooth_core::progress::{Kind, Load, PACE};
    use smooth_platform::tray::Event;
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    let mut c = config();
    c.bar.order = vec![Island::Apps, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.run_for(2500);
    a.timers.retain(|t| matches!(t.0, Tick::Minute));
    // Of a window that is really there, or the next look at all windows would take it away.
    let window = a.st.tasks.iter().find_map(|t| t.windows.first().copied()).expect("no window is open");
    let mut b = Bench { a, parts: vec![] };
    let far = move |kind, percent| Event::Progress([(window, Load { kind, percent })].into(), vec![]);
    for _ in 0..3 {
        b.go("nothing goes on", 3000, None);
        let link = b.a.link.post(Msg::Tray);
        let reports = std::thread::spawn(move || {
            for i in 0..16u8 {
                link(far(Kind::Running, i * 6));
                std::thread::sleep(PACE);
            }
        });
        b.go("four times a second", 4000, None);
        reports.join().unwrap();
        assert_eq!(b.a.far_along.len(), 1);
        b.a.link.post(Msg::Tray)(far(Kind::Busy, 0));
        b.a.run_for(500);
        b.go("busy", 3000, None);
        b.a.link.post(Msg::Tray)(far(Kind::Paused, 40));
        b.a.run_for(800);
        b.go("paused", 3000, None);
        b.a.link.post(Msg::Tray)(Event::Progress(Default::default(), vec![window]));
        b.a.run_for(1500);
        assert!(b.a.far_along.is_empty() && b.a.st.finished.is_empty());
    }
    println!("\n{:<20}| woken/s paint/s   kpx/s | cpu ms/s all  ours", "");
    for p in &b.parts {
        let s = p.sums.map(|n| n as f64 / p.seconds);
        println!("{:<20}| {:>7.1} {:>7.1} {:>7.1} | {:>12.2} {:>5.2}", p.name, p.steps.len() as f64 / p.seconds, s[0], s[1] / 1e3, p.used[0] / p.seconds, p.used[1] / p.seconds);
    }
    assert!(b.parts.iter().filter(|p| p.name == "four times a second").all(|p| p.sums[0] as f64 / p.seconds < 5.0), "it is painted");
}

/// All that can happen to a day, in any order and without a pause: panels, themes, languages, no animations, a locked session, screens
/// that go and come, a new Explorer, a game, and everybody who wants the place of the music at once. Nothing is clicked. The same
/// day once more takes no more of Windows than the first.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell a_rough_day -- --ignored --nocapture`, `SMOOTH_SEED` for another one.
#[test]
#[ignore = "needs a desktop; takes a minute"]
fn a_rough_day() {
    use crate::resume::{Ask, Asked, Work};
    use smooth_core::config::{Controls, Edge, Hide};
    use smooth_core::guest::Steps;
    use smooth_core::screens::Reach;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetGuiResources(process: HANDLE, what: u32) -> u32;
    }
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    let all = SCREENS.with_borrow(|s| s.clone());
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.run_for(2500);
    let taken = || {
        let mut n = 0;
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n).unwrap() };
        let gui = |what| unsafe { GetGuiResources(GetCurrentProcess(), what) };
        [n, gui(0), gui(1)]
    };
    const PLACES: [&str; 32] = [
        "home",
        "month",
        "calendar",
        "player",
        "start",
        "search",
        "code",
        "update",
        "clips",
        "clips-search",
        "switch",
        "windows",
        "windows-long",
        "quick",
        "tray-quick",
        "wifi",
        "bluetooth",
        "mixer",
        "sound",
        "power",
        "weather",
        "menu",
        "tip",
        "level",
        "shot",
        "general",
        "look",
        "bar",
        "feeds",
        "keys",
        "privacy",
        "about",
    ];
    let seed = std::env::var("SMOOTH_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(7u64);
    let mut days = vec![];
    for day in 0..3 {
        let mut dice = seed;
        let mut roll = |n: usize| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) as usize % n
        };
        for n in 0..260 {
            let asked = |what| Some(Asked { what, apps: ["Notes", "Mail", "Ünïcode 🦷"].map(|n| (n.to_string(), n.to_string())).to_vec(), steps: Steps::default() });
            match roll(27) {
                0..=7 => {
                    let name = PLACES[roll(PLACES.len())];
                    let was = a.st.cfg.clone();
                    let full = crate::render::demo(true, None, None);
                    (a.st.events, a.st.own, a.st.todos, a.st.notes, a.st.track) = (full.events, full.own, full.todos, full.notes, full.track);
                    for w in crate::render::pick(&mut a.st, name).unwrap_or_default() {
                        a.open(w, Some(1 + roll(3) as isize), None);
                    }
                    a.st.cfg = was;
                }
                8 => a.close(true),
                9 => a.close(false),
                10 => a.set(|c| c.look.wear(smooth_core::theme::ALL[roll(smooth_core::theme::ALL.len())].id)),
                11 => a.set(|c| c.look.controls = Controls::ALL[roll(5)]),
                12 => a.set(|c| c.general.language = ["en", "fr", "pl"][roll(3)].into()),
                13 => {
                    a.st.look.animations = !a.st.look.animations;
                    a.restyle();
                }
                14 => win::push(Ev::Visible(roll(2) == 0)),
                15 => {
                    // The main one stays: without any screen there is nothing to be seen.
                    a.pretend = all.iter().filter(|m| m.primary || roll(2) == 0).cloned().collect();
                    win::push(Ev::Display);
                }
                16 => win::push(Ev::Explorer),
                17 => win::push(Ev::Resumed),
                18 => {
                    a.game = roll(2) == 0;
                    a.dirty = topic::ALL;
                }
                19 => {
                    let g = &mut a.st.guests;
                    g.work = (roll(2) == 0).then(|| Work { space: Some("Atelier".into()), done: roll(4), of: 3, opening: Some("Notes".into()), end: None });
                    g.offer = asked(Ask::Before).filter(|_| roll(2) == 0);
                    g.hint = asked(Ask::Space).filter(|_| roll(2) == 0);
                    a.dirty = topic::ALL;
                }
                20 => a.set(|c| c.bar.order = Island::ALL.iter().copied().filter(|_| roll(2) == 0).collect()),
                21 => a.set(|c| c.bar.edge = if roll(2) == 0 { Edge::Top } else { Edge::Bottom }),
                22 => a.set(|c| c.bar.hide = Hide::ALL[roll(Hide::ALL.len())]),
                // The bars of the other screens go their own ways, and come together again.
                23 => {
                    let (plugs, m, i, right) = (a.st.plugs.clone(), 1 + roll(3) as isize, Island::ALL[roll(Island::ALL.len())], roll(2) == 0);
                    let reach = if roll(3) == 0 { Reach::Everywhere } else { Reach::Here };
                    match roll(7) {
                        0 => a.set(|c| c.bar.arrange(&plugs, m, reach, |r| r.take_off(i))),
                        1 => a.set(|c| c.bar.arrange(&plugs, m, reach, |r| r.add(i))),
                        2 => a.set(|c| c.bar.arrange(&plugs, m, reach, |r| r.join(i, Island::Status, right))),
                        3 => a.set(|c| c.bar.switch(&plugs, m, right)),
                        4 => a.set(|c| c.bar.follow(&plugs, m)),
                        5 => a.set(|c| c.bar.copy(&plugs, m, 1 + m % 3)),
                        _ => a.set(|c| c.bar.lighten(&plugs)),
                    }
                }
                24 => {
                    a.arrange(1 + roll(3) as isize);
                    a.st.reach = if roll(2) == 0 { Reach::Everywhere } else { Reach::Here };
                }
                25 => {
                    a.set(|c| c.bar.others_offered = false);
                    a.about_others();
                    a.run_for(10);
                    if a.st.guests.others.is_some() {
                        a.lightened(roll(2) == 0);
                    }
                }
                _ => {
                    let m = a.screens[0].m.clone();
                    let (x, y) = (m.x + roll(m.w as usize) as i32, m.y + m.h - roll(90) as i32);
                    win::push(Ev::Move(a.screens[0].input, x, y));
                }
            }
            a.run_for([0, 0, 20, 90][n % 4]);
        }
        // Everything as in the morning.
        a.close(false);
        (a.pretend, a.game, a.st.guests) = (all.clone(), false, Default::default());
        a.st.look.animations = true;
        a.set(|c| *c = config());
        win::push(Ev::Visible(true));
        win::push(Ev::Display);
        a.run_for(5000);
        assert_eq!(a.screens.len(), 3);
        assert!(a.screens.iter().all(|s| s.surface(Slot::Bar(Island::Apps)).is_some()), "there is a bar everywhere");
        days.push(taken());
        println!("day {day}: handles, GDI, windows {:?}", days[day]);
    }
    let (second, third) = (days[1], days[2]);
    assert!((0..3).all(|i| third[i] <= second[i] + [40, 6, 3][i]), "it takes more every day: {days:?}");
}

#[test]
#[ignore = "needs a desktop; measures"]
fn how_soon_the_bar_is_there() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    let begin = Instant::now();
    let since = || begin.elapsed().as_millis();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    assert!(a.screens.iter().all(|s| s.surface(Slot::Bar(Island::Apps)).is_some()), "nothing is asked of Explorer before the bar is there");
    println!("on all screens, and all else begun, after {} ms", since());
    // What arrives later: icons, numbers, the network.
    let mut worst = 0;
    while since() < 3000 {
        let t = Instant::now();
        let next = a.settle();
        worst = worst.max(t.elapsed().as_millis());
        let soon = Instant::now() + Duration::from_millis(100);
        a.wait(Some(next.map_or(soon, |n| n.min(soon))));
        a.turn();
    }
    println!("then never busy for longer than {worst} ms");
}

/// The large calendar over a year of 2000 entries: how long the thread is busy while it opens, turns and changes the day,
/// and what it costs while nobody touches it.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_the_calendar_costs -- --ignored --nocapture`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_the_calendar_costs() {
    use crate::calendar::Diary;
    use smooth_core::ics::Event;
    use smooth_core::store::{Often, OwnEvent, Repeat};
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    let mut c = config();
    c.bar.order = vec![Island::Apps, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    let day = a.st.today();
    a.st.events = (0..2000)
        .map(|i| (i, day.add(i % 365 - 180).at(480 + i * 37 % 600)))
        .map(|(i, start)| Event {
            title: format!("Réunion numéro {i} avec toute l’équipe"),
            place: String::new(),
            link: None,
            start,
            end: start + 3600,
            all_day: false,
            feed: i as usize % 4,
            unknown_zone: None,
        })
        .collect();
    a.st.own = (0..60)
        .map(|i| OwnEvent {
            title: format!("Habitude {i}"),
            start: day.add(-i * 5).at(420 + i * 10),
            repeat: Repeat::new(if i < 3 { Often::Daily } else { [Often::Weekly, Often::Monthly][i as usize % 2] }, 1),
            ..Default::default()
        })
        .collect();
    a.run_for(2500);
    let t = std::time::Instant::now();
    let found: usize = (0..100).map(|i| crate::views::calendar::days(&a.st, day.add(i), 42).on(day.add(i)).len()).sum();
    println!("six weeks out of all that: {:.3} ms, {found} found", t.elapsed().as_secs_f64() * 10.0);
    let mut b = Bench { a, parts: vec![] };
    for full in [true, true, false, false] {
        if !full {
            (b.a.st.events, b.a.st.own) = Default::default();
            println!("the last two rounds have nothing in it");
        }
        b.a.open(crate::state::What::Home, None, None);
        b.go("the centre", 900, None);
        for (name, act) in [
            ("opens", Diary::Grow(day)),
            ("next month", Diary::Turn(1)),
            ("today", Diary::Today),
            ("week", Diary::Week(true)),
            ("month", Diary::Week(false)),
            ("hours", Diary::Hours(true)),
            ("list", Diary::Hours(false)),
        ] {
            b.a.diary(act);
            b.go(name, 700, None);
        }
        b.a.act(Act::Day(day.add(1)), b.a.keyboard());
        b.go("next day", 700, None);
        b.go("rest", 2500, None);
        b.a.diary(Diary::Shrink);
        b.go("closes", 700, None);
        b.a.close(false);
        b.go("rest without it", 2500, None);
    }
    println!("\n{:<16}| longest at one go ms | paint/s | cpu ms/s all  ours", "");
    for p in &b.parts {
        println!("{:<16}| {:>20.2} | {:>7.1} | {:>12.2} {:>5.2}", p.name, p.steps.iter().copied().fold(0.0, f64::max), p.sums[0] as f64 / p.seconds, p.used[0] / p.seconds, p.used[1] / p.seconds);
    }
}

/// Start: how long the thread is busy until it is on its way, from a key to its results, and what an open one costs while
/// nobody touches it. `SMOOTH_START` is the look of it, and `SMOOTH_BAND` what is at its top, as in the file of the settings;
/// for a film `SMOOTH_PROGRAM` is the program that shows it.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_start_costs -- --ignored --nocapture`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_start_costs() {
    use crate::state::What;
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    let mut c = config();
    if let Ok(band) = std::env::var("SMOOTH_BAND") {
        c.search.band = Config::parse(&format!("[search]\nband = \"{band}\"\n")).search.band;
    }
    if let Some(p) = std::env::var_os("SMOOTH_PROGRAM") {
        let _ = smooth_platform::projector::PROGRAM.set(p.into());
    }
    if let Ok(look) = std::env::var("SMOOTH_START") {
        c.look = Config::parse(&format!("[look]\nstart = \"{look}\"\nglass = \"solid\"\n")).look;
    }
    c.bar.order = vec![Island::Apps, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    a.run_for(3000);
    let pins: Vec<String> = a.st.apps.iter().take(14).map(|x| x.id.clone()).collect();
    println!("{} apps, {} pins", a.st.apps.len(), pins.len());
    a.set(|c| c.bar.start_pins = Some(pins));
    // The first time icons are read from the disk.
    a.open(What::Start, None, None);
    a.run_for(1500);
    a.close(false);
    a.run_for(700);
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let (mut opens, mut after, mut keys, mut back) = (vec![], vec![], vec![], vec![]);
    let mut b = Bench { a, parts: vec![] };
    for round in 0..10 {
        let t = Instant::now();
        b.a.open(What::Start, None, None);
        b.a.settle();
        opens.push(ms(t));
        b.go("opening", 700, None);
        after.push(b.parts.last().unwrap().steps.iter().sum::<f64>());
        let word = ["notes", "param", "expl"][round % 3];
        for l in word.chars() {
            let t = Instant::now();
            win::push(Ev::Char(l));
            b.a.turn();
            b.a.settle();
            keys.push(ms(t));
            b.go("typing", 90, None);
        }
        assert_eq!(b.a.st.draft(crate::state::Field::Search), word);
        let t = Instant::now();
        b.a.st.drafts.insert(crate::state::Field::Search, Default::default());
        b.a.dirty |= topic::EDIT | topic::SEARCH;
        b.a.settle();
        back.push(ms(t));
        b.go("back", 400, None);
        b.a.close(false);
        b.go("closing", 500, None);
    }
    for (name, mut v) in [("until it is on its way", opens), ("busy in the 700 ms after", after), ("from a key to its results", keys), ("back to the grid", back)] {
        v.sort_by(f64::total_cmp);
        println!("{name:<28} median {:>6.2} ms, worst {:>6.2} ms, of {}", v[v.len() / 2], v[v.len() - 1], v.len());
    }
    b.a.run_for(5500);
    let me = std::process::id();
    let closed = taken(me).0;
    b.a.open(What::Start, None, None);
    b.go("open", 1500, None);
    let film = b.a.st.backs.reel.as_ref().and_then(|r| r.showing.pid());
    println!("the process that shows the film: {film:?}");
    let was = film.map(taken);
    b.go("rest", 6000, None);
    if let (Some(pid), Some(was)) = (film, was) {
        let now = taken(pid);
        assert!(b.a.st.backs.reel.is_some(), "the film has ended by itself");
        println!("it takes {:.1} MB and {:.2} ms/s of processor", now.0, (now.1 - was.1) / 6.0);
    }
    let open = taken(me).0;
    b.a.close(false);
    b.a.run_for(6500);
    println!("ours: {closed:.1} MB closed, {open:.1} MB open, {:.1} MB closed again; its film is gone: {}", taken(me).0, film.is_none_or(|p| taken(p).0 == 0.0));
    let p = b.parts.last().unwrap();
    println!("open and left alone: {} pieces painted in 6 s, processor {:.2} ms/s in all, {:.2} ms/s ours", p.sums[0], p.used[0] / p.seconds, p.used[1] / p.seconds);
}

/// A picture and a film of `SMOOTH_MEDIA` are pulled about with a mouse that reports a thousand times a second.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_a_cut_costs -- --ignored --nocapture`.
#[test]
#[ignore = "needs a desktop, and pictures to try it with; measures"]
fn what_a_cut_costs() {
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};
    let (Some(_), Some(media), Some(program)) = (std::env::var_os("SMOOTH_HOME"), std::env::var_os("SMOOTH_MEDIA"), std::env::var_os("SMOOTH_PROGRAM")) else { return };
    let _ = smooth_platform::projector::PROGRAM.set(program.into());
    let _queue = stage();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    a.run_for(1500);
    mouse();
    // The first time it finds out how fast the processor is.
    let _ = used();
    let mut b = Bench { a, parts: vec![] };
    for (rest, held, file) in [("picture at rest", "picture held", "photo12.jpg"), ("film at rest", "film held", "uhd60.mp4")] {
        b.a.bring_backs(vec![std::path::Path::new(&media).join(file).to_string_lossy().into_owned()]);
        let ready = |a: &App| a.st.backs.crop.as_ref().is_some_and(|c| c.still.is_some() && (!file.ends_with("mp4") || c.reel.as_ref().is_some_and(|r| r.seen.get())));
        let begin = Instant::now();
        while !ready(&b.a) {
            assert!(begin.elapsed().as_secs() < 30, "{file} is not there");
            b.a.run_for(20);
        }
        b.a.run_for(2500);
        b.go(rest, 3000, None);
        let (r, own) = (b.a.crop_frame().unwrap(), b.a.screens.own.as_ref().unwrap());
        let (h, k) = (smooth_platform::util::hwnd(own.input), own.scale);
        let at = |x: f32, y: f32| ((x * k) as i32, (y * k) as i32);
        let (cx, cy) = (r.cx(), r.cy());
        let send = |m: u32, w: usize| {
            let (x, y) = at(cx, cy);
            unsafe { SendMessageW(h, m, Some(WPARAM(w)), Some(LPARAM((y as isize) << 16 | (x as isize & 0xffff)))) };
        };
        send(WM_MOUSEMOVE, 0);
        send(WM_LBUTTONDOWN, 1);
        b.a.run_for(500);
        let was = b.a.st.backs.crop.as_ref().unwrap().own.cut;
        b.go(held, 4000, Some(&|t| at(cx + 60.0 * (t * 5.0).sin(), cy + 90.0 * (t * 3.0).sin())));
        assert_ne!(b.a.st.backs.crop.as_ref().unwrap().own.cut, was, "nothing has moved");
        send(WM_LBUTTONUP, 0);
        b.a.back(crate::backs::Back::Leave);
        b.a.run_for(700);
    }
    println!("{:<16}|  steps/s   med   p95  worst | missed at 120 165 240 360 480 | cpu ms/s all  ours", "");
    for p in &b.parts {
        let m = p.row();
        println!("{:<16}| {:>8.0} {:>5.2} {:>5.2} {:>6.2} | {:>12.0} {:>3.0} {:>3.0} {:>3.0} {:>3.0} | {:>12.1} {:>5.1}", p.name, m[0], m[1], m[2], m[3], m[7], m[8], m[9], m[10], m[11], m[19], m[20]);
    }
}

/// The memory of a process that is only its own, in MB, and how many milliseconds of processor it has used.
pub fn taken(pid: u32) -> (f64, f64) {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        size: u32,
        faults: u32,
        sizes: [usize; 9],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(process: HANDLE, counters: *mut Counters, size: u32) -> i32;
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (0.0, 0.0) };
        let mut c = Counters::default();
        K32GetProcessMemoryInfo(h, &mut c, size_of::<Counters>() as u32);
        let mut t = [FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        let _ = GetProcessTimes(h, a, b, k, u);
        let _ = CloseHandle(h);
        let ms = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 10_000.0;
        // The last of them is what only this process has.
        (c.sizes[8] as f64 / 1e6, ms(t[2]) + ms(t[3]))
    }
}

/// The faces of the player as the program shows them: what an open one costs while a song plays and while it rests, and
/// that the way to the lists leads back.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_a_face_costs -- --ignored --nocapture`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_a_face_costs() {
    use crate::state::{Act, What};
    use smooth_core::config::Player;
    use smooth_core::music::Tab;
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    let mut c = config();
    c.bar.order = vec![Island::Apps, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    // Nothing goes to the players of whoever sits here.
    let (tx, _told) = std::sync::mpsc::channel();
    a.to.media = tx;
    a.run_for(2500);
    let song = |a: &mut App, playing: bool| {
        let mut t = crate::render::demo(true, None, None).track.unwrap();
        (t.playing, t.at) = (playing, Instant::now());
        a.heard = Some(t.clone());
        a.track(Some(t));
        a.run_for(200);
    };
    let mut b = Bench { a, parts: vec![] };
    for player in [Player::Plain, Player::Cover, Player::Colour, Player::Wave] {
        b.a.set(|c| c.look.player = player);
        song(&mut b.a, true);
        b.a.open(What::Player, None, None);
        b.go("opening", 1200, None);
        assert!(b.a.panel() == Some(&What::Player) && b.a.st.face == (player != Player::Plain));
        b.go("plays", 5000, None);
        song(&mut b.a, false);
        b.go("stops", 1200, None);
        b.go("rests", 4000, None);
        let of = |i: usize| {
            let p = &b.parts[b.parts.len() - i];
            (p.sums[0], p.used[0] / p.seconds, p.used[1] / p.seconds)
        };
        let (on, off) = (of(3), of(1));
        println!("{player:?}: plays {} pieces in 5 s, {:.2} ms/s in all, {:.2} ours; rests {} pieces in 4 s, {:.2} ms/s in all, {:.2} ours", on.0, on.1, on.2, off.0, off.1, off.2);
        if player != Player::Plain {
            let at = b.a.keyboard();
            b.a.act(Act::SongTab(Tab::Next), at);
            b.a.run_for(500);
            assert!(!b.a.st.face && b.a.panel() == Some(&What::Player));
            let at = b.a.keyboard();
            b.a.act(Act::Face, at);
            b.a.run_for(500);
            assert!(b.a.st.face && b.a.panel() == Some(&What::Player));
        }
        b.a.close(false);
        b.a.run_for(500);
    }
}

/// What the panel of the clock takes: until it is there, and while it lies open for twenty seconds, with each face or with those in
/// `SMOOTH_ONLY`.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_the_clock_costs -- --ignored --nocapture`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_the_clock_costs() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = stage();
    let mut c = config();
    c.bar.order = vec![Island::Apps, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    a.run_for(2500);
    let only = std::env::var("SMOOTH_ONLY").unwrap_or_default();
    for f in Face::ALL.iter().filter(|f| only.is_empty() || only.split(',').any(|o| o == format!("{f:?}"))) {
        a.st.cfg.home.face = *f;
        let mut first = vec![];
        for _ in 0..7 {
            let t = Instant::now();
            a.open(crate::state::What::Home, None, None);
            a.settle();
            first.push(t.elapsed().as_secs_f64() * 1000.0);
            a.run_for(400);
            a.close(true);
            a.run_for(400);
        }
        let cold = first[0];
        first.sort_by(f64::total_cmp);
        println!("\n{f:?} opens in {:.1} ms, the first time in {cold:.1} ms", first[first.len() / 2]);
    }
    let mut b = Bench { a, parts: vec![] };
    b.go("closed", 10_000, None);
    for f in Face::ALL.iter().filter(|f| only.is_empty() || only.split(',').any(|o| o == format!("{f:?}"))) {
        b.a.set(|c| c.home.face = *f);
        b.a.open(crate::state::What::Home, None, None);
        b.a.run_for(2500);
        b.go(format!("{f:?}").leak(), 20_000, None);
        b.a.close(true);
        b.a.run_for(1500);
    }
    b.go("closed again", 10_000, None);
    for p in &b.parts {
        println!("{:<13}| painted {:>4} | cpu ms/s all {:>6.2} ours {:>6.3}", p.name, p.sums[0], p.used[0] / p.seconds, p.used[1] / p.seconds);
    }
}
/// The mixer of BetterTrumpet: what it costs open, with and without levels, and closed. With the real sounds of Windows, which
/// are only read. `SMOOTH_HOME=<new folder> cargo test --release -p smooth-shell bench::mixer -- --ignored --nocapture`
#[test]
#[ignore = "takes a while"]
fn mixer() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("en".into(), true, false, false);
    c.bar.order = vec![Island::Status, Island::Trumpet];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    a.run_for(3000);
    let mut b = Bench { a, parts: vec![] };
    b.go("closed", 10000, None);
    b.a.open(crate::trumpet::PANEL, None, None);
    b.a.run_for(1500);
    println!("{} apps have a sound, {} of them play", b.a.st.sound.sessions.len(), b.a.st.sound.sessions.iter().filter(|s| s.playing).count());
    b.go("open, as it is", 10000, None);
    b.a.close(false);
    b.a.run_for(1000);
    b.go("closed again", 10000, None);
    b.a.open(crate::trumpet::PANEL, None, None);
    b.a.run_for(1500);
    // Three that never stand still, on top of that.
    let mut st = crate::render::demo(true, None, None);
    crate::render::pick(&mut st, "trumpet-panel").unwrap();
    (b.a.st.sound, b.a.st.trumpet, b.a.st.wins) = (st.sound, st.trumpet, st.wins);
    b.a.dirty |= topic::ALL;
    b.a.run_for(500);
    let say = b.a.link.post(crate::jobs::Msg::Peaks);
    let names: Vec<String> = b.a.st.sound.sessions.iter().map(|s| s.exe.clone()).take(3).collect();
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let end = over.clone();
    let t = std::thread::spawn(move || {
        for n in 0u32.. {
            if end.load(SeqCst) {
                break;
            }
            say(names.iter().enumerate().map(|(i, e)| (e.clone(), 5 + ((n * 7 + i as u32 * 5) % 13) as u8)).collect());
            std::thread::sleep(smooth_platform::audio::PEAK);
        }
    });
    b.go("open, three play", 10000, None);
    over.store(true, SeqCst);
    t.join().unwrap();
    b.a.close(false);
    b.a.run_for(1000);
    b.go("closed after that", 10000, None);
    for p in &b.parts {
        println!("{:<18} awake {} times, {} pieces painted, processor {:.2} ms/s in all, {:.2} ms/s ours", p.name, p.steps.len(), p.sums[0], p.used[0] / p.seconds, p.used[1] / p.seconds);
    }
}
