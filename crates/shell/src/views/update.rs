//! A new version: what is new in it, and the button that brings it. Where the program knows scenes for it they are shown one after
//! the other, with a list of them at the side. Otherwise, and where there is no room for that, there is one column to read.
use crate::overlay::actor::Stand;
use crate::showcase::{Perch, Rail, Scene, Seat, Sight, MOST};
use crate::state::*;
use crate::ui::*;
use crate::views::bar::percent;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::i18n::{self, tr};
use smooth_core::paper::{self, Exhibit, Note, Paper, Story};
use smooth_core::release::Version;
use smooth_core::{rect, Rect};

/// One column.
const W: f32 = 480.0;
const PAD: f32 = 24.0;
const HEAD: f32 = 64.0;
const FOOT: f32 = 38.0;
/// The list of scenes, and the stage beside it.
const WIDE: (f32, f32) = (780.0, 1060.0);
const HIGH: (f32, f32) = (350.0, 452.0);
/// The title and the text: under a panel, and beside one, where there is more room for them.
const UNDER: (f32, f32) = (22.0, 14.0);
const BESIDE: (f32, f32) = (28.0, 16.0);
const EDGE: f32 = 14.0;
const ROUND: f32 = 20.0;
/// The word for the welcome in the notes. It is no scene: whether there is a page for it is not for them to say.
const WELCOME: &str = "welcome";
/// What the page about the welcome says.
const NEW: &str = "The welcome is all new";
const AGAIN: &str = "Would you like to go through it again? Your settings stay as they are.";
const ONCE_MORE: &str = "Go through the welcome again";
/// The bar, and some air above the panel.
const BAR: f32 = 84.0;

fn papers(st: &State) -> Vec<Paper> {
    st.update.newer().map_or_else(|| st.update.papers.clone(), |r| vec![r.paper()])
}
/// The size of the wide one, with what is on it. `None`: it does not fit, or there is nothing to show.
fn wide(st: &State, ctx: Ctx) -> Option<(f32, f32, Exhibit)> {
    let (w, h) = ((ctx.w - 24.0).min(WIDE.1), (ctx.h - BAR).min(HIGH.1));
    let mut e = (w >= WIDE.0 && h >= HIGH.0).then(|| paper::exhibit(&papers(st), |s| Sight::find(s).is_some())).flatten()?;
    // The page before the last one asks about it, so it is not told once more.
    e.rest.retain(|n| !asks(st) || !matches!(n, Note::Story(s) if s.scene == WELCOME));
    Some((w, h, e))
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Leaf {
    Scene(usize),
    /// Whether they want to go through the new welcome.
    Asks,
    Rest,
}
fn asks(st: &State) -> bool {
    st.update.asks && st.update.newer().is_none()
}
fn leaves(st: &State, e: &Exhibit) -> Vec<Leaf> {
    (0..e.scenes.len()).map(Leaf::Scene).chain(asks(st).then_some(Leaf::Asks)).chain((!e.rest.is_empty()).then_some(Leaf::Rest)).collect()
}
/// How many pages there are to go through.
pub fn pages(st: &State, ctx: Ctx) -> usize {
    wide(st, ctx).map_or(0, |(_, _, e)| leaves(st, &e).len())
}
/// Which of them is there, and which one is only to be read.
pub fn page(st: &State, ctx: Ctx) -> (usize, bool) {
    let Some((_, _, e)) = wide(st, ctx) else { return (0, true) };
    let all = leaves(st, &e);
    let p = st.update.page.min(all.len().saturating_sub(1));
    (p, matches!(all.get(p), None | Some(Leaf::Rest)))
}
/// After how long the page that is there makes room for the next one by itself. Never, if it asks something or is to be read, or if its
/// scene is the only one.
pub fn stays(st: &State, ctx: Ctx) -> Option<std::time::Duration> {
    let (_, _, e) = wide(st, ctx)?;
    let all = leaves(st, &e);
    let at = page(st, ctx).0;
    match all.get(at)? {
        Leaf::Scene(i) if at + 1 < all.len() && (e.scenes.len() > 1 || asks(st)) => Some(Sight::find(&e.scenes[*i].scene)?.stays()),
        _ => None,
    }
}
/// Whether something goes on in the page that is there.
pub fn plays(st: &State, ctx: Ctx) -> bool {
    wide(st, ctx).is_some_and(|(_, _, e)| page(st, ctx).0 < e.scenes.len())
}
/// What a screen reader says of page `i`.
pub fn says(st: &State, ctx: Ctx, i: usize) -> String {
    let Some((_, _, e)) = wide(st, ctx) else { return String::new() };
    match leaves(st, &e).get(i) {
        Some(Leaf::Scene(i)) => format!("{}. {}", e.scenes[*i].title.trim_end_matches('.'), e.scenes[*i].text),
        Some(Leaf::Asks) => format!("{}. {}", tr(NEW), tr(AGAIN)),
        _ => tr("And also").into(),
    }
}
/// What there is to read in the scrolled part.
fn text(st: &State, ctx: Ctx) -> Vec<Note> {
    wide(st, ctx).map_or_else(|| paper::reading(&papers(st)), |(_, _, e)| e.rest)
}

/// A line of the notes, where it is, and how it is written.
struct Bit {
    text: String,
    r: Rect,
    size: f32,
    weight: u16,
    loud: bool,
}
/// Lines in a column of this width, one below the other, and the height of them all.
fn column(sh: &Shared, all: &[Note], w: f32) -> (Vec<Bit>, f32) {
    let (mut y, mut v) = (0.0, vec![]);
    let mut put = |text: &str, size: f32, weight: u16, loud, gap: f32| {
        if text.is_empty() {
            return;
        }
        let h = sh.measure(text, size, weight, Some(w)).1.ceil();
        y += if v.is_empty() { 0.0 } else { gap };
        v.push(Bit { text: text.into(), r: rect(0.0, y, w, h), size, weight, loud });
        y += h;
    };
    for (i, n) in all.iter().enumerate() {
        let after = i > 0 && matches!(all[i - 1], Note::Head(_));
        match n {
            Note::Head(t) => put(t, 17.0, 600, true, 24.0),
            Note::Item(t) | Note::Text(t) => put(t, 13.5, 400, false, if after { 8.0 } else { 11.0 }),
            Note::Story(s) => {
                put(&s.title, 14.0, 600, true, if after { 10.0 } else { 16.0 });
                // Paragraphs stay apart.
                s.text.split('\n').for_each(|t| put(t, 13.5, 400, false, 3.0));
            }
        }
    }
    (v, y)
}
/// The same in two columns, where there is room for them and enough to fill them.
fn columns(sh: &Shared, all: &[Note], w: f32) -> (Vec<Bit>, f32) {
    const BETWEEN: f32 = 40.0;
    let half = ((w - BETWEEN) / 2.0).floor();
    let cut = (w >= 460.0).then(|| paper::halves(all, |n| column(sh, n, half).1)).flatten();
    let Some(i) = cut else { return column(sh, all, w.min(560.0)) };
    let ((mut a, ha), (b, hb)) = (column(sh, &all[..i], half), column(sh, &all[i..], half));
    a.extend(b.into_iter().map(|b| Bit { r: b.r.offset(w - half, 0.0), ..b }));
    (a, ha.max(hb))
}

/// Room for what went wrong, if something did.
fn trouble(st: &State, sh: &Shared, w: f32) -> f32 {
    match &st.update.stage {
        Stage::Failed(e) => 12.0 + sh.measure(e, 12.5, 400, Some(w)).1.ceil().min(68.0),
        _ => 0.0,
    }
}
fn has_foot(st: &State) -> bool {
    asks(st) || st.update.newer().is_some() || st.update.release.as_ref().is_some_and(|r| !r.page.is_empty()) || st.update.papers.is_empty()
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    if let Some((w, h, _)) = wide(st, ctx) {
        return (w, h);
    }
    let w = W.min(ctx.w - 24.0);
    let notes = columns(sh, &text(st, ctx), w - 2.0 * PAD).1;
    let notes = if notes > 0.0 { notes + 14.0 } else { 0.0 };
    let foot = if has_foot(st) { 18.0 + FOOT } else { 0.0 };
    (w, (PAD - 4.0 + HEAD + notes + trouble(st, sh, w - 2.0 * PAD) + foot + PAD).min(ctx.h - BAR).min(640.0))
}

/// The number, and what there is to say of it.
fn head(ui: &mut Ui, r: Rect, size: f32, block: bool) {
    let (st, c) = (ui.st, ui.c);
    let (u, own) = (&st.update, Version::own());
    let shown = u.newer().map_or(own, |r| r.version);
    let line = (size * 1.08).round();
    let number = shown.short();
    let at = rect(r.x - size * 0.045, r.y, r.w, line);
    // Otherwise the block writes it, whose place is in the middle of it.
    if !block {
        ui.part("number", at, |ui| ui.text(&number, at, size, 600, c.text));
    }
    let day = papers(st).first().and_then(|p| p.day).map(i18n::full_date);
    let sub = match (&u.stage, u.newer().is_some()) {
        (_, true) => tr("You have {}").replace("{}", &own.short()),
        (Stage::Looking, _) => tr("Looking for a new version…").into(),
        _ => day.unwrap_or_else(|| tr("ButterSmooth is up to date").into()),
    };
    let q = rect(r.x, r.y + line + 2.0, r.w, 18.0);
    ui.part("about", q, |ui| ui.text(&sub, q, 13.0, 400, c.dim));
}
/// What went wrong, over the buttons, or how far it is. Says how much of the foot is left.
fn foot(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let u = &st.update;
    let mut foot = a.cut_bottom(FOOT);
    if let Stage::Failed(e) = &u.stage {
        let r = a.cut_bottom(trouble(st, ui.p.shared(), a.w));
        ui.part("trouble", r, |ui| ui.para(e, rect(r.x, r.y, r.w, r.h), 12.5, c.bad));
    }
    let part = match u.stage {
        Stage::Fetching(v) => Some((v, tr("Fetching the new version"))),
        Stage::Ready => Some((1.0, tr("Starting the new version"))),
        _ => None,
    };
    if let Some((v, label)) = part {
        // The button has become as wide as the work is long, and fills up.
        let (r, done) = (foot, foot.w * v);
        ui.begin("work", r);
        ui.live();
        for (x, w, back, ink) in [(done, r.w - done, c.track, c.text), (0.0, done, c.accent, c.on_accent)] {
            ui.p.clip(rect(r.x + x, r.y, w, r.h));
            ui.p.fill(r, CARD, back);
            ui.center(label, r, 13.0, 600, ink);
            ui.p.unclip();
        }
        ui.end();
        ui.spot(r, label, CARD, Act::None).glow = None;
        return;
    }
    let wide = |ui: &Ui, label: &str, by: f32| ui.p.measure(label, 13.0, 600) + by;
    if u.newer().is_some() {
        let what = match u.stage {
            Stage::Failed(_) => tr("Try again"),
            Stage::Held => tr("Restart the bar"),
            _ => tr("Update now"),
        };
        let (w, later) = (wide(ui, what, 36.0).max(92.0), tr("Later"));
        ui.button(foot.cut_left(w.min(foot.w)), None, what, Kind::Primary, Act::Update);
        foot.cut_left(6.0);
        let w = wide(ui, later, 28.0);
        if w <= foot.w {
            ui.button(foot.cut_left(w), None, later, Kind::Quiet, Act::Close);
        }
        return;
    }
    // Where there is no page for it, the question is a button.
    if asks(st) {
        let w = wide(ui, tr(ONCE_MORE), 36.0).min(foot.w);
        ui.button(foot.cut_left(w), None, tr(ONCE_MORE), Kind::Primary, Act::Again(true));
        foot.cut_left(19.0);
    }
    if let Some(r) = u.release.as_ref().filter(|r| !r.page.is_empty()) {
        let label = tr("All changes");
        let w = wide(ui, label, 26.0);
        if w - 13.0 > foot.w {
            return;
        }
        // The words, not the invisible button, line up with what is above.
        ui.button(rect(foot.x - 13.0, foot.y, w, foot.h), None, label, Kind::Quiet, Act::Url(r.page.clone())).role = Role::Link;
    } else if u.papers.is_empty() && !asks(st) {
        let w = wide(ui, tr("Close"), 36.0).max(92.0);
        ui.button(foot.cut_left(w), None, tr("Close"), Kind::Normal, Act::Close);
    }
}

pub fn draw(ui: &mut Ui) {
    if let Some((_, _, e)) = wide(ui.st, ui.ctx) {
        return exhibit(ui, &e);
    }
    let st = ui.st;
    let mut a = ui.p.area().inset(PAD, PAD);
    (a.y, a.h) = (a.y - 4.0, a.h + 4.0);
    ui.icon_button(rect(a.right() - 26.0, a.y - 4.0, 30.0, 30.0), g::CLOSE, tr("Close"), Act::Close);
    let top = a.cut_top(HEAD);
    head(ui, rect(top.x, top.y, top.w - 40.0, top.h), 34.0, false);
    if has_foot(st) {
        let high = FOOT + trouble(st, ui.p.shared(), a.w);
        let r = a.cut_bottom(high);
        foot(ui, r);
        a.cut_bottom(18.0);
    }
    a.cut_top(14.0);
    let h = columns(ui.p.shared(), &text(st, ui.ctx), a.w).1;
    if h > 0.0 {
        ui.out.body = Some((a, h));
    }
}

/// The list on the left, and beside it what is chosen there.
fn exhibit(ui: &mut Ui, e: &Exhibit) {
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    let u = &st.update;
    let (at, reads) = page(st, ui.ctx);
    let left = if a.w >= 1000.0 { 256.0 } else { 204.0 };
    let list = rect(28.0, 20.0, left, a.h - 44.0);
    let big = if a.w >= 1000.0 { 60.0 } else { 48.0 };
    let offers = u.newer().is_some();
    head(ui, list, big, !offers);
    let mut rows = list;
    rows.cut_top((big * 1.08).round() + 20.0 + 24.0);
    if offers {
        let high = FOOT + trouble(st, ui.p.shared(), list.w);
        let r = rows.cut_bottom(high);
        foot(ui, r);
        rows.cut_bottom(10.0);
    }
    let rest = !e.rest.is_empty();
    let all = leaves(st, e);
    // A single one needs no list: its words are there instead, and it has the stage for itself.
    let one = e.scenes.first().filter(|_| e.scenes.len() == 1 && !asks(st)).map(|s| (s, high(ui.p.shared(), s, UNDER, list.w))).filter(|(_, h)| h + 78.0 <= rows.h);
    if let Some((s, h)) = one {
        let r = rect(list.x, rows.y, list.w, h);
        words(ui, s, r, UNDER, !reads);
        if rest {
            if reads {
                let t = ui.spot(r, &s.title, 0.0, Act::Notes(0));
                (t.role, t.glow) = (Role::Radio(false), None);
            }
            let named = Sight::find(&s.scene) == Some(Sight::Themes);
            let r = rect(list.x, r.bottom() + if named { 46.0 } else { 14.0 }, list.w, 31.0);
            ui.part("rest", r, |ui| ui.text(tr("And also"), r, 14.0, 400, if reads { c.text } else { c.dim }));
            let w = ui.p.measure(tr("And also"), 14.0, 400) + 20.0;
            ui.spot(rect(r.x - 10.0, r.y, w, r.h), tr("And also"), 10.0, Act::Notes(1)).role = Role::Radio(reads);
        }
    }
    // As far apart as there is room.
    let step = ((rows.h - if rest { 38.0 } else { 0.0 }) / (all.len() - rest as usize) as f32).clamp(26.0, 42.0).floor();
    let mut y = rows.y;
    for (i, leaf) in all.iter().enumerate().filter(|_| one.is_none()) {
        let scene = if let Leaf::Scene(i) = leaf { Some(&e.scenes[*i]) } else { None };
        let sight = scene.and_then(|s| Sight::find(&s.scene));
        let (name, title) = match leaf {
            Leaf::Scene(_) => (sight.map_or("", |s| s.name()), scene.map_or("", |s| s.title.as_str())),
            Leaf::Asks => (tr("The welcome"), tr(NEW)),
            Leaf::Rest => (tr("And also"), ""),
        };
        let (h, size, weight) = if *leaf == Leaf::Rest { (31.0, 14.0, 400) } else { (step, if step < 34.0 { 15.0 } else { 17.0 }, 600) };
        if *leaf == Leaf::Rest {
            y += 7.0;
        }
        let r = rect(list.x, y, list.w, h);
        let on = i == at;
        // The names keep their place, only their light changes.
        ui.part(("name", i), rect(r.x + 16.0, r.y, r.w - 16.0, r.h), |ui| ui.text(name, rect(r.x + 16.0, r.y, r.w - 16.0, r.h), size, weight, if on { c.text } else { c.dim }));
        let s = ui.spot(rect(r.x + 6.0, r.y + 1.0, r.w - 6.0, r.h - 2.0), name, 10.0, Act::Notes(i));
        (s.role, s.detail) = (Role::Radio(on), title.into());
        if on {
            let q = (h - 18.0).max(14.0);
            ui.out.rail = Some(Rail {
                r: rect(list.x, (r.cy() - q / 2.0).round(), 2.0, q),
                page: (i, u.turn),
                runs: u.runs && stays(st, ui.ctx).is_some(),
                stays: sight.map_or(Default::default(), |s| s.stays()),
            });
        }
        y += h;
    }

    let stage = rect(28.0 + left + 20.0, EDGE, a.w - left - 48.0 - EDGE, a.h - 2.0 * EDGE);
    ui.row_card("stage", stage, ROUND, c.card);
    ui.out.place = (0, at as i32);
    let leaf = all.get(at).copied().unwrap_or(Leaf::Rest);
    let seat = match leaf {
        Leaf::Scene(_) => Seat::Dot,
        Leaf::Asks => Seat::Asks,
        Leaf::Rest => Seat::End,
    };
    let there = place(stage, seat);
    if !offers {
        let line = (big * 1.08).round();
        ui.out.perch = Some(Perch { seat, version: Version::own(), number: rect(list.x - big * 0.045, list.y, list.w, line), size: big, there, high: a.h });
    }
    if leaf == Leaf::Asks {
        ui.within("asks", |ui| question(ui, stage));
    } else if let Leaf::Rest = leaf {
        let mut r = rect(stage.x + 28.0, stage.y + 26.0, stage.w - 28.0 - 52.0, stage.h - 26.0 - 10.0);
        // The block may still stand beside the question when this comes, and goes down from there.
        if asks(st) {
            let from = place(stage, Seat::Asks);
            r.w = from.x - from.size * 0.55 - 16.0 - r.x;
        }
        let mut h = columns(ui.p.shared(), &e.rest, r.w).1;
        // The block has its corner for itself.
        if !offers && r.y + h > there.y - there.size - 14.0 {
            r.w = r.w.min(there.x - there.size / 2.0 - 24.0 - r.x);
            h = columns(ui.p.shared(), &e.rest, r.w).1;
        }
        ui.out.body = Some((r, h + 16.0));
    } else if let Leaf::Scene(i) = leaf {
        let s = &e.scenes[i];
        match Sight::find(&s.scene).filter(|_| one.is_some()) {
            Some(sight) => {
                let under = one.map_or(0.0, |o| rows.y + o.1 + 16.0);
                ui.out.scene = Some(Scene { sight, room: stage.inset(50.0, 24.0), most: 0.95, name: rect(list.x, under, list.w, 22.0) });
            }
            None => ui.within(("page", at), |ui| scene(ui, s, stage)),
        }
    }
    ui.icon_button(rect(stage.right() - 40.0, stage.y + 10.0, 30.0, 30.0), g::CLOSE, tr("Close"), Act::Close);
}
/// Where the block stands on the stage, once it is no longer the dot.
fn place(stage: Rect, seat: Seat) -> Stand {
    match seat {
        Seat::End => Stand { x: stage.right() - 62.0, y: stage.bottom() - 26.0, size: 64.0 },
        _ => Stand { x: stage.right() - if stage.w > 700.0 { 124.0 } else { 84.0 }, y: (stage.cy() + 44.0).round(), size: 96.0 },
    }
}
/// The one thing the notes ask.
fn question(ui: &mut Ui, stage: Rect) {
    // Not so wide that the block would come down over the end of a line.
    let (sizes, side, most) = if stage.w > 700.0 { (BESIDE, 40.0, 400.0) } else { (UNDER, 28.0, 340.0) };
    let (yes, no) = (tr(ONCE_MORE), tr("No, thanks"));
    let w = (place(stage, Seat::Asks).x - 48.0 - 24.0 - stage.x - side).min(most);
    let s = Story { title: tr(NEW).into(), text: tr(AGAIN).into(), scene: String::new() };
    let h = high(ui.p.shared(), &s, sizes, w);
    let (a, b) = (ui.p.measure(yes, 13.0, 600) + 36.0, ui.p.measure(no, 13.0, 600) + 28.0);
    // One below the other, if the words are long.
    let two = a + 6.0 + b > w;
    let foot = if two { 2.0 * FOOT + 6.0 } else { FOOT };
    let whole = h + 24.0 + foot;
    // Where there is less room the words are at the foot, as they are under a scene.
    let y = if stage.w > 700.0 { stage.cy() - whole / 2.0 } else { stage.bottom() - 24.0 - whole }.round();
    let r = rect(stage.x + side, y, w, h);
    words(ui, &s, r, sizes, true);
    let y = r.bottom() + 24.0;
    ui.button(rect(r.x, y, a.min(w), FOOT), None, yes, Kind::Primary, Act::Again(true));
    let q = if two { rect(r.x, y + FOOT + 6.0, b, FOOT) } else { rect(r.x + a + 6.0, y, b, FOOT) };
    ui.button(q, None, no, Kind::Quiet, Act::Again(false));
}
/// The narrowest room in which a title has as few lines as in `w`, so that no word is left alone on the last one.
fn snug(sh: &Shared, text: &str, size: f32, w: f32) -> f32 {
    let high = |w: f32| sh.measure(text, size, 600, Some(w)).1;
    let h = high(w);
    if h <= high(9999.0) + 1.0 {
        return w;
    }
    let (mut a, mut b) = (w * 0.5, w);
    while b - a > 4.0 {
        let m = (a + b) / 2.0;
        if high(m) <= h + 1.0 {
            b = m;
        } else {
            a = m;
        }
    }
    b.ceil()
}
/// How much room the title and the text of a novelty take.
fn high(sh: &Shared, s: &Story, (title, text): (f32, f32), w: f32) -> f32 {
    sh.measure(&s.title, title, 600, Some(w)).1.ceil() + (title * 0.3).round() + sh.measure(&s.text, text, 400, Some(w)).1.ceil()
}
/// The title and the text. Says which part of the page they are.
fn words(ui: &mut Ui, s: &Story, r: Rect, (title, text): (f32, f32), lit: bool) {
    let c = ui.c;
    let a = ui.p.shared().measure(&s.title, title, 600, Some(r.w)).1.ceil();
    let gap = a + (title * 0.3).round();
    let (t, p) = (rect(r.x, r.y, snug(ui.p.shared(), &s.title, title, r.w), a), rect(r.x, r.y + gap, r.w, r.h - gap));
    let color = if lit { c.text } else { c.dim };
    ui.part("title", t, |ui| ui.p.text(&s.title, rect(t.x, t.y, t.w, t.h + 1.0), TextStyle { size: title, weight: 600, align: Align::Left, color, wrap: true }));
    ui.part("text", p, |ui| ui.para(&s.text, rect(p.x, p.y, p.w, p.h + 1.0), text, c.dim));
    // It is read as a whole.
    let spot = ui.spot(r, &s.title, 0.0, Act::None);
    (spot.role, spot.glow, spot.detail) = (Role::Text, None, s.text.clone());
}
/// The words, and where the panel they speak of goes.
fn scene(ui: &mut Ui, s: &Story, stage: Rect) {
    let Some(sight) = Sight::find(&s.scene) else { return };
    let (room, name);
    if sight.wide() {
        let w = stage.w - 56.0;
        let h = high(ui.p.shared(), s, UNDER, w);
        let r = rect(stage.x + 28.0, stage.bottom() - 24.0 - h, w, h);
        words(ui, s, r, UNDER, true);
        // Clear of the cross in the corner.
        let side = if stage.w > 700.0 { 26.0 } else { 46.0 };
        let (y, h) = (stage.y + 18.0, r.y - stage.y - 18.0 - 18.0);
        // The bar goes through from one edge to the other.
        room = if sight == Sight::Volume { rect(stage.x, y, stage.w, h) } else { rect(stage.x + side, y, stage.w - 2.0 * side, h) };
        name = Rect::default();
    } else {
        // The two stand together in the middle, and none of it is empty.
        let (sizes, side) = if stage.w > 700.0 { (BESIDE, 40.0) } else { (UNDER, 28.0) };
        let w = (stage.w * 0.4).min(284.0).floor();
        let h = high(ui.p.shared(), s, sizes, w);
        let y = (stage.cy() - h / 2.0 - 16.0).max(stage.y + 24.0).round();
        words(ui, s, rect(stage.x + side, y, w, h), sizes, true);
        name = rect(stage.x + side, y + h + 20.0, w, 22.0);
        let x = stage.x + side + w + 28.0;
        room = rect(x, stage.y + 14.0, stage.right() - 46.0 - x, stage.h - 28.0);
    }
    ui.out.scene = Some(Scene { sight, room, most: if sight.wide() { MOST } else { 0.95 }, name });
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let w = ui.p.area().w;
    let all = columns(ui.p.shared(), &text(st, ui.ctx), w).0;
    for b in &all {
        let color = if b.loud { c.text } else { c.dim };
        ui.p.text(&b.text, rect(b.r.x, b.r.y, b.r.w, b.r.h + 1.0), TextStyle { size: b.size, weight: b.weight, align: Align::Left, color, wrap: true });
        let s = ui.spot(b.r, &b.text, 0.0, Act::None);
        (s.role, s.glow) = (Role::Text, None);
    }
}

/// What the bar says of the packet: two lines, and how far it has come.
struct Word {
    /// The same number is the same word, whatever its figures are.
    of: u8,
    title: String,
    more: String,
    part: Option<f32>,
}
fn word(st: &State, sign: Sign) -> Option<Word> {
    let u = Update { release: st.update.release.clone(), stage: st.update.stage.clone(), why: st.update.why, ..Default::default() };
    let as_if = |stage: Stage| Update { stage, ..u.clone() }.tells();
    let (of, (title, more), part) = match sign {
        Sign::Offer if matches!(st.update.stage, Stage::Failed(_)) => (5, u.tells()?, None),
        Sign::Offer => (0, as_if(Stage::Rest)?, None),
        Sign::Loading(v) => (1, (tr("Being fetched").into(), tr("Click to cancel").into()), Some(v)),
        Sign::Held => (2, as_if(Stage::Held)?, None),
        Sign::Restarting => (3, as_if(Stage::Ready)?, None),
        Sign::News => (4, st.update.tells()?, None),
    };
    Some(Word { of, title, more, part })
}
const TITLE: f32 = 12.5;
const MORE: f32 = 12.0;
/// Between the first line and the figure at the end of it.
const APART: f32 = 14.0;
/// As much room as it needs for all it says until the version is there, so that nothing of it moves on the way.
pub fn tip_size(st: &State, sh: &Shared) -> (f32, f32) {
    let Some(sign) = st.update.sign() else { return (0.0, 0.0) };
    let way = matches!(sign, Sign::Offer | Sign::Loading(_) | Sign::Restarting) && !matches!(st.update.stage, Stage::Failed(_));
    let all: &[Sign] = if way { &[Sign::Offer, Sign::Loading(1.0), Sign::Restarting] } else { std::slice::from_ref(&sign) };
    let sizes = all.iter().filter_map(|s| word(st, *s)).map(|w| {
        let figure = w.part.map_or(0.0, |_| APART + sh.measure(&percent(1.0), TITLE, 400, None).0);
        let (more, high) = sh.measure(&w.more, MORE, 400, Some(super::TIP));
        ((sh.measure(&w.title, TITLE, 600, None).0 + figure).max(more), high)
    });
    let (w, h) = sizes.fold((0.0f32, 0.0f32), |a, s| (a.0.max(s.0), a.1.max(s.1)));
    (w.ceil() + 24.0, 32.0 + h.ceil())
}
pub fn tip(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = st.update.sign().and_then(|s| word(st, s)) else { return };
    let mut a = ui.p.area().inset(12.0, 8.0);
    let mut top = a.cut_top(16.0);
    if let Some(v) = w.part {
        let r = top.cut_right(sh_wide(ui));
        // Only this changes on the way, and it changes as it is.
        ui.part("figure", r, |ui| {
            ui.live();
            ui.right(&percent(v), r, TITLE, 400, c.dim);
        });
    }
    ui.part(("title", w.of), top, |ui| ui.text(&w.title, top, TITLE, 600, c.text));
    ui.part(("more", w.of), a, |ui| ui.para(&w.more, a, MORE, c.dim));
}
fn sh_wide(ui: &Ui) -> f32 {
    ui.p.measure(&percent(1.0), TITLE, 400).ceil() + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    use smooth_core::release::Release;
    fn ctx(w: f32, h: f32) -> Ctx {
        Ctx { docked: false, apps: 0, monitor: 1, w, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true }
    }
    fn with(md: &str) -> State {
        let mut st = crate::render::demo(true, None, None);
        st.update.papers = vec![paper::read(Version(0, 7, 0), None, md, "en")];
        st
    }
    fn many(n: usize) -> String {
        ["clock", "screens", "themes", "clips", "call", "calendar"][..n].iter().map(|s| format!("- **Title.** Text. <!-- scene: {s} -->\n")).collect::<String>()
            + "### Better\n- a\n- b\n### Fixed\n- c\n"
    }
    /// On every screen and at every size of the interface: it is never wider than the screen and never reaches under the bar.
    #[test]
    fn it_fits_on_every_screen() {
        let sh = Gfx::fonts().unwrap();
        for (w, h) in [(1366.0, 768.0), (1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0), (3840.0, 2160.0), (1080.0, 1920.0)] {
            for k in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5] {
                let c = ctx(w / k, h / k);
                for md in [many(1), many(6), "- plain\n".repeat(40), "One line".into(), String::new()] {
                    let st = with(&md);
                    let (a, b) = size(&st, &sh, c);
                    assert!(a <= c.w - 24.0 && b <= c.h - BAR + 0.1, "{a}x{b} on {}x{}", c.w, c.h);
                }
            }
        }
        // The two the task speaks of: small and enlarged there is still room for the scenes, and below that there is one column.
        assert_eq!(pages(&with(&many(6)), ctx(1366.0 / 1.5, 768.0 / 1.5)), 7);
        assert_eq!(pages(&with(&many(6)), ctx(1366.0 / 2.0, 768.0 / 2.0)), 0);
    }
    #[test]
    fn as_many_pages_as_there_is_to_see() {
        let c = ctx(1920.0, 1080.0);
        assert_eq!(pages(&with(&many(1)), c), 2);
        assert_eq!(pages(&with("- **Title.** Text. <!-- scene: clock -->"), c), 1, "nothing is left to read, so there is no page for it");
        // Plain notes, and scenes that only a later version knows.
        assert_eq!(pages(&with("### New\n- a\n- **B.** b <!-- scene: teleport -->"), c), 0);
        let mut st = with(&many(3));
        assert_eq!(page(&st, c), (0, false));
        st.update.page = 3;
        assert_eq!(page(&st, c), (3, true));
        st.update.page = 99;
        assert_eq!(page(&st, c), (3, true), "the last one");
    }
    fn see(gfx: &std::rc::Rc<Gfx>, st: &State, c: Ctx) -> Out {
        let (w, h) = size(st, &gfx.shared, c);
        let mut out = Out::default();
        gfx.rehearse(w, h, 1.0, rect(0.0, 0.0, w, h), |p| {
            let mut ui = Ui::new(p, st, c);
            draw(&mut ui);
            out = ui.done();
        })
        .unwrap();
        out
    }
    /// It stands before the last page, waits, and is only there if somebody is to be asked. The notes themselves cannot bring it.
    #[test]
    fn the_question_is_a_page_of_its_own() {
        let c = ctx(1920.0, 1080.0);
        let mut st = with(&many(3));
        assert_eq!((pages(&st, c), stays(&st, c)), (4, Some(Sight::Clock.stays())));
        st.update.page = 3;
        assert_eq!((page(&st, c), stays(&st, c)), ((3, true), None));
        st.update.asks = true;
        assert_eq!((pages(&st, c), page(&st, c), stays(&st, c)), (5, (3, false), None), "it does not go on past a question");
        st.update.page = 4;
        assert_eq!((page(&st, c), stays(&st, c)), ((4, true), None));
        (st.update.page, st.update.asks) = (2, false);
        assert!(stays(&st, c).is_some());
        let mut st = with("- **A.** a <!-- scene: clock -->\n- **B.** b <!-- scene: welcome -->\n### Fixed\n- c");
        assert_eq!(pages(&st, c), 2);
        assert!(text(&st, c).iter().any(|n| matches!(n, Note::Story(s) if s.title == "B")));
        st.update.asks = true;
        assert_eq!(pages(&st, c), 3);
        assert!(!text(&st, c).iter().any(|n| matches!(n, Note::Story(s) if s.title == "B")), "it is told twice");
        // Before the version is there nobody is asked.
        st.update.release = Some(Release { version: Version(99, 0, 0), day: None, body: many(2), url: String::new(), api: String::new(), size: 0, sum: String::new(), page: String::new() });
        assert!(st.update.newer().is_some() && pages(&st, c) == 3);
    }
    /// In every language and on every screen it fits, both answers can be clicked, and the block passes over nothing there is to read. Where there
    /// is no room for pages there is still a button.
    #[test]
    fn the_question_fits_and_the_block_passes_over_no_word() {
        if !crate::bench::aside(module_path!(), "the_question_fits_and_the_block_passes_over_no_word") {
            return;
        }
        crate::reel::on_stage();
        let gfx = Gfx::new().unwrap();
        for lang in ["en", "fr", "de", "es", "it", "pl", "pt", "ru", "zh-cn"] {
            i18n::set_language(lang);
            let md = include_str!("../../../../CHANGELOG.md").split("\n## ").nth(1).and_then(|t| t.split_once('\n')).unwrap().1;
            let mut st = with("");
            (st.update.papers, st.update.asks) = (vec![paper::read(Version::own(), None, md, lang)], true);
            for (w, h) in [(1920.0, 1080.0), (1280.0, 720.0), (911.0, 512.0), (804.0, 450.0)] {
                let c = ctx(w, h);
                st.update.page = 4;
                let out = see(&gfx, &st, c);
                let (size, sh) = (size(&st, &gfx.shared, c), &gfx.shared);
                let answers: Vec<Rect> = [true, false].iter().map(|yes| out.spots.iter().find(|s| matches!(s.act, Act::Again(y) if y == *yes)).unwrap().r).collect();
                let perch = out.perch.unwrap();
                assert_eq!(perch.seat, Seat::Asks);
                let said = out.spots.iter().find(|s| s.label == tr(NEW)).unwrap().r;
                let block = rect(perch.there.x - perch.there.size / 2.0, perch.there.y - perch.there.size, perch.there.size, perch.there.size);
                let meets = |a: &Rect, b: &Rect| a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom();
                let all = [said, answers[0], answers[1]];
                // The title is not as wide as the text.
                let big = if size.0 > 1000.0 { BESIDE.0 } else { UNDER.0 };
                let (a, b) = sh.measure(tr(NEW), big, 600, Some(said.w));
                let lines = [rect(said.x, said.y, a, b), rect(said.x, said.y + b, sh.measure(tr(AGAIN), said.h, 400, None).0.min(said.w), said.h - b)];
                for (i, r) in all.iter().enumerate() {
                    assert!(r.y > 0.0 && r.bottom() < size.1 && r.right() < size.0, "{lang} {w}: {r:?} in {size:?}");
                    assert!(!meets(r, &block) && !all[i + 1..].iter().any(|b| meets(r, b)), "{lang} {w}: {all:?} {block:?}");
                }
                let names: Vec<Rect> = out.spots.iter().filter(|s| matches!(s.act, Act::Notes(_))).map(|s| s.r).collect();
                assert_eq!(names.len(), 6);
                let from = Perch { seat: Seat::Dot, ..perch };
                for r in from.path(sh, perch.there, from.hop(sh)) {
                    assert!(r.y >= 0.0 && r.right() < size.0, "{lang} {w}: {r:?} leaves the panel");
                    let what = lines.iter().chain(&all[1..]).chain(&names).find(|b| meets(&r, b));
                    assert!(what.is_none(), "{lang} {w}: at {r:?} it is over {what:?}");
                }
                // And from there to its corner on the last page.
                st.update.page = 5;
                let out = see(&gfx, &st, c);
                let (last, (body, high)) = (out.perch.unwrap(), out.body.unwrap());
                let text = rect(body.x, body.y, body.w, high.min(body.h));
                assert_eq!(last.seat, Seat::End);
                assert!(perch.path(sh, last.there, 22.0).iter().all(|r| !meets(r, &text)), "{lang} {w}: {text:?}");
            }
            // One column, and notes without a scene.
            for md in ["- **A.** a <!-- scene: clock -->", "- a"] {
                st.update.papers = vec![paper::read(Version::own(), None, md, lang)];
                let c = if md.contains("scene") { ctx(683.0, 384.0) } else { ctx(1920.0, 1080.0) };
                let out = see(&gfx, &st, c);
                let r = out.spots.iter().find(|s| matches!(s.act, Act::Again(true))).unwrap().r;
                assert!(out.perch.is_none() && r.right() < W, "{lang}: {r:?}");
            }
        }
    }
    /// What is written for the next version has the same scenes in both languages, the program knows all of them, and what is left is short.
    #[test]
    fn the_next_notes_are_ready() {
        let all = include_str!("../../../../CHANGELOG.md");
        let md = all.split("\n## ").nth(1).and_then(|t| t.split_once('\n')).unwrap().1;
        let seen = |l: &str| {
            let p = paper::read(Version(9, 0, 0), None, md, l);
            let scenes: Vec<String> = p.lead.iter().chain(p.notes.iter().filter_map(|n| if let Note::Story(s) = n { Some(s) } else { None })).map(|s| s.scene.clone()).collect();
            (scenes, p.notes.len())
        };
        let (en, fr) = (seen("en"), seen("fr"));
        assert_eq!(en, fr);
        assert!(en.0.iter().all(|s| Sight::find(s).is_some() || s == WELCOME), "{:?}", en.0);
        assert!(en.1 <= 30, "{} lines are too many: the rest goes under Everything in detail", en.1);
    }
    /// Nothing of the notes is lost on the way to the page, in one column or in two, and nothing lies on something else.
    #[test]
    fn every_line_has_its_place() {
        let sh = Gfx::fonts().unwrap();
        let md = "### New\n- **A.** alpha <!-- scene: later -->\n- beta\n### Better\n- a longer line that has to be broken in two, since a column is not as wide as all that\n- x\n### Fixed\n- gamma";
        let st = with(md);
        let all = text(&st, ctx(1920.0, 1080.0));
        let mut words: Vec<String> = all
            .iter()
            .flat_map(|n| match n {
                Note::Head(t) | Note::Item(t) | Note::Text(t) => vec![t.clone()],
                Note::Story(s) => vec![s.title.clone(), s.text.clone()],
            })
            .collect();
        words.sort();
        for w in [300.0, 432.0, 700.0] {
            let (bits, h) = columns(&sh, &all, w);
            let mut said: Vec<String> = bits.iter().map(|b| b.text.clone()).collect();
            said.sort();
            assert_eq!(said, words);
            assert_eq!(bits.iter().any(|b| b.r.x > 0.0), w >= 460.0, "two columns only where there is room for them");
            for (i, a) in bits.iter().enumerate() {
                assert!(a.r.x >= 0.0 && a.r.right() <= w && a.r.bottom() <= h, "{:?} in {w}x{h}", a.r);
                assert!(bits[i + 1..].iter().all(|b| a.r.right() <= b.r.x || b.r.right() <= a.r.x || a.r.bottom() <= b.r.y || b.r.bottom() <= a.r.y));
            }
        }
    }
}
