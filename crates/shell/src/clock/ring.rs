// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! L'anneau: sixty lines around the time. Each second lights another one, and with the new minute all of them go out.
use super::round::{corners, round, sun};
use super::strip::{Digits, HOURS, HOURS_12, MINUTES, SECONDS};
use super::{Kit, Look, Says};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::moment::Moment;
use smooth_core::{rect, Rect};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

/// It is drawn for a ring of this radius.
const R: f32 = 146.0;
const LONG: f32 = 16.0;
const WIDE: f32 = 3.6;
/// How bright a line is that is not lit, and how long one takes to come to light and all of them to go out, in seconds.
const FAINT: f32 = 0.16;
const COMES: f32 = 0.45;
const GOES: f32 = 0.9;
const SIZE: f32 = 84.0;
const TIGHT: f32 = 3.0;
const COLON: f32 = 20.0;
const SMALL: f32 = 27.0;
/// Where the digits and the seconds have their middle, above and below that of the ring.
const DIGITS: f32 = -10.0;
const SECS: f32 = 50.0;

/// It fills from the top to where it belongs.
pub fn behind(_: &Says, t: Moment) -> [f32; 3] {
    [t.rounds()[0], 0.0, 0.0]
}

/// `more`: how much wider the line is than usual.
fn tick(p: &Painter, r: Rect, i: usize, more: f32, color: Color) {
    let (f, wide) = (r.w / 2.0 / R, WIDE * more);
    let (sin, cos) = (i as f32 * std::f32::consts::TAU / 60.0).sin_cos();
    let at = |d: f32| (r.cx() + sin * d * f, r.cy() - cos * d * f);
    let end = R - wide / 2.0;
    p.line(at(end - LONG), at(end), wide * f, color);
}
fn at(r: Rect, y: f32, size: f32, wide: f32) -> Rect {
    let f = r.w / 2.0 / R;
    rect(r.cx() - wide * f / 2.0, r.cy() + (y - size) * f, wide * f, size * 2.0 * f)
}
fn half(p: &Painter, r: Rect, l: &Look) {
    if let Some(half) = &l.says.half {
        p.text(half, at(r, -66.0, 13.0, 120.0), TextStyle { size: 13.0, weight: 600, align: Align::Center, color: l.c.dim, wrap: false });
    }
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    let r = round(all, l.small);
    let (c, f, lit) = (l.c, r.w / 2.0 / R, t.second() as usize);
    if !l.small {
        corners(p, all, l);
        sun(p, r, l);
        half(p, r, l);
    }
    for i in (0..60).step_by(if l.small { 3 } else { 1 }) {
        tick(p, r, i, if l.small { 2.2 } else { 1.0 }, if i <= lit { l.hand } else { c.text.alpha(FAINT) });
    }
    let [a, b, m, n] = t.digits(l.h24);
    let hours = if a == 0 && !l.h24 { b.to_string() } else { format!("{a}{b}") };
    let size = if l.small { SIZE * 1.04 } else { SIZE };
    let style = |size: f32, color| TextStyle { size: size * f, weight: 600, align: Align::Center, color, wrap: false };
    let time = |s: &str, x: f32, w: f32| p.text_lit(s, at(r, DIGITS, size, w).offset(x * f, 0.0), style(size, c.text), c.text.mix(c.solid, 0.16));
    if l.small {
        return p.text(&format!("{hours}:{m}{n}"), at(r, 0.0, size, 2.4 * R), style(size, c.text));
    }
    let wide = p.measure("0", size * f, 600) / f - TIGHT;
    let shift = if hours.len() == 1 { -wide / 2.0 } else { 0.0 };
    for (i, d) in [a, b, m, n].into_iter().enumerate() {
        if i > 0 || hours.len() == 2 {
            time(&d.to_string(), (i as f32 - 1.5) * wide + if i > 1 { COLON / 2.0 } else { -COLON / 2.0 } + shift, wide + 24.0);
        }
    }
    time(":", shift, 60.0);
    p.text(&format!("{lit:02}"), at(r, SECS, SMALL, 90.0), style(SMALL, l.hand));
}
/// Half a circle of light, its edge at the top and soft: whatever it stands behind comes to light as the edge goes over it.
fn lit(p: &Painter, r: Rect, col: Color) {
    const STEP: f32 = 0.5;
    let (f, soft) = (r.w / 2.0 / R, COMES * 6.0);
    // A little more than half, or it would cut the first line of each half in two.
    for i in 0..=(184.0 / STEP) as usize {
        let back = i as f32 * STEP;
        let (sin, cos) = (-back).to_radians().sin_cos();
        let at = |d: f32| (r.cx() + sin * d * f, r.cy() - cos * d * f);
        // Lines this close lie on each other, so while they are faint each is fainter still.
        let a = (back / soft).min(1.0);
        p.line(at(R - LONG - 4.0), at(R + 1.0), 1.8 * f, col.alpha(col.a * a * a));
    }
}
pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let r = round(all, false);
    let f = r.w / 2.0 / R;
    kit.layer(all, |p| {
        corners(p, all, l);
        sun(p, r, l);
        half(p, r, l);
        (0..60).for_each(|i| tick(p, r, i, 1.0, l.c.text.alpha(FAINT)));
    })?;
    // Two halves of the ring, and behind each half a circle of light that turns in from the other side: together they are lit
    // from the top to the hand, for the price of two pictures instead of sixty.
    let white = l.hand.alpha(1.0);
    // Without movement a line is there as soon as its second is.
    let seconds = &format!("([s] + [so] + [still] * {COMES})");
    for (from, turns) in [(0, format!("Clamp({seconds} * 6, 0, 180)")), (30, format!("Clamp({seconds} * 6, 180, 360)"))] {
        let (half, turn) = kit.through(r, |p| (from..from + 30).for_each(|i| tick(p, r, i, 1.0, white)), |p| lit(p, r, l.hand))?;
        kit.follow(&turn, h!("RotationAngleInDegrees"), &turns)?;
        if from > 0 {
            // At half past it would be a sliver of light on the first line of its half.
            kit.follow(&half, h!("Opacity"), &format!("{seconds} > 29.99 ? 1 : 0"))?;
        }
    }
    // The one for the second that has just begun flares up a little.
    let wide = r.inset(-14.0 * f, -14.0 * f);
    let new = kit.layer(wide, |p| {
        let y = r.cy() - (R - LONG / 2.0) * f;
        p.glow(r.cx(), y, 21.0 * f, &[(0.0, l.hand.alpha(0.5)), (0.4, l.hand.alpha(0.16)), (1.0, l.hand.alpha(0.0))]);
    })?;
    new.SetCenterPoint(Vector3 { X: wide.w * k / 2.0, Y: wide.h * k / 2.0, Z: 0.0 })?;
    kit.follow(&new, h!("RotationAngleInDegrees"), &format!("Floor({seconds} + 0.0001) * 6"))?;
    kit.follow(&new, h!("Opacity"), "[still] > 0.5 ? 0.35 : 0.25 + 0.75 * Pow(1 - ([s] - [S]), 3)")?;
    // Those of the minute before go out together, unless it is only just filling.
    let old = kit.layer(r, |p| (0..60).for_each(|i| tick(p, r, i, 1.0, l.hand)))?;
    kit.follow(&old, h!("Opacity"), &format!("Abs([so]) < 0.01 && [still] < 0.5 ? Pow(Clamp(1 - [s] / {GOES}, 0, 1), 2) : 0"))?;

    let shades = (l.c.text, l.c.text.mix(l.c.solid, 0.16));
    let digits = Digits::new(kit, SIZE * f, 600, shades, TIGHT * f)?;
    let time = kit.c().CreateContainerVisual()?;
    time.SetSize(Vector2 { X: kit.w * k, Y: kit.h * k })?;
    let colon = (COLON * f * k).round();
    let left = (r.cx() * k - colon / 2.0 - 2.0 * digits.wide).round();
    let top = ((r.cy() + DIGITS * f) * k - digits.high / 2.0).round();
    let hours = if l.h24 { HOURS } else { HOURS_12 };
    for (i, p) in hours.into_iter().chain(MINUTES).enumerate() {
        let x = left + i as f32 * digits.wide + if i > 1 { colon } else { 0.0 };
        time.Children()?.InsertAtTop(&digits.place(kit, x, top, p, i == 0 && !l.h24)?)?;
    }
    kit.show(&time)?;
    let q = at(r, DIGITS, SIZE, 60.0);
    let dots = kit.layer(q, |p| p.text_lit(":", q, TextStyle { size: SIZE * f, weight: 600, align: Align::Center, color: shades.0, wrap: false }, shades.1))?;
    if !l.h24 {
        // Without the first digit the rest stands in the middle.
        let shift = format!("(({}) == 0 ? -{} : 0)", HOURS_12[0].now, (digits.wide / 2.0).round());
        kit.follow(&time, h!("Offset.X"), &shift)?;
        let at = dots.Offset()?.X;
        kit.follow(&dots, h!("Offset.X"), &format!("{at} + {shift}"))?;
    }
    let small = Digits::new(kit, SMALL * f, 600, (l.hand, l.hand), 0.0)?;
    for (i, p) in SECONDS.into_iter().enumerate() {
        let x = (r.cx() * k + (i as f32 - 1.0) * small.wide).round();
        kit.show(&small.place(kit, x, ((r.cy() + SECS * f) * k - small.high / 2.0).round(), p, false)?)?;
    }
    Ok(())
}
