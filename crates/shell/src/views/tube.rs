// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! YouTube Music: the guide to our extension, the row that offers it in the player, and what the settings say about it.
//! The panel itself is that of Spotify, in `spotify.rs`; what it says differently here is in this file, too.
//!
//! What the guide knows and when it goes on is in `adding.rs`, the small picture in it in `peek.rs`.
use super::settings::{List, ROW_HIGH, ROW_PAD};
use crate::peek::{Peek, Play};
use crate::services::{self, Mark};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::browsers::{Browser, Corner};
use smooth_core::i18n::tr;
use smooth_core::music::{Link, Word};
use smooth_core::peek::{self, SIZE};
use smooth_core::spotify::Fault;
use smooth_core::{inner, rect, sites, Rect};

// The guide.

const W: f32 = 340.0;
const EDGE: f32 = 14.0;
const HEAD: f32 = 52.0;
/// A line and its number, and what a line with keys in it takes.
const NUMBER: f32 = 22.0;
const LINE: f32 = 18.0;
const KEYS: f32 = 26.0;
const TILE: f32 = 58.0;
const FOOT: f32 = 32.0;
const SMALL: f32 = 13.0;
/// The good news.
const NEWS: f32 = 132.0;

pub fn key(st: &State) -> String {
    st.web_guide.as_ref().map_or(String::new(), |g| format!("adding{:?}", g.step))
}
fn title(g: &WebGuide) -> String {
    match g.step {
        Step::Store => tr("Add the extension").into(),
        Step::Paste => tr("Open the extensions").into(),
        Step::Drop => tr("Put the extension on the page").into(),
        Step::Met(Met::Shut) => tr("The extension is there").into(),
        Step::Met(Met::Deaf) => tr("The extension is there").into(),
        Step::Met(_) => tr("YouTube Music is connected").into(),
    }
}
/// What stands under the good news.
fn news(g: &WebGuide) -> &'static str {
    match (g.step, g.browser) {
        (Step::Met(Met::Shut), _) => tr("Now open YouTube Music"),
        (Step::Met(Met::Deaf), _) => tr("The tab with YouTube Music has to load again"),
        (Step::Met(Met::Wait), _) => tr("One moment"),
        // Chrome switches the extension off together with it.
        (_, Browser::Edge) => tr("If Edge asks, keep the extension"),
        _ => tr("Leave the developer mode switched on"),
    }
}
/// A line of the guide. What stands for `{}` in it is set in bold, or is a key.
struct Line {
    text: String,
    with: Vec<&'static str>,
    keys: bool,
}
fn lines(g: &WebGuide) -> Vec<Line> {
    let plain = |text: &str, with: Vec<&'static str>| Line { text: text.into(), with, keys: false };
    match g.step {
        Step::Store => vec![plain(tr("Choose to add it, then agree"), vec![])],
        Step::Paste => vec![Line { text: tr("In the new tab, press {} then {}").into(), with: vec!["Ctrl V", tr("Enter")], keys: true }],
        Step::Drop => {
            let switch = match g.browser.switch() {
                Some(Corner::TopRight) => tr("Turn on {}, at the top right"),
                Some(Corner::BottomLeft) => tr("Turn on {}, at the bottom left"),
                None => tr("Turn on {}"),
            };
            vec![plain(switch, vec![tr("Developer mode")]), plain(tr("Drag this block onto the page"), vec![])]
        }
        Step::Met(_) => vec![],
    }
}
/// What there is to say if it does not go on. The last part is the way without a mouse.
fn help(g: &WebGuide) -> Option<(&'static str, &'static str)> {
    let by_hand = match g.browser {
        Browser::Edge => tr("Without dragging: in Edge, click “Load unpacked”, then paste the path of the folder."),
        _ => tr("Without dragging: click “Load unpacked” on the page, then paste the path of the folder."),
    };
    Some(match (g.step, g.help?) {
        (Step::Paste, _) => (tr("Is the page with the extensions there already? Then go on."), ""),
        (Step::Drop, Stuck::Asked) => (tr("The developer mode comes first. Without it the browser does not take the block."), by_hand),
        (Step::Drop, Stuck::Slow) => (tr("The extension is not there yet. First turn on the developer mode, then drag the block onto the page."), by_hand),
        (Step::Drop, Stuck::Missed) => (tr("The extension has not arrived. The developer mode is probably off: turn it on, then drag the block once more."), by_hand),
        (Step::Drop, Stuck::Off) => (tr("The developer mode is off. Go back to the extensions tab, turn it on, then drag the block once more."), by_hand),
        _ => return None,
    })
}
/// The same for those who cannot see it.
pub fn speech(st: &State) -> String {
    let Some(g) = &st.web_guide else { return String::new() };
    let mut all = title(g);
    for l in lines(g) {
        let said = l.with.iter().fold(l.text, |t, w| t.replacen("{}", w, 1));
        all += &format!(". {said}");
    }
    if matches!(g.step, Step::Met(_)) {
        all += &format!(". {}", news(g));
    }
    all
}
pub fn helps(st: &State) -> String {
    st.web_guide.as_ref().and_then(help).map_or(String::new(), |(a, b)| format!("{a} {b}").trim().into())
}

/// A word of a line, where it goes, and what it is: 0 for a plain one, 1 for a bold one, 2 and on for the keys.
struct Piece {
    text: String,
    r: Rect,
    sort: usize,
}
/// Set a line in words, since not all of them look the same. Returns how high it gets.
fn set(sh: &Shared, l: &Line, w: f32) -> (Vec<Piece>, f32) {
    let wide = |s: &str, weight: u16, size: f32| sh.measure(s, size, weight, None).0;
    let gap = wide("a a", 400, SMALL) - 2.0 * wide("a", 400, SMALL);
    let high = if l.keys { KEYS } else { LINE };
    let (mut out, mut x, mut y): (Vec<Piece>, f32, f32) = (vec![], 0.0, 0.0);
    let mut with = l.with.iter().enumerate();
    for word in l.text.split(' ') {
        // A comma stays with the bold word before it.
        let mut row: Vec<(String, usize, f32)> = vec![];
        for (i, part) in word.split("{}").enumerate() {
            if i > 0 {
                if let Some((n, s)) = with.next() {
                    if l.keys {
                        row.push((s.to_string(), 2 + n, wide(s, 600, 12.0) + 16.0));
                    } else {
                        row.extend(s.split(' ').map(|s| (s.to_string(), 1, wide(s, 600, SMALL))));
                    }
                }
            }
            if !part.is_empty() {
                row.push((part.into(), 0, wide(part, 400, SMALL)));
            }
        }
        for (i, (text, sort, w_)) in row.into_iter().enumerate() {
            let tight = i > 0 && sort == 0;
            if i > 0 && !tight {
                x += gap;
            }
            if x > 0.0 && x + w_ > w && !tight {
                (x, y) = (0.0, y + high);
            }
            out.push(Piece { text, r: rect(x, y, w_, high), sort });
            x += w_;
        }
        x += gap;
    }
    (out, y + high)
}
struct Plan {
    lines: Vec<(Vec<Piece>, f32)>,
    /// How high the box with the help is, or nothing.
    help: f32,
    /// On a screen too low for all of it, the small picture makes way for the help.
    picture: bool,
    all: f32,
}
const HELP: f32 = 12.5;
fn plan(st: &State, sh: &Shared, ctx: Ctx) -> Plan {
    let Some(g) = &st.web_guide else { return Plan { lines: vec![], help: 0.0, picture: false, all: NEWS } };
    if let Step::Met(m) = g.step {
        let button = if matches!(m, Met::Shut | Met::Deaf) { 46.0 } else { 0.0 };
        return Plan { lines: vec![], help: 0.0, picture: false, all: NEWS + button };
    }
    let all = lines(g);
    let numbers = if all.len() > 1 { NUMBER + 11.0 } else { 0.0 };
    let set: Vec<_> = all.iter().map(|l| set(sh, l, W - 36.0 - numbers)).collect();
    let high: f32 = set.iter().map(|l| (l.1 + if numbers > 0.0 { 6.0 } else { 0.0 }).max(24.0)).sum::<f32>() + 9.0 * (set.len() as f32 - 1.0);
    let tile = if g.step == Step::Drop { 12.0 + TILE } else { 0.0 };
    let help = help(g).map_or(0.0, |(a, b)| {
        let h = |s: &str| if s.is_empty() { 0.0 } else { sh.measure(s, HELP, 400, Some(W - 2.0 * EDGE - 28.0)).1.ceil() };
        11.0 + h(a) + if b.is_empty() { 0.0 } else { 8.0 + h(b) } + 10.0 + 30.0 + 11.0
    });
    let box_ = if help > 0.0 { 13.0 + help } else { 0.0 };
    let (words, small) = (HEAD + high + tile + box_ + 11.0 + FOOT + 12.0, SIZE.1 + 15.0);
    let picture = g.step.scene().is_some() && words + small <= ctx.h - 24.0;
    Plan { lines: set, help, picture, all: words + if picture { small } else { 0.0 } }
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    (W, plan(st, sh, ctx).all.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let Some(g) = &ui.st.web_guide else { return };
    let plan = plan(ui.st, ui.p.shared(), ui.ctx);
    ui.within("adding", |ui| match g.step {
        Step::Met(m) => met(ui, g, m),
        _ => step(ui, g, plan),
    });
}
fn step(ui: &mut Ui, g: &WebGuide, plan: Plan) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut head = a.cut_top(HEAD);
    let close = rect(W - 12.0 - 28.0, head.cy() - 14.0, 28.0, 28.0);
    head.cut_left(18.0);
    let mark = head.cut_left(20.0).center(20.0, 20.0);
    ui.part("mark", mark, |ui| services::draw(ui, Mark::YoutubeMusic, mark));
    head.cut_left(10.0);
    let name = rect(head.x, head.y, close.x - head.x - 6.0, head.h);
    let says = title(g);
    ui.part("title", name, |ui| ui.text(&says, name, 15.0, 600, c.text));
    ui.part("close", close, |ui| ui.p.icon(g::CLOSE, close, 10.0, c.faint));
    ui.spot(close, tr("Close"), soft(28.0), Act::Tubing(Tubing::Leave)).tip = Some(tr("Close").into());

    // Where the small picture is, and which line it is about.
    let (mut now, mut down) = (None, None);
    if let Some(scene) = g.step.scene().filter(|_| plan.picture) {
        let r = a.cut_top(SIZE.1).center(SIZE.0, SIZE.1);
        let edge = g.browser == Browser::Edge;
        let (n, rests) = match ui.st.still() {
            true => (peek::telling(scene), true),
            false => peek::at(scene, g.beat),
        };
        let beat = peek::beats(scene, edge)[n];
        (now, down) = ((!rests).then_some(beat.line), beat.key);
        ui.p.fill(r, crate::peek::ROUND, c.well);
        ui.out.peek = Some(Peek { r, play: Play::Scene(scene, edge, n) });
        let s = ui.spot(r, tr("What to do, as a small picture"), crate::peek::ROUND, Act::None);
        (s.role, s.glow, s.over) = (Role::Text, None, Some(Over::Peek));
        a.cut_top(15.0);
    }
    let many = plan.lines.len() > 1;
    for (i, (pieces, high)) in plan.lines.iter().enumerate() {
        if i > 0 {
            a.cut_top(9.0);
        }
        let mut r = a.cut_top((high + if many { 6.0 } else { 0.0 }).max(24.0)).inset(18.0, 0.0);
        let lit = now.is_none_or(|n| n as usize == i);
        if many {
            let disc = r.cut_left(NUMBER).cut_top(NUMBER);
            r.cut_left(11.0);
            r.cut_top(2.0);
            ui.plate(("disc", i), disc, NUMBER / 2.0, if lit { c.primary } else { c.track });
            ui.part(("number", i), disc, |ui| ui.center(&(i + 1).to_string(), disc, 12.0, 600, if lit { c.on_primary } else { c.text }));
        }
        let ink = if lit { c.text } else { c.dim };
        // The lines of another step are other lines, and do not run across those that make way.
        ui.part(("line", g.step == Step::Paste, i), r, |ui| {
            for p in pieces.iter().filter(|p| p.sort < 2) {
                ui.text(&p.text, rect(r.x + p.r.x, r.y + p.r.y, p.r.w + 2.0, p.r.h), SMALL, if p.sort == 1 { 600 } else { 400 }, ink);
            }
        });
        for p in pieces.iter().filter(|p| p.sort > 1) {
            let pressed = down == Some((p.sort - 2) as u8);
            let k = rect(r.x + p.r.x, r.y + p.r.y + 1.0 + if pressed { 1.5 } else { 0.0 }, p.r.w, 24.0);
            ui.plate(("under", p.sort), rect(k.x, r.y + p.r.y + 2.5, k.w, 24.0), 7.0, c.track);
            ui.plate(("key", p.sort), k, 7.0, c.raised);
            ui.part(("letters", p.sort), k, |ui| ui.center(&p.text, k, 12.0, 600, c.text));
        }
    }
    if g.step == Step::Drop {
        a.cut_top(12.0);
        tile(ui, a.cut_top(TILE).inset(EDGE, 0.0), g.held);
    }
    if let Some((one, two)) = help(g).filter(|_| plan.help > 0.0) {
        a.cut_top(13.0);
        let r = a.cut_top(plan.help).inset(EDGE, 0.0);
        ui.plate("help", r, CARD, c.card);
        ui.part(("help", g.help.map(|w| w as u8)), r, |ui| {
            let mut q = r.inset(14.0, 11.0);
            let h = ui.para(one, q, HELP, c.text);
            q.cut_top(h.ceil() + 8.0);
            if !two.is_empty() {
                ui.para(two, q, HELP, c.dim);
            }
        });
        let b = rect(r.x + 10.0, r.bottom() - 11.0 - 30.0, r.w - 20.0, 30.0);
        match g.step {
            Step::Paste => ui.button(b, None, tr("Go on"), Kind::Normal, Act::Tubing(Tubing::Next)),
            _ => {
                let done = g.copied == Some(Copied::Folder);
                ui.button(b, None, if done { tr("Path copied") } else { tr("Copy the path") }, Kind::Normal, Act::Tubing(Tubing::Copy(Copied::Folder)))
            }
        };
    }
    a.cut_top(11.0);
    let mut foot = a.cut_top(FOOT);
    foot.cut_right(10.0);
    let (label, act) = match g.step {
        Step::Paste if g.copied == Some(Copied::Address) => (tr("Copied"), Tubing::Copy(Copied::Address)),
        Step::Paste => (tr("Copy again"), Tubing::Copy(Copied::Address)),
        _ if g.help.is_some() => (tr("Hide"), Tubing::Help),
        _ => (tr("Need help?"), Tubing::Help),
    };
    let w = ui.p.measure(label, 13.0, 600).ceil() + 20.0;
    ui.button(foot.cut_right(w), None, label, Kind::Quiet, Act::Tubing(act));
    foot.cut_left(18.0);
    foot.cut_right(6.0);
    ui.part(("foot", g.step == Step::Paste), foot, |ui| {
        if g.step == Step::Paste {
            return ui.text(tr("The address is copied already"), foot, 13.0, 400, c.dim);
        }
        ui.picture(&IconRef::File(g.exe.clone()), foot.cut_left(16.0).center(16.0, 16.0));
        foot.cut_left(8.0);
        let who = g.browser.name().map_or_else(|| tr("Waiting for your browser").into(), |n| tr("Waiting for {}").replace("{}", n));
        ui.text(&who, foot, 13.0, 400, c.dim);
    });
}
/// The block that goes to the browser. Only what is on it gives way while it hangs on the pointer.
fn tile(ui: &mut Ui, r: Rect, held: bool) {
    let c = ui.c;
    let much = if held { 0.35 } else { 1.0 };
    let faint = |k: smooth_core::color::Color| k.alpha(k.a * much);
    ui.plate("tile", r, crate::peek::ROUND, faint(c.track));
    ui.part(("tile", held), r, |ui| {
        let mut q = r.inset(12.0, 0.0);
        let cube = q.cut_left(36.0).center(36.0, 36.0);
        if !held {
            crate::logo::icon(ui.p, cube);
        }
        q.cut_left(12.0);
        ui.text(smooth_core::NAME, rect(q.x, r.cy() - 18.0, q.w, 18.0), 13.0, 600, faint(c.text));
        ui.text(tr("for YouTube Music"), rect(q.x, r.cy(), q.w, 17.0), 12.0, 400, faint(c.dim));
        for i in 0..6 {
            let (x, y) = ((i % 2) as f32 * 6.0, (i / 2) as f32 * 6.0);
            ui.p.circle(r.right() - 24.0 + x, r.cy() - 6.0 + y, 1.5, faint(c.faint));
        }
    });
    let s = ui.spot(r, tr("ButterSmooth for YouTube Music"), crate::peek::ROUND, Act::Tubing(Tubing::Help));
    s.detail = tr("Drag this block onto the page").into();
    s.take = Some(crate::adding::BLOCK);
}
fn met(ui: &mut Ui, g: &WebGuide, m: Met) {
    let c = ui.c;
    let a = ui.p.area();
    let disc = rect(a.cx() - 22.0, 22.0, 44.0, 44.0);
    ui.plate("disc", disc, 22.0, c.good.alpha(0.15));
    ui.out.peek = Some(Peek { r: disc, play: Play::Check });
    let (one, two) = (rect(14.0, 78.0, a.w - 28.0, 22.0), rect(14.0, 101.0, a.w - 28.0, 18.0));
    let says = title(g);
    ui.part(("title", &says), one, |ui| ui.center(&says, one, 16.0, 600, c.text));
    ui.part(("news", m), two, |ui| ui.center(news(g), two, 12.5, 400, c.dim));
    let (label, act) = match m {
        Met::Shut => (tr("Open YouTube Music"), Tubing::Music),
        Met::Deaf => (tr("Load the tab again"), Tubing::Refresh),
        _ => return,
    };
    let w = ui.p.measure(label, 13.0, 600) + 32.0;
    ui.button(rect(a.cx() - w / 2.0, 130.0, w, 32.0), None, label, Kind::Primary, Act::Tubing(act));
    let close = rect(a.w - 40.0, 12.0, 28.0, 28.0);
    ui.part("close", close, |ui| ui.p.icon(g::CLOSE, close, 10.0, c.faint));
    ui.spot(close, tr("Close"), soft(28.0), Act::Tubing(Tubing::Leave));
}

// The settings.

/// The row in the settings of the music.
pub(super) fn start(l: &mut List) {
    let (st, c) = (l.ui.st, l.ui.c);
    let (known, on) = (st.cfg.music.tube, st.web.link == Link::On);
    l.section(sites::TUBE);
    // It needs an extension, and a package may not lay one down for a browser.
    if st.packaged {
        return l.says(tr("Shows the song that plays, and its buttons work"), tr("Search and next songs are not in the version from the Store"));
    }
    if let Some(r) = l.slot(sites::TUBE, if known { ROW_HIGH } else { 76.0 }) {
        let mut q = r.inset(ROW_PAD, 0.0);
        let mut button = |l: &mut List, label: &str, kind: Kind, act: Tubing| {
            let w = l.ui.p.measure(label, 13.0, 600) + 28.0;
            l.ui.button(q.cut_right(w).center(w, 32.0), None, label, kind, Act::Tubing(act)).detail = sites::TUBE.into();
            q.cut_right(6.0);
        };
        if known {
            button(l, tr("Remove"), if on { Kind::Normal } else { Kind::Quiet }, Tubing::Remove);
            if !on {
                button(l, tr("Show the steps"), Kind::Normal, Tubing::Start);
            }
        } else {
            button(l, tr("Install"), Kind::Primary, Tubing::Start);
        }
        l.ui.part("tube", rect(q.x, r.y, q.w, r.h), |ui| {
            let side = if known { 28.0 } else { 36.0 };
            services::draw(ui, Mark::YoutubeMusic, q.cut_left(side).center(side, side));
            q.cut_left(14.0);
            let (one, two) = (rect(q.x, r.cy() - 21.0, q.w, 20.0), rect(q.x, r.cy() - 1.0, q.w, 18.0));
            if known {
                ui.text(if on { tr("Connected") } else { tr("Not connected at the moment") }, one, 13.5, 400, c.text);
                ui.p.circle(two.x + 3.5, two.y + 9.0, 3.5, if on { c.good } else { c.warn });
                let how = if on { tr("With the extension in your browser") } else { tr("Open YouTube Music in your browser") };
                ui.text(how, rect(two.x + 13.0, two.y, two.w - 13.0, two.h), 12.0, 400, c.dim);
            } else {
                ui.text(tr("Search and next songs from YouTube Music"), one, 14.0, 600, c.text);
                ui.text(tr("With a small extension for your browser"), two, 12.0, 400, c.dim);
            }
        });
    }
    l.more("web-rights", tr("What the extension can do"), rights);
    if known {
        l.more("web-why", tr("Nothing happens?"), |l| {
            for (sign, s) in [
                (g::PUZZLE, tr("Leave the developer mode of your browser switched on. Without it the browser switches the extension off.")),
                (g::GLOBE, tr("The extension has to be in the browser that plays the music, and it has to be switched on there.")),
                (g::PERSON, tr("If you use several profiles in your browser, each of them has its own extensions.")),
            ] {
                l.fact(Mark::Sign(sign), s);
            }
        });
    }
    if on && st.web_old {
        l.gap(10.0);
        l.hint(g::REFRESH, c.accent, tr("One last time by hand: click the round arrow under the extension on the extensions page of your browser. After that it keeps itself up to date."));
    }
    if st.web_left {
        l.gap(10.0);
        l.hint(g::DELETE, c.accent, tr("One click is left for you: on the extensions page of your browser, choose “Remove” under “ButterSmooth for YouTube Music”."));
    }
}
fn rights(l: &mut List) {
    for (sign, s) in [
        (g::GLOBE, tr("It only works on music.youtube.com and does not see any other page.")),
        (g::SHIELD, tr("It never reads your password or your cookies.")),
        (g::LINK, tr("It only talks to ButterSmooth on this PC, and to nobody on the internet.")),
        (g::MOON, tr("Without a tab with YouTube Music it does nothing at all.")),
    ] {
        l.fact(Mark::Sign(sign), s);
    }
}

// In the player.

/// How much higher a player gets by the row that offers all this.
pub const OFFER: f32 = 58.0;
const ROW: f32 = 54.0;
pub fn offered(st: &State) -> bool {
    let new = st.tube() && !st.cfg.music.tube && st.web.link != Link::On && st.web_guide.is_none();
    new && (st.web_no || st.cfg.music.tube_offer && st.web_browser().is_some())
}
/// Under the buttons of the song, for whoever has not set it up. It can be sent away for good. `r` is as wide as the
/// panel leaves room for it.
pub fn offer(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    let r = rect(r.x, r.y, r.w, ROW);
    let q = inner(PANEL, 16.0);
    ui.plate("offer", r, q, c.card);
    if ui.st.web_no {
        let says = tr("All right. You will find it in the settings.");
        return ui.part("offer-no", r, |ui| ui.center(says, r.inset(10.0, 0.0), 13.0, 400, c.dim));
    }
    let label = tr("Add");
    let w = ui.p.measure(label, 13.0, 600).ceil() + 26.0;
    let mut a = r.inset(5.0, 0.0);
    let close = a.cut_right(28.0).center(28.0, 28.0);
    a.cut_right(2.0);
    let yes = a.cut_right(w).center(w, 32.0);
    a.cut_right(8.0);
    a.cut_left(9.0);
    let with = match ui.st.web_browser().and_then(|b| b.0.name()) {
        Some(n) => tr("With a small {} extension").replace("{}", n),
        None => tr("With a small extension for your browser").into(),
    };
    ui.part("offer", a, |ui| {
        ui.text(tr("Search for songs from here"), rect(a.x, r.cy() - 17.5, a.w, 18.0), 13.0, 600, c.text);
        ui.text(&with, rect(a.x, r.cy() + 0.5, a.w, 17.0), 12.0, 400, c.dim);
    });
    ui.button(yes, None, label, Kind::Primary, Act::Tubing(Tubing::Start)).detail = with;
    ui.part("offer-close", close, |ui| ui.p.icon(g::CLOSE, close, 10.0, c.faint));
    let s = ui.spot(close, tr("Do not offer this again"), soft(28.0), Act::Tubing(Tubing::Refuse));
    s.tip = Some(tr("Do not offer this again").into());
}

/// What went wrong, where it differs from Spotify.
pub fn fault(f: Fault) -> (&'static str, &'static str) {
    match f {
        Fault::Offline => (tr("No connection"), tr("Check your internet connection, then try again.")),
        Fault::NoDevice => (tr("YouTube Music is not open"), tr("Open it in your browser, then try again here.")),
        Fault::Gone => (tr("Not there any more"), tr("YouTube Music cannot find it. It may have been removed.")),
        Fault::SignIn => (tr("You are not signed in"), tr("Sign in to YouTube Music in your browser. Your playlists and likes appear here then.")),
        _ => (tr("YouTube Music gave an unexpected answer"), tr("Try again. If it stays that way, look for a new version of ButterSmooth.")),
    }
}
pub fn word(w: Word) -> Option<&'static str> {
    Some(match w {
        Word::Liked => tr("Added to your liked music"),
        Word::Unliked => tr("Removed from your liked music"),
        _ => return None,
    })
}
/// The song that plays is liked, or not. The site has a thumb for it.
pub fn thumb(ui: &mut Ui, b: Rect, on: bool) {
    let c = ui.c;
    ui.plate("thumb", b.center(32.0, 32.0), 16.0, c.accent.alpha(if on { 0.16 } else { 0.0 }));
    ui.part("like", b, |ui| ui.p.icon(g::LIKE, b, 17.0, if on { c.accent } else { c.dim }));
}
/// Any order and once more, beside the mark at the foot.
pub fn ways(ui: &mut Ui, mut r: Rect) {
    let Some(n) = &ui.st.web_now else { return };
    use smooth_platform::media::{Cmd, Repeat};
    let how = n.again.map(|a| [Repeat::Off, Repeat::All, Repeat::One][a.min(2) as usize]);
    let mix = n.shuffle.map(|on| (g::SHUFFLE, if on { tr("Shuffle: on") } else { tr("Shuffle: off") }, on, Cmd::Shuffle));
    let again = how.map(|h| {
        let (glyph, says) = super::bar::repeat(Some(h));
        (glyph, says, h != Repeat::Off, Cmd::Repeat)
    });
    for (glyph, says, on, cmd) in [mix, again].into_iter().flatten() {
        let b = r.cut_left(32.0).center(30.0, 30.0);
        let col = if on { ui.c.accent } else { ui.c.dim };
        ui.part(("way", glyph), b, |ui| ui.p.icon(glyph, b, 15.0, col));
        let s = ui.spot(b, says, soft(30.0), Act::Media(cmd));
        (s.role, s.tip) = (Role::Toggle(on), Some(says.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_step_and_every_fault_has_its_words() {
        let all = [Step::Store, Step::Paste, Step::Drop, Step::Met(Met::Yes), Step::Met(Met::Shut), Step::Met(Met::Deaf), Step::Met(Met::Wait)];
        for step in all {
            let g = WebGuide { step, ..Default::default() };
            assert!(!title(&g).is_empty() && matches!(step, Step::Met(_)) == lines(&g).is_empty());
            for l in lines(&g) {
                assert_eq!(l.text.matches("{}").count(), l.with.len(), "{}", l.text);
            }
        }
        for help_ in [Stuck::Asked, Stuck::Slow, Stuck::Missed, Stuck::Off] {
            assert!(help(&WebGuide { step: Step::Drop, help: Some(help_), ..Default::default() }).is_some_and(|h| !h.0.is_empty() && !h.1.is_empty()));
        }
        for f in [Fault::Offline, Fault::NoDevice, Fault::Gone, Fault::SignIn, Fault::Odd] {
            assert!(!fault(f).0.is_empty() && !fault(f).1.contains("Spotify"));
        }
    }
}
