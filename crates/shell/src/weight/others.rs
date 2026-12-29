// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What a panel on one screen costs the bars on the others, counted and not timed, so that it says the same beside a game.
//! No program, no hooks and no window that can be seen: three bars far away, told what they are told when a panel opens.
use super::{config, screens};
use crate::overlay::{Overlay, Panel, Shown};
use crate::state::*;
use crate::surface::proof;
use crate::views::topic;
use smooth_compose::tally::{self, What as Did, KINDS};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::rect;
use smooth_motion::Motion;
use std::rc::Rc;
use windows::UI::Composition::Visual;

struct Bars {
    gfx: Rc<Gfx>,
    st: State,
    all: Vec<(Overlay, Visual)>,
}
impl Bars {
    fn new(mut st: State) -> Bars {
        use smooth_core::config::Island::*;
        crate::reel::on_stage();
        let gfx = Gfx::new().unwrap();
        st.cfg = config();
        st.cfg.bar.order = vec![Start, Apps, Memory, Cpu, Network, Music, Discord, Chat, Mail, Trumpet, ScreenTime, System, Status];
        let all = screens().iter().map(|m| Overlay::offstage(&gfx, &st, m).unwrap()).collect();
        let mut b = Bars { gfx, st, all };
        b.settle(&Shown::default());
        b
    }
    /// All of it, until no picture is missing.
    fn settle(&mut self, shown: &Shown) {
        for _ in 0..3 {
            self.told(shown, topic::ALL);
            let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                let i = crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                self.st.icons.borrow_mut().insert(k, i);
            }
        }
    }
    /// What each screen did when it was told so.
    fn told(&mut self, shown: &Shown, dirty: u32) -> Vec<[u64; KINDS]> {
        let st = &self.st;
        let one = |o: &mut Overlay| {
            let was = tally::sums();
            o.refresh(st, Motion::default(), shown, dirty).unwrap();
            let now = tally::sums();
            std::array::from_fn(|i| now[i] - was[i])
        };
        self.all.iter_mut().map(|(o, _)| one(o)).collect()
    }
}
fn open(what: What) -> Shown {
    Shown { panel: Some(Panel { what, monitor: 1, from: rect(600.0, 750.0, 200.0, 40.0) }), ..Default::default() }
}

#[test]
fn a_panel_leaves_the_other_screens_alone() {
    let mut b = Bars::new(crate::render::demo(true, None, None));
    let open = open(What::Quick(Quick::Sound));
    b.told(&Shown::default(), topic::VIEW);
    for (name, shown) in [("opens", &open), ("something in it changes", &open), ("closes", &Shown::default())] {
        let did = b.told(shown, topic::VIEW);
        for (n, d) in did.iter().enumerate() {
            println!("{name}, screen {}: {} painted, {} pixels, {} texts measured, {} moved", n + 1, d[Did::Paint as usize], d[Did::Pixels as usize], d[Did::Text as usize], d[Did::Move as usize]);
        }
        assert!(did[1..].iter().all(|d| [Did::Paint, Did::Pixels, Did::Move].iter().all(|k| d[*k as usize] == 0)), "{name}: a screen without it has done something");
    }
    assert!(Rc::strong_count(&b.gfx) > 1);
}
/// Two of the three have the same scale, and one sheet for what both say. A second goes by on it as on one of its own: if that failed,
/// all bars would be painted from scratch each time.
#[test]
fn a_timer_only_paints_its_digits() {
    let mut b = Bars::new(crate::render::demo(true, None, None));
    b.st.timer = Some(Timer::new(1500, std::time::Duration::from_millis(1_112_500), true, 0));
    b.settle(&Shown::default());
    let [(sheets, pixels), _] = b.gfx.held();
    for n in 0..3 {
        if let Some(t) = &mut b.st.timer {
            t.ends -= std::time::Duration::from_secs(1);
        }
        for (i, (o, _)) in b.all.iter_mut().enumerate() {
            assert!(o.counts(), "nobody sees it on screen {}", i + 1);
            let was = tally::sums();
            o.second(&b.st, Motion::default(), &Shown::default()).unwrap();
            let did = tally::sums().map(|v| v as i64).into_iter().zip(was).map(|(a, b)| a - b as i64).collect::<Vec<_>>();
            assert!(did[Did::Surface as usize] == 0 && did[Did::Pixels as usize] < 4000, "second {n}, screen {}: {did:?}", i + 1);
        }
    }
    assert_eq!(b.gfx.held()[0], (sheets, pixels));
}
#[test]
fn what_is_not_painted_again_looks_the_same() {
    let mut b = Bars::new(crate::render::demo(true, None, None));
    let light = crate::render::demo(false, None, None).pal;
    proof::begin();
    b.settle(&Shown::default());
    use What::*;
    let pages = [Page::Home, Page::Bar, Page::Look].map(Settings);
    for what in [Quick(crate::state::Quick::Sound), Home, Player, Timer, Mail, Chat, Start, Clips].into_iter().chain(pages) {
        let open = open(what);
        b.told(&open, topic::VIEW);
        for t in 0..32 {
            b.told(&open, 1 << t);
        }
        // And while something does change: what is taken for the same has to be the same then as well.
        let was = (b.st.pal, b.st.selected);
        for n in 1..4 {
            b.st.selected = n;
            b.told(&open, topic::VIEW | topic::EDIT);
            b.st.pal = if n % 2 == 1 { light } else { was.0 };
            b.told(&open, topic::VIEW | topic::APPS | topic::STATS);
        }
        (b.st.pal, b.st.selected) = was;
        b.told(&Shown::default(), topic::VIEW);
    }
    let saved = proof::end();
    println!("{saved} times nothing was painted, and nothing was missing");
    assert!(saved > 100, "{saved}");
}
#[test]
#[ignore = "measures"]
fn what_news_cost_that_change_nothing() {
    use super::fluid::{all_threads, own};
    let mut b = Bars::new(crate::render::demo(true, None, None));
    let shown = Shown::default();
    let order = b.st.cfg.bar.order.clone();
    println!("for one widget on one screen, in ms of this thread and of all threads: news of something it cares for, and everything painted");
    for i in order {
        b.st.cfg.bar.order = vec![i];
        b.settle(&shown);
        let mut cost = |dirty| {
            let (o, a, p) = (own(), all_threads(), tally::sums()[Did::Paint as usize]);
            (0..100).for_each(|_| _ = b.told(&shown, dirty));
            // What was asked for is done elsewhere.
            std::thread::sleep(std::time::Duration::from_millis(100));
            [own() - o, all_threads() - a, (tally::sums()[Did::Paint as usize] - p) as f64].map(|v| v / 300.0)
        };
        let ([a, b, n], [c, d, m]) = (cost(topic::VIEW), cost(topic::ALL));
        println!("{i:?}: {a:.3} {b:.3} ({n} painted), {c:.3} {d:.3} ({m} painted)");
    }
}
/// The numbers of the computer are other ones every two seconds, on all three bars.
#[test]
#[ignore = "measures"]
fn what_new_numbers_cost() {
    use super::fluid::{all_threads, own};
    let mut b = Bars::new(crate::render::demo(true, None, None));
    let shown = Shown::default();
    b.settle(&shown);
    let mut runs = vec![];
    for n in 0..240 {
        let load = 0.10 + (n * 37 % 80) as f32 / 100.0;
        b.st.stats.cpu = load;
        b.st.stats.mem_used = (b.st.stats.mem_total as f64 * load as f64) as u64;
        b.st.stats.down = load as f64 * 9e6;
        b.st.cpu.push_back(load);
        let (o, a, was) = (own(), all_threads(), tally::sums());
        b.told(&shown, topic::STATS | topic::MEMORY | topic::CPU | topic::TRAFFIC);
        let mine = own() - o;
        std::thread::sleep(std::time::Duration::from_millis(12));
        let did = tally::sums();
        runs.push([mine, all_threads() - a, (did[Did::Paint as usize] - was[Did::Paint as usize]) as f64, (did[Did::Pixels as usize] - was[Did::Pixels as usize]) as f64]);
    }
    let mid = |i: usize| {
        let mut v: Vec<f64> = runs[40..].iter().map(|r| r[i]).collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let [(sheets, pixels), _] = b.gfx.held();
    println!(
        "new numbers on three bars: {:.2} ms of this thread, {:.2} of all, {} painted with {:.0} pixels; in all {sheets} sheets with {:.2} million pixels",
        mid(0),
        mid(1),
        mid(2),
        mid(3),
        pixels as f64 / 1e6
    );
}
/// What opens is on its way before its page is painted, and nobody ever finds it empty. A picture of the bar tells what the
/// compositor has heard of.
#[test]
#[ignore = "needs a desktop"]
fn a_panel_sets_out_before_its_page_is_painted() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = super::begin();
    a.dirty = topic::ALL;
    a.run_for(300);
    let (show, w, h) = (a.screens[0].show, a.screens[0].m.w, a.screens[0].m.h);
    let picture = || crate::film::shot(show, w, h);
    let apart = |x: &[u8], y: &[u8]| x.as_chunks::<4>().0.iter().zip(y.as_chunks::<4>().0).filter(|(x, y)| x != y).count();
    let behind = |a: &crate::app::App| a.screens.iter().any(|s| s.is_behind());
    let still = std::time::Duration::from_millis(120);
    for what in [What::Home, What::Quick(Quick::Main), What::Start, What::Notes] {
        let before = picture();
        a.open(what.clone(), Some(a.screens[0].m.id), None);
        let next = a.settle();
        assert!(behind(&a), "{what:?} was painted at once");
        // Nobody listens to the compositor, so it has heard of nothing.
        std::thread::sleep(still);
        let unheard = apart(&before, &picture());
        a.wait(next);
        assert!(behind(&a), "{what:?} was painted before the compositor had heard of it");
        std::thread::sleep(still);
        let glass = picture();
        // The page with all that can be clicked on it comes first, and what is left of it right after. It has 40 milliseconds.
        a.turn();
        let (n, slot) = a.front().unwrap();
        assert!(!a.screens[n].surface(slot).unwrap().page.order().is_empty(), "{what:?} is empty");
        let mut turns = 1;
        while behind(&a) {
            let next = a.settle();
            a.wait(next);
            a.turn();
            turns += 1;
        }
        assert!(turns < 8, "{what:?} took {turns} turns");
        a.run_for(700);
        let (sent, page) = (apart(&before, &glass), apart(&glass, &picture()));
        println!("{what:?}: other pixels before the wait {unheard}, after it {sent}, with the page {page}, which took {turns} turns");
        assert!(sent > unheard + 10_000, "the glass of {what:?} waits for its page");
        a.close(false);
        a.run_for(700);
    }
}

/// One that is closed while it still grows comes to a stop at a size of its own, and goes. Its shadow is made for a size, is the
/// dearest picture of all and is kept, so there must be none for that.
#[test]
fn a_panel_that_is_closed_too_soon_paints_nothing() {
    let mut b = Bars::new(crate::render::demo(true, None, None));
    b.all.truncate(1);
    for (what, ms) in [(What::Home, 40), (What::Player, 120), (What::Start, 250)] {
        let (screen, st) = (&mut b.all[0].0, &b.st);
        screen.refresh(st, Motion::default(), &open(what.clone()), topic::VIEW).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(ms));
        let was = tally::sums()[Did::Surface as usize];
        screen.refresh(st, Motion::default(), &Shown::default(), topic::VIEW).unwrap();
        assert_eq!(screen.leaving(), 1);
        assert_eq!(tally::sums()[Did::Surface as usize] - was, 0, "{what:?} after {ms} ms");
        std::thread::sleep(std::time::Duration::from_millis(350));
        screen.tick(std::time::Instant::now());
        assert_eq!(screen.leaving(), 0);
    }
}

/// What a panel holds up as it goes: when it is told to, and when it is gone and all of it is taken down.
#[test]
#[ignore = "measures"]
fn what_it_costs_to_close() {
    use super::fluid::own;
    let mut b = Bars::new(crate::render::demo(true, None, None));
    b.st.cfg.bar.order.truncate(3);
    b.all.truncate(1);
    let middle = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    for name in ["home", "month", "calendar", "player", "quick", "notes", "start", "search", "mail-inbox", "chat-long", "wifi", "mixer", "power", "weather"] {
        let what = crate::render::pick(&mut b.st, name).and_then(|w| w.into_iter().next()).unwrap();
        let (mut at_once, mut down) = (vec![], vec![]);
        for _ in 0..7 {
            let (screen, st) = (&mut b.all[0].0, &b.st);
            screen.set_out(st, Motion::default(), &open(what.clone()), topic::ALL).unwrap();
            while screen.is_behind() {
                screen.fill_in(st, Motion::default()).unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
            while screen.tick(std::time::Instant::now()).is_some_and(|t| t <= std::time::Instant::now()) {}
            let o = own();
            screen.set_out(st, Motion::default(), &Shown::default(), topic::VIEW).unwrap();
            at_once.push(own() - o);
            let mut most = 0.0f64;
            let end = std::time::Instant::now() + std::time::Duration::from_millis(700);
            while std::time::Instant::now() < end {
                let o = own();
                screen.tick(std::time::Instant::now());
                most = most.max(own() - o);
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            assert_eq!(screen.leaving(), 0);
            down.push(most);
        }
        println!("{name:<12} at once {:>5.2} ms, taken down {:>5.2} at most", middle(at_once), middle(down));
    }
}

/// Each step of a panel into another state of itself: what it holds up at one go, and what is taken down when it is over.
/// `SMOOTH_ONLY=pages` or `days`; without it both.
#[test]
#[ignore = "measures"]
fn what_a_step_costs() {
    use super::fluid::own;
    type Turn = fn(&mut State);
    type Step = (String, What, Turn);
    let only = std::env::var("SMOOTH_ONLY").unwrap_or_default();
    let mut steps: Vec<Step> = Page::ALL.iter().map(|p| (format!("{p:?}"), What::Settings(*p), (|_| ()) as Turn)).collect();
    let days: [(&str, Turn); 8] = [
        ("opens", |st| (st.cal, st.day) = (crate::calendar::Cal { big: true, ..Default::default() }, st.today())),
        ("next month", |st| st.cal.page = Some(st.cal_page().add_months(1))),
        ("today", |st| st.cal.page = None),
        ("week", |st| st.cfg.calendar.week = true),
        ("month", |st| st.cfg.calendar.week = false),
        ("hours", |st| st.cfg.calendar.hours = true),
        ("list", |st| st.cfg.calendar.hours = false),
        ("closes", |st| st.cal = Default::default()),
    ];
    if only == "days" {
        steps.clear();
    }
    if only != "pages" {
        steps.extend(days.map(|(n, f)| (n.into(), What::Home, f)));
    }
    let mut b = Bars::new(crate::render::demo(true, None, None));
    crate::render::desk(&mut b.st);
    b.all.truncate(1);
    b.settle(&open(steps[0].1.clone()));
    let mut all: Vec<Vec<[f64; 7]>> = vec![vec![]; steps.len()];
    for _ in 0..6 {
        for (i, (_, what, step)) in steps.iter().enumerate() {
            let shown = open(what.clone());
            step(&mut b.st);
            let (screen, st) = (&mut b.all[0].0, &b.st);
            let (o, was) = (own(), tally::sums());
            screen.set_out(st, Motion::default(), &shown, topic::VIEW).unwrap();
            let (first, mut most, mut n) = (own() - o, 0.0f64, 0.0);
            while screen.is_behind() {
                let o = own();
                screen.fill_in(st, Motion::default()).unwrap();
                (most, n) = (most.max(own() - o), n + 1.0);
            }
            let did = tally::sums();
            let d = |k: Did| (did[k as usize] - was[k as usize]) as f64;
            std::thread::sleep(std::time::Duration::from_millis(700));
            let (mut down, mut again) = (0.0f64, true);
            while again {
                let (o, now) = (own(), std::time::Instant::now());
                again = screen.tick(now).is_some_and(|t| t <= now);
                down = down.max(own() - o);
            }
            all[i].push([first, most, n, d(Did::Paint), d(Did::Pixels) / 1000.0, d(Did::Text), down]);
        }
    }
    let middle = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    for ((name, ..), runs) in steps.iter().zip(all) {
        let mid = |i: usize| middle(runs[1..].iter().map(|r| r[i]).collect());
        println!(
            "{name:<12} at once {:>5.2} ms, then {:>5.2} at most in {}, taken down {:>5.2} at most | {} layers, {:.0} thousand pixels, {} texts",
            mid(0),
            mid(1),
            mid(2),
            mid(6),
            mid(3),
            mid(4),
            mid(5)
        );
    }
}
