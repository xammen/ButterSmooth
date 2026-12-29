// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Le grand disque: the edge of a large disc that turns under a needle that stands still, as on an old radio. The outer scale
//! has the seconds, the inner one the minutes, and what comes under the needle grows and lights up.
use super::round::{at, fan};
use super::strip::Line;
use super::{Kit, Look, Says};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::moment::Moment;
use smooth_core::{rect, Rect};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// Where the outer scale begins, and how far its middle is below the edge of the box.
const R: f32 = 318.0;
const LOW: f32 = R + 20.0;
/// The disc: its rim, the step between the two scales, and where it ends below.
const RIM: f32 = R + 9.0;
const STEP: f32 = R - 54.0;
const FOOT: f32 = R - 118.0;
/// So far to each side a scale can be seen, in radians, and so much of it is made.
const SEEN: f32 = 0.6;
const LINE: Line = Line { y: 47.0, size: 118.0, tight: 3.0, apart: 20.0 };
const DATE: f32 = 285.0;
/// From here on the disc goes over into the panel, so nothing is cut off where the month begins.
const ENDS: f32 = 0.72;
/// The needle, from the edge down.
const NEEDLE: (f32, f32) = (6.0, 112.0);
/// How long the light of a new minute stays, in seconds.
const FLASH: f32 = 1.8;
/// How much larger a number is under the needle, and how near it has to be for that.
const GROWS: f32 = 0.32;
const NEAR: f32 = 0.055;

/// A scale with sixty of something around it, a number at every fifth.
struct Scale {
    r: f32,
    /// Lines for one of them.
    sub: usize,
    long: f32,
    size: f32,
    /// How near the needle a line lights up, by how much it grows, and how bright the three kinds of lines are otherwise.
    near: f32,
    more: f32,
    light: [f32; 3],
    numbers: f32,
}
const SECONDS: Scale = Scale { r: R, sub: 5, long: 15.0, size: 14.0, near: 0.02, more: 5.0, light: [1.0, 0.62, 0.26], numbers: 0.72 };
const MINUTES: Scale = Scale { r: R - 61.0, sub: 2, long: 10.0, size: 11.5, near: 0.016, more: 3.0, light: [0.85, 0.42, 0.18], numbers: 0.7 };
impl Scale {
    /// How long, how thick and how bright line `i` is.
    fn line(&self, i: usize) -> (f32, f32, f32) {
        match (i.is_multiple_of(5 * self.sub), i.is_multiple_of(self.sub)) {
            (true, _) => (self.long, 2.4, self.light[0]),
            (_, true) => (self.long * 0.68, 1.5, self.light[1]),
            _ => (self.long * 0.36, 1.0, self.light[2]),
        }
    }
    /// How far from the middle its numbers are.
    fn numbers_at(&self) -> f32 {
        self.r - self.long - self.size * 0.95 - 1.0
    }
    fn colors(&self, l: &Look) -> (Color, Color) {
        if self.sub == 5 {
            (l.c.text, l.hand.mix(l.c.text, 0.15))
        } else {
            (l.c.text.mix(l.c.dim, 0.7).alpha(1.0), l.c.text)
        }
    }
}
/// How far a scale has faded towards its ends.
fn fade(a: f32) -> f32 {
    (1.0 - (a / SEEN).powi(2)).max(0.0)
}
/// 1 at the needle, and soon nothing beside it.
fn near(a: f32, within: f32) -> f32 {
    (-(a / within).powi(2)).exp()
}

/// The disc turns forward into the time.
pub fn behind(_: &Says, _: Moment) -> [f32; 3] {
    [24.0, 720.0, 0.0]
}

fn middle(all: Rect) -> (f32, f32) {
    (all.cx(), all.y + LOW)
}
/// How bright the metal is at so many degrees from the needle.
const SHEEN: [(f32, f32); 8] = [(-60.0, 0.0), (-30.0, 0.0), (-13.8, 0.05), (-4.8, 0.015), (0.0, 0.13), (5.0, 0.015), (13.2, 0.055), (29.4, 0.0)];
fn sheen(a: f32) -> f32 {
    let a = a.to_degrees();
    SHEEN.windows(2).find(|w| a <= w[1].0).map_or(0.0, |w| w[0].1 + (w[1].1 - w[0].1) * ((a - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0))
}
/// What the disc is made of. It stands still, as light on metal does while it turns.
fn plate(p: &Painter, all: Rect, l: &Look) {
    let (m, dark) = (middle(all), l.c.dark);
    let of = |r: f32| r / RIM;
    let body = |a: f32| if dark { Color::WHITE.alpha(a) } else { l.c.text.alpha(a * 0.75) };
    p.glow(m.0, m.1, RIM, &[(of(FOOT), body(0.0)), (of(STEP) - 0.004, body(0.032)), (of(STEP), body(0.006)), (of(STEP) + 0.012, body(0.058)), (1.0, body(0.094))]);
    fan(p, m, (FOOT, RIM), (-0.56, 0.56), 160, |a| Color::WHITE.alpha(sheen(a) * if dark { 1.0 } else { 4.0 }));
    let end = ((all.w / 2.0 + 4.0) / STEP).min(1.0).asin();
    for (r, much) in [(RIM, 0.34), (STEP, 0.16)] {
        let light = |a: f32| (1.0 - (at(m, a, r).0 - m.0).abs() / (all.w / 2.0)).max(0.0) * much;
        fan(p, m, (r - 0.5, r + 0.5), (-end, end), 90, |a| l.c.text.alpha(light(a) * if dark { 1.0 } else { 0.6 }));
    }
}
fn needle(p: &Painter, all: Rect, l: &Look) {
    let (x, (top, end)) = (all.cx(), NEEDLE);
    let hot = l.hand.mix(l.c.text, if l.c.dark { 0.3 } else { 0.0 });
    let fades = |c: Color, a: f32| [(0.0, c.alpha(a)), (0.5, c.alpha(a * 0.9)), (1.0, c.alpha(0.0))];
    for (wide, a) in [(14.0, 0.035), (10.0, 0.05), (7.0, 0.08), (4.6, 0.13)] {
        p.line_fading((x, all.y + top), (x, all.y + end), wide, &fades(l.hand, a));
    }
    p.line_fading((x, all.y + top), (x, all.y + end), 2.2, &[(0.0, hot), (0.5, l.hand), (1.0, l.hand.alpha(0.0))]);
    p.area_of(&[(x - 6.5, all.y), (x + 6.5, all.y), (x, all.y + 10.0)], hot);
}
/// The light the needle throws on the disc.
fn light(p: &Painter, all: Rect, l: &Look, much: f32) {
    p.glow(all.cx(), all.y + 24.0, 120.0, &[(0.0, l.hand.alpha(much)), (0.4, l.hand.alpha(much * 0.42)), (1.0, l.hand.alpha(0.0))]);
}
fn date(p: &Painter, all: Rect, l: &Look) {
    let day = match &l.says.half {
        Some(half) => format!("{}  ·  {half}", l.says.date),
        None => l.says.date.clone(),
    };
    let long = format!("{day}  ·  {} {}", l.says.week.0.to_lowercase(), l.says.week.1);
    let s = if p.measure(&long, 14.0, 500) < all.w - 40.0 { long } else { day };
    // Under a clock that is less high the month begins sooner.
    let y = DATE.min(all.h - 16.0);
    if y < LINE.y + all.h / 2.0 + LINE.size * 0.4 {
        return;
    }
    p.text(&s, rect(all.x, all.y + y - 12.0, all.w, 24.0), TextStyle { size: 14.0, weight: 500, align: Align::Center, color: l.c.dim, wrap: false });
}
fn number(p: &Painter, r: Rect, n: usize, size: f32, color: Color) {
    p.text(&format!("{n:02}"), r, TextStyle { size, weight: 600, align: Align::Center, color, wrap: false });
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    let [s, m, _] = t.rounds();
    if l.small {
        // Only the shape of it: the edge, its lines, and the needle.
        let (r, turn) = (all.w * 0.72, s / 60.0 * std::f32::consts::TAU);
        let mid = (all.cx(), all.y + all.h * 0.12 + r);
        fan(p, mid, (r - 1.0, r), (-0.76, 0.76), 40, |a| l.c.text.alpha(0.3 * (1.0 - (a / 0.76).abs())));
        for i in 0..60 {
            let a = (i as f32 / 60.0 * std::f32::consts::TAU - turn + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            if fade(a) > 0.0 {
                let long = all.h * if i % 5 == 0 { 0.13 } else { 0.07 };
                p.line(at(mid, a, r - 4.0), at(mid, a, r - 4.0 - long), 1.6, l.c.text.alpha(fade(a) * 0.55));
            }
        }
        p.line((all.cx(), all.y + 2.0), (all.cx(), all.y + all.h * 0.36), 2.2, l.hand);
        let [a, b, m, n] = t.digits(l.h24);
        let hours = if a == 0 && !l.h24 { b.to_string() } else { format!("{a}{b}") };
        let style = TextStyle { size: all.h * 0.36, weight: 650, align: Align::Center, color: l.c.text, wrap: false };
        return p.text(&format!("{hours} {m}{n}"), rect(all.x - 20.0, all.y + all.h * 0.48, all.w + 40.0, all.h * 0.44), style);
    }
    p.ending(all, ENDS, |p| {
        plate(p, all, l);
        light(p, all, l, 0.17);
    });
    let mid = middle(all);
    for (is, value) in [(SECONDS, s), (MINUTES, m / 60.0)] {
        let (plain, hot) = is.colors(l);
        for i in 0..60 * is.sub {
            let from = i as f32 / is.sub as f32 - value;
            let a = ((from + 30.0).rem_euclid(60.0) - 30.0) * 6f32.to_radians();
            if fade(a) <= 0.0 {
                continue;
            }
            let ((long, wide, much), n) = (is.line(i), near(a, is.near));
            p.line(at(mid, a, is.r), at(mid, a, is.r - long - n * is.more), wide, plain.mix(hot, n).alpha(fade(a) * (much + (1.0 - much) * n)));
            if i % (5 * is.sub) == 0 {
                let (z, (x, y)) = (near(a, NEAR), at(mid, a, is.numbers_at()));
                let r = rect(x - 30.0, y - 15.0, 60.0, 30.0);
                p.leaning(r, a.to_degrees(), |p| number(p, p.area(), i / is.sub, is.size * (1.0 + GROWS * z), plain.alpha(fade(a) * (is.numbers + (1.0 - is.numbers) * z))));
            }
        }
    }
    needle(p, all, l);
    LINE.draw(p, all, l, t);
    date(p, all, l);
}

/// The lines of a scale, which turn, seen in a light that stands still. Every fifth of sixty looks like the one before, so
/// a piece of the scale is enough, and it begins again whenever it has gone so far.
fn lines(kit: &mut Kit, is: &Scale, value: &str, hot: bool) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let c = kit.c().clone();
    let (m, five) = (middle(all), 30f32.to_radians());
    let reach = if hot { is.near * 2.6 } else { SEEN };
    // What can be seen of it, and as much more as goes by until it begins again.
    let half = (reach.sin() * is.r + 2.0).ceil();
    let top = (m.1 - is.r - 2.0).floor();
    let seen = rect((m.0 - half).floor(), top, half * 2.0 + 1.0, (m.1 - reach.cos() * (is.r - is.long - is.more) - top + 2.0).ceil());
    let seen = rect(seen.x, seen.y, (seen.w * k).ceil() / k, (seen.h * k).ceil() / k);
    let far = reach + five;
    let whole = rect(seen.x, seen.y, m.0 + far.sin() * is.r + 2.0 - seen.x, m.1 - far.cos() * (is.r - is.long - is.more) + 2.0 - seen.y);
    let from = |r: Rect| rect(-r.x, -r.y, all.w, all.h);
    let sheet = kit.sheet(whole.w, whole.h, |p| {
        p.inner(from(whole), |p| {
            let first = -(reach / 6f32.to_radians() * is.sub as f32).ceil() as i32 - 1;
            for i in first..=(far / 6f32.to_radians() * is.sub as f32).ceil() as i32 {
                let ((long, wide, much), a) = (is.line(i.rem_euclid(5 * is.sub as i32) as usize), i as f32 / is.sub as f32 * 6f32.to_radians());
                let (long, much) = if hot { (long + is.more, 1.0) } else { (long, much) };
                p.line(at(m, a, is.r), at(m, a, is.r - long), wide, Color::WHITE.alpha(much));
            }
        })
    })?;
    let (plain, bright) = is.colors(l);
    let light = kit.sheet(seen.w, seen.h, |p| {
        p.inner(from(seen), |p| {
            let far = (is.r - is.long - is.more - 3.0, is.r + 3.0);
            fan(p, m, far, (-reach, reach), if hot { 40 } else { 90 }, |a| if hot { bright.alpha(near(a, is.near)) } else { plain.alpha(fade(a)) });
        })
    })?;
    let brush = |s: &CompositionDrawingSurface| -> Result<CompositionSurfaceBrush> {
        let b = c.CreateSurfaceBrushWithSurface(s)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetHorizontalAlignmentRatio(0.0)?;
        b.SetVerticalAlignmentRatio(0.0)?;
        Ok(b)
    };
    let mask = brush(&sheet)?;
    mask.SetCenterPoint(Vector2 { X: (m.0 - seen.x) * k, Y: (m.1 - seen.y) * k })?;
    kit.follow(&mask, h!("RotationAngleInDegrees"), &format!("-6 * Mod({{{value}}}, 5)"))?;
    let both = c.CreateMaskBrush()?;
    both.SetMask(&mask)?;
    both.SetSource(&brush(&light)?)?;
    let v = c.CreateSpriteVisual()?;
    v.SetSize(Vector2 { X: seen.w * k, Y: seen.h * k })?;
    v.SetOffset(Vector3 { X: seen.x * k, Y: seen.y * k, Z: 0.0 })?;
    v.SetBrush(&both)?;
    kit.show(&v)
}
/// The numbers of a scale. There are never more than four to be seen, so there are four, and each says what comes by.
fn numbers(kit: &mut Kit, is: &Scale, value: &str) -> Result<()> {
    let (l, k, c) = (kit.look, kit.k(), kit.c().clone());
    let m = middle(rect(0.0, 0.0, kit.w, kit.h));
    let plain = is.colors(l).0;
    // Painted as large as they get.
    let size = is.size * (1.0 + GROWS);
    let (wide, high) = ((size * 2.0 * k).round(), (size * 1.4 * k).round());
    let sheet = kit.sheet(wide / k, high * 12.0 / k, |p| (0..12).for_each(|i| number(p, rect(0.0, i as f32 * high / k, wide / k, high / k), i * 5, size, plain)))?;
    for j in -1..=2 {
        let v = c.CreateSpriteVisual()?;
        v.SetSize(Vector2 { X: wide, Y: high })?;
        let b = c.CreateSurfaceBrushWithSurface(&sheet)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetHorizontalAlignmentRatio(0.0)?;
        b.SetVerticalAlignmentRatio(0.0)?;
        kit.follow(&b, h!("Offset.Y"), &format!("-{high} * Mod(Floor({{{value}}} / 5) + {}, 12)", j + 12))?;
        v.SetBrush(&b)?;
        // How far it is from the needle, in radians.
        let (a, z) = (format!("{value}a{}", j + 1), format!("{value}z{}", j + 1));
        kit.number(&a, &format!("((Floor({{{value}}} / 5) + {j}) * 5 - {{{value}}}) * {}", 6f32.to_radians()))?;
        kit.number(&z, &format!("Pow(2.71828, -{{{a}}} * {{{a}}} / {})", NEAR * NEAR))?;
        v.SetCenterPoint(Vector3 { X: wide / 2.0, Y: high / 2.0, Z: 0.0 })?;
        kit.follow(&v, h!("RotationAngle"), &format!("{{{a}}}"))?;
        kit.follow(&v, h!("Scale"), &format!("Vector3(1, 1, 1) * ((1 + {GROWS} * {{{z}}}) / {})", 1.0 + GROWS))?;
        let far = is.numbers_at() * k;
        kit.follow(&v, h!("Offset"), &format!("Vector3({} + Sin({{{a}}}) * {far}, {} - Cos({{{a}}}) * {far}, 0)", m.0 * k - wide / 2.0, m.1 * k - high / 2.0))?;
        kit.follow(&v, h!("Opacity"), &format!("Max(1 - {{{a}}} * {{{a}}} / {}, 0) * ({} + {} * {{{z}}})", SEEN * SEEN, is.numbers, 1.0 - is.numbers))?;
        kit.show(&v)?;
    }
    Ok(())
}
pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, all) = (kit.look, rect(0.0, 0.0, kit.w, kit.h));
    kit.layer(all, |p| {
        p.ending(all, ENDS, |p| plate(p, all, l));
        date(p, all, l);
    })?;
    // It beats with the seconds, and a new minute lights up all of the disc around the needle.
    let round = rect((all.cx() - 121.0).floor(), 0.0, 243.0, 146.0);
    let glow = kit.layer(round, |p| light(p, all, l, 0.4))?;
    kit.follow(&glow, h!("Opacity"), &format!("[still] > 0.5 ? 0.42 : 0.36 + 0.14 * Pow(1 - ([s] - [S]), 2) + (Abs([so]) < 0.01 ? 0.5 * Pow(Clamp(1 - [s] / {FLASH}, 0, 1), 2) : 0)"))?;
    // Both are never below nought, wherever the opening begins.
    kit.number("vs", "Mod([s] + [so] + 120, 60)")?;
    kit.number("vm", "Mod(([m] + [mo]) / 60 + 120, 60)")?;
    for (is, value) in [(SECONDS, "vs"), (MINUTES, "vm")] {
        lines(kit, &is, value, false)?;
        lines(kit, &is, value, true)?;
        numbers(kit, &is, value)?;
    }
    kit.layer(rect((all.cx() - 12.0).floor(), 0.0, 25.0, NEEDLE.1 + 8.0), |p| needle(p, all, l))?;
    LINE.build(kit)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_more_than_four_numbers_are_seen_at_once() {
        for i in 0..600 {
            let v = i as f32 / 10.0;
            let seen: Vec<_> = (-12..=24).filter(|n| fade((*n as f32 * 5.0 - v) * 6f32.to_radians()) > 0.0).collect();
            let first = (v / 5.0).floor() as i32 - 1;
            assert!(seen.iter().all(|n| (first..=first + 3).contains(n)), "at {v}: {seen:?}");
        }
    }
    #[test]
    fn a_scale_looks_the_same_five_further_on() {
        for is in [SECONDS, MINUTES] {
            assert!((0..60 * is.sub).all(|i| is.line(i) == is.line((i + 5 * is.sub) % (60 * is.sub))));
        }
    }
    #[test]
    fn the_metal_shines_where_the_light_falls() {
        assert_eq!((sheen(-1.0), sheen(0.0), sheen(1.0)), (0.0, 0.13, 0.0));
        assert!(sheen(0.05) < 0.13 && sheen(0.05) > 0.015);
    }
}
