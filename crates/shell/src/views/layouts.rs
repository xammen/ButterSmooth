// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The choice between the layouts of the control centre, of Start and of the player, each as a small picture of itself.
//! One line on a page of the settings places it: `layouts::choose(l)`.
use super::settings::{List, ROW_PAD};
use crate::dial::{self, Dial, Form};
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Config, Controls, Face, Player, Start};
use smooth_core::i18n::tr;
use smooth_core::moment::Moment;
use smooth_core::screens::Reach;
use smooth_core::zones::Ready;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub fn name(way: Controls) -> &'static str {
    match way {
        Controls::Tiles => tr("Tiles"),
        Controls::Gauges => tr("Gauges"),
        Controls::Meters => tr("Meters"),
        Controls::Ruler => tr("Ruler"),
        Controls::Big => tr("Large numbers"),
    }
}

pub(super) fn choose(l: &mut List) {
    let now = l.ui.st.cfg.look.controls;
    pictures(l, tr("Control centre"), Controls::ALL.len(), |i| Controls::ALL[i], now, &name, miniature, |c, w| c.look.controls = w);
}
/// How Start is laid out.
pub(super) fn choose_start(l: &mut List) {
    let now = l.ui.st.cfg.look.start;
    let name = |w| match w {
        Start::Plain => tr("Only the apps"),
        Start::Band => tr("With the time and your day"),
    };
    pictures(l, tr("Layout of Start"), Start::ALL.len(), |i| Start::ALL[i], now, &name, small_start, |c, w| c.look.start = w);
}
/// What the panel of the music shows first.
pub(super) fn choose_player(l: &mut List) {
    let now = l.ui.st.cfg.look.player;
    let name = |w| match w {
        Player::Plain => tr("Standard"),
        Player::Cover => tr("Large cover"),
        Player::Colour => tr("In its colour"),
        Player::Wave => tr("Small, with a wave"),
    };
    pictures(l, tr("Player panel"), Player::ALL.len(), |i| Player::ALL[i], now, &name, small_player, |c, w| c.look.player = w);
}

/// Where the widgets of a screen stand. What somebody has arranged otherwise is none of these.
pub(super) fn choose_groups(l: &mut List) {
    let (st, desk) = (l.ui.st, l.ui.st.on_desk());
    let now = Ready::ALL.into_iter().find(|r| st.row_on(desk).is_ready(*r));
    let name = |w| match w {
        Some(Ready::Centre) => tr("All in the centre"),
        Some(Ready::Windows) => tr("Like Windows"),
        _ => tr("Spread out"),
    };
    let plugs = st.plugs.clone();
    let put = move |c: &mut Config, w: Option<Ready>| c.bar.arrange(&plugs, desk, Reach::Here, |r| w.into_iter().for_each(|w| r.ready(w)));
    pictures(l, tr("Arrangement of the widgets"), Ready::ALL.len(), |i| Some(Ready::ALL[i]), now, &name, small_groups, put);
}

pub fn face_name(f: Face) -> &'static str {
    match f {
        Face::Dial => tr("The dial"),
        Face::Ring => tr("The ring"),
        Face::Fill => tr("Digits that fill"),
        Face::Rolls => tr("Three rolls"),
        Face::Words => tr("In words"),
        Face::Flaps => tr("Flaps"),
        Face::Tracks => tr("Tracks"),
        Face::Disc => tr("Large disc"),
        Face::Course => tr("The sun’s way"),
        Face::Dots => tr("Dots"),
    }
}
/// The face of the clock in its panel. One of them is there as it is, large and alive: the one that is chosen, or the one somebody
/// points at. All of them are beside it by their names, so ten are as easy to take in as three.
pub(super) fn choose_clock(l: &mut List) {
    const HIGH: f32 = 204.0;
    const GAP: f32 = 16.0;
    let (st, title) = (l.ui.st, tr("Look of the clock"));
    let Some(r) = l.slot(title, HIGH + GAP * 2.0) else { return };
    let (c, now, all) = (l.ui.c, st.cfg.home.face, crate::clock::offered());
    let mut a = r.inset(GAP, GAP);
    let picture = a.cut_left((HIGH * super::home::SHAPE).round());
    a.cut_left(GAP);
    let shown = match &st.over {
        Some(Over::Face(f)) if all.contains(f) => *f,
        _ => now,
    };
    let rows = all.len().div_ceil(2);
    let (w, h) = (a.w / 2.0, a.h / rows as f32);
    // Down the one side and then down the other, in the order they are in everywhere.
    let cell = |i: usize| rect(a.x + (i / rows) as f32 * w, a.y + (i % rows) as f32 * h, w, h).inset(2.0, 2.0);
    l.ui.within(title, |ui| {
        ui.plate("ground", picture, CORNER, c.well);
        super::home::sample(ui, shown, picture, CORNER);
        if let Some(i) = all.iter().position(|f| *f == now) {
            ui.light("chosen", a, cell(i), 11.0, c.track);
        }
        for (i, face) in all.iter().copied().enumerate() {
            let (r, on, name) = (cell(i), face == now, face_name(face));
            let mut q = r.inset(6.0, 0.0);
            q.w += 4.0;
            let small = q.cut_left(36.0).center(36.0, 28.0);
            ui.part(("picture", i), r, |ui| small_clock(ui, face, small, ten_past()));
            q.cut_left(8.0);
            ui.part(("choice", i), q, |ui| ui.text(name, q, 12.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim }));
            let s = ui.spot(r, name, 11.0, Act::Set(Rc::new(move |c| c.home.face = face)));
            (s.role, s.detail, s.over) = (Role::Radio(on), title.into(), Some(Over::Face(face)));
        }
    });
}
const CORNER: f32 = 14.0;
/// Ten past ten, as in every shop window.
fn ten_past() -> Moment {
    Moment::new(10 * 3600 + 8 * 60 + 36, 0)
}
pub(super) fn small_clock(ui: &mut Ui, way: Face, r: Rect, at: Moment) {
    crate::clock::draw(ui.p, way, r, &crate::clock::Look::new(&ui.c, &Default::default(), true, true), at);
}

/// One of several, each as a small picture of itself.
#[allow(clippy::too_many_arguments)]
fn pictures<T: Copy + PartialEq + 'static>(
    l: &mut List,
    title: &str,
    n: usize,
    way: fn(usize) -> T,
    now: T,
    name: &dyn Fn(T) -> &'static str,
    miniature: fn(&mut Ui, T, Rect),
    put: impl Fn(&mut Config, T) + Clone + 'static,
) {
    const HEAD: f32 = 44.0;
    const PICTURE: f32 = 70.0;
    const TILE: f32 = PICTURE + 38.0;
    let Some(r) = l.slot(title, HEAD + TILE + ROW_PAD - 4.0) else { return };
    let c = l.ui.c;
    let mut q = r.inset(ROW_PAD, 0.0);
    let head = q.cut_top(HEAD);
    l.ui.part(("row", title), head, |ui| ui.text(title, head, 13.5, 400, c.text));
    let all = q.cut_top(TILE);
    let w = all.w / n as f32;
    let cell = |i: usize| rect(all.x + i as f32 * w, all.y, w, all.h).inset(2.0, 0.0);
    l.ui.within(title, |ui| {
        if let Some(i) = (0..n).position(|i| way(i) == now) {
            ui.light("chosen", all, cell(i), 12.0, c.track);
        }
        for i in 0..n {
            let (r, way) = (cell(i), way(i));
            let on = way == now;
            let picture = rect(r.x, r.y + 8.0, r.w, PICTURE).center((r.w - 16.0).min(88.0), PICTURE);
            ui.part(("picture", i), picture, |ui| miniature(ui, way, picture));
            let word = rect(r.x, r.bottom() - 25.0, r.w, 18.0);
            ui.part(("choice", i), word, |ui| ui.center(name(way), word.inset(2.0, 0.0), 12.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim }));
            let put = put.clone();
            let s = ui.spot(r, name(way), 12.0, Act::Set(Rc::new(move |c| put(c, way))));
            (s.role, s.detail) = (Role::Radio(on), title.into());
        }
    });
}

/// A screen with its bar, small.
fn small_groups(ui: &mut Ui, way: Option<Ready>, r: Rect) {
    let c = ui.c;
    let r = r.center(r.w, 54.0);
    ui.p.fill(r, 8.0, c.well);
    let a = r.inset(5.0, 5.0);
    // How many things lie on each piece: the apps in the main colour, and the rest.
    let pieces: &[(f32, &[bool])] = match way {
        Some(Ready::Centre) => &[(0.5, &[true, true, true, false, false])],
        Some(Ready::Windows) => &[(0.5, &[true, true, true]), (1.0, &[false, false])],
        _ => &[(0.0, &[true, true, true]), (0.5, &[false]), (1.0, &[false, false])],
    };
    for (at, all) in pieces {
        let w = all.len() as f32 * 7.0 + 4.0;
        let q = rect(a.x + (a.w - w) * at, a.bottom() - 10.0, w, 10.0);
        ui.p.fill(q, 3.5, c.track);
        for (n, app) in all.iter().enumerate() {
            ui.p.fill(rect(q.x + 3.0 + n as f32 * 7.0, q.y + 2.5, 5.0, 5.0), 1.5, if *app { c.level } else { c.text });
        }
    }
}
/// Start, small.
fn small_start(ui: &mut Ui, way: Start, r: Rect) {
    let c = ui.c;
    ui.p.fill(r, 8.0, c.well);
    let mut a = r.inset(6.0, 6.0);
    let dots = |ui: &mut Ui, a: &mut Rect, rows: usize, n: usize| {
        for _ in 0..rows {
            for q in a.cut_top(10.0).columns(n, 0.0) {
                ui.p.fill(q.center(6.5, 6.5), 2.0, c.track);
            }
        }
    };
    if way == Start::Band {
        ui.p.fill_gradient(rect(r.x, r.y, r.w, 26.0), 8.0, &[(0.0, c.level.alpha(0.32)), (1.0, c.level.alpha(0.0))], false);
        ui.p.fill(rect(a.x + 1.0, a.y + 1.0, 24.0, 8.0), 2.0, c.text);
        a.cut_top(14.0);
        ui.p.fill(a.cut_top(7.0), 3.5, c.track);
        a.cut_top(3.0);
        dots(ui, &mut a, 1, 7);
        a.cut_top(2.0);
        for q in a.columns(2, 4.0) {
            ui.p.fill(q, 3.5, c.track);
        }
    } else {
        ui.p.fill(a.cut_top(8.0), 4.0, c.track);
        a.cut_top(4.0);
        dots(ui, &mut a, 3, 6);
        ui.p.circle(a.x + 4.0, a.bottom() - 5.0, 4.0, c.level);
        for i in 0..3 {
            ui.p.circle(a.right() - 3.0 - i as f32 * 8.0, a.bottom() - 5.0, 2.5, c.track);
        }
    }
}
/// The panel of the music, small.
fn small_player(ui: &mut Ui, way: Player, r: Rect) {
    let c = ui.c;
    let line = |ui: &mut Ui, r: Rect, col| ui.p.fill(r, r.h / 2.0, col);
    let play = |ui: &mut Ui, x: f32, y: f32, k: f32, col, sign| {
        ui.p.circle(x, y, k, col);
        ui.p.icon(g::PLAY, rect(x - k, y - k, 2.0 * k, 2.0 * k), k * 0.9, sign);
    };
    match way {
        Player::Plain => {
            ui.p.fill(r, 8.0, c.well);
            let mut a = r.inset(6.0, 0.0).center(r.w - 12.0, 34.0);
            ui.p.fill(a.cut_left(30.0).center(30.0, 34.0), 4.0, c.level);
            a.cut_left(6.0);
            line(ui, rect(a.x, a.y + 3.0, a.w * 0.8, 4.0), c.text);
            line(ui, rect(a.x, a.y + 10.0, a.w * 0.5, 3.0), c.track);
            line(ui, rect(a.x, a.y + 18.0, a.w, 2.0), c.track);
            play(ui, a.cx(), a.bottom() - 5.0, 5.0, c.text, c.on_text);
        }
        Player::Cover => {
            ui.p.fill(r, 8.0, c.well);
            let q = r.center(48.0, r.h);
            ui.p.fill_gradient(rect(q.x, q.y, q.w, 44.0), 8.0, &[(0.0, c.level), (0.4, c.level), (1.0, c.level.alpha(0.0))], false);
            line(ui, rect(q.x + 6.0, q.y + 44.0, 26.0, 4.0), c.text);
            line(ui, rect(q.x + 6.0, q.y + 51.0, 36.0, 2.0), c.track);
            play(ui, q.cx(), q.bottom() - 9.0, 5.0, c.text, c.on_text);
        }
        Player::Colour => {
            ui.p.fill(r, 8.0, c.level);
            let a = r.inset(8.0, 8.0);
            line(ui, rect(a.x, a.y + 1.0, a.w * 0.85, 7.0), c.on_level);
            line(ui, rect(a.x, a.y + 11.0, a.w * 0.5, 7.0), c.on_level);
            play(ui, a.x + 10.0, a.bottom() - 10.0, 10.0, c.on_level, c.level);
            ui.p.fill(rect(a.right() - 24.0, a.bottom() - 24.0, 24.0, 24.0), 4.0, c.on_level.alpha(0.3));
        }
        Player::Wave => {
            ui.p.fill(r, 8.0, c.well);
            let mut a = r.center(r.w - 12.0, 40.0);
            let mut top = a.cut_top(22.0);
            ui.p.fill(top.cut_left(22.0), 4.0, c.level);
            top.cut_left(5.0);
            line(ui, rect(top.x, top.y + 6.0, top.w * 0.5, 4.0), c.text);
            line(ui, rect(top.x, top.y + 13.0, top.w * 0.4, 3.0), c.track);
            for (i, h) in [7.0, 14.0, 10.0, 5.0].into_iter().enumerate() {
                line(ui, rect(top.right() - 14.0 + i as f32 * 3.8, top.cy() - h / 2.0, 2.4, h), c.level);
            }
            a.cut_top(7.0);
            line(ui, a.center(a.w - 24.0, 11.0), c.track);
            ui.p.icon(g::PLAY, a, 6.0, c.text);
        }
    }
}

/// What it looks like, small, in `r`: only what sets it apart.
fn miniature(ui: &mut Ui, way: Controls, r: Rect) {
    let c = ui.c;
    let gap = 3.0;
    ui.p.fill(r, 8.0, c.well);
    let mut a = r.inset(5.0, 5.0);
    let tile = |ui: &mut Ui, r: Rect, lit: bool| ui.p.fill(r, 2.5, if lit { c.chosen } else { c.track });
    let cells = |ui: &mut Ui, a: Rect, rows: usize| {
        let h = (a.h - gap * (rows - 1) as f32) / rows as f32;
        for y in 0..rows {
            for q in rect(a.x, a.y + y as f32 * (h + gap), a.w, h).columns(4, gap) {
                tile(ui, q, false);
            }
        }
    };
    let dial = |ui: &mut Ui, form, r: Rect, v: f32, k: f32, plain| {
        let d = Dial { plain, ..Dial::new(Slide::Volume, form, r, v) };
        dial::still(ui.p, &c, &d, k);
    };
    match way {
        Controls::Tiles => {
            for (i, row) in [a.cut_top(9.0), {
                a.cut_top(gap);
                a.cut_top(9.0)
            }]
            .into_iter()
            .enumerate()
            {
                for (j, q) in row.columns(2, gap).into_iter().enumerate() {
                    tile(ui, q, i + j == 0);
                }
            }
            a.cut_top(gap);
            dial(ui, Form::Pill, a.cut_top(6.0), 0.6, 1.0, false);
            a.cut_top(gap);
            cells(ui, a, 2);
        }
        Controls::Gauges => {
            let row = a.cut_top(27.0);
            for (q, v) in row.columns(2, 0.0).into_iter().zip([0.62, 0.8]) {
                dial(ui, Form::Gauge, q.center(25.0, 25.0), v, 0.45, false);
            }
            a.cut_top(gap);
            cells(ui, a, 2);
        }
        Controls::Meters => {
            for q in a.cut_top(13.0).columns(2, gap) {
                tile(ui, q, true);
            }
            a.cut_top(4.0);
            dial(ui, Form::Meter, a.cut_top(8.0), 0.65, 0.55, false);
            a.cut_top(4.0);
            dial(ui, Form::Meter, a.cut_top(8.0), 0.8, 0.55, false);
            a.cut_top(4.0);
            cells(ui, a, 1);
        }
        Controls::Ruler => {
            dial(ui, Form::Ruler, a.cut_top(11.0), 0.6, 0.6, false);
            a.cut_top(4.0);
            let n = 5;
            let h = (a.h - gap * (n - 1) as f32) / n as f32;
            for i in 0..n {
                let q = rect(a.x, a.y + i as f32 * (h + gap), a.w, h);
                ui.p.fill(rect(q.x, q.y, q.w * [0.5, 0.62, 0.4, 0.55, 0.45][i], q.h), q.h / 2.0, c.track);
                ui.p.fill(rect(q.right() - 6.0, q.y, 6.0, q.h), q.h / 2.0, c.track);
            }
        }
        Controls::Big => {
            for (v, plain) in [(0.62, false), (0.8, true)] {
                let q = a.cut_top(15.0);
                ui.p.fill(q, 4.0, c.track);
                ui.p.clip(rect(q.x, q.y, q.w * v, q.h));
                ui.p.fill(q, 4.0, if plain { c.text } else { c.level });
                ui.p.unclip();
                a.cut_top(gap);
            }
            cells(ui, a, 2);
        }
    }
}
