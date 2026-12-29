// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! En toutes lettres: the time as one says it, in three lines. Whatever a line will ever say is painted once, and it only shows
//! another part of its picture when the words change.
use super::{heading, Kit, Look, Says};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::moment::Moment;
use smooth_core::spoken::{self, Spoken};
use smooth_core::{i18n, rect, Rect};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

const EDGE: f32 = 22.0;
const TOP: f32 = 46.0;
const FOOT: f32 = 14.0;
/// How much of the room below the date each line has, and how large its words are at most, in parts of its height.
const ROWS: [f32; 3] = [0.37, 0.37, 0.26];
const LARGE: f32 = 0.78;
/// What a picture of a line has under it for the letters that go below, in parts of the line.
const BELOW: f32 = 0.2;
const WEIGHT: u16 = 650;
/// How long new words take to come and old ones to go, in seconds, and from how far, in parts of a line.
const COMES: f32 = 0.52;
const GOES: f32 = 0.3;
const FAR: f32 = 0.4;

/// The lines come one after the other: not a time to be behind, only how much of that is still to be done.
pub fn behind(_: &Says, _: Moment) -> [f32; 3] {
    [3.0, 0.0, 0.0]
}
fn words(h24: bool) -> Spoken {
    spoken::all(i18n::language_code(), h24)
}
fn rows(all: Rect, small: bool) -> [Rect; 3] {
    let a = if small { all } else { rect(all.x + EDGE, all.y + TOP, all.w - EDGE * 1.6, all.h - TOP - FOOT) };
    let mut y = a.y;
    ROWS.map(|part| {
        let r = rect(a.x, y, a.w, a.h * part);
        y = r.bottom();
        r
    })
}
fn colors(l: &Look) -> [Color; 3] {
    [l.c.text, l.c.text, l.c.dim.mix(l.c.faint, 0.3)]
}
/// How large words are in a line so that they fit.
fn fits(p: &Painter, s: &str, r: Rect) -> f32 {
    let most = r.h * LARGE;
    most.min(most * r.w / (p.measure(s, most, WEIGHT) + 2.0))
}
/// The seconds are all as large as the longest of them: something that changes that often should not breathe as well.
fn one_size(p: &Painter, all: &[String], r: Rect) -> f32 {
    all.iter().map(|s| fits(p, s, r)).fold(f32::MAX, f32::min)
}
fn line(p: &Painter, s: &str, r: Rect, size: f32, color: Color) {
    p.text(s, rect(r.x, r.y - 20.0, r.w + 40.0, r.h + 40.0), TextStyle { size, weight: WEIGHT, align: Align::Left, color, wrap: false });
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    if !l.small {
        heading(p, all, l);
    }
    let (w, (h, m)) = (words(l.h24), spoken::at(t.hour(true), t.rounds()[1] as u32 / 60));
    for (i, ((r, s), c)) in rows(all, l.small).into_iter().zip([&w.hours[h], &w.minutes[m], &w.seconds[t.second() as usize]]).zip(colors(l)).enumerate() {
        if l.small && i == 2 {
            // Nobody could read it.
            break;
        }
        let size = if i == 2 { one_size(p, &w.seconds, r) } else { fits(p, s, r) };
        line(p, s, r, size, c);
    }
}

/// So many side by side: a picture may not be higher than the graphics card allows.
const SIDE: usize = 2;
pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let c = kit.c().clone();
    kit.layer(all, |p| heading(p, all, l))?;
    let w = words(l.h24);
    // Which words these are, and which they were a minute ago. Noon and midnight have a name, on the minute.
    let sharp = |h: &str, m: &str, midnight: usize, noon: usize, else_: &str| format!("({m} == 0 && {h} == 0 ? {midnight} : ({m} == 0 && {h} == 12 ? {noon} : {else_}))");
    for (name, e) in [
        ("h", "[H]".into()),
        ("m", "[M]".into()),
        ("hb", "Mod({h} + ({m} == 0 ? 23 : 0), 24)".into()),
        ("mb", "Mod({m} + 59, 60)".into()),
        ("now0", sharp("{h}", "{m}", spoken::MIDNIGHT, spoken::NOON, "{h}")),
        ("was0", sharp("{hb}", "{mb}", spoken::MIDNIGHT, spoken::NOON, "{hb}")),
        ("now1", sharp("{h}", "{m}", spoken::SHARP, spoken::SHARP, "{m}")),
        ("was1", sharp("{hb}", "{mb}", spoken::SHARP, spoken::SHARP, "{mb}")),
        ("now2", "[S]".into()),
        ("was2", "Mod([S] + 59, 60)".into()),
    ] {
        kit.number(name, &e)?;
    }
    let lines = [(&w.hours, "[s]"), (&w.minutes, "[s]"), (&w.seconds, "([s] - [S])")];
    for (i, ((r, color), (words, since))) in rows(all, false).into_iter().zip(colors(l)).zip(lines).enumerate() {
        let (wide, high) = ((r.w * k).ceil(), (r.h * (1.0 + BELOW) * k).ceil());
        let down = words.len().div_ceil(SIDE);
        let sheet = kit.sheet(wide * SIDE as f32 / k, high * down as f32 / k, |p| {
            let same = (i == 2).then(|| one_size(p, words, r));
            for (n, s) in words.iter().enumerate() {
                let q = rect((n % SIDE) as f32 * wide / k, (n / SIDE) as f32 * high / k, r.w, r.h);
                line(p, s, q, same.unwrap_or_else(|| fits(p, s, q)), color);
            }
        })?;
        let row = c.CreateContainerVisual()?;
        row.SetSize(Vector2 { X: wide, Y: high })?;
        row.SetClip(&c.CreateInsetClip()?)?;
        // It waits for the line above.
        let late = format!("Clamp(-[so] - {}, 0, 1)", 2 - i);
        let (x, y) = ((r.x * k).round(), (r.y * k).round());
        kit.follow(&row, h!("Offset"), &format!("Vector3({x}, {y} + {late} * {}, 0)", high * 0.5))?;
        kit.follow(&row, h!("Opacity"), &format!("1 - {late}"))?;
        let (now, before) = (format!("{{now{i}}}"), format!("{{was{i}}}"));
        let same = format!("{now} == {before}");
        let comes = format!("({same} ? 1 : 1 - Pow(1 - Clamp({since} / {COMES} + [still], 0, 1), 4))");
        let goes = format!("({same} ? 1 : 1 - Pow(1 - Clamp({since} / {GOES} + [still], 0, 1), 3))");
        for (n, from, light) in [(&before, format!("-{} * {goes}", high * FAR), format!("1 - {goes}")), (&now, format!("{} * (1 - {comes})", high * FAR), comes)] {
            let (v, b) = (c.CreateSpriteVisual()?, c.CreateSurfaceBrushWithSurface(&sheet)?);
            b.SetStretch(CompositionStretch::None)?;
            b.SetHorizontalAlignmentRatio(0.0)?;
            b.SetVerticalAlignmentRatio(0.0)?;
            kit.follow(&b, h!("Offset"), &format!("Vector2(-Mod({n}, {SIDE}) * {wide}, -Floor(({n}) / {SIDE} + 0.001) * {high})"))?;
            v.SetSize(Vector2 { X: wide, Y: high })?;
            v.SetBrush(&b)?;
            kit.follow(&v, h!("Offset"), &format!("Vector3(0, {from}, 0)"))?;
            kit.follow(&v, h!("Opacity"), &light)?;
            row.Children()?.InsertAtTop(&v)?;
        }
        kit.show(&row)?;
    }
    Ok(())
}
