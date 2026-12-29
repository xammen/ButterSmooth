// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Les chiffres se remplissent: large digits that light rises in like water, from the first second of a minute to the last. With the
//! new minute it drains, and begins again.
use super::strip::{Digits, HOURS, HOURS_12, MINUTES, SECONDS};
use super::{Kit, Look, Says};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::moment::Moment;
use smooth_core::{rect, Rect};
use std::f32::consts::TAU;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

const EDGE: f32 = 20.0;
const GAP: f32 = 20.0;
const WEIGHT: u16 = 700;
/// How much of the height of a line its digits have, from the middle up and down.
const CAP: f32 = 0.36;
/// They are drawn out in height, or there would be nothing but air above and below.
const TALL: f32 = 1.46;
/// Digits this large may stand closer than those in a text.
const TIGHT: f32 = 0.05;
const SMALL: f32 = 62.0;
/// How far the digits are from the top.
const TOP: f32 = 27.0;
/// How long the light takes to drain, in seconds.
const DRAINS: f32 = 0.9;
/// The surface: from crest to crest, how high it goes, and how many crests pass in a minute.
const WAVE: f32 = 208.0;
const HIGH: f32 = 3.2;
const PASS: f32 = 18.0;

/// It rises to where it belongs.
pub fn behind(_: &Says, t: Moment) -> [f32; 3] {
    [t.rounds()[0], 0.0, 0.0]
}
/// How full it is, from 0 to 1.
fn full(s: f32) -> f32 {
    if s < DRAINS {
        let k = s / DRAINS;
        1.0 - k * k * (3.0 - 2.0 * k)
    } else {
        s / 60.0
    }
}
/// How far the surface is above its middle there.
fn wave(x: f32) -> f32 {
    ((x / WAVE * TAU).sin() + 0.45 * (x / WAVE * TAU * 2.0 + 1.1).sin()) * HIGH
}
struct Place {
    size: f32,
    /// Where the first digit begins, the middle of all, and how wide one is.
    x: f32,
    y: f32,
    wide: f32,
}
fn place(measure: impl Fn(f32) -> f32, all: Rect, small: bool) -> Place {
    let (edge, gap) = if small { (0.0, 5.0) } else { (EDGE, GAP) };
    let wide = (all.w - edge * 2.0 - gap) / 4.0;
    let size = 100.0 * wide / (measure(100.0) - TIGHT * 100.0);
    Place { size, x: all.x + edge, y: if small { all.cy() } else { all.y + TOP + size * CAP * TALL }, wide }
}
fn ghost(l: &Look) -> Color {
    l.c.text.alpha(0.2)
}
/// Which day it is, in two lines, on the left under the digits. The seconds are on the right.
fn says(p: &Painter, r: Rect, l: &Look) {
    let line = |s: &str, y: f32, size, weight, color| p.text(s, rect(r.x, r.cy() + y - 14.0, r.w - 90.0, 28.0), TextStyle { size, weight, align: Align::Left, color, wrap: false });
    line(&l.says.date, -11.0, 19.0, 600, l.c.text);
    let week = format!("{} {}", l.says.week.0, l.says.week.1);
    line(&l.says.half.as_ref().map_or(week.clone(), |half| format!("{half}  ·  {week}")), 14.0, 14.0, 400, l.c.dim);
}
fn below(all: Rect, p: &Place) -> Rect {
    let top = p.y + p.size * CAP * TALL;
    rect(all.x + EDGE + 2.0, top, all.w - EDGE * 2.0 - 4.0, all.bottom() - top - 4.0)
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    let q = place(|s| p.measure("0", s, WEIGHT), all, l.small);
    let gap = if l.small { 5.0 } else { GAP };
    let digits = t.digits(l.h24);
    let lone = digits[0] == 0 && !l.h24;
    let shift = if lone { -q.wide / 2.0 } else { 0.0 };
    let write = |p: &mut Painter, color: Color, foot: Color| {
        for (i, d) in digits.iter().enumerate().skip(lone as usize) {
            let x = q.x + shift + i as f32 * q.wide + if i > 1 { gap } else { 0.0 };
            let r = rect(x - 20.0, q.y - q.size, q.wide + 40.0, q.size * 2.0);
            p.taller(rect(r.x, q.y - q.size * TALL, r.w, q.size * TALL * 2.0), TALL, |p| {
                p.text_lit(&d.to_string(), p.area(), TextStyle { size: q.size, weight: WEIGHT, align: Align::Center, color, wrap: false }, foot)
            });
        }
    };
    write(p, ghost(l), ghost(l));
    let (top, high) = (q.y - q.size * CAP * TALL, q.size * CAP * TALL * 2.0);
    let level = top + high * (1.0 - full(t.rounds()[0]));
    p.clip(rect(all.x, level, all.w, all.h));
    write(p, l.c.text, l.c.text);
    p.unclip();
    if l.small {
        return;
    }
    let r = below(all, &q);
    says(p, r, l);
    p.text(&format!("{:02}", t.second()), r, TextStyle { size: SMALL, weight: 600, align: Align::Right, color: l.hand, wrap: false });
}

/// The light, from its surface down. It is as long as a digit is wide and one wave more.
fn water(p: &Painter, w: f32, h: f32, l: &Look) {
    const DEEP: f32 = 26.0;
    const LINES: i32 = 52;
    p.fill(rect(0.0, DEEP, w, h - DEEP), 0.0, l.c.text);
    // The surface shines in the colour of the second hand, and goes over into plain light below. Line by line from the bottom
    // up, each over the one before.
    for i in (0..=LINES).rev() {
        let t = i as f32 / LINES as f32;
        let color = l.hand.mix(l.c.text, if t < 0.12 { t / 0.12 * 0.35 } else { 0.35 + 0.65 * (t - 0.12) / 0.88 });
        let thick = 2.0 * HIGH * 2.0;
        let line: Vec<_> = (-2..=(w / 2.0) as i32 + 2).map(|x| (x as f32 * 2.0, 2.0 * HIGH - wave(x as f32 * 2.0) + t * DEEP + thick / 2.0)).collect();
        p.trace(&line, thick, false, color);
    }
}
pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let shared = kit.cx.gfx.shared.clone();
    let q = place(|s| shared.measure("0", s, WEIGHT, None).0, all, false);
    let r = below(all, &q);
    kit.layer(all, |p| {
        says(p, r, l);
    })?;
    let white = l.c.text.alpha(1.0);
    let digits = Digits::taller(kit, q.size, WEIGHT, (white, white), TIGHT * q.size, TALL)?;
    let ghosts = digits.dimmed((ghost(l).a / l.c.text.a.max(0.01)).to_string());
    let c = kit.c().clone();
    let deep = digits.high / k + HIGH * 4.0;
    let water = kit.sheet(digits.wide / k + WAVE, deep, |p| water(p, digits.wide / k + WAVE, deep, l))?;
    let (left, top) = ((q.x * k).round(), (q.y * k - digits.high / 2.0).round());
    let gap = (GAP * k).round();
    let time = c.CreateContainerVisual()?;
    time.SetSize(Vector2 { X: all.w * k, Y: all.h * k })?;
    // Where the surface is, in the box of a digit: from just below its foot to just above its head.
    let (head, foot) = (digits.high / 2.0 - q.size * CAP * TALL * k - HIGH * 3.4 * k, digits.high / 2.0 + q.size * CAP * TALL * k - HIGH * 0.6 * k);
    let k1 = format!("([s] / {DRAINS})");
    let full = format!("([s] < {DRAINS} && Abs([so]) < 0.01 && [still] < 0.5 ? 1 - {k1} * {k1} * (3 - 2 * {k1}) : Max([s] + [so], 0) / 60)");
    let level = format!("({foot} + ({head} - {foot}) * {full})");
    let hours = if l.h24 { HOURS } else { HOURS_12 };
    for (i, p) in hours.into_iter().chain(MINUTES).enumerate() {
        let x = left + i as f32 * digits.wide + if i > 1 { gap } else { 0.0 };
        let lone = i == 0 && !l.h24;
        time.Children()?.InsertAtTop(&ghosts.place(kit, x, top, p, lone)?)?;
        let light = |roll: &str| -> Result<CompositionBrush> {
            let b = c.CreateSurfaceBrushWithSurface(&water)?;
            b.SetStretch(CompositionStretch::None)?;
            b.SetHorizontalAlignmentRatio(0.0)?;
            b.SetVerticalAlignmentRatio(0.0)?;
            // The rest of a number below nought would be below nought too, so it begins some waves further on.
            // The surface goes through all the digits as one, and stays where it is while they turn over.
            let along = format!("Mod({} - [s] * {} * (1 - [still]), {})", WAVE * k * (PASS + 4.0) - (x - left), WAVE * k * PASS / 60.0, WAVE * k);
            kit.follow(&b, h!("Offset"), &format!("Vector2({along} - {}, {level} - ({roll}))", WAVE * k))?;
            b.cast()
        };
        time.Children()?.InsertAtTop(&digits.seen(kit, x, top, p, lone, Some(&light))?)?;
    }
    if !l.h24 {
        kit.follow(&time, h!("Offset.X"), &format!("(({}) == 0 ? -{} : 0)", HOURS_12[0].now, (digits.wide / 2.0).round()))?;
    }
    kit.show(&time)?;
    let small = Digits::new(kit, SMALL, 600, (l.hand, l.hand), 1.0)?;
    for (i, p) in SECONDS.into_iter().enumerate() {
        let x = (r.right() * k + (i as f32 - 2.0) * small.wide).round();
        kit.show(&small.place(kit, x, (r.cy() * k - small.high / 2.0).round(), p, false)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_drains_and_then_rises_all_minute() {
        assert_eq!((full(0.0), full(30.0), full(60.0)), (1.0, 0.5, 1.0));
        assert!((1..100).all(|i| full(i as f32 * 0.008) <= full((i - 1) as f32 * 0.008)), "it drains");
        assert!((10..600).all(|i| full(i as f32 / 10.0) <= full(i as f32 / 10.0 + 0.1)), "it rises");
        // One wave fits onto the next.
        assert!((wave(0.0) - wave(WAVE)).abs() < 1e-3);
    }
}
