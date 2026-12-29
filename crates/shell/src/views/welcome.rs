//! The few questions of the very first start, each on a small card over the bar. What is asked is `core::tour`, and what a click
//! does is `tour.rs`.
use super::desk;
use crate::state::*;
use crate::ui::*;
use crate::{gallery, logo};
use smooth_compose::painter::Shared;
use smooth_core::config::{AltTab, Island};
use smooth_core::i18n::tr;
use smooth_core::theme::ALL;
use smooth_core::tour::{self, Choice, Moment};
use smooth_core::{inner, rect, Rect};
use std::rc::Rc;

const PAD: f32 = 20.0;
const HEAD: f32 = 26.0;
/// Under the title, and above the buttons.
const GAP: f32 = 16.0;
const FOOT: f32 = 36.0;
const NEXT: f32 = 118.0;

/// A piece of the bar in another theme, and its name under it.
const TILE: (f32, f32) = (100.0, 62.0);
const NAMED: f32 = 26.0;
const RING: f32 = 2.5;
const CHIP: f32 = 46.0;
const BETWEEN: f32 = 8.0;
/// The drawing of the screens.
const MAP: f32 = 148.0;
const ROW: f32 = 58.0;

fn inside(st: &State, sh: &Shared, m: Moment) -> (f32, f32) {
    match m {
        Moment::Style => (4.0 * TILE.0 + 3.0 * 10.0, TILE.1 + NAMED),
        Moment::Widgets => {
            let rows = rows(st, sh);
            // As wide as the row that has the most to say.
            let w = rows.iter().map(|r| r.iter().map(|c| c.1).sum::<f32>() + (r.len() - 1) as f32 * BETWEEN).fold(0.0, f32::max);
            (w.ceil().max(420.0), rows.len() as f32 * (CHIP + BETWEEN) - BETWEEN)
        }
        Moment::Screens => (420.0, MAP + 14.0 + 38.0 + 10.0 + 20.0),
        Moment::Ready => (430.0, asks(st) as f32 * ROW),
    }
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx, step: u8) -> (f32, f32) {
    let (w, h) = inside(st, sh, Moment::from(step));
    ((w + 2.0 * PAD).min(ctx.w - 24.0), PAD + HEAD + GAP + h + GAP + FOOT + PAD - 4.0)
}

pub fn draw(ui: &mut Ui, step: u8) {
    let (st, m) = (ui.st, Moment::from(step));
    let mut a = ui.p.area();
    // The buttons are the same on every card, and stay under the pointer.
    let foot = rect(PAD, a.bottom() - PAD + 4.0 - FOOT, a.w - 2.0 * PAD, FOOT);
    ui.out.place.0 = step.into();
    a = rect(PAD, PAD, a.w - 2.0 * PAD, foot.y - GAP - PAD);
    let title = a.cut_top(HEAD);
    let says = title_of(st, m);
    ui.part(("title", step), title, |ui| ui.text(says, title, 19.0, 600, ui.c.text));
    a.cut_top(GAP);
    ui.within(("moment", step), |ui| match m {
        Moment::Style => style(ui, a),
        Moment::Widgets => widgets(ui, a),
        Moment::Screens => screens(ui, a),
        Moment::Ready => ready(ui, a),
    });
    feet(ui, foot, m);
}
pub fn title_of(st: &State, m: Moment) -> &'static str {
    match m {
        Moment::Style => tr("Which style do you like?"),
        Moment::Widgets => tr("What would you like to keep in sight?"),
        Moment::Screens if st.plugs.len() > 2 => tr("And on your other screens?"),
        Moment::Screens => tr("And on the other screen?"),
        Moment::Ready => tr("All set."),
    }
}

/// Where one is, and the way on.
fn feet(ui: &mut Ui, mut r: Rect, m: Moment) {
    let c = ui.c;
    let mut x = r.x;
    for (n, d) in Moment::asked(ui.st.plugs.len()).enumerate() {
        let on = d == m;
        let q = rect(x, r.cy() - 3.0, if on { 20.0 } else { 6.0 }, 6.0);
        ui.plate(("dot", d as u8), q, 3.0, if on { c.chosen } else { c.track });
        let s = ui.spot(rect(q.x - 4.0, r.cy() - 12.0, q.w + 8.0, 24.0), &tr("Step {}").replace("{}", &(n + 1).to_string()), 0.0, Act::Tour(Go::To(d)));
        (s.glow, s.role) = (None, Role::Radio(on));
        x += q.w + 8.0;
    }
    let last = m == Moment::Ready;
    ui.button(r.cut_right(NEXT), None, if last { tr("Get started") } else { tr("Continue") }, Kind::Primary, Act::Tour(Go::Next));
    if !last {
        let label = tr("Skip");
        let w = (ui.p.measure(label, 13.0, 600) + 28.0).ceil();
        r.cut_right(4.0);
        ui.button(r.cut_right(w), None, label, Kind::Quiet, Act::Tour(Go::Skip));
    }
}

fn style(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let w = (a.w - 3.0 * 10.0) / 4.0;
    let tile = |n: usize| rect(a.x + n as f32 * (w + 10.0), a.y, w, TILE.1);
    let all: Vec<usize> = tour::STYLES.iter().filter_map(|id| ALL.iter().position(|t| t.id == *id)).collect();
    if let Some(n) = tour::STYLES.iter().position(|id| *id == st.cfg.look.scheme) {
        ui.light("worn", a, tile(n).inset(-RING, -RING), CARD + RING, c.accent);
    }
    for (n, i) in all.into_iter().enumerate() {
        let (r, on) = (tile(n), tour::STYLES[n] == st.cfg.look.scheme);
        ui.part(("piece", n), r, |ui| piece(ui, r, i));
        // What it is made of, rather than what it is called.
        let name = if tour::STYLES[n] == "echo" { tr("Wallpaper") } else { tr(ALL[i].name) };
        let l = rect(r.x - 4.0, r.bottom() + 6.0, r.w + 8.0, 20.0);
        ui.part(("name", n), l, |ui| ui.center(name, l, 12.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim }));
        ui.spot(Rect { h: r.h + NAMED, ..r }, name, CARD, Act::Wear(i)).role = Role::Radio(on);
    }
}
/// A piece of the bar as it is in that theme, on a piece of the desk.
fn piece(ui: &mut Ui, r: Rect, theme: usize) {
    let st = ui.st;
    let c = st.colours(&gallery::worn(&st.cfg.look, theme));
    ui.p.fill(r, CARD, ui.c.solid.alpha(1.0));
    match &st.wallpaper {
        Some(b) => ui.p.image(b, r, CARD, 1.0),
        None => ui.p.fill_gradient(r, CARD, &[(0.0, st.accent.mix(c.solid, 0.35)), (1.0, st.accent.mix(c.solid, 0.8))], false),
    }
    let bend = std::mem::replace(&mut ui.p.bend, 0.0);
    let bar = rect(r.x + 7.0, r.bottom() - 7.0 - 38.0, r.w - 14.0, 38.0);
    ui.p.fill(bar, 13.0, c.solid.alpha(1.0));
    ui.p.fill_gradient(bar, 13.0, &[(0.0, c.tint.0), (1.0, c.tint.1)], false);
    ui.p.stroke(bar, 13.0, 1.0, c.rim);
    let cells = bar.inset(5.0, 0.0).columns(3, 0.0);
    logo::icon(ui.p, cells[0].offset(0.0, -1.0).center(20.0, 20.0));
    let mut pins = st.tasks.iter().filter(|t| t.pinned).map(|t| t.id.clone());
    for (n, cell) in cells.into_iter().enumerate().skip(1) {
        let q = cell.offset(0.0, -1.0).center(20.0, 20.0);
        if let Some(id) = pins.next() {
            ui.picture(&IconRef::App(id), q);
        }
        if n == 1 {
            ui.p.fill(rect(q.cx() - 6.5, bar.bottom() - 6.0, 13.0, 3.0), 1.5, c.accent);
        }
    }
    ui.p.bend = bend;
}

fn sign(i: Island) -> (char, &'static str) {
    match i {
        Island::Mail => (g::MAIL, tr("Mail")),
        Island::Chat => (g::CHAT, tr("AI assistant")),
        Island::Clips => (g::PASTE, tr("Clipboard")),
        Island::Discord => (g::HEADPHONES, tr("Discord calls")),
        Island::Cpu => (g::CPU, tr("Processor")),
        Island::Memory => (g::MEMORY, tr("Memory")),
        _ => (g::TIMER, tr("Screen time")),
    }
}
const SIGN: f32 = 20.0;
/// Those that are offered, in two rows, each with the least room it needs.
fn rows(st: &State, sh: &Shared) -> [Vec<(Island, f32)>; 2] {
    let all: Vec<_> = tour::widgets(st.has_discord()).into_iter().map(|i| (i, 12.0 + SIGN + 9.0 + sh.measure(sign(i).1, 13.0, 600, None).0.ceil() + 15.0)).collect();
    let (a, b) = all.split_at(all.len() / 2);
    // Where there are as many in both, they stand under each other.
    let widest = all.iter().map(|x| x.1).fold(0.0, f32::max);
    [a, b].map(|r| r.iter().map(|x| (x.0, if a.len() == b.len() { widest } else { x.1 })).collect())
}
fn widgets(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let rows = rows(st, ui.p.shared());
    for row in rows {
        let mut r = a.cut_top(CHIP);
        a.cut_top(BETWEEN);
        // Whatever is over is shared, so both rows end at the same edge.
        let need = row.iter().map(|x| x.1).sum::<f32>() + (row.len() - 1) as f32 * BETWEEN;
        let (more, squeeze) = (((r.w - need) / row.len() as f32).max(0.0), (r.w / need).min(1.0));
        for (i, w) in row {
            let q = r.cut_left((w + more) * squeeze);
            r.cut_left(BETWEEN * squeeze);
            let (on, (glyph, name)) = (st.cfg.bar.row.has(i), sign(i));
            ui.row_card(("chip", i as u8), q, CARD, if on { c.raised } else { c.card });
            let mut l = q.inset(12.0, 0.0);
            let s = l.cut_left(SIGN);
            ui.part(("sign", i as u8), s, |ui| ui.p.icon(glyph, s, 17.0, if on { c.accent } else { c.dim }));
            l.cut_left(9.0);
            let l = Rect { w: l.w + 8.0, ..l };
            ui.part(("chip", i as u8), l, |ui| ui.text(name, l, 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim }));
            ui.spot(q, name, CARD, Act::Tour(Go::Put(i, !on))).role = Role::Toggle(on);
        }
    }
}

fn screens(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    desk::to_turn(ui, a.cut_top(MAP));
    a.cut_top(14.0);
    let now = tour::others(&st.cfg.bar, &st.plugs);
    let name = |x: Choice| match x {
        Choice::Same => tr("The same"),
        Choice::Light => tr("Lighter"),
        Choice::Nothing => tr("Nothing"),
    };
    ui.segments(a.cut_top(38.0), &Choice::ALL.map(|x| (name(x).to_string(), now == Some(x), Act::Tour(Go::Others(x)))));
    a.cut_top(10.0);
    let many = st.plugs.len() > 2;
    let says = match now {
        Some(Choice::Same) => tr("The same bar everywhere"),
        Some(Choice::Light) if many => tr("They keep your apps and the time"),
        Some(Choice::Light) => tr("It keeps your apps and the time"),
        Some(Choice::Nothing) if many => tr("No bar on these screens"),
        Some(Choice::Nothing) => tr("No bar on this screen"),
        None => tr("Each screen has its own"),
    };
    let l = a.cut_top(20.0);
    ui.part(("says", says), l, |ui| ui.center(says, l, 13.0, 400, c.dim));
}

/// The two keys that are asked about, as they are on a keyboard.
const CAPS: f32 = 26.0 + 5.0 + 54.0;
fn caps(ui: &mut Ui, mut r: Rect, on: bool) {
    let c = ui.c;
    ui.part(("caps", on), r, |ui| {
        let ink = if on { c.text } else { c.dim };
        let win = r.cut_left(26.0);
        r.cut_left(5.0);
        for q in [win, r] {
            ui.p.fill(q, 7.0, c.track);
        }
        for (x, y) in [(-5.5, -5.5), (0.5, -5.5), (-5.5, 0.5), (0.5, 0.5)] {
            ui.p.fill(rect(win.cx() + x, win.cy() + y, 5.0, 5.0), 0.8, ink);
        }
        ui.center("Alt Tab", r, 11.5, 600, ink);
    });
}

/// How many rows the last card has. Windows can only be asked for the last one since 22H2.
fn asks(st: &State) -> usize {
    3 + st.noted.windows.is_some() as usize
}
fn ready(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let gen = &st.cfg.general;
    let t = st.tour.unwrap_or_default();
    ui.card(rect(a.x, a.y, a.w, asks(st) as f32 * ROW));
    let keys = gen.win_key && gen.alt_tab != AltTab::Windows;
    let set = Act::Set(Rc::new(move |c| (c.general.win_key, c.general.alt_tab) = (!keys, if keys { AltTab::Windows } else { AltTab::Bar })));
    let pad = 16.0;
    for n in 0..asks(st) {
        let r = a.cut_top(ROW);
        let q = r.inset(pad, 0.0);
        if n > 0 {
            ui.plate(("line", n), rect(q.x, r.y, q.w, 1.0), 0.0, c.line);
        }
        let once = if st.once() { tr("Windows no longer shows its own") } else { tr("Switch on “Do not disturb” in Windows") };
        let (title, sub) = [
            (tr("Each notification only once"), once),
            (tr("Windows key and Alt+Tab"), tr("They open ButterSmooth. Try them!")),
            (tr("Start with Windows"), ""),
            (tr("The Windows taskbar"), tr("It comes back as soon as you quit")),
        ][(n + 1) % 4];
        let w = q.w - if n == 0 { CAPS + 62.0 } else { 100.0 };
        ui.part(("row", n), rect(q.x, r.y + 1.0, w, r.h - 2.0), |ui| {
            ui.text(title, rect(q.x, r.cy() - if sub.is_empty() { 10.0 } else { 19.0 }, w, 20.0), 13.5, 600, c.text);
            ui.text(sub, rect(q.x, r.cy() + 1.0, w, 18.0), 12.5, 400, c.dim);
        });
        if n == 0 {
            caps(ui, rect(q.right() - 54.0 - CAPS, r.cy() - 13.0, CAPS, 26.0), keys);
        }
        let corner = inner(CARD, 0.0);
        match n {
            0 => ui.toggle(r, pad, corner, keys, title, set.clone()),
            1 => ui.toggle(r, pad, corner, t.boot, title, Act::Tour(Go::Boot)),
            3 if st.once() => ui.part("once", rect(q.right() - 30.0, r.y, 30.0, r.h), |ui| ui.p.icon(g::CHECK, rect(q.right() - 30.0, r.y, 30.0, r.h), 14.0, c.accent)),
            3 => {
                let b = rect(q.right() - 84.0, r.cy() - 16.0, 84.0, 32.0);
                ui.button(b, None, tr("Open"), Kind::Normal, Act::Noting(crate::notes::Noting::Once)).detail = format!("{title}, {sub}");
            }
            _ => {
                let b = rect(q.right() - 84.0, r.cy() - 16.0, 84.0, 32.0);
                _ = ui.button(b, None, if t.peeks { tr("Back") } else { tr("Show") }, Kind::Normal, Act::Tour(Go::Peek));
            }
        }
    }
}
