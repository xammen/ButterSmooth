// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The other place under Win+V: the emojis, kind by kind on one long page, or what is found. What it does is in
//! `crate::emoji`.
use crate::emoji::Emojing;
use crate::logo::Still;
use crate::state::*;
use crate::ui::*;
use smooth_core::emoji::{Cell, Line, Plan, KINDS};
use smooth_core::i18n::tr;
use smooth_core::{inner, rect, Rect};

/// One of them with the room around it, and its picture. In whole pixels at 125, 150 and 175 %, or it would be blurred.
pub const CELL: f32 = 44.0;
pub const FACE: f32 = 36.0;
/// The name of a kind.
const NAME: f32 = 28.0;
/// What shows the tones.
const HAND: &str = "👋";
const TAB: f32 = 38.0;
const TONE: f32 = 28.0;

fn kind_name(k: u8) -> &'static str {
    match k {
        0 => tr("Recent"),
        1 => tr("Smileys"),
        2 => tr("People and gestures"),
        3 => tr("Animals and nature"),
        4 => tr("Food and drink"),
        5 => tr("Travel and places"),
        6 => tr("Activities"),
        7 => tr("Objects"),
        _ => tr("Symbols"),
    }
}
const SIGNS: [char; KINDS as usize + 1] = [g::CLOCK, '\u{E76E}', '\u{E77B}', '\u{EC0A}', '\u{ED56}', '\u{E804}', '\u{E7FC}', '\u{EA80}', '\u{EB52}'];

pub fn tones() -> impl Iterator<Item = String> {
    ["", "🏻", "🏼", "🏽", "🏾", "🏿"].into_iter().map(|t| format!("{HAND}{t}"))
}
fn typing(st: &State) -> bool {
    !st.draft(Field::Clips).trim().is_empty()
}
/// Where they all are on a page of this width.
pub fn grid(st: &State, wide: f32) -> Plan {
    let cols = ((wide - 2.0 * super::clips::PAD) / CELL) as usize;
    Plan::new(&st.emoji.cells, cols, (!typing(st)).then_some(NAME), CELL)
}
/// Those between two heights of the page.
pub fn near(st: &State, wide: f32, (from, to): (f32, f32)) -> impl Iterator<Item = &Cell> {
    let rows = grid(st, wide).lines.into_iter().filter(move |l| l.0 + CELL > from && l.0 < to);
    rows.filter_map(|l| if let Line::Row(r) = l.1 { Some(r) } else { None }).flatten().map(|i| &st.emoji.cells[i])
}

/// What was copied, or these: on the left of both.
pub fn places(ui: &mut Ui, r: &mut Rect) {
    let on = ui.st.emoji.on;
    let all = [("Clipboard", false), ("Emojis", true)].map(|(n, to)| (tr(n).to_string(), on == to, Act::Emoji(Emojing::Place(to))));
    let w = all.iter().map(|s| ui.p.measure(&s.0, 12.5, 600) + 26.0).fold(0.0, f32::max) * 2.0;
    let at = r.cut_left(w);
    ui.within("places", |ui| ui.segments(at, &all));
    r.cut_left(10.0);
}

/// All but the page of them. `list`: from edge to edge.
pub fn draw(ui: &mut Ui, mut head: Rect, list: Rect, foot: Rect) {
    let st = ui.st;
    ui.out.place.0 = 100;
    (ui.out.brisk, ui.out.settled) = (typing(st), st.settled);
    if !typing(st) {
        kinds(ui, &mut head);
    }
    ui.field(rect(head.x, head.y, head.w.min(420.0), head.h), Field::Clips, tr("Search for an emoji"), Some(g::SEARCH), 15.0);
    if st.emoji.cells.is_empty() {
        match () {
            _ if !st.emoji.ready => {}
            _ if st.emoji.book.all().is_empty() => ui.rest(list, Still::Dish, tr("No emojis here"), tr("The typeface of Windows that draws them is missing")),
            _ => ui.rest(list, Still::Dish, tr("Nothing found"), &tr("Nothing matches “{}”").replace("{}", st.draft(Field::Clips).trim())),
        }
        return;
    }
    ui.out.list = typing(st) as u32;
    ui.out.body = Some((list, grid(st, list.w).total));
    below(ui, foot);
}
/// The kinds, with a light behind the one that is chosen. As the page goes by under the pointer it goes along.
fn kinds(ui: &mut Ui, head: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut there: Vec<u8> = st.emoji.cells.iter().map(|c| c.kind).collect();
    there.dedup();
    if there.is_empty() {
        return;
    }
    let on = st.emoji.cells.get(st.emoji.at).map(|c| c.kind);
    // The places stay as they are when the first one is used.
    let all = KINDS as usize + 1;
    let r = head.cut_right((TAB * all as f32 + 6.0).min(head.w * 0.6));
    head.cut_right(10.0);
    let cells = r.inset(3.0, 3.0).columns(all, 0.0);
    let q = inner(CARD, 3.0);
    ui.within("kinds", |ui| {
        ui.plate("well", r, CARD, c.well);
        if let Some(k) = on {
            ui.light("chosen", r, cells[k as usize], q, c.raised);
        }
        for (k, cell) in cells.into_iter().enumerate() {
            let (is, off) = (on == Some(k as u8), !there.contains(&(k as u8)));
            ui.part(("kind", k), cell, |ui| {
                ui.p.icon(
                    SIGNS[k],
                    cell,
                    15.0,
                    if off {
                        c.faint
                    } else if is {
                        c.text
                    } else {
                        c.dim
                    },
                )
            });
            let name = kind_name(k as u8);
            let s = ui.spot(cell, name, q, Act::Emoji(Emojing::Kind(k as u8)));
            (s.role, s.off, s.tip) = (Role::Radio(is), off, Some(name.into()));
        }
    });
}
/// What the chosen one is called, what the keys do, and in which tone hands and people come.
fn below(ui: &mut Ui, mut r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let hands = r.cut_right(TONE * 6.0);
    r.cut_right(16.0);
    let cells = hands.columns(6, 0.0);
    let on = st.emoji.used.tone.min(5) as usize;
    ui.light("tone", hands, cells[on], 8.0, c.track);
    let names = [tr("Yellow"), tr("Light skin tone"), tr("Medium-light skin tone"), tr("Medium skin tone"), tr("Medium-dark skin tone"), tr("Dark skin tone")];
    for (n, ((sign, cell), name)) in tones().zip(cells).zip(names).enumerate() {
        ui.part(("tone", n), cell, |ui| _ = st.emoji.paint(ui.p, &sign, cell.center(24.0, 24.0)));
        let s = ui.spot(cell, name, 8.0, Act::Emoji(Emojing::Tone(n as u8)));
        (s.role, s.tip) = (Role::Radio(n == on), Some(name.into()));
    }
    let Some(e) = st.emoji.cells.get(st.emoji.at) else { return };
    ui.part("called", r, |ui| {
        ui.live();
        let mut r = r.inset(2.0, 0.0);
        let mut name = e.name.chars();
        let name: String = name.next().into_iter().flat_map(char::to_uppercase).chain(name).collect();
        let w = (ui.p.measure(&name, 12.5, 600) + 14.0).min(r.w);
        ui.text(&name, r.cut_left(w), 12.5, 600, c.text);
        let says = tr("{} to paste · {} to only copy").replacen("{}", &keys("Enter"), 1).replacen("{}", &keys("Ctrl + Enter"), 1);
        if ui.p.measure(&says, 11.5, 400) < r.w {
            ui.text(&says, r, 11.5, 400, c.faint);
        }
    });
}

/// The page of them.
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    let p = grid(st, a.w);
    // What is left over beside them goes to both sides, by whole pixels at every scale.
    let left = ((a.w - p.cols as f32 * CELL) / 8.0).floor() * 4.0;
    let mut kind = 0;
    for (n, (y, line)) in p.lines.iter().enumerate() {
        match line {
            Line::Head(k) => {
                kind = *k;
                // Over the first of them.
                let r = rect(left + 6.0, *y, a.w - 2.0 * left, NAME);
                ui.part(("name", kind), r, |ui| ui.text(kind_name(kind), r, 12.0, 600, c.dim));
                if st.emoji.jumped && st.emoji.cells.get(st.emoji.at).is_some_and(|e| e.kind == kind) {
                    // As far from the top as `Body::show` leaves room above it.
                    ui.out.opened = Some(rect(0.0, y + 24.0, a.w, 1000.0));
                }
            }
            Line::Row(cells) => {
                let r = rect(left, *y, p.cols as f32 * CELL, CELL);
                let place = |i: usize| rect(left + (i - cells.start) as f32 * CELL, *y, CELL, CELL);
                ui.part(("row", kind, n), r, |ui| {
                    if !ui.p.sees(r) {
                        return;
                    }
                    for i in cells.clone() {
                        let at = place(i).center(FACE, FACE);
                        if !st.emoji.paint(ui.p, &st.emoji.cells[i].sign, at) {
                            ui.p.fill(at.center(20.0, 20.0), 10.0, c.track);
                        }
                    }
                });
                for i in cells.clone() {
                    let (cell, on) = (place(i).inset(2.0, 2.0), i == st.emoji.at);
                    if on && !st.pointing {
                        ui.out.ring = Some((cell, 11.0));
                    }
                    ui.spot(cell, &st.emoji.cells[i].name, 11.0, Act::Emoji(Emojing::Put(i))).role = Role::Radio(on);
                }
            }
        }
    }
}
