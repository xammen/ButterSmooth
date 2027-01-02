// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The packet for a new version, what it says, and the line of butter once the version is there.
//! `SMOOTH_FILM_ONLY` picks films by their whole names.
use super::*;
use crate::state::{Stage, State};
use smooth_core::config::{BarStyle, Edge};
use smooth_core::packet::Say;
use smooth_core::release::{Release, Version};

const HIGH: i32 = 110;
pub(super) fn bar(dark: bool) -> State {
    let mut st = crate::render::demo(dark, None, Some(smooth_core::color::BUTTER));
    crate::render::pick(&mut st, "dock").unwrap();
    st.cfg.bar.order = vec![Island::Apps, Island::System, Island::Status];
    st.track = None;
    (st.code, st.attention) = (None, Default::default());
    for id in st.tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>() {
        let p = crate::icons::load(&id, None);
        st.icons.borrow_mut().insert(id, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
    }
    st.update = Default::default();
    // Only the main screen has a packet.
    st.main = 1;
    st
}
fn offer(st: &mut State) {
    let own = Version::own();
    st.update.release =
        Some(Release { version: Version(own.0, own.1 + 1, 0), day: None, body: String::new(), url: String::new(), api: String::new(), size: 8_400_000, sum: String::new(), page: String::new() });
}
pub(super) fn news(st: &mut State) {
    (st.update.news, st.update.landing) = (true, true);
}
/// Every frame, for the script that makes moving pictures of them.
pub(super) fn raw(name: &str, film: &[Frame], high: usize) {
    raw_of(name, film, (SCREEN.0, high as i32));
}
pub fn raw_of(name: &str, film: &[Frame], (w, h): (i32, i32)) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let mut all = [w as u32, h as u32, film.len() as u32].map(u32::to_le_bytes).concat();
    for f in film {
        all.extend(f.ms.to_le_bytes());
        all.extend(&f.px);
    }
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.raw")), all).unwrap();
}
/// The name of a film, how large everything is, whether it is dark, and what is different on this bar.
type Look = (&'static str, f32, bool, fn(&mut State));
struct Reel {
    set: Set,
    film: Vec<Frame>,
    name: String,
    high: usize,
}
impl Reel {
    fn new(name: &str, st: State, k: f32) -> Option<Reel> {
        Reel::tall(name, st, k, HIGH)
    }
    fn tall(name: &str, st: State, k: f32, high: i32) -> Option<Reel> {
        if std::env::var("SMOOTH_FILM_ONLY").is_ok_and(|o| !o.split(',').any(|o| o == name)) {
            return None;
        }
        let top = st.cfg.bar.edge == Edge::Top;
        let high = (high as f32 * k).floor();
        let mut set = Set::part(st, k, SCREEN, rect(0.0, if top { 0.0 } else { SCREEN.1 as f32 - high }, SCREEN.0 as f32, high)).unwrap();
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        let mut film = vec![];
        set.roll(700, &mut film).unwrap();
        film.drain(..film.len() - 1);
        Some(Reel { set, film, name: name.into(), high: high as usize })
    }
    fn change(&mut self, f: impl Fn(&mut State)) {
        f(&mut self.set.st);
        self.set.o.refresh(&self.set.st, self.set.motion, &Shown::default(), topic::UPDATE | topic::PILL).unwrap();
    }
    fn roll(&mut self, ms: u64) {
        self.set.roll(ms, &mut self.film).unwrap();
    }
    fn shine(&mut self, loud: f32) {
        let motion = self.set.motion;
        let _ = self.set.o.with(&self.set.st, motion, Slot::Bar(Island::Status), |cx, s| s.page.packet().map_or(Ok(()), |p| p.shine(cx, loud)));
    }
    /// It writes, says it for a moment, and is quiet again.
    fn says(&mut self, say: Say, stays: u64) {
        let writes = self.set.o.say(&self.set.st, self.set.motion, say, |_| true).unwrap().expect("it cannot say it");
        self.roll(writes.as_millis() as u64);
        self.set.o.said(&self.set.st);
        self.roll(stays);
        self.set.o.hush(self.set.motion).unwrap();
        self.roll(350);
    }
    fn end(mut self) -> Vec<Frame> {
        let t = self.film.get(1).map_or(0.0, |f| f.ms);
        self.film.iter_mut().for_each(|f| f.ms -= t);
        raw(&self.name, &self.film, self.high);
        println!("== {}: {} frames in {:.0} ms", self.name, self.film.len(), self.film.last().unwrap().ms);
        self.film
    }
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_packet() {
    on_stage();
    smooth_core::i18n::set_language("fr");
    // It comes, a light runs over it, and it says something.
    let looks: [Look; 7] = [
        ("offer", 1.5, true, |_| ()),
        ("offer-100", 1.0, true, |_| ()),
        ("offer-125", 1.25, false, |_| ()),
        ("offer-200", 2.0, true, |_| ()),
        ("offer-150", 1.5, false, |_| ()),
        ("offer-top", 1.5, true, |st| st.cfg.bar.edge = Edge::Top),
        ("offer-islands", 1.5, true, |st| st.cfg.bar.style = BarStyle::Islands),
    ];
    for (name, k, dark, f) in looks {
        let mut st = bar(dark);
        f(&mut st);
        let Some(mut r) = Reel::new(name, st, k) else { continue };
        r.change(offer);
        r.roll(420);
        r.shine(1.0);
        r.says(Say::Offer(4), 1200);
        r.end();
    }
    if let Some(mut r) = Reel::new(
        "coming",
        {
            let mut st = bar(true);
            offer(&mut st);
            st
        },
        1.5,
    ) {
        r.change(|st| st.update.stage = Stage::Fetching(0.0));
        let writes = r.set.o.say(&r.set.st, r.set.motion, Say::Coming, |_| true).unwrap().unwrap();
        r.roll(writes.as_millis() as u64);
        r.set.o.said(&r.set.st);
        for i in 1..=20 {
            r.change(|st| st.update.stage = Stage::Fetching(i as f32 / 20.0));
            if i == 12 {
                r.set.o.hush(r.set.motion).unwrap();
            }
            r.roll(100);
        }
        r.change(|st| st.update.stage = Stage::Ready);
        r.roll(1100);
        r.end();
    }
    let done: [Look; 4] = [("done", 1.5, true, |_| ()), ("done-100", 1.0, false, |_| ()), ("done-islands", 1.25, true, |st| st.cfg.bar.style = BarStyle::Islands), ("done-calm", 1.5, true, |_| ())];
    for (name, k, dark, f) in done {
        let mut st = bar(dark);
        f(&mut st);
        news(&mut st);
        let Some(mut r) = Reel::new(name, st, k) else { continue };
        r.set.motion.reduced = name == "done-calm";
        r.set.st.update.landing = false;
        let time = r.set.o.butter(&r.set.st, r.set.motion).unwrap().as_millis() as u64;
        assert!(time <= 1500 && (time > 0) != r.set.motion.reduced);
        r.change(|_| ());
        r.roll(time + 450);
        r.says(Say::Done, 1200);
        r.end();
        // Everything it brought along is gone again.
    }
}

/// All of it in one go while somebody talks on Discord: it comes, gives its sign and speaks, is pointed at and clicked, fetches the version
/// while its tip is read, and makes way; and in the next copy the butter passes. `whole`, `whole-light`.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_whole_way() {
    use crate::overlay::Panel;
    on_stage();
    smooth_core::i18n::set_language("fr");
    for (name, k, dark) in [("whole", 1.5, true), ("whole-light", 1.0, false), ("whole-200", 2.0, true)] {
        let mut st = bar(dark);
        st.cfg.bar.order.insert(2, Island::Discord);
        st.call = Some(crate::views::bar::sample_call());
        st.in_use.microphone = vec!["Discord".into()];
        let Some(mut r) = Reel::tall(name, st, k, 130) else { continue };
        r.roll(300);
        r.change(offer);
        r.roll(1500);
        r.shine(1.0);
        r.says(Say::Offer(0), 1300);
        r.roll(300);
        let from = r.set.o.packet().unwrap();
        let shown = Shown { tip: Some(Panel { what: What::Packet, monitor: 1, from }), ..Default::default() };
        let tell = |r: &mut Reel, stage: Stage, dirty: u32, ms: u64| {
            r.set.st.update.stage = stage;
            r.set.o.refresh(&r.set.st, r.set.motion, &shown, dirty).unwrap();
            r.roll(ms);
        };
        tell(&mut r, Stage::Rest, topic::PLACES, 900);
        for i in 0..=50 {
            tell(&mut r, Stage::Fetching(i as f32 / 50.0), topic::UPDATE, if i == 0 { 260 } else { 60 });
        }
        tell(&mut r, Stage::Ready, topic::UPDATE, 1000);
        // The next copy.
        r.set.st.update = Default::default();
        news(&mut r.set.st);
        r.change(|_| ());
        r.roll(700);
        r.set.st.update.landing = false;
        let time = r.set.o.butter(&r.set.st, r.set.motion).unwrap().as_millis() as u64;
        r.change(|_| ());
        r.roll(time + 450);
        r.says(Say::Done, 1300);
        r.end();
    }
}

/// The notes of a version as somebody sees them who only looks on. `<name>.raw` has a frame about every thirtieth of a second.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_showcase() {
    use crate::overlay::Panel;
    on_stage();
    smooth_core::i18n::set_language("fr");
    const ALL: [&str; 6] = ["clock", "screens", "themes", "clips", "call", "calendar"];
    // The name, how large everything is, the screen, whether it is dark, which scenes, and whether there is a last page.
    type Case = (&'static str, f32, (i32, i32), bool, &'static [&'static str], bool);
    let cases: [Case; 14] = [
        // The next version's own notes. Each scene has its time. `-en` in English, `-still` without motion.
        ("next", 1.0, (1920, 1080), true, &[], true),
        ("next-en", 1.0, (1920, 1080), true, &[], true),
        ("next-light", 1.5, (1920, 1080), false, &[], true),
        ("next-large", 1.5, (1920, 1080), true, &[], true),
        ("next-still", 1.5, (1920, 1080), true, &[], true),
        ("next-small", 1.5, (1366, 768), true, &[], true),
        ("show", 1.0, (1920, 1080), true, &ALL[..4], true),
        ("show-six", 1.0, (1920, 1080), true, &ALL, true),
        ("show-one", 1.0, (1920, 1080), true, &ALL[..1], false),
        ("show-light", 1.25, (1920, 1080), false, &ALL[..4], true),
        ("show-small", 1.5, (1366, 768), true, &ALL, true),
        ("show-tiny", 2.0, (1366, 768), true, &ALL[..4], true),
        ("show-plain", 1.0, (1920, 1080), true, &[], true),
        ("show-offer", 1.0, (1920, 1080), true, &ALL[..3], true),
    ];
    for (name, k, screen, dark, scenes, rest) in cases {
        if std::env::var("SMOOTH_FILM_ONLY").is_ok_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let mut st = bar(dark);
        let next = name.starts_with("next");
        let language = if name.ends_with("-en") { "en" } else { "fr" };
        smooth_core::i18n::set_language(language);
        let own = include_str!("../../../../CHANGELOG.md").split("\n## ").find(|t| t.starts_with("0.3.0")).and_then(|t| t.split_once('\n')).unwrap().1;
        let md = if next { own.into() } else { crate::render::told(scenes, rest) };
        st.update.papers =
            vec![smooth_core::paper::read(Version(0, 7, 0), Some(if next { smooth_core::date::Date::new(2027, 1, 1) } else { smooth_core::date::Date::new(2026, 12, 28) }), &md, language)];
        if name == "show-offer" {
            offer(&mut st);
            st.update.release.as_mut().unwrap().body = md;
        }
        st.update.runs = true;
        // Only the corner in which it opens: a whole screen would be gigabytes.
        let seen = ((screen.0 as f32).min(1100.0 * k).round(), (screen.1 as f32).min(500.0 * k).round());
        let mut set = Set::part(st, k, screen, rect(screen.0 as f32 - seen.0, screen.1 as f32 - seen.1, seen.0, seen.1)).unwrap();
        set.motion.reduced = name == "next-still";
        let mut film = vec![];
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        set.roll(500, &mut film).unwrap();
        film.drain(..film.len() - 1);
        let from = set.o.packet().unwrap_or(rect(set.o.ctx.w - 60.0, set.o.ctx.h - 50.0, 30.0, 40.0));
        let shown = Shown { panel: Some(Panel { what: What::Update, monitor: 1, from }), ..Default::default() };
        let pages = crate::views::update::pages(&set.st, set.o.ctx).max(1);
        for p in 0..pages {
            (set.st.update.page, set.st.update.turn) = (p, p as u32);
            set.o.refresh(&set.st, set.motion, &shown, if p == 0 { topic::ALL } else { topic::UPDATE }).unwrap();
            let long = std::env::var("SMOOTH_FILM_LONG").map_or(2600, |s| s.parse().unwrap());
            let long = if next { crate::views::update::stays(&set.st, set.o.ctx).map_or(3400, |d| d.as_millis() as u64) } else { long };
            let end = Instant::now() + Duration::from_millis(long);
            let mut next = Instant::now();
            while Instant::now() < end {
                if Instant::now() >= next {
                    let d = set.o.perform(&set.st, set.motion).unwrap();
                    next = Instant::now() + d.unwrap_or(Duration::from_secs(9));
                    let wanted: Vec<String> = set.st.wanted.borrow_mut().drain().collect();
                    for w in wanted {
                        let i = crate::icons::load(&w, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                        set.st.icons.borrow_mut().insert(w, i);
                    }
                }
                let mut some = vec![];
                set.roll(33, &mut some).unwrap();
                film.extend(some.pop());
            }
        }
        println!("== {name}: {} frames, {pages} pages", film.len());
        raw_of(name, &film, (seen.0 as i32, seen.1 as i32));
    }
}

/// The butter as it reaches the screen, by its own colours: on a bar that floats and on one that a window has joined to the edge, where its
/// ground is larger than the screen, as one piece and in islands, on glass and without, at every size. It is wherever the bar is, one stretch
/// after the other, for as long as it takes, and nothing of it before or after.
fn the_butter_at(k: f32) {
    use smooth_core::config::{BarStyle, Glass};
    on_stage();
    let inks = [0xfffbe6, 0xfff0b0, 0xfdd96e, 0xf2bf52].map(|c: u32| [c as u8, (c >> 8) as u8, (c >> 16) as u8]);
    let mut wrong = vec![];
    for (joined, style, glass) in [
        (false, BarStyle::Dock, Glass::Solid),
        (true, BarStyle::Dock, Glass::Solid),
        (true, BarStyle::Dock, Glass::Live),
        (false, BarStyle::Islands, Glass::Live),
        (true, BarStyle::Islands, Glass::Solid),
    ] {
        let mut st = bar(true);
        (st.cfg.bar.style, st.cfg.look.glass) = (style, glass);
        news(&mut st);
        let name = format!("{style:?} {glass:?} {k} {}", if joined { "at the edge" } else { "floating" });
        let mut set = Set::high(st, k, 60).unwrap();
        set.o.join_edge(joined);
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        let mut film = vec![];
        set.roll(900, &mut film).unwrap();
        let (wide, first) = (SCREEN.0 as usize, film.len());
        set.st.update.landing = false;
        let time = set.o.butter(&set.st, set.motion).unwrap();
        // As the program does it: what else is new is painted right after.
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::UPDATE).unwrap();
        set.roll(time.as_millis() as u64 + 400, &mut film).unwrap();
        let high = film[0].px.len() / 4 / wide;
        raw_of(&format!("butter {name}").replace(' ', "-"), &film, (SCREEN.0, high as i32));
        // How many columns of the lowest rows have butter in them, and which.
        let seen = |f: &Frame| -> Vec<usize> {
            let rows = high - (20.0 * k) as usize..high;
            (0..wide).filter(|x| rows.clone().filter(|y| inks.iter().any(|c| f.px[(y * wide + x) * 4..][..3] == *c)).count() >= k as usize).collect()
        };
        // The block at the end, and the icons, may have such a colour as well: only what was not there before counts.
        let rest: std::collections::HashSet<usize> = seen(&film[first - 1]).into_iter().collect();
        let mut over = std::collections::BTreeSet::new();
        let (mut from, mut to) = (f32::MAX, 0.0f32);
        for f in &film[first..] {
            let now: Vec<_> = seen(f).into_iter().filter(|x| !rest.contains(x)).collect();
            if now.len() > (40.0 * k) as usize {
                (from, to) = (from.min(f.ms), to.max(f.ms));
                over.extend(now);
            }
        }
        // It sets out and leaves gently, beyond both ends: more than half of its time it is there to be seen.
        let whole = time.as_millis() as f32 - 250.0;
        println!("== {name}: on {} columns, for {:.0} ms of {whole}", over.len(), (to - from).max(0.0));
        if over.len() < 700 || to - from < whole * 0.52 {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "it is not seen: {wrong:#?}");
}
#[test]
#[ignore = "needs a desktop"]
fn the_butter_reaches_the_screen_at_100() {
    the_butter_at(1.0);
}
#[test]
#[ignore = "needs a desktop"]
fn the_butter_reaches_the_screen_at_125() {
    the_butter_at(1.25);
}
#[test]
#[ignore = "needs a desktop"]
fn the_butter_reaches_the_screen_at_150() {
    the_butter_at(1.5);
}
#[test]
#[ignore = "needs a desktop"]
fn the_butter_reaches_the_screen_at_200() {
    the_butter_at(2.0);
}
