// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Is there anything that holds up what moves? Every panel is opened and closed, every page is turned, words are typed, and meanwhile a
//! song plays and an icon in the notification area moves. What glides is moved by the compositor and goes on whatever this thread does. But what
//! begins has to wait for it, so each time it was busy is held against the pictures of a screen: how many begin without an answer.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast nothing_holds_up -- --ignored --nocapture`. `SMOOTH_ONLY=nothing`: without song and
//! icon. `SMOOTH_EACH=<file>`: every movement on a line of its own, to put several runs together: what else runs on the computer only ever adds
//! to the time.
use super::*;
use crate::calendar::Diary;
use crate::state::{Field, Page};

const RATES: [f64; 5] = [120.0, 165.0, 240.0, 360.0, 480.0];
/// More than that at one go is too much while something moves, in milliseconds.
const MUCH: f64 = 4.0;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
}
/// How many cycles go by in a millisecond.
fn rate() -> f64 {
    static RATE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *RATE.get_or_init(|| {
        let ticks = || unsafe { std::arch::x86_64::_rdtsc() };
        let (since, was) = (Instant::now(), ticks());
        std::thread::sleep(Duration::from_millis(50));
        (ticks() - was) as f64 / (since.elapsed().as_secs_f64() * 1000.0)
    })
}
/// Milliseconds this thread has run so far. Unlike the clock it stands still while another program has the processor.
pub fn own() -> f64 {
    let (rate, mut n) = (rate(), 0);
    unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n) };
    n as f64 / rate
}
/// The same for all threads together. Pixels are filled by others than the one that asks for them.
pub fn all_threads() -> f64 {
    let (rate, mut n) = (rate(), 0);
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) };
    n as f64 / rate
}

/// All movements of a kind.
#[derive(Default)]
struct Kind {
    name: &'static str,
    /// What was moved, and for how long the thread was busy each time it was awake: by the clock, and of that by itself.
    each: Vec<(String, Vec<f64>, Vec<f64>)>,
}
impl Kind {
    fn new(name: &'static str) -> Kind {
        Kind { name, each: vec![] }
    }
    /// Do this, and go on as the main loop does.
    fn go(&mut self, a: &mut App, what: &str, ms: u64, act: impl FnOnce(&mut App)) {
        let begin = Instant::now();
        let end = begin + Duration::from_millis(ms);
        let (mut woke, mut busy, mut ran, mut alone) = (begin, vec![], own(), vec![]);
        act(a);
        loop {
            let next = a.settle();
            busy.push(woke.elapsed().as_secs_f64() * 1000.0);
            alone.push(own() - ran);
            if Instant::now() >= end {
                break;
            }
            woke = a.wait(Some(next.map_or(end, |n| n.min(end))));
            ran = own();
            a.turn();
        }
        self.each.push((what.into(), busy, alone));
    }
    fn say(&self) {
        let mut all: Vec<f64> = self.each.iter().flat_map(|e| &e.1).copied().collect();
        all.sort_by(f64::total_cmp);
        let missed = RATES.map(|hz| all.iter().map(|ms| (ms * hz / 1000.0).floor()).sum::<f64>() / self.each.len() as f64);
        let worst = |e: &(String, Vec<f64>, Vec<f64>)| e.1.iter().copied().fold(0.0, f64::max);
        let mut first: Vec<f64> = self.each.iter().map(worst).collect();
        first.sort_by(f64::total_cmp);
        let mut slow: Vec<_> = self.each.iter().filter(|e| worst(e) > MUCH).collect();
        slow.sort_by(|a, b| worst(b).total_cmp(&worst(a)));
        let slow: Vec<String> = slow.iter().take(6).map(|e| format!("{} {:.1}", e.0, worst(e))).collect();
        println!(
            "{:<16}| {:>3} | {:>6.2} {:>6.2} {:>6.2} | {:>7.1} | {:>5.2} {:>5.2} {:>5.2} {:>5.2} {:>5.2} | {:>3} {}",
            self.name,
            self.each.len(),
            first[first.len() / 2],
            first[first.len() * 9 / 10],
            first[first.len() - 1],
            all.iter().sum::<f64>() / self.each.len() as f64,
            missed[0],
            missed[1],
            missed[2],
            missed[3],
            missed[4],
            all.iter().filter(|ms| **ms > MUCH).count(),
            slow.join(", ")
        );
        if let Some(to) = std::env::var_os("SMOOTH_EACH") {
            use std::io::Write;
            let line = |v: &[f64]| v.iter().map(|ms| format!("{ms:.3}")).collect::<Vec<_>>().join(" ");
            let mut f = std::fs::File::options().append(true).create(true).open(to).unwrap();
            for (n, (what, busy, alone)) in self.each.iter().enumerate() {
                writeln!(f, "{}|{n}|{what}|{}|{}", self.name, line(busy), line(alone)).unwrap();
            }
        }
    }
}

#[test]
#[ignore = "needs a desktop; measures, and takes a minute"]
fn nothing_holds_up_what_moves() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    let a = &mut a;
    let evening = std::env::var("SMOOTH_ONLY").as_deref() != Ok("nothing");
    // The first time it finds out how fast the processor counts, and that takes a while.
    own();
    let mut over = vec![];
    if evening {
        a.st.track = crate::render::demo(true, None, None).track.map(|mut t| {
            (t.playing, t.position, t.duration, t.at) = (true, 20.0, 240.0, Instant::now());
            t
        });
        over.push(song_that_plays(a));
        over.push(icon_that_moves(a, true, 24));
    }
    let (audio, _heard) = std::sync::mpsc::channel();
    a.to.audio = audio;
    let [mut opens, mut again, mut closes, mut turns, mut types, mut days] = ["a panel opens", "and once more", "it closes", "a page is turned", "a key is hit", "in the calendar"].map(Kind::new);
    let places = PLACES.iter().filter(|p| !["themes", "arranging", "screens", "covers", "typing", "menu", "shot"].contains(p) && !p.starts_with("settings"));
    for name in places {
        let was = a.st.cfg.clone();
        let track = a.st.track.clone();
        let Some(what) = crate::render::pick(&mut a.st, name).and_then(|w| w.into_iter().next()) else { continue };
        a.st.track = track;
        a.dirty = topic::ALL;
        a.run_for(150);
        for kind in [&mut opens, &mut again] {
            kind.go(a, name, 550, |a| a.open(what.clone(), Some(1), None));
            closes.go(a, name, 400, |a| a.close(false));
        }
        a.st.cfg = was;
    }
    a.open(What::Settings(Page::General), None, None);
    a.run_for(900);
    for p in Page::ALL.iter().chain(&Page::ALL[..3]) {
        turns.go(a, &format!("{p:?}"), 400, |a| a.open(What::Settings(*p), None, None));
    }
    a.close_window();
    a.run_for(500);
    a.open(What::Start, None, None);
    a.run_for(900);
    for word in ["notes", "param", "expl"] {
        for c in word.chars() {
            types.go(a, word, 90, |_| crate::win::push(crate::win::Ev::Char(c)));
        }
        a.st.drafts.insert(Field::Search, Default::default());
        a.dirty |= topic::EDIT | topic::SEARCH;
        a.run_for(300);
    }
    a.close(false);
    a.run_for(500);
    a.open(What::Home, None, None);
    a.run_for(900);
    for (name, act) in diary(a) {
        days.go(a, name, 500, |a| a.diary(act));
    }
    a.close(false);
    println!("\n{:<16}| {:>3} | {:^20} | {:>7} | {:^29} | more than {MUCH} ms at one go", "", "", "longest at one go ms", "busy ms", "missed at 120 165 240 360 480");
    for k in [opens, again, closes, turns, types, days] {
        k.say();
    }
    over.into_iter().for_each(|o| o.store(true, Relaxed));
}
/// Every way the large calendar changes, one after the other.
fn diary(a: &App) -> [(&'static str, Diary); 8] {
    [
        ("opens", Diary::Grow(a.st.today())),
        ("next month", Diary::Turn(1)),
        ("today", Diary::Today),
        ("week", Diary::Week(true)),
        ("month", Diary::Week(false)),
        ("hours", Diary::Hours(true)),
        ("list", Diary::Hours(false)),
        ("closes", Diary::Shrink),
    ]
}
/// The same few panels for as long as somebody looks on with a profiler. `SMOOTH_ONLY`: which ones, or `pages` for those of the
/// settings, or `days` for the steps in the large calendar. `SMOOTH_SECS`: for how long, `SMOOTH_COLD`: every time as if none had
/// been open for a while.
#[test]
#[ignore = "needs a desktop; to be looked at from outside"]
fn a_panel_over_and_over() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    let a = &mut a;
    own();
    let only = std::env::var("SMOOTH_ONLY").unwrap_or("quick,home,notes,player".into());
    let secs = std::env::var("SMOOTH_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
    let mut kinds = ["it opens", "it closes"].map(Kind::new);
    let mut whats = vec![];
    match only.as_str() {
        "pages" => a.open(What::Settings(Page::General), None, None),
        "days" => a.open(What::Home, None, None),
        _ => {}
    }
    a.run_for(600);
    for name in only.split(',') {
        whats.extend(crate::render::pick(&mut a.st, name).and_then(|w| w.into_iter().next()).map(|w| (name, w)));
    }
    a.dirty = topic::ALL;
    let cold = std::env::var_os("SMOOTH_COLD").is_some();
    let round = |a: &mut App, kinds: &mut [Kind; 2]| {
        if only == "pages" {
            Page::ALL.iter().for_each(|p| kinds[0].go(a, &format!("{p:?}"), 350, |a| a.open(What::Settings(*p), None, None)));
        }
        if only == "days" {
            diary(a).into_iter().for_each(|(name, act)| kinds[0].go(a, name, 400, |a| a.diary(act)));
        }
        for (name, what) in &whats {
            if cold {
                a.give_back();
            }
            kinds[0].go(a, name, 450, |a| a.open(what.clone(), Some(1), None));
            kinds[1].go(a, name, 350, |a| a.close(false));
        }
    };
    // What happens only once is over.
    round(a, &mut ["", ""].map(Kind::new));
    println!("process {}", std::process::id());
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        round(a, &mut kinds);
    }
    kinds.iter().filter(|k| !k.each.is_empty()).for_each(Kind::say);
}
