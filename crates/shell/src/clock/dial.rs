// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Le cadran: sixty lines, four numbers and three hands. The one for the seconds glides and never stops.
use super::round::{corners, round, sun};
use super::{Kit, Look, Says};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::moment::Moment;
use smooth_core::{rect, Rect};
use windows::core::*;
use windows_numerics::Vector3;

/// It is drawn for a dial of this radius. The lines reach its edge, so nothing around it is empty.
const R: f32 = 116.0;

struct Hand {
    /// How far it reaches behind the middle and in front of it, and how thick it is.
    back: f32,
    tip: f32,
    wide: f32,
    /// How much of its colour it has where it begins.
    root: f32,
}
const HOUR: Hand = Hand { back: 0.0, tip: 56.0, wide: 7.0, root: 0.62 };
const MINUTE: Hand = Hand { back: 0.0, tip: 90.0, wide: 4.6, root: 0.62 };
const SECOND: Hand = Hand { back: 23.0, tip: 104.0, wide: 1.9, root: 1.0 };

/// A swing into the time from a little before it: the hand of the seconds has the longest way.
pub fn behind(_: &Says, _: Moment) -> [f32; 3] {
    [26.0, 1000.0, 5400.0]
}

fn plate(p: &Painter, r: Rect, l: &Look) {
    let (c, f) = (l.c, r.w / 2.0 / R);
    for i in (0..60).step_by(if l.small { 5 } else { 1 }) {
        let (sin, cos) = (i as f32 * std::f32::consts::TAU / 60.0).sin_cos();
        let hour = i % 5 == 0;
        let (wide, long, col) = if l.small {
            (5.0, 14.0, c.faint)
        } else if hour {
            (2.7, 12.0, c.text)
        } else {
            (1.5, 6.0, c.faint.alpha(c.faint.a * 0.75))
        };
        let end = R - wide / 2.0;
        let at = |d: f32| (r.cx() + sin * d * f, r.cy() - cos * d * f);
        p.line(at(end - long), at(end), wide * f, col);
    }
    if !l.small {
        for (n, x, y) in [("12", 0.0, -1.0), ("3", 1.0, 0.0), ("6", 0.0, 1.0), ("9", -1.0, 0.0)] {
            let at = rect(r.cx() + x * 84.0 * f - 24.0, r.cy() + y * 84.0 * f - 18.0, 48.0, 36.0);
            p.text(n, at, TextStyle { size: 21.0 * f, weight: 600, align: Align::Center, color: c.text, wrap: false });
        }
    }
}
/// One of the sixty lines.
fn line(p: &Painter, r: Rect, i: usize, col: Color) {
    let f = r.w / 2.0 / R;
    let (sin, cos) = (i as f32 * std::f32::consts::TAU / 60.0).sin_cos();
    let (wide, long) = if i.is_multiple_of(5) { (2.7, 12.0) } else { (1.5, 6.0) };
    let end = R - wide / 2.0;
    let at = |d: f32| (r.cx() + sin * d * f, r.cy() - cos * d * f);
    p.line(at(end - long), at(end), wide * f, col);
}
/// What the hand of the seconds leaves behind it: a light that goes out within so many seconds.
const TRAIL: f32 = 13.0;
fn trail(p: &Painter, r: Rect, end: f32, col: Color) {
    const PARTS: usize = 52;
    let (f, wide) = (r.w / 2.0 / R, 24.0);
    for i in 0..PARTS {
        let old = (i as f32 + 0.5) / PARTS as f32;
        let to = end - old * TRAIL / 60.0;
        // The parts lie on each other a little, and their ends are round.
        p.arc(r.cx(), r.cy(), (R - 6.0) * f, wide * f, to - TRAIL / 60.0 / PARTS as f32, to, col.alpha(col.a * (1.0 - old).powi(2) * 0.3));
    }
}
/// The lines as they glow behind the hand, for a picture.
fn lit(p: &Painter, r: Rect, seconds: f32, col: Color) {
    for i in 0..60 {
        let old = (seconds / 6.0 - i as f32).rem_euclid(60.0) / TRAIL;
        if old < 1.0 {
            line(p, r, i, col.alpha(col.a * (1.0 - old).powi(2)));
        }
    }
}
/// A hand from `y`, its shadow under it. It is a little darker towards the middle, where the light does not reach.
fn hand(p: &Painter, h: &Hand, (col, shade): (Color, Color), from: (f32, f32), to: (f32, f32), f: f32) {
    let wide = h.wide * f;
    for (more, a) in [(5.0, 0.05), (3.0, 0.08), (1.4, 0.12)] {
        p.line((from.0, from.1 + 1.2 * f), (to.0, to.1 + 1.2 * f), wide + more * f, shade.alpha(a));
    }
    p.line_fading(from, to, wide, &[(0.0, col.alpha(col.a * h.root)), (0.55, col), (1.0, col)]);
}
fn hub(p: &Painter, x: f32, y: f32, f: f32, l: &Look) {
    p.circle(x, y, 5.8 * f, l.hand);
    p.circle(x, y, 2.1 * f, l.c.solid);
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    let r = round(all, l.small);
    if !l.small {
        corners(p, all, l);
    }
    let f = r.w / 2.0 / R;
    if !l.small {
        sun(p, r, l);
    }
    plate(p, r, l);
    let [h, m, s] = t.angles();
    if !l.small {
        lit(p, r, s, l.hand);
    }
    for (is, angle, col) in [(HOUR, h, l.c.text), (MINUTE, m, l.c.text), (SECOND, s, l.hand)] {
        let (sin, cos) = angle.to_radians().sin_cos();
        let at = |d: f32| (r.cx() + sin * d * f, r.cy() - cos * d * f);
        let (from, to) = (at(-is.back), at(is.tip - is.wide / 2.0));
        if l.small {
            p.line(from, to, is.wide * f * 1.9, col);
        } else {
            hand(p, &is, (col, l.c.solid), from, to, f);
        }
    }
    if l.small {
        p.circle(r.cx(), r.cy(), 8.0 * f, l.hand);
    } else {
        hub(p, r.cx(), r.cy(), f, l);
    }
}
pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, all) = (kit.look, rect(0.0, 0.0, kit.w, kit.h));
    let r = round(all, false);
    kit.layer(all, |p| corners(p, all, l))?;
    let (x, y, f) = (r.cx(), r.cy(), r.w / 2.0 / R);
    kit.layer(r, |p| {
        sun(p, r, l);
        plate(p, r, l);
    })?;
    // One light turns behind all the lines, so they glow as the hand passes and go out behind it without anybody counting.
    let (_, turns) = kit.through(r, |p| (0..60).for_each(|i| line(p, r, i, l.hand.alpha(1.0))), |p| trail(p, r, 1.0, l.hand))?;
    kit.follow(&turns, h!("RotationAngleInDegrees"), "([s] + [so]) * 6")?;
    // With the new minute the hours light up once. Not while the hands are still on their way.
    let new = kit.layer(r, |p| (0..60).step_by(5).for_each(|i| line(p, r, i, l.hand)))?;
    kit.follow(&new, h!("Opacity"), "Abs([so]) < 0.01 && [still] < 0.5 ? Pow(Clamp(1 - [s] / 1.6, 0, 1), 2) : 0")?;
    for (hand, col, turns) in [(HOUR, l.c.text, "([h] + [ho]) / 120"), (MINUTE, l.c.text, "([m] + [mo]) / 10"), (SECOND, l.hand, "([s] + [so]) * 6")] {
        turning(kit, hand, col, turns, (x, y), f)?;
    }
    let q = rect(x - 7.0 * f, y - 7.0 * f, 14.0 * f, 14.0 * f);
    kit.layer(q, |p| hub(p, x, y, f, l))?;
    Ok(())
}
fn turning(kit: &mut Kit, is: Hand, col: Color, turns: &str, (x, y): (f32, f32), f: f32) -> Result<()> {
    // With some air around it for the shadow, or its edge would be cut into steps as it turns.
    let (side, air) = ((is.wide * f / 2.0 + 4.0 * f).ceil(), 5.0 * f);
    let top = y - is.tip * f - air;
    let r = rect(x - side, top, side * 2.0, (is.tip + is.back) * f + is.wide * f + air * 2.0);
    let v = kit.layer(r, |p| hand(p, &is, (col, kit.look.c.solid), (x, y + is.back * f), (x, y - (is.tip - is.wide / 2.0) * f), f))?;
    let (k, at) = (kit.k(), v.Offset()?);
    v.SetCenterPoint(Vector3 { X: x * k - at.X, Y: y * k - at.Y, Z: 0.0 })?;
    kit.follow(&v, h!("RotationAngleInDegrees"), turns)
}
