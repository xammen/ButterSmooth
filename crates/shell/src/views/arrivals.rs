// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Finished downloads: the parcel with the newest in the bar, and a line for each of the others where the bar has grown over it.
use crate::arrivals::{Arriving, Way};
use crate::icons::{FACE, KIND};
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, TextStyle};
use smooth_core::arrivals::{kind, plain, shorten, Arrival, Face, PAD, ROW};
use smooth_core::i18n::{plural, tr};
use smooth_core::progress::Kind;
use smooth_core::tips::Tip;
use smooth_core::{inner, rect, Rect};

/// The parcel itself, in the middle of its place in the bar. The lines over it go as far.
const TALL: f32 = 34.0;
const WIDE: f32 = 204.0;
const ROUND: f32 = 10.0;
/// The picture in it, and how far from the edge it is.
const FACE_SIZE: f32 = 26.0;
const INSET: f32 = 5.0;
/// What hangs on the pointer while one is dragged.
pub const HELD: (f32, f32) = (WIDE, ROW);
pub const HELD_ROUND: f32 = ROUND;

/// How much of the bar it takes. Always the same, whatever the name: the bar does not move with each file.
pub fn wide(small: bool) -> f32 {
    2.0 * PAD + if small { TALL } else { WIDE }
}
/// What of its place can be seen, and how round it is.
pub fn ground(st: &State, r: Rect) -> (Rect, f32) {
    let h = TALL.min(r.h);
    (rect(r.x + PAD, r.cy() - h / 2.0, r.w - 2.0 * PAD, h), round(st))
}
/// It fits into the corners of the dock, or into those of an island of its own, which is much rounder.
fn round(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        ROUND
    } else {
        inner(super::bar::PILL_H / 2.0, PAD)
    }
}
/// Its size, and where it is from.
fn about(a: &Arrival) -> String {
    match &a.site {
        Some(s) => format!("{} · {s}", bytes(a.bytes)),
        None => bytes(a.bytes),
    }
}
/// A click opens it, unless it would do something then.
fn opens(a: &Arrival) -> Act {
    if a.face == Face::Risky {
        Act::Reveal(a.path.clone())
    } else {
        Act::Arrival(Arriving::Open(a.id))
    }
}
/// The whole name, and what the line has no room for.
fn tip(a: &Arrival) -> String {
    let mut more = about(a);
    if a.face == Face::Risky {
        more = format!("{more}\n{}", tr("Show in folder"));
    }
    format!("{}\n{more}", plain(&a.name))
}

/// The newest of them, and how many more there are. It is taken from here as well as from the list.
pub fn parcel(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let way = st.arrivals.way.as_ref();
    if let Some(w) = way.filter(|w| w.ends.is_none()) {
        return on_its_way(ui, r, w, true);
    }
    let Some(a) = st.arrivals.newest().and_then(|id| st.arrivals.shelf.get(id)) else { return };
    let (n, away) = (st.arrivals.shown().len(), st.arrivals.held == Some(a.id));
    let (g, round) = ground(st, r);
    let more = if n > 1 { format!("+{}", n - 1) } else { String::new() };
    let s = ui.spot(r, tr("Finished downloads"), round, opens(a));
    (s.ground, s.detail) = (Some(g), format!("{}, {} {more}", plain(&a.name), about(a)));
    s.alt = Act::Open(What::Menu(if n > 1 { Menu::Arrivals } else { Menu::Arrival(a.id) }));
    s.take = Some(crate::arrivals::TAKE | a.id);
    s.tip = Some(tip(a));
    // It is there, and can be taken. The butter only has not got there yet.
    if let Some(w) = way {
        return on_its_way(ui, r, w, false);
    }
    ui.plate("ground", g, round, c.track);
    // While the last of them is on the pointer only its place is left.
    if !away {
        line(ui, a, g, Some(more).filter(|m| !m.is_empty()), true);
    }
}
/// What can be said about how far it is: a number only if somebody knows it, and then the one for where the butter is; otherwise how much
/// has come.
fn how_far(w: &Way) -> String {
    match (w.far.kind, w.far.bytes) {
        (Kind::Paused, _) => tr("Paused").into(),
        (Kind::Failed, _) => tr("Failed").into(),
        _ if w.known => super::bar::percent(w.said as f32 / 100.0),
        (_, Some(b)) if b > 0 => bytes(b),
        _ => String::new(),
    }
}
/// The same word alone, when only that is another one.
pub fn count(st: &State) -> Option<String> {
    st.arrivals.way.as_ref().map(how_far)
}
/// So much higher it all is while butter lies under it.
const LIFT: f32 = 4.5;
/// One that is still coming, or several: the same parcel with butter in it. `runs`: nothing can be done with it yet but to see where it
/// will be.
fn on_its_way(ui: &mut Ui, r: Rect, w: &Way, runs: bool) {
    let (st, c, f) = (ui.st, ui.c, &w.far);
    let (g, round) = ground(st, r);
    let name = match (f.files, &f.name) {
        (1, Some(n)) => plain(n),
        (1, None) => tr("Download").into(),
        (n, _) => plural(n as u64, "file", "files"),
    };
    let far = how_far(w);
    if runs {
        let mut more = vec![far.clone()];
        // Also what is not in the bar: the number of one that is held, and how much there is of one with a number.
        more.extend(f.part.filter(|_| w.held()).map(super::bar::percent));
        more.extend(f.bytes.filter(|b| *b > 0).map(bytes).filter(|b| *b != far));
        more.retain(|m| !m.is_empty());
        let more = more.join(" · ");
        let s = ui.spot(r, tr("Downloading"), round, Act::Arrival(Arriving::Folder));
        (s.ground, s.detail) = (Some(g), format!("{name}, {more}"));
        s.alt = Act::Open(What::Menu(Menu::Arrivals));
        s.tip = Some(if more.is_empty() { name.clone() } else { format!("{name}\n{more}") });
    }
    ui.plate("ground", g, round, c.track);
    let small = g.w < 2.0 * ROW;
    let side = FACE_SIZE.min(g.h - 2.0 * PAD);
    let mid = g.cy() - LIFT;
    let pic = rect(if small { g.cx() - side / 2.0 } else { g.x + INSET }, mid - side / 2.0, side, side);
    ui.part("face", pic, |ui| ui.p.icon(g::DOWNLOAD, pic, 14.0, c.dim));
    if !small {
        let bad = f.kind == Kind::Failed;
        let wide = ui.p.measure(&far, 12.0, 400).ceil() + 1.0;
        // Every number has the same room, so the name does not move with it.
        let kept = if w.held() { wide } else { wide.max(ui.p.measure("88,8 MB", 12.0, 400).ceil()) };
        let x = g.x + INSET + side + 9.0;
        let room = g.right() - 9.0 - kept - 8.0 - x;
        let short = shorten(&name, |t| ui.p.measure(t, 12.5, 400) <= room);
        // As wide as it is: the same name is the same whatever stands beside it.
        let r = rect(x, mid - 9.0, ui.p.measure(&short, 12.5, 400).ceil() + 1.0, 18.0);
        ui.part("name", r, |ui| ui.text(&short, r, 12.5, 400, c.text));
        // It lies on a layer of its own: with every number only that is painted. No place is ever pointed at that it would yield to.
        let style = TextStyle { size: 12.0, weight: 400, align: Align::Right, color: if bad { c.bad } else { c.dim }, wrap: false };
        ui.out.yields.push(Yield { of: COUNT, r: rect(g.right() - 9.0 - kept, mid - 9.0, kept, 18.0), text: far, style });
    }
    ui.out.butter = Some(Butter { r: g, nr: w.nr, way: *w.glide.way(), surge: w.glide.surges, known: w.known || w.ends.is_some(), held: w.held(), over: w.over.is_some() });
}
/// One of the others.
pub fn draw(ui: &mut Ui, id: u64) {
    let all = ui.p.area();
    if id == 0 {
        crate::tips::line(ui, Tip::Take, all.inset(PAD + INSET, 0.0), Align::Left);
        return;
    }
    let Some(a) = ui.st.arrivals.shelf.get(id) else { return };
    let g = rect(all.x + PAD, all.y, all.w - 2.0 * PAD, all.h);
    let s = ui.spot(all, &format!("{}, {}", plain(&a.name), about(a)), round(ui.st), opens(a));
    (s.ground, s.alt) = (Some(g), Act::Open(What::Menu(Menu::Arrival(id))));
    (s.take, s.tip) = (Some(crate::arrivals::TAKE | id), Some(tip(a)));
    line(ui, a, g, None, true);
}
/// The same on its way to somewhere else.
pub fn held(ui: &mut Ui, id: u64) {
    let (all, c) = (ui.p.area(), ui.c);
    ui.p.fill(all, ROUND, c.solid);
    ui.p.stroke(all, ROUND, 1.0, c.rim);
    if let Some(a) = ui.st.arrivals.shelf.get(id) {
        line(ui, a, all, None, false);
    }
}
/// Picture, name, and at the end how large it is, or `more`. `cross`: under the pointer that makes room for the way to be rid of it.
fn line(ui: &mut Ui, a: &Arrival, g: Rect, more: Option<String>, cross: bool) {
    let c = ui.c;
    let small = g.w < 2.0 * ROW;
    let side = FACE_SIZE.min(g.h - 2.0 * PAD);
    let pic = rect(if small { g.cx() - side / 2.0 } else { g.x + INSET }, g.cy() - side / 2.0, side, side);
    ui.part("face", pic, |ui| face(ui, a, pic, inner(ROUND, PAD)));
    if small {
        return;
    }
    let (end, weight) = more.map_or_else(|| (bytes(a.bytes), 400), |m| (m, 600));
    let wide = ui.p.measure(&end, 12.0, weight).ceil() + 1.0;
    let x = g.x + INSET + side + 9.0;
    // The cross is wider than some of what it stands in for.
    let room = g.right() - 9.0 - wide.max(20.0) - 8.0 - x;
    let short = shorten(&a.name, |t| ui.p.measure(t, 12.5, 400) <= room);
    // As wide as it is: the same name is the same whatever stands beside it.
    let r = rect(x, g.cy() - 9.0, ui.p.measure(&short, 12.5, 400).ceil() + 1.0, 18.0);
    ui.part("name", r, |ui| ui.text(&short, r, 12.5, 400, c.text));
    let at = rect(g.right() - 9.0 - wide, g.cy() - 9.0, wide, 18.0);
    let style = TextStyle { size: 12.0, weight, align: Align::Right, color: c.dim, wrap: false };
    if !cross {
        return ui.p.text(&end, at, style);
    }
    let (of, n) = (ui.out.spots.len() - 1, ui.out.spots.len());
    ui.out.yields.push(Yield { of, r: at, text: end, style });
    let label = tr("Remove from here");
    ui.spot(rect(g.right() - 6.0 - 24.0, g.cy() - 12.0, 24.0, 24.0), label, soft(24.0), Act::Arrival(Arriving::Hide(a.id))).tip = Some(label.into());
    ui.out.reveals.push(Reveal { of, at: n, glyph: g::CLOSE, look: Look::Plain });
}
/// The picture itself, or the icon of its kind.
fn face(ui: &Ui, a: &Arrival, r: Rect, round: f32) {
    if let Some(b) = (a.face == Face::Picture).then(|| ui.st.icon(&format!("{FACE}{}", a.path))).flatten() {
        // As much of its middle as is square.
        ui.p.image(&b, r, round, 1.0);
        return ui.p.stroke(r, round, 1.0, ui.c.line);
    }
    let s = (r.h * 0.84).round();
    match ui.st.icon(&format!("{KIND}{}", kind(&a.name))) {
        Some(b) => ui.p.image_fit(&b, r.center(s, s), 1.0),
        None => ui.p.icon(g::FILE, r, r.h * 0.42, ui.c.dim),
    }
}
