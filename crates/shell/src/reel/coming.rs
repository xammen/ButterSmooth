// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar comes, and goes. `SMOOTH_FILM_ONLY` picks one of the films by a part of its name.
use super::*;
use crate::overlay::Show;
use smooth_core::config::{BarStyle, Edge};
use smooth_motion::Style;

/// The bar somebody might have. Nothing in it belongs to anybody.
fn bar(dark: bool) -> State {
    crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut st = crate::render::demo(dark, None, Some(smooth_core::color::BUTTER));
    crate::render::pick(&mut st, "dock").unwrap();
    st.cfg.bar.order = vec![Island::Apps, Island::Music, Island::Ai, Island::System, Island::Status];
    // Nothing on it moves by itself.
    st.track.as_mut().unwrap().playing = false;
    (st.code, st.attention) = (None, Default::default());
    let apps: Vec<String> = st.tasks.iter().map(|t| t.id.clone()).collect();
    for id in apps {
        let p = crate::icons::load(&id, None);
        st.icons.borrow_mut().insert(id, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
    }
    st
}
/// Something that happens after so many milliseconds.
type Later = (u64, Act);
type Act = fn(&mut Set);
struct Scene {
    name: &'static str,
    st: State,
    how: Show,
    style: Style,
    /// A maximised window reaches the edge.
    docked: bool,
    leaves: bool,
    late: Vec<Later>,
}
/// When Explorer does what, in milliseconds since the first picture was on the screen, as in the traces of real starts: the
/// taskbars are out of sight, there is no room, there is room for us, all is done. It shows a taskbar again in between.
const GONE: u64 = 300;
const NO_ROOM: u64 = 330;
const ROOM: u64 = 800;
const SETTLED: u64 = 880;
/// How tall the taskbar of Windows is.
const TASKBAR: i32 = 48;

fn scenes() -> Vec<Scene> {
    let one = |name, how, style, docked, change: fn(&mut State)| {
        let mut st = bar(true);
        change(&mut st);
        Scene { name, st, how, style, docked, leaves: false, late: vec![] }
    };
    let late = |s: Scene, late| Scene { late, ..s };
    let exit = |s: Scene| Scene { leaves: true, ..s };
    let (full, dynamic, calm) = (Show::Full, Style::Springy, Style::Calm);
    let same: fn(&mut State) = |_| {};
    let quiet: fn(&mut State) = |st| st.track = None;
    let islands: fn(&mut State) = |st| st.cfg.bar.style = BarStyle::Islands;
    let song: fn(&mut Set) = |s| s.st.track = bar(true).track;
    vec![
        one("attached", full, calm, true, same),
        one("attached-light", full, calm, true, |st| *st = bar(false)),
        one("attached-top", full, calm, true, |st| st.cfg.bar.edge = Edge::Top),
        one("attached-apart", full, calm, true, |st| st.cfg.bar.join(Island::Start, Island::Status, false)),
        one("desktop", full, calm, false, same),
        one("desktop-dynamic", full, dynamic, false, same),
        one("desktop-light", full, calm, false, |st| *st = bar(false)),
        one("desktop-top", full, dynamic, false, |st| st.cfg.bar.edge = Edge::Top),
        one("islands", full, calm, false, islands),
        one("joined", full, calm, false, |st| {
            st.cfg.bar.style = BarStyle::Islands;
            st.cfg.bar.join(Island::Music, Island::Ai, false);
        }),
        one("start-apart", full, dynamic, false, |st| st.cfg.bar.join(Island::Start, Island::Status, false)),
        // The song is known before anything is seen, or only while the bar is coming.
        late(one("song-soon", full, calm, true, quiet), vec![(400, song)]),
        late(one("song-late", full, calm, true, quiet), vec![(1250, song)]),
        late(one("song-late-desktop", full, calm, false, quiet), vec![(560, song)]),
        // A window is restored, and one is maximised, in the middle of it.
        late(one("restored-early", full, calm, true, same), vec![(500, |s| _ = s.o.join_edge(false))]),
        late(one("restored", full, calm, true, same), vec![(1200, |s| _ = s.o.join_edge(false))]),
        late(one("maximised", full, calm, false, same), vec![(700, |s| _ = s.o.join_edge(true))]),
        late(one("maximised-early", full, calm, false, same), vec![(200, |s| _ = s.o.join_edge(true))]),
        // On this screen windows go on reaching under the bar after it has come.
        late(one("cramped", full, calm, true, same), vec![(860, |s| s.o.has_room(false, s.motion).unwrap()), (2100, |s| s.o.has_room(true, s.motion).unwrap())]),
        one("handover", Show::Over, calm, true, |st| st.track.as_mut().unwrap().title = "Another Song".into()),
        one("handover-desktop", Show::Over, calm, false, same),
        one("crash", Show::Quiet, calm, true, same),
        one("rise", Show::Rise, calm, false, same),
        exit(one("exit-attached", full, calm, true, same)),
        exit(one("exit", full, calm, false, same)),
        exit(one("exit-islands", full, calm, false, islands)),
    ]
}
/// How much of two pictures is not the same.
fn change(a: &Frame, b: &Frame) -> f32 {
    a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32 / 1e4
}
/// Every frame, for the script that makes a moving picture of them: width, height, and then for each its time and pixels.
fn raw(name: &str, film: &[Frame]) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let mut all = [SCREEN.0 as u32, TALL as u32, film.len() as u32].map(u32::to_le_bytes).concat();
    for f in film {
        all.extend(f.ms.to_le_bytes());
        all.extend(&f.px);
    }
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.raw")), all).unwrap();
}

/// What is around the bar, for the same script: the taskbar of Windows by its opacity, how much windows keep off the edge, and
/// for how long there is a picture of the bar before this one.
fn world(how: Show, docked: bool, dark: bool, leaves: Option<u64>) -> String {
    let (taskbar, room) = match (leaves, how) {
        // It comes back when ours is gone, and windows go along with it.
        (Some(t), _) => (vec![(t + 19, 0.0), (t + 20, 1.0)], vec![(0, 42), (t + 60, 48)]),
        (_, Show::Full) if docked => (vec![(GONE - 11, 1.0), (GONE - 10, 0.0)], vec![(0, TASKBAR), (NO_ROOM, 0), (ROOM, 42)]),
        (_, Show::Full) => ((0..=14).map(|i| (i * 20, i as f32 / 14.0)).map(|(t, p)| (t, 1.0 - p * p * (3.0 - 2.0 * p))).collect(), vec![(0, TASKBAR), (NO_ROOM, 0), (ROOM, 42)]),
        _ => (vec![(0, 0.0)], vec![(0, 42)]),
    };
    let hold = if how == Show::Over { "340" } else { "0" };
    format!(r#"{{"taskbar":{taskbar:?},"room":{room:?},"hold":{hold},"window":{docked},"light":{}}}"#, !dark).replace('(', "[").replace(')', "]")
}
/// Milliseconds on the clock of the films.
pub fn clock() -> f64 {
    unsafe extern "system" {
        fn QueryPerformanceCounter(now: *mut i64) -> i32;
        fn QueryPerformanceFrequency(per: *mut i64) -> i32;
    }
    let (mut now, mut per) = (0, 0);
    unsafe {
        QueryPerformanceCounter(&mut now);
        QueryPerformanceFrequency(&mut per);
    }
    now as f64 * 1000.0 / per as f64
}
/// From the moment the ground is there nothing behind it may be seen: neither a taskbar, however often Explorer shows it, nor
/// a gap between it and the window above.
fn nothing_behind(name: &str, film: &[Frame], tall: u64, until: f32) {
    let lowest = |f: &Frame, rows: i32| (0..rows).flat_map(|y| (0..SCREEN.0).map(move |x| (x, TALL - 1 - y))).map(|(x, y)| f.at(x as usize, y as usize)[3]).min().unwrap_or(255);
    for f in film {
        // The same moments as in `world`.
        let rows = if f.ms < (GONE - 11) as f32 {
            0
        } else if f.ms < tall as f32 {
            TASKBAR
        } else {
            42
        };
        assert!(f.ms > until || lowest(f, rows) >= 254, "{name}: something shines through after {:.0} ms", f.ms);
    }
    println!("   nothing is seen behind the ground from {} ms on", GONE - 11);
}

#[test]
#[ignore = "needs a desktop; writes films"]
fn the_bar_comes() {
    on_stage();
    for s in scenes() {
        if std::env::var("SMOOTH_FILM_ONLY").is_ok_and(|o| !o.split(',').any(|o| o == s.name)) {
            continue;
        }
        let Scene { name, st, how, style, docked, leaves, late } = s;
        let (top, dark) = (st.cfg.bar.edge == Edge::Top, st.pal.dark);
        let around = |leaves| {
            if let Ok(dir) = std::env::var("SMOOTH_FILM") {
                std::fs::write(std::path::Path::new(&dir).join(format!("{name}.json")), world(how, docked, dark, leaves)).unwrap();
            }
        };
        around(None);
        let mut set = Set::new(st).unwrap();
        set.motion.style = style;
        if top {
            // The other end of the screen.
            set.camera._stage.Children().unwrap().First().unwrap().Current().unwrap().SetOffset(Vector3::default()).unwrap();
        }
        set.o.join_edge(docked);
        set.o.comes(how, TASKBAR as f32, Duration::ZERO);
        let mut film = vec![];
        set.roll(60, &mut film).unwrap();
        let first = clock();
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        // Nothing can be seen yet, and everything can be clicked.
        let app = set.o.island(Island::Apps).unwrap();
        assert!(set.o.hit(&set.st, app.right() - 20.0, app.cy()).is_some_and(|h| h.1.is_some()), "{name}");
        // All that happens, in the order it does.
        let begins = match (how, docked) {
            (Show::Full, true) => SETTLED,
            (Show::Full, false) => GONE,
            _ => 20,
        };
        let mut cues: Vec<(u64, Option<Act>)> = late.iter().map(|l| (l.0, Some(l.1))).chain([(begins, None)]).collect();
        cues.sort_by_key(|c| c.0);
        for (at, change) in cues {
            set.roll(at.saturating_sub((clock() - first) as u64), &mut film).unwrap();
            match change {
                Some(change) => {
                    change(&mut set);
                    set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
                }
                None => set.o.enter(&set.st, set.motion).unwrap(),
            }
        }
        set.roll(1800, &mut film).unwrap();
        let mut from = first;
        if leaves {
            film.drain(..film.len() - 1);
            from = clock();
            film[0].ms = (from - set.camera.since.get().unwrap() as f64 / 1e4) as f32;
            let time = set.o.depart(&set.st, set.motion);
            assert!(time <= Duration::from_millis(250));
            set.roll(time.as_millis() as u64 + 400, &mut film).unwrap();
            around(Some(time.as_millis() as u64));
        }
        // Since the bar was painted, or began to go.
        let zero = (from - set.camera.since.get().unwrap() as f64 / 1e4) as f32;
        film.iter_mut().for_each(|f| f.ms -= zero);
        let steps: Vec<(i32, i32)> = film.windows(2).map(|w| (w[1].ms as i32, change(&w[0], &w[1]) as i32)).filter(|s| s.1 > 0).collect();
        println!("== {}: {} frames, the last change after {:?} ms\n{steps:?}", name, film.len(), steps.last().map(|s| s.0));
        raw(name, &film);
        if how == Show::Full && docked && !leaves && !top {
            // Once a window is restored there is a bar in the middle, and a desk around it.
            nothing_behind(name, &film, if name == "cramped" { 2100 } else { SETTLED }, if name.starts_with("restored") { late[0].0 as f32 } else { f32::MAX });
        }
    }
}
