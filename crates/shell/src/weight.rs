// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Whether the program gets heavier the longer it is used, and what it does while nobody does anything.
//!
//! It is the whole program on three pretended screens far off the desktop, as in `bench.rs`, where the times of movements are
//! measured. Each takes about a minute and wants a folder of its own, so they can run at once:
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast nothing_grows -- --ignored --nocapture`, and the same with
//! `quiet_at_rest` and `another_device_is_not_seen`.
use crate::app::{file, App, Run, Tick};
use crate::bench::SCREENS;
use crate::state::What;
use crate::views::topic;
use smooth_core::config::{Config, Glass, Island};
use smooth_platform::util::Monitor;
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;

/// Counts what our own code holds.
struct Counted;
static HELD: AtomicIsize = AtomicIsize::new(0);
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        HELD.fetch_add(l.size() as isize, Relaxed);
        System.alloc(l)
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        HELD.fetch_add(l.size() as isize, Relaxed);
        System.alloc_zeroed(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        HELD.fetch_sub(l.size() as isize, Relaxed);
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        HELD.fetch_add(n as isize - l.size() as isize, Relaxed);
        System.realloc(p, l, n)
    }
}
#[global_allocator]
static COUNTED: Counted = Counted;

mod alone;
mod fluid;
mod made_of;
mod others;
mod page;

const MB: f64 = 1048576.0;
#[link(name = "user32")]
unsafe extern "system" {
    fn GetGuiResources(process: windows::Win32::Foundation::HANDLE, what: u32) -> u32;
}
/// What this process has on graphics cards, in MB.
fn gpu() -> f64 {
    use windows::core::*;
    unsafe {
        let (mut q, mut c) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
        PdhOpenQueryW(PCWSTR::null(), 0, &mut q);
        PdhAddEnglishCounterW(q, &HSTRING::from(format!(r"\GPU Process Memory(pid_{}_*)\Total Committed", GetCurrentProcessId())), 0, &mut c);
        PdhCollectQueryData(q);
        let (mut size, mut n) = (0, 0);
        PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, None);
        let mut b = vec![0u64; size as usize / 8 + 1];
        let all = b.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        let ok = PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, Some(all)) == 0;
        let sum = if ok { (0..n as usize).map(|i| (*all.add(i)).FmtValue.Anonymous.doubleValue).sum() } else { 0.0 };
        PdhCloseQuery(q);
        sum / MB
    }
}
/// What this process has now.
#[derive(Clone, Copy, Default)]
pub(crate) struct Weight {
    /// MB: all that is only for us, what of it our own code holds, and on graphics cards.
    private: f64,
    pub ours: f64,
    pub gpu: f64,
    pub handles: f64,
    /// Of GDI and USER.
    pub objects: f64,
    threads: f64,
    /// Surfaces, and pixels on them in millions.
    pub surfaces: f64,
    pixels: f64,
}
pub(crate) fn weigh(a: &App) -> Weight {
    unsafe {
        let me = GetCurrentProcess();
        let mut c = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        GetProcessMemoryInfo(me, &mut c as *mut _ as _, c.cb).unwrap();
        let mut handles = 0;
        GetProcessHandleCount(me, &mut handles).unwrap();
        let [(n, px), (old, lost)] = a.gfx.held();
        let objects = GetGuiResources(me, 0) + GetGuiResources(me, 1);
        Weight {
            private: c.PrivateUsage as f64 / MB,
            ours: HELD.load(Relaxed) as f64 / MB,
            gpu: gpu(),
            handles: handles as f64,
            objects: objects as f64,
            threads: threads().len() as f64,
            surfaces: (n + old) as f64,
            pixels: (px + lost) as f64 / 1e6,
        }
    }
}
fn say(what: &str, a: &App) -> Weight {
    let w = weigh(a);
    println!(
        "{what:<24} private {:>6.1} MB, ours {:>5.1}, gpu {:>5.1} | handles {:>5}, objects {:>3}, threads {:>3} | surfaces {:>3} with {:>4.1} Mpx",
        w.private, w.ours, w.gpu, w.handles, w.objects, w.threads, w.surfaces, w.pixels
    );
    w
}
/// How often each of our threads has begun to run so far. Windows only tells it for all programs at once.
fn threads() -> HashMap<u64, u32> {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQuerySystemInformation(class: u32, to: *mut u64, size: u32, needs: *mut u32) -> i32;
    }
    // SYSTEM_PROCESS_INFORMATION and the SYSTEM_THREAD_INFORMATION after it, on 64 bits.
    const PROCESSES: u32 = 5;
    const HEAD: usize = 0x100;
    const EACH: usize = 0x50;
    let mut all = vec![0u64; 1 << 18];
    let mut needs = 0;
    while unsafe { NtQuerySystemInformation(PROCESSES, all.as_mut_ptr(), all.len() as u32 * 8, &mut needs) } != 0 {
        all.resize(needs as usize / 8 + (1 << 15), 0);
    }
    let u32_at = |at: usize| (all[at / 8] >> (at % 8 * 8)) as u32;
    let mut at = 0;
    while all[(at + 0x50) / 8] != std::process::id() as u64 {
        assert!(u32_at(at) != 0, "we are not among them");
        at += u32_at(at) as usize;
    }
    (0..u32_at(at + 4) as usize).map(|i| at + HEAD + i * EACH).map(|t| (all[(t + 0x30) / 8], u32_at(t + 0x40))).collect()
}
/// Our own threads have names. Of the others at least the file is known in which they begin.
fn name_of(thread: u64) -> String {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationThread(thread: HANDLE, class: u32, to: *mut usize, size: u32, needs: *mut u32) -> i32;
    }
    const START: u32 = 9;
    unsafe {
        let Ok(h) = OpenThread(THREAD_QUERY_INFORMATION, false, thread as u32) else { return "gone".into() };
        let name = GetThreadDescription(h).map(smooth_platform::util::take).unwrap_or_default();
        let mut start = 0;
        NtQueryInformationThread(h, START, &mut start, 8, std::ptr::null_mut());
        let _ = CloseHandle(h);
        if !name.is_empty() {
            return name;
        }
        let mut file = [0u16; 260];
        let n = GetMappedFileNameW(GetCurrentProcess(), start as _, &mut file);
        String::from_utf16_lossy(&file[..n as usize]).rsplit('\\').next().unwrap_or_default().into()
    }
}

/// Two lying ones and one that stands. `SMOOTH_SAME`: all of them have the same scale.
fn screens() -> Vec<Monitor> {
    let other = if std::env::var_os("SMOOTH_SAME").is_some() { 1.0 } else { 1.25 };
    let screen = |n: i32, w: i32, h: i32, scale: f32| Monitor { id: n as isize, name: String::new(), x: -30000 + n * 5000, y: -20000, w, h, scale, primary: n == 1 };
    vec![screen(1, 2560, 1440, 1.0), screen(2, 2560, 1440, other), screen(3, 1440, 2560, 1.0)]
}
fn config() -> Config {
    use Island::*;
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass) = (false, false, Glass::Live);
    c.bar.order = vec![Apps, Memory, Cpu, Network, Music, System, Status];
    c
}
const PLACES: [&str; 44] = [
    "themes",
    "arranging",
    "screens",
    "covers",
    "typing",
    "home",
    "month",
    "calendar",
    "player",
    "face-cover",
    "face-colour",
    "face-wave",
    "web-offer",
    "web-paste-1",
    "web-drop-7",
    "web-met",
    "spotify-queue",
    "spotify-search-albums",
    "start",
    "search",
    "clips-pictures",
    "switch",
    "windows",
    "quick",
    "wifi",
    "bluetooth",
    "mixer",
    "trumpet-panel",
    "sound",
    "power",
    "weather",
    "menu",
    "mail-inbox",
    "mail-letter",
    "mail-sorted",
    "mail-sorted-promotions",
    "mail-sorted-spam-letter",
    "chat-long",
    "chat-list",
    "settings-general",
    "settings-look",
    "settings-bar",
    "settings-privacy",
    "about",
];

/// Something is opened and closed again, or happens.
fn show(a: &mut App, name: &str, round: usize, stay: u64) {
    let was = a.st.cfg.clone();
    match name {
        "themes" => {
            let all = smooth_core::theme::ALL;
            for i in 0..4 {
                a.set(|c| c.look.wear(all[(round * 4 + i) % all.len()].id));
                a.run_for(stay.max(320));
            }
            a.set(|c| c.look = was.look.clone());
            return a.run_for(stay.max(320));
        }
        "screens" => {
            let all = screens();
            for some in [&all[..1], &all[..]] {
                a.pretend = some.to_vec();
                crate::win::push(crate::win::Ev::Display);
                a.run_for(1700);
            }
            return;
        }
        "covers" => {
            for i in 0..6u32 {
                let mut t = crate::render::demo(true, None, None).track.unwrap();
                let side = 600;
                let n = i + round as u32 * 6;
                let bgra = (0..side * side).flat_map(|p| [(p * (n + 3) / side) as u8, (p >> (n % 8)) as u8, (n * 40) as u8, 255]).collect();
                (t.title, t.cover) = (format!("Chanson {n}"), Some(std::sync::Arc::new(smooth_platform::image::Pixels { w: side, h: side, bgra })));
                (t.playing, t.at) = (true, std::time::Instant::now());
                a.track(Some(t));
                if i == 2 {
                    a.open(What::Player, None, None);
                }
                a.run_for(stay);
            }
            a.close(false);
            return a.run_for(stay);
        }
        "arranging" => {
            let monitor = a.screens.get(round % 3).map_or(1, |s| s.m.id);
            a.arrange(monitor);
            a.run_for(stay.max(400));
            a.end_arrange(true);
            return a.run_for(stay.max(400));
        }
        "typing" => {
            a.open(What::Start, None, None);
            a.run_for(stay);
            for word in ["notes", "param", "expl", "a", "e", "fire"] {
                word.chars().for_each(|c| {
                    crate::win::push(crate::win::Ev::Char(c));
                    a.run_for(20);
                });
                a.run_for(stay);
                a.st.drafts.insert(crate::state::Field::Search, Default::default());
                a.dirty |= topic::EDIT | topic::SEARCH;
            }
            a.close(false);
            return a.run_for(60);
        }
        _ => {}
    }
    let full = crate::render::demo(true, None, None);
    (a.st.events, a.st.own, a.st.todos, a.st.notes, a.st.track) = (full.events, full.own, full.todos, full.notes, full.track);
    let places: Vec<What> = crate::render::pick(&mut a.st, name).unwrap_or_default();
    if places.is_empty() {
        println!("nothing is called {name}");
    }
    for w in places {
        a.open(w, Some(1 + round as isize % 3), None);
    }
    a.dirty = topic::ALL;
    a.run_for(stay);
    a.st.cfg = was;
    a.close(false);
    a.run_for(60);
}

fn begin() -> (windows::System::DispatcherQueueController, App) {
    let queue = crate::bench::stage();
    SCREENS.set(screens());
    config().save(&file("config.toml")).unwrap();
    // With what the start takes written down, as somebody may leave it for weeks.
    std::fs::write(file("start.log"), "").unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    // Nothing that asks the network or reads what belongs to other programs.
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    a.run_for(2500);
    (queue, a)
}

/// Everything is opened and closed, over and over, while the window of the settings is there but put away: some leave it like
/// that for days. `SMOOTH_ONLY=player,start`: only these. `SMOOTH_ROUNDS`, `SMOOTH_STAY`: how often, and for how many
/// milliseconds each is open.
#[test]
#[ignore = "needs a desktop; takes a minute"]
fn nothing_grows() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let env = |n: &str, or: u64| std::env::var(n).ok().and_then(|n| n.parse().ok()).unwrap_or(or);
    let (_queue, mut a) = begin();
    say("begun", &a);
    let made_of = std::env::var_os("SMOOTH_MADE_OF").is_some();
    if made_of {
        made_of::say("begun");
    }
    a.open(What::Settings(crate::state::Page::Look), None, None);
    a.run_for(1000);
    crate::win::shrink(a.screens.own.as_ref().unwrap().input, true);
    let only = std::env::var("SMOOTH_ONLY").ok();
    let mut after = vec![];
    for n in 0..env("SMOOTH_ROUNDS", 4) as usize {
        for name in PLACES.iter().filter(|p| only.as_ref().is_none_or(|o| o.split(',').any(|o| o == **p))) {
            show(&mut a, name, n, env("SMOOTH_STAY", 60));
        }
        say(&format!("round {n}"), &a);
        // What time does by itself, without the waiting.
        a.run_for(300);
        a.go_on_with(smooth_compose::Gfx::begin());
        a.run_for(1200);
        a.give_back();
        a.run_for(300);
        after.push(say("  and what is left", &a));
        if made_of {
            made_of::say("  what is left");
        }
    }
    // The first round leaves what is made once. Of the others the smallest step counts: one may have fallen into something that
    // Windows does now and then.
    let grows = |of: fn(&Weight) -> f64| after[1..].windows(2).map(|w| of(&w[1]) - of(&w[0])).fold(f64::MAX, f64::min);
    type Of = fn(&Weight) -> f64;
    let all: [(&str, Of, f64); 7] = [
        // It goes on rising a little for five or six rounds, as Windows gets more threads and heaps for them, and then no more. What
        // we leave behind ourselves shows sooner in the ones below.
        ("private memory", |w| w.private, 6.0),
        ("our memory", |w| w.ours, 0.3),
        ("graphics memory", |w| w.gpu, 2.0),
        // They come with the threads of Windows, up to seventeen in the third round, and stop after about ten. One forgotten in
        // every panel would be more than thirty.
        ("handles", |w| w.handles, 24.0),
        ("windows and pens", |w| w.objects, 0.5),
        // Every device begins with some of its own, which Windows keeps for a while: up to three for each processor.
        ("threads", |w| w.threads, 6.0),
        ("surfaces", |w| w.surfaces, 0.5),
    ];
    for (name, of, most) in all {
        println!("{name}: {:+.1} with each round", grows(of));
        assert!(grows(of) <= most, "{name} grows with each round");
    }
    let [_, left] = a.gfx.held();
    assert_eq!(left.0, 0, "something is still on a device that was replaced");

    // And it does come by itself.
    a.open(What::Start, None, None);
    a.run_for(300);
    a.close(false);
    let before = say("one more", &a);
    a.run_for(6000);
    let now = say("a few seconds later", &a);
    assert!(!a.waiting(Tick::Trim) || now.private < before.private, "nothing was given back");
    assert!(now.private < after.last().unwrap().private + 25.0, "nothing was given back");
}

/// Milliseconds of processor a second, and how often in a second any thread, and ours, begins to run. Of the two seconds in
/// which there was the least of each: what runs all day is in them too, but not what other programs have just been up to.
fn rest(a: &mut App, name: &str, secs: u64) -> [f64; 3] {
    let (first, begun) = (threads(), Instant::now());
    let (mut least, mut sum) = ([f64::MAX; 3], [0.0; 3]);
    // What other programs do with their windows is their business. These two only listen.
    let since = |was: &HashMap<u64, u32>| -> Vec<(u32, String)> {
        let all = threads().into_iter().map(|(t, n)| (n.wrapping_sub(was.get(&t).copied().unwrap_or(0)), t)).filter(|e| e.0 > 0);
        all.map(|(n, t)| (n, name_of(t))).filter(|e| !["windows", "list of windows"].contains(&&*e.1)).collect()
    };
    for _ in 0..secs / 2 {
        let (was, cpu, begun) = (threads(), crate::bench::used()[0], Instant::now());
        let end = begun + Duration::from_secs(2);
        let mut woke = 0;
        loop {
            let next = a.settle();
            if Instant::now() >= end {
                break;
            }
            a.wait(Some(next.map_or(end, |n| n.min(end))));
            a.turn();
            woke += 1;
        }
        let time = begun.elapsed().as_secs_f64();
        let is = [crate::bench::used()[0] - cpu, since(&was).iter().map(|e| e.0).sum::<u32>() as f64, woke as f64].map(|v| v / time);
        for i in 0..3 {
            (least[i], sum[i]) = (least[i].min(is[i]), sum[i] + is[i] / (secs / 2) as f64);
        }
    }
    let mut each = since(&first);
    each.sort_unstable();
    let time = begun.elapsed().as_secs_f64();
    let most: Vec<String> = each.iter().rev().take(4).map(|(n, t)| format!("{t} {:.0}", *n as f64 / time)).collect();
    for (what, [cpu, runs, woke]) in [(name, sum), ("  at the least", least)] {
        println!("{what:<16} {cpu:>5.1} ms/s, {runs:>4.0} times a second, the interface {woke:>4.1}");
    }
    println!("  the busiest threads: {}", most.join(", "));
    least
}
/// Twelve icons, one of which is another picture fifty times a second until the answer is set, and after `pictures` of them the first
/// comes again. As in the program they come by
/// way of what holds back those that nobody could tell apart.
fn icon_that_moves(a: &mut App, pinned: bool, pictures: usize) -> Arc<AtomicBool> {
    let icon = |n: u8, v: u8| {
        // Round, with a soft edge and other colours in every corner.
        let dot = |p: u32| {
            let (x, y) = (p % 32, p / 32);
            let far = ((x as f32 - 15.5).powi(2) + (y as f32 - 15.5).powi(2)).sqrt();
            let much = ((15.5 - far) / 3.0).clamp(0.0, 1.0);
            [v as f32, x as f32 * 8.0, (y * 8) as f32, 255.0].map(|c| (c * much) as u8)
        };
        let mut i = smooth_platform::tray::Icon::kept(format!("app:{n}"), smooth_platform::image::Pixels { w: 32, h: 32, bgra: (0..32 * 32).flat_map(dot).collect() });
        i.hwnd = 1 + n as isize;
        i
    };
    let all = |v: u8| (0..12).map(|n| icon(n, if n == 2 { v } else { 200 })).collect::<Vec<_>>();
    a.st.cfg.bar.tray_pins = if pinned { (0..3).map(|n| format!("app:{n}")).collect() } else { vec![] };
    if !a.st.cfg.bar.order.contains(&Island::Tray) {
        a.st.cfg.bar.order.push(Island::Tray);
    }
    a.take_tray(all(0));
    a.dirty = topic::ALL;
    a.run_for(1500);
    let (send, over) = (a.link.post(crate::jobs::Msg::Tray), Arc::new(AtomicBool::new(false)));
    // Made before, so that it costs nothing later.
    let every: Vec<_> = (0..=255).take(pictures).map(all).collect();
    std::thread::spawn({
        let over = over.clone();
        move || {
            let mut told = smooth_platform::tray::Told::default();
            for now in every.iter().cycle().take_while(|_| !over.load(Relaxed)) {
                if told.due(now).is_some_and(|t| t.is_zero()) {
                    send(told.tell(now));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    });
    over
}
/// Whatever is playing on this computer: the waves get what a song would do to them.
fn song_that_plays(a: &App) -> Arc<AtomicBool> {
    smooth_platform::audio::stop_listening();
    let (link, over) = (a.link.post(crate::jobs::Msg::Levels), Arc::new(AtomicBool::new(false)));
    std::thread::spawn({
        let over = over.clone();
        move || {
            let mut t = 0.0f32;
            while !over.load(Relaxed) {
                let look = |t: f32| std::array::from_fn(|i| ((t * (3.0 + i as f32 * 1.7)).sin() * 0.5 + 0.5).powi(2));
                link([look(t), look(t + 0.033)]);
                t += 0.066;
                std::thread::sleep(smooth_platform::audio::LOOK * 2);
            }
        }
    });
    over
}
/// Another volume every so many milliseconds, as under a finger on a fast screen, by so many hundredths each.
fn volume_that_moves(a: &App, every: u64, by: f32) -> Arc<AtomicBool> {
    let (send, over, was) = (a.link.post(crate::jobs::Msg::Sound), Arc::new(AtomicBool::new(false)), a.st.sound.clone());
    std::thread::spawn({
        let over = over.clone();
        move || {
            // As in the program, by way of what holds back what nobody could tell.
            let mut told = was.clone();
            for n in (0..20).cycle().take_while(|_| !over.load(Relaxed)) {
                let now = smooth_platform::audio::Sound { volume: 0.4 + n as f32 * by / 100.0, ..was.clone() };
                if now.is_news(&told, false) {
                    told = now.clone();
                    send(now);
                }
                std::thread::sleep(Duration::from_millis(every));
            }
        }
    });
    over
}
/// A mailbox like those of Google in a program of its own, so that its work is not taken for ours.
#[test]
#[ignore = "only for the others here"]
fn a_mailbox_for_others() {
    if std::env::var_os("SMOOTH_SERVES").is_none() {
        return;
    }
    let mut m = crate::post::played::Mailbox::google();
    crate::post::played::morning(&mut m);
    println!("port {}", crate::post::played::serve(0, Arc::new(std::sync::Mutex::new(m))));
    std::thread::sleep(Duration::from_secs(300));
}
struct Served(std::process::Child);
impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn served() -> Served {
    use std::io::{BufRead, BufReader};
    let mut p = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["a_mailbox_for_others", "--ignored", "--nocapture"])
        .env("SMOOTH_SERVES", "1")
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let port = BufReader::new(p.stdout.take().unwrap()).lines().map_while(Result::ok).find_map(|l| l.rsplit_once("port ")?.1.trim().parse().ok());
    smooth_platform::mail::rehearse(port.expect("it did not say where it is"));
    Served(p)
}
fn of_google(n: usize) -> smooth_core::config::Mailbox {
    smooth_core::config::Mailbox { user: format!("moi{n}@gmail.com"), server: "imap.gmail.com".into(), enabled: true, ..Default::default() }
}
/// What the quiet question costs with two mailboxes, and nothing else in this program. The server is played and without
/// encryption; `what_encryption_adds` in `platform/mail.rs` has the rest.
#[test]
#[ignore = "measures; takes a minute"]
fn what_the_quiet_question_costs() {
    let _server = served();
    let news = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let watches = [0, 1].map(|n| {
        let news = news.clone();
        smooth_platform::mail::start(of_google(n), true, Arc::new(move |_| _ = news.fetch_add(1, Relaxed)))
    });
    std::thread::sleep(Duration::from_secs(2));
    let go = |pace: Option<u64>, secs: u64| {
        watches.iter().for_each(|w| w.pace(pace.map(Duration::from_millis)));
        std::thread::sleep(Duration::from_millis(1500));
        let runs = |was: &HashMap<u64, u32>| threads().into_iter().map(|(t, n)| n.wrapping_sub(was.get(&t).copied().unwrap_or(0))).sum::<u32>();
        let (told, was, cpu) = (news.load(Relaxed), threads(), crate::bench::used()[0]);
        std::thread::sleep(Duration::from_secs(secs));
        let cost = [(crate::bench::used()[0] - cpu) / secs as f64, runs(&was) as f64 / secs as f64];
        println!("{:<16} {:>6.3} ms/s, {:>5.1} times a second a thread runs", pace.map_or("not at all".into(), |p| format!("every {p} ms")), cost[0], cost[1]);
        assert_eq!(news.load(Relaxed), told, "the interface has heard of it");
        cost
    };
    // The ruler is made before anything is measured.
    crate::bench::per_ms();
    let nothing = go(None, 10);
    let slow = go(Some(5000), 30);
    go(Some(500), 10);
    assert!(slow[0] - nothing[0] <= 0.3, "it costs more than it may");
}
/// Nothing goes on, music plays, somebody talks: whatever then runs, runs all day.
#[test]
#[ignore = "needs a desktop; takes a minute"]
fn quiet_at_rest() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    if std::env::var_os("SMOOTH_T3").is_some() {
        a.st.cfg.alerts.agents = smooth_core::config::Agents::All;
        a.after(Tick::Agents, 0);
    }
    // The start and its table are over.
    a.run_for(11_000);
    let nothing = rest(&mut a, "nothing", 10);

    // The guide to our extension, once its small picture has come to rest: it may stand there for minutes.
    // Its song is paused: music is measured below.
    a.st.track = crate::render::demo(true, None, None).track.map(|t| smooth_platform::media::Track { playing: false, ..t });
    let guide = crate::render::pick(&mut a.st, "web-drop").unwrap().remove(0);
    a.open(guide, None, None);
    a.run_for(2000);
    let guide = rest(&mut a, "the guide", 6);
    a.close(false);
    (a.st.web_guide, a.st.track) = (None, None);
    a.dirty = topic::ALL;
    a.run_for(1500);

    // Two mailboxes at Google, asked every five seconds beside the line that listens.
    let server = served();
    a.set(|c| c.mail.accounts = vec![of_google(0), of_google(1)]);
    a.sync_mail();
    a.run_for(2000);
    assert!(a.st.mail.len() == 2 && a.st.mail.values().all(|s| *s == smooth_platform::mail::Status::Connected), "they are not there");
    a.to.mail.values().for_each(|w| w.pace(Some(Duration::from_secs(5))));
    a.run_for(2000);
    let boxes = rest(&mut a, "two mailboxes", 10);
    a.set(|c| c.mail.accounts.clear());
    a.sync_mail();
    drop(server);

    a.st.track = crate::render::demo(true, None, None).track.map(|mut t| {
        (t.playing, t.position, t.duration, t.at) = (true, 20.0, 240.0, Instant::now());
        t
    });
    a.dirty |= topic::MEDIA;
    a.run_for(1000);
    let over = song_that_plays(&a);
    let music = rest(&mut a, "music", 10);
    over.store(true, Relaxed);

    a.st.track = None;
    crate::render::call(&mut a.st, "on", 12);
    a.st.cfg.bar.order.push(Island::Discord);
    a.dirty = topic::ALL;
    a.run_for(1500);
    let call = rest(&mut a, "a call", 10);
    // Some program shows by its icon in the notification area that it is at work. First nobody sees it, then it is on the bar.
    let icon = icon_that_moves(&mut a, false, 256);
    let hidden = rest(&mut a, "a hidden icon", 6);
    icon.store(true, Relaxed);
    let icon = icon_that_moves(&mut a, true, 256);
    let pinned = rest(&mut a, "one on the bar", 6);
    icon.store(true, Relaxed);
    a.run_for(300);
    // Some program turns the volume, by nothing anybody could tell, and then by a lot.
    let volume = volume_that_moves(&a, 3, 0.02);
    let still = rest(&mut a, "volume, the same", 6);
    volume.store(true, Relaxed);
    let volume = volume_that_moves(&a, 14, 1.0);
    let turned = rest(&mut a, "volume, turned", 6);
    volume.store(true, Relaxed);
    // About twice of what it was when this was written, on a computer that had a lot of other things to do.
    let all = [
        ("nothing", nothing, [10.0, 160.0, 15.0]),
        ("the guide", guide, [10.0, 160.0, 15.0]),
        // The quiet question may add a few times, and nothing to the interface.
        ("two mailboxes", boxes, [10.0, 170.0, 15.0]),
        ("music", music, [24.0, 300.0, 60.0]),
        ("a call", call, [10.0, 160.0, 15.0]),
        ("a hidden icon", hidden, [14.0, 200.0, 45.0]),
        ("one on the bar", pinned, [90.0, 1800.0, 45.0]),
        ("a volume that stays the same", still, [50.0, 1500.0, 420.0]),
        ("a volume that is turned", turned, [220.0, 3000.0, 130.0]),
    ];
    for (name, is, most) in all {
        for (what, is, most) in [("ms of processor a second", is[0], most[0]), ("times a second a thread runs", is[1], most[1]), ("times a second the interface wakes up", is[2], most[2])] {
            assert!(is <= most, "{name}: {is:.1} {what}, and {most} were enough");
        }
    }
}

/// What the notes of a version cost: each scene while it plays and once it is through, and the last page. Whatever the page has
/// come to, it may stand there for an hour, and then nothing may wake anybody for it.
#[test]
#[ignore = "needs a desktop; takes a minute"]
fn the_notes_at_rest() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    let md = include_str!("../../../CHANGELOG.md").split("\n## ").find(|t| t.starts_with("0.3.0")).and_then(|t| t.split_once('\n')).unwrap().1;
    a.st.update.papers = vec![smooth_core::paper::read(smooth_core::release::Version::own(), None, md, "fr")];
    a.memory.unwelcomed = true;
    a.run_for(4000);
    let nothing = rest(&mut a, "nothing", 4);
    a.open(What::Update, None, None);
    a.run_for(200);
    a.notes_held();
    let mut all = vec![];
    for (i, name) in ["toolbox", "drawing", "pinned", "dictation", "the last page"].into_iter().enumerate() {
        if i > 0 {
            a.turn_to(i, true);
        }
        if i < 4 {
            rest(&mut a, &format!("{name}, playing"), 6);
            // Some take longer than that, and what they moved last has to come to rest as well.
            let since = Instant::now();
            while !a.screens.iter().any(|s| s.showcase().is_some_and(|c| c.over())) {
                assert!(since.elapsed() < Duration::from_secs(6), "{name}: it does not end");
                a.run_for(50);
            }
            a.run_for(1600);
        } else {
            a.run_for(2500);
        }
        assert!(!a.waiting(Tick::Perform) && !a.waiting(Tick::Turn), "{name}: something is still due");
        // Of so many seconds, some are not disturbed by other programs.
        all.push((name, rest(&mut a, name, 8)));
    }
    for (name, is) in all {
        assert!(is[2] <= nothing[2] + 1.0 && is[0] <= nothing[0] + 6.0, "{name}: {is:.1?} at rest, and {nothing:.1?} without the notes");
    }
}

/// The processor, the memory and the like are measured for as long as a bar shows them, also when a number is the same as before.
/// Nothing is painted then, and once nobody asked for the next one: it stood still until something else happened, up to a minute.
#[test]
#[ignore = "needs a desktop"]
fn a_number_that_stays_is_measured_again() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    a.st.track = None;
    for i in crate::app::MEASURED.map(|m| m.0) {
        a.st.cfg.bar.order = vec![Island::Apps, i, Island::Status];
        a.dirty = topic::ALL;
        a.run_for(1500);
        assert!(a.in_sight(i), "{i:?} is not on the bar");
        for _ in 0..3 {
            let same = a.st.stats.clone();
            a.cancel(Tick::Stats);
            a.message(crate::jobs::Msg::Stats(same, None));
            a.settle();
            assert!(a.waiting(Tick::Stats), "nobody measures for {i:?} any more");
        }
    }
    a.st.cfg.bar.order = vec![Island::Apps, Island::Status];
    a.dirty = topic::ALL;
    a.run_for(500);
    a.message(crate::jobs::Msg::Stats(a.st.stats.clone(), None));
    a.settle();
    assert!(!a.waiting(Tick::Stats), "it is measured for nobody");
}

/// Millions of cycles each of our threads has used, and the window manager, which has to show what we do.
fn cycles() -> (HashMap<u64, u64>, u64) {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQuerySystemInformation(class: u32, to: *mut u64, size: u32, needs: *mut u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
    }
    let of = |t: u64| unsafe {
        let h = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, t as u32).ok()?;
        let mut n = 0;
        QueryThreadCycleTime(h, &mut n);
        let _ = CloseHandle(h);
        Some((t, n))
    };
    let mut all = vec![0u64; 1 << 18];
    let mut needs = 0;
    while unsafe { NtQuerySystemInformation(5, all.as_mut_ptr(), all.len() as u32 * 8, &mut needs) } != 0 {
        all.resize(needs as usize / 8 + (1 << 15), 0);
    }
    let (mut at, mut dwm) = (0, 0);
    loop {
        let len = (all[(at + 0x38) / 8] & 0xffff) as usize / 2;
        // The first has no name.
        let name = if len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(all[(at + 0x40) / 8] as *const u16, len) } };
        if String::from_utf16_lossy(name) == "dwm.exe" {
            dwm += all[(at + 0x18) / 8];
        }
        match all[at / 8] as u32 {
            0 => break,
            n => at += n as usize,
        }
    }
    (threads().into_keys().filter_map(of).collect(), dwm)
}
/// The evening of somebody with three screens: a film in the browser shown as music, a call in Discord, and an icon in the
/// notification area that moves all the time. Everything at once, or only `SMOOTH_ONLY=nothing`, `music`, `call`,
/// `icon` or `new`, for one that never shows the same twice, or several of them with commas; `SMOOTH_SECS` long. And the volume, turned by
/// another program (`volume`), while its slider can be seen (`panel`), or by a key that is held down (`keys`).
#[test]
#[ignore = "needs a desktop; measures"]
fn the_users_evening() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let only = std::env::var("SMOOTH_ONLY").unwrap_or("music,call,icon".into());
    let is = |p: &str| only.split(',').any(|o| o == p);
    let secs = std::env::var("SMOOTH_SECS").ok().and_then(|n| n.parse().ok()).unwrap_or(8u64);
    let (_queue, mut a) = begin();
    a.st.cfg.bar.sizes.insert(Island::Music, smooth_core::config::Width::Wide);
    let mut over = vec![];
    if is("music") {
        a.st.track = crate::render::demo(true, None, None).track.map(|mut t| {
            (t.playing, t.position, t.duration, t.at) = (true, 20.0, 240.0, Instant::now());
            t
        });
        a.dirty = topic::ALL;
        a.run_for(300);
        over.push(song_that_plays(&a));
    }
    if is("call") {
        crate::render::call(&mut a.st, "on", 12);
        a.st.cfg.bar.order.push(Island::Discord);
        a.dirty = topic::ALL;
    }
    // Without the widgets that say every two seconds how much the computer has to do.
    if is("bare") {
        a.st.cfg.bar.order.retain(|i| !matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network));
        a.dirty = topic::ALL;
    }
    // An animation that goes round, or never the same picture.
    for (_, pictures) in [("icon", 24), ("new", 256)].into_iter().filter(|i| is(i.0)) {
        over.push(icon_that_moves(&mut a, true, pictures));
    }
    // Only the apps and the clock on the other two.
    if std::env::var_os("SMOOTH_LIGHT").is_some() {
        let plugs = a.st.plugs.clone();
        a.st.cfg.bar.lighten(&plugs);
        a.dirty = topic::ALL;
    }
    // Whatever is said to the sound goes nowhere: this must not turn the volume of the computer.
    let (audio, _heard) = std::sync::mpsc::channel();
    a.to.audio = audio;
    if is("volume") || is("panel") || is("keys") {
        a.st.cfg.bar.sizes.insert(Island::System, smooth_core::config::Width::Wide);
        a.dirty = topic::ALL;
    }
    // Another program turns it, the same while the panel with the slider is open, and somebody holds a key down.
    if is("panel") {
        a.open(What::Quick(crate::state::Quick::Main), None, None);
    }
    if is("volume") || is("panel") {
        over.push(volume_that_moves(&a, 14, 1.0));
    }
    if is("keys") {
        use smooth_platform::keys::Key;
        let (send, off) = (a.link.post(crate::jobs::Msg::Key), Arc::new(AtomicBool::new(false)));
        over.push(off.clone());
        std::thread::spawn(move || {
            for n in (0..60).cycle().take_while(|_| !off.load(Relaxed)) {
                send(if n < 30 { Key::VolumeUp } else { Key::VolumeDown });
                std::thread::sleep(Duration::from_millis(33));
            }
        });
    }
    a.run_for(2500);
    let per = crate::bench::per_ms();
    println!("process {}", std::process::id());
    let (sums, was, ran, all, begun) = (smooth_compose::tally::sums(), cycles(), threads(), crate::bench::used()[0], Instant::now());
    rest(&mut a, &only, secs);
    let (now, all, time) = (cycles(), crate::bench::used()[0] - all, begun.elapsed().as_secs_f64());
    let mut each: Vec<(String, f64, u32, f64)> = vec![];
    let runs = threads();
    for (t, n) in &now.0 {
        let ms = (n - was.0.get(t).copied().unwrap_or(0)) as f64 / per / time;
        let times = runs.get(t).copied().unwrap_or(0).wrapping_sub(ran.get(t).copied().unwrap_or(0)) as f64 / time;
        let name = name_of(*t);
        match each.iter_mut().find(|e| e.0 == name) {
            Some(e) => (e.1, e.2, e.3) = (e.1 + ms, e.2 + 1, e.3 + times),
            None => each.push((name, ms, 1, times)),
        }
    }
    each.sort_by(|a, b| b.3.total_cmp(&a.3));
    let often: Vec<String> = each.iter().take(8).map(|e| format!("{} {:.1}", e.0, e.3)).collect();
    println!("  times a second a thread begins to run: {}", often.join(", "));
    each.sort_by(|a, b| b.1.total_cmp(&a.1));
    let each: Vec<String> = each.iter().take(8).map(|e| format!("{} ({}) {:.2}", e.0, e.2, e.1)).collect();
    println!("  in all {:.1} ms/s, by threads: {}", all / time, each.join(", "));
    let names = ["paint", "pixels", "surface", "text", "layout", "refresh", "move"];
    let sums: Vec<String> = names.iter().zip(smooth_compose::tally::sums()).zip(sums).map(|((n, a), b)| format!("{n} {:.1}", (a - b) as f64 / time)).collect();
    println!("  each second: {}; the window manager {:.0} ms/s", sums.join(", "), (now.1 - was.1) as f64 / per / time);
    over.into_iter().for_each(|o| o.store(true, Relaxed));
}

/// What a dictation costs: us, the thread that draws, and the window manager. A recording stands in for the microphone (`SMOOTH_VOICE`), and the
/// files of the engine are those in `SMOOTH_MODELS`.
#[test]
#[ignore = "needs a desktop, the files of the engine and a recording"]
fn what_talking_costs() {
    if ["SMOOTH_HOME", "SMOOTH_MODELS", "SMOOTH_VOICE"].iter().any(|n| std::env::var_os(n).is_none()) {
        return;
    }
    let (_queue, mut a) = begin();
    crate::dictation::live::bring_files();
    let per = crate::bench::per_ms();
    let go = |a: &mut App, name: &str| {
        let (own, all, was, begun) = (fluid::own(), fluid::all_threads(), cycles().1, Instant::now());
        let is = rest(a, name, 8);
        let time = begun.elapsed().as_secs_f64();
        let costs = [fluid::own() - own, fluid::all_threads() - all, (cycles().1 - was) as f64 / per].map(|v| v / time);
        println!("  {name}: the interface {:.1} ms/s, all our threads {:.1}, the window manager {:.1}", costs[0], costs[1], costs[2]);
        (is, costs)
    };
    a.run_for(4000);
    let (nothing, _) = go(&mut a, "nothing");
    a.begin_dictation(1);
    a.run_for(1000);
    assert!(a.st.voice.live);
    let (_, talking) = go(&mut a, "talking");
    assert!(!a.st.voice.text.is_empty());
    println!("  private memory while talking: {:.1} MB", weigh(&a).private);
    a.end_dictation();
    a.run_for(1500);
    smooth_platform::dictate::let_go();
    let (after, _) = go(&mut a, "nothing again");
    println!("  private memory afterwards: {:.1} MB", weigh(&a).private);
    assert!(talking[0] < 120.0, "drawing takes {:.1} ms of each second", talking[0]);
    assert!(after[0] <= nothing[0] + 3.0 && after[2] <= nothing[2] + 3.0, "something goes on after a dictation");
}

/// Bars that differ cost no more than three that are alike, and what no screen shows costs nothing at all.
#[test]
#[ignore = "needs a desktop"]
fn other_bars_cost_no_more() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    a.st.track = crate::render::demo(true, None, None).track.map(|mut t| {
        (t.playing, t.position, t.duration, t.at) = (true, 20.0, 240.0, Instant::now());
        t
    });
    a.dirty = topic::ALL;
    let over = [song_that_plays(&a), icon_that_moves(&mut a, true, 24)];
    let each = |a: &mut App| {
        a.run_for(2500);
        let (was, begun) = (smooth_compose::tally::sums(), Instant::now());
        a.run_for(6000);
        let time = begun.elapsed().as_secs_f64();
        smooth_compose::tally::sums().iter().zip(was).map(|(a, b)| (a - b) as f64 / time).collect::<Vec<f64>>()
    };
    let alike = each(&mut a);
    assert!(a.waiting(Tick::Stats));
    let plugs = a.st.plugs.clone();
    a.set(|c| c.bar.lighten(&plugs));
    let light = each(&mut a);
    assert!(a.waiting(Tick::Stats), "the main screen still shows them");
    println!("each second, three alike: {alike:.1?}\none full and two light:   {light:.1?}");
    // Paintings and their pixels, and how often a bar was looked at. A second more or less of the clock is no difference.
    for n in [0, 1, 4, 5] {
        assert!(light[n] <= alike[n] * 1.05 + 1.0, "{n}: {} and not {}", light[n], alike[n]);
    }
    a.set(|c| c.bar.order.retain(|i| !matches!(i, Island::Memory | Island::Cpu | Island::Network)));
    let none = each(&mut a);
    println!("and nothing measured:     {none:.1?}");
    assert!(!a.waiting(Tick::Stats), "nobody shows them, and they are still measured");
    over.into_iter().for_each(|o| o.store(true, Relaxed));
}

/// Everything is painted on another device while the bar and the settings are there: not one picture in between is another one.
#[test]
#[ignore = "needs a desktop"]
fn another_device_is_not_seen() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    // Their numbers are other ones all the time.
    a.st.cfg.bar.order.retain(|i| !matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network));
    a.dirty = topic::ALL;
    a.open(What::Settings(crate::state::Page::Look), None, None);
    a.run_for(2500);
    let wins: Vec<(isize, i32, i32)> = a.screens.all_mut().map(|s| (s.show, s.m.w, s.m.h)).collect();
    let look = |w: &(isize, i32, i32)| crate::film::shot(w.0, w.1, w.2);
    let differs = |a: &mut App, was: &[Vec<u8>]| {
        a.run_for(1);
        let all = wins.iter().zip(was).map(|(w, was)| look(w).iter().zip(was).filter(|(a, b)| a.abs_diff(**b) > 2).count());
        all.max().unwrap()
    };
    // The bar shows what really is open on this computer, so now and then something moves by itself. Then it is tried again.
    let (mut same, mut seen) = (0, vec![]);
    while same < 3 && seen.len() < 12 {
        a.run_for(300);
        let was: Vec<_> = wins.iter().map(look).collect();
        assert!(was.iter().all(|p| p.as_chunks::<4>().0.iter().any(|c| c[..3] != [0; 3])), "there is nothing to be seen at all");
        a.go_on_with(smooth_compose::Gfx::begin());
        let news: Vec<usize> = (0..8).map(|_| differs(&mut a, &was)).collect();
        same += news.iter().all(|n| *n == 0) as usize;
        seen.push(news);
    }
    assert_eq!(same, 3, "{seen:?}");
    println!("{seen:?}");
}

/// Volumes and icons that are painted where they lie look like a bar that is laid out from the beginning, on every screen.
#[test]
#[ignore = "needs a desktop"]
fn what_is_painted_in_place_looks_the_same() {
    use crate::overlay::Slot;
    use crate::state::Act;
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    a.st.cfg.bar.order.retain(|i| !matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network));
    a.st.cfg.bar.sizes.insert(Island::System, smooth_core::config::Width::Wide);
    a.st.sound.volume = 0.4;
    let icon = icon_that_moves(&mut a, true, 256);
    a.run_for(600);
    icon.store(true, Relaxed);
    a.run_for(1500);
    let wins: Vec<(isize, i32, i32)> = a.screens.all_mut().map(|s| (s.show, s.m.w, s.m.h)).collect();
    let look = || wins.iter().map(|w| crate::film::shot(w.0, w.1, w.2)).collect::<Vec<_>>();
    // How much differs on each screen, and between which columns.
    let apart = |a: &[Vec<u8>], b: &[Vec<u8>]| {
        let one = |a: &[u8], b: &[u8], wide: i32| {
            let at: Vec<usize> = a.iter().zip(b).enumerate().filter(|(_, (a, b))| a.abs_diff(**b) > 2).map(|(i, _)| i / 4 % wide as usize).collect();
            if let (Some(l), Some(r)) = (at.iter().min(), at.iter().max()) {
                println!("  {l} to {r} of {wide}");
            }
            at.len()
        };
        a.iter().zip(b).zip(&wins).map(|((a, b), w)| one(a, b, w.1)).collect::<Vec<_>>()
    };
    // This must not turn the volume of the computer.
    let (audio, _heard) = std::sync::mpsc::channel();
    a.to.audio = audio;
    // The icons have layers of their own, as have the sign of the sound and its number, and nobody could tell.
    let page = |a: &mut App, on: bool| {
        crate::views::quick::ON_THE_PAGE.set(on);
        a.dirty = topic::ALL;
        a.run_for(900);
        look()
    };
    let alike = (0..4).any(|_| {
        let differs = apart(&page(&mut a, false), &page(&mut a, true));
        println!("on layers and on the page: {differs:?}");
        differs.iter().all(|n| *n == 0)
    });
    assert!(alike, "they look different on layers of their own");
    page(&mut a, false);
    for (volume, muted) in [(0.57, false), (0.572, false), (0.07, false), (0.33, false), (0.336, false), (1.0, false), (0.99, false), (0.99, true), (0.2, false)] {
        // The bar shows what really is open on this computer, so something may have moved by itself.
        let right = (0..4).any(|_| {
            let was = a.st.sound.clone();
            (a.st.sound.volume, a.st.sound.muted) = (volume, muted);
            a.sounds(was);
            a.run_for(700);
            let is = look();
            let says = a.screens.iter().all(|s| {
                let page = &s.surface(Slot::Bar(Island::System)).unwrap().page;
                page.order().into_iter().filter_map(|p| page.spot(p)).any(|s| matches!(&s.act, Act::Toggle(What::Quick(_))) && s.detail.ends_with(&crate::views::bar::percent(volume)))
            });
            let differs = apart(&is, &page(&mut a, true));
            page(&mut a, false);
            println!("{volume} {muted}: {differs:?} {says}");
            says && differs.iter().all(|n| *n == 0)
        });
        assert!(right, "{volume} {muted}");
    }
    // Held down, a key paints nothing but the number, and at the end it is as if the bar had been laid out for it.
    a.st.sound.volume = 0.5;
    let held = |a: &mut App, steps: i32| {
        for _ in 0..6 {
            a.volume(steps);
            a.run_for(30);
        }
        a.st.volume_until = Some(Instant::now() + Duration::from_secs(60));
        a.run_for(900);
        look()
    };
    let right = (0..4).any(|_| {
        let is = held(&mut a, 2);
        let differs = apart(&is, &page(&mut a, true));
        page(&mut a, false);
        let back = apart(&is, &held(&mut a, -2));
        println!("held down: {differs:?}, and back: {back:?}");
        a.volume(12);
        differs.iter().all(|n| *n == 0) && back.iter().all(|n| *n > 0)
    });
    assert!(right, "a key that is held down leaves another picture");
}

/// The waves are where the music says, on the way there as well, and a clock of the compositor that begins anew is not seen.
#[test]
#[ignore = "needs a desktop"]
fn the_waves_follow_the_clock() {
    use crate::overlay::Slot;
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    a.st.track = crate::render::demo(true, None, None).track.map(|mut t| {
        (t.playing, t.at) = (true, Instant::now());
        t
    });
    a.dirty = topic::ALL;
    a.run_for(1200);
    smooth_platform::audio::stop_listening();
    a.run_for(300);
    let s = &a.screens[1];
    let (r, k) = (s.surface(Slot::Bar(Island::Music)).unwrap().page.out.wave.expect("no waves").0, s.scale);
    let at = s.island(Island::Music).unwrap();
    let (x, y, w, h) = (((at.x + r.x) * k) as usize, ((at.y + r.y) * k) as usize, (r.w * k) as usize, (r.h * k) as usize);
    let (win, wide, high) = (s.show, s.m.w, s.m.h);
    // How high the bars stand together.
    let stands = || {
        let p = crate::film::shot(win, wide, high);
        (y..y + h).flat_map(|y| (x..x + w).map(move |x| (y * wide as usize + x) * 4)).map(|i| p[i..i + 3].iter().map(|c| *c as f64).sum::<f64>()).sum::<f64>()
    };
    let dance = |a: &mut App, v: [f32; 5], ms: u64| {
        a.gfx.dance.to(&v, Duration::from_millis(ms)).unwrap();
        a.run_for(ms + 120);
    };
    dance(&mut a, [0.0; 5], 1);
    let low = stands();
    dance(&mut a, [1.0; 5], 1);
    let high = stands();
    assert!(high > low * 1.3, "nothing moves: {low} {high}");
    let part = |v: f64| (v - low) / (high - low);
    dance(&mut a, [0.5; 5], 1);
    let half = part(stands());
    assert!((half - 0.5).abs() < 0.12, "half of the way is {half}");
    dance(&mut a, [0.0; 5], 1);
    // Each look goes a good half of the way that is left, and takes as long as it is told.
    for round in 0..3 {
        a.gfx.dance.steps(&[[1.0; 5]; 2], Duration::from_millis(500)).unwrap();
        let (begun, mut seen) = (Instant::now(), vec![]);
        while begun.elapsed() < Duration::from_millis(1300) {
            a.run_for(1);
            seen.push((begun.elapsed().as_secs_f64(), part(stands())));
        }
        assert!(seen.windows(2).all(|w| w[1].1 >= w[0].1 - 0.02), "they only rise: {seen:?}");
        let near = |t: f64| seen.iter().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).unwrap().1;
        println!("round {round}: {:.2} after half a second, {:.2} after a whole one, {:.2} in the end", near(0.5), near(1.0), seen.last().unwrap().1);
        assert!((near(0.5) - 0.55).abs() < 0.12 && (seen.last().unwrap().1 - 0.80).abs() < 0.12);
        a.gfx.dance.steps(&[[0.0; 5]; 2], Duration::from_millis(33)).unwrap();
        a.run_for(250);
        assert!(part(stands()).abs() < 0.02, "silence is silence");
    }
}
