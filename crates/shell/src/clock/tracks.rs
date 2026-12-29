// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Les pistes: three tracks around the time. A light runs on the outer one and leaves a trail, once around in a minute; the
//! minutes and the hours fill the other two, piece by piece, brightest where they are now.
use super::strip::{Digits, Line, Place};
use super::{px, Kit, Look, Says};
use smooth_compose::track::Track;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::moment::Moment;
use smooth_core::{i18n, rect, spoken, Rect};
use std::f32::consts::{PI, TAU};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// How far the tracks are from the edge, and how round they are.
const TRACKS: [(f32, f32); 3] = [(13.0, 28.0), (28.0, 17.0), (42.0, 8.0)];
const WIDE: f32 = 6.5;
/// How long the trail is, in laps, and how thick at its ends.
const TRAIL: f32 = 0.34;
const THICK: (f32, f32) = (0.8, 4.4);
/// The trail is so many strokes on each other. They all begin at the head, and each adds as little as the others.
const STROKES: usize = 22;
/// How far the light around the head reaches.
const LIGHT: f32 = 30.0;
/// The pieces of a track.
struct Pieces {
    count: usize,
    gap: f32,
    /// Each is uncovered in so many steps, so the light goes around a bend as well.
    parts: usize,
    /// So bright is what was filled long ago, and what was filled in the last `reach` pieces is brighter.
    least: f32,
    reach: f32,
}
const MINUTE: Pieces = Pieces { count: 60, gap: 3.4, parts: 1, least: 0.55, reach: 40.0 };
const HOUR: Pieces = Pieces { count: 12, gap: 4.4, parts: 4, least: 0.6, reach: 7.0 };
impl Pieces {
    fn bright(&self, ago: f32) -> f32 {
        self.least + (1.0 - self.least) * (1.0 - ago / self.reach).clamp(0.0, 1.0).powi(2)
    }
}
/// How long the light of a new lap stays, and what was full takes to go out, in seconds.
const FLASH: f32 = 1.6;
const GOES: f32 = 0.9;
/// Where the date, the digits and the seconds are, above and below the middle.
const DATE: f32 = -56.0;
const LINE: Line = Line { y: -2.0, size: 82.0, tight: 2.0, apart: 13.0 };
const SECS: f32 = 55.0;

/// All three fill from the top.
pub fn behind(_: &Says, t: Moment) -> [f32; 3] {
    let [s, m, h] = t.rounds();
    [s, m, h % 43200.0]
}

/// One of the tracks, to be painted.
struct Lap {
    r: Rect,
    q: f32,
    long: f32,
}
impl Lap {
    fn new(all: Rect, i: usize, f: f32) -> Lap {
        let (r, q) = (all.inset(TRACKS[i].0 * f, TRACKS[i].0 * f), TRACKS[i].1 * f);
        Lap { r, q, long: 2.0 * (r.w + r.h) - 8.0 * q + TAU * q }
    }
    /// The point so many laps from the middle at the top.
    fn at(&self, lap: f32) -> (f32, f32) {
        let (r, q, mut d) = (self.r, self.q, lap.rem_euclid(1.0) * self.long);
        let (wide, high, bend) = (r.w - 2.0 * q, r.h - 2.0 * q, q * PI / 2.0);
        let turn = |x: f32, y: f32, from: f32, d: f32| (x + (from + d / q).cos() * q, y + (from + d / q).sin() * q);
        let (left, right, top, low) = (r.x + q, r.right() - q, r.y + q, r.bottom() - q);
        for (i, len) in [wide / 2.0, bend, high, bend, wide, bend, high, bend].into_iter().enumerate() {
            if d < len {
                return match i {
                    0 => (r.cx() + d, r.y),
                    1 => turn(right, top, -PI / 2.0, d),
                    2 => (r.right(), top + d),
                    3 => turn(right, low, 0.0, d),
                    4 => (right - d, r.bottom()),
                    5 => turn(left, low, PI / 2.0, d),
                    6 => (r.x, low - d),
                    _ => turn(left, top, PI, d),
                };
            }
            d -= len;
        }
        (left + d, r.y)
    }
    /// One part of one of its pieces.
    fn piece_of(&self, is: &Pieces, i: usize) -> Vec<(f32, f32)> {
        let (whole, part, gap) = ((i / is.parts) as f32, (i % is.parts) as f32, is.gap / self.long * is.count as f32);
        let at = |part: f32| (whole + gap / 2.0 + part / is.parts as f32 * (1.0 - gap)) / is.count as f32;
        self.piece(at(part), at(part + 1.0))
    }
    fn piece(&self, from: f32, to: f32) -> Vec<(f32, f32)> {
        let n = ((to - from) * self.long / 2.0).ceil().max(1.0) as usize;
        (0..=n).map(|i| self.at(from + (to - from) * i as f32 / n as f32)).collect()
    }
}
/// What does not move: points for the seconds, and the pieces before they are filled.
fn ground(p: &Painter, all: Rect, l: &Look, f: f32) {
    let faint = |a: f32| l.c.text.alpha(a);
    let [a, b, c] = [0, 1, 2].map(|i| Lap::new(all, i, f));
    for i in 0..60 {
        let (x, y) = a.at(i as f32 / 60.0);
        let five = i % 5 == 0;
        p.circle(x, y, if five { 1.7 } else { 1.0 }, faint(if five { 0.34 } else { 0.16 }));
    }
    for (lap, is) in [(b, MINUTE), (c, HOUR)] {
        let (n, g) = (is.count, is.gap / 2.0 / lap.long);
        (0..n).for_each(|i| p.trace(&lap.piece(i as f32 / n as f32 + g, (i + 1) as f32 / n as f32 - g), WIDE * f, false, faint(0.085)));
    }
}
fn middle(all: Rect, y: f32, size: f32) -> Rect {
    rect(all.x, all.cy() + y - size, all.w, size * 2.0)
}
fn date(p: &Painter, all: Rect, l: &Look) {
    let s = match &l.says.half {
        Some(half) => format!("{}  ·  {half}", l.says.date),
        None => l.says.date.clone(),
    };
    p.text(&s, middle(all, DATE, 13.5), TextStyle { size: 13.5, weight: 500, align: Align::Center, color: l.c.dim, wrap: false });
}
/// "37 seconds", the number in the colour of the light.
fn seconds(p: &Painter, r: Rect, n: u64, l: &Look) {
    let (number, word) = spoken::count(i18n::language_code(), n);
    let style = |size, weight, color| TextStyle { size, weight, align: Align::Left, color, wrap: false };
    let (a, b) = (p.measure(&number, 17.0, 600), p.measure(&word, 13.5, 500));
    let x = r.cx() - (a + 5.0 + b) / 2.0;
    p.text(&number, rect(x, r.y, a + 4.0, r.h), style(17.0, 600, l.hand));
    p.text(&word, rect(x + a + 5.0, r.y + 1.0, b + 4.0, r.h), style(13.5, 500, l.c.dim));
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    let (c, f) = (l.c, if l.small { 0.2 } else { 1.0 });
    let [s, m, h] = t.rounds();
    let [a, b, d] = [0, 1, 2].map(|i| Lap::new(all, i, f));
    if l.small {
        // Only the shape of it: a trail, and one track.
        p.trace(&a.piece(0.0, 1.0), 1.4, false, c.text.alpha(0.12));
        p.trace(&a.piece(s / 60.0 - TRAIL, s / 60.0), 2.0, true, l.hand);
        for (lap, at, much) in [(&b, m / 3600.0, 0.85), (&d, h % 43200.0 / 43200.0, 0.5)] {
            p.trace(&lap.piece(0.0, 1.0), 1.8, false, c.text.alpha(0.1));
            p.trace(&lap.piece(0.0, at), 1.8, false, c.text.alpha(much));
        }
    } else {
        ground(p, all, l, f);
        for (lap, is, at, color) in [(&b, MINUTE, m / 60.0, c.text), (&d, HOUR, h % 43200.0 / 3600.0, c.dim)] {
            let (n, g) = (is.count, is.gap / 2.0 / lap.long);
            for i in 0..=at as usize {
                let (from, to) = (i as f32 / n as f32 + g, (i + 1) as f32 / n as f32 - g);
                let to = to.min(at / n as f32);
                if to > from {
                    p.trace(&lap.piece(from, to), WIDE, false, color.alpha(color.a * is.bright(at.floor() - i as f32)));
                }
            }
        }
        let head = s / 60.0;
        for i in 0..40 {
            let k = (i + 1) as f32 / 40.0;
            let from = head - TRAIL * (1.0 - i as f32 / 40.0);
            p.trace(&a.piece(from, from + TRAIL / 40.0), THICK.0 + (THICK.1 - THICK.0) * k, false, l.hand.alpha(k * k * 0.95));
        }
        let (x, y) = a.at(head);
        p.glow(x, y, 30.0, &[(0.0, l.hand.alpha(0.55)), (0.35, l.hand.alpha(0.16)), (1.0, l.hand.alpha(0.0))]);
        p.circle(x, y, 3.3, l.hand.mix(c.text, 0.75));
        date(p, all, l);
        seconds(p, middle(all, SECS, 14.0), t.second() as u64, l);
    }
    if !l.small {
        LINE.draw(p, all, l, t);
    }
}

/// A track that fills, a small picture for each piece. The number `name` says how many are full, and the last of those has been
/// uncovered as far as it goes. `out`: how much is still there of the lap before.
fn fills(kit: &mut Kit, lap: &Lap, is: &Pieces, name: &str, color: smooth_core::color::Color) -> Result<()> {
    let (k, c) = (kit.k(), kit.c().clone());
    let n = is.count * is.parts;
    let all: Vec<_> = (0..n).map(|i| lap.piece_of(is, i)).collect();
    let boxes: Vec<Rect> = all
        .iter()
        .map(|l| {
            let of = |f: fn(f32, f32) -> f32, by: fn(&(f32, f32)) -> f32| l.iter().map(by).reduce(f).unwrap_or_default();
            let (x, y) = (of(f32::min, |p| p.0) - WIDE / 2.0 - 0.5, of(f32::min, |p| p.1) - WIDE / 2.0 - 0.5);
            let (r, b) = (of(f32::max, |p| p.0) + WIDE / 2.0 + 0.5, of(f32::max, |p| p.1) + WIDE / 2.0 + 0.5);
            px(rect(x, y, r - x, b - y), k)
        })
        .collect();
    // All on one picture, one below the other.
    let wide = boxes.iter().map(|b| b.w).fold(0.0, f32::max);
    let high = boxes.iter().map(|b| b.h).fold(0.0, f32::max) + 1.0;
    let sheet = kit.sheet(wide / k, high * n as f32 / k, |p| {
        for (i, (l, b)) in all.iter().zip(&boxes).enumerate() {
            let line: Vec<_> = l.iter().map(|q| (q.0 - b.x / k, q.1 - b.y / k + i as f32 * high / k)).collect();
            p.trace(&line, WIDE, false, color);
        }
    })?;
    for (i, (l, r)) in all.iter().zip(&boxes).enumerate() {
        let v = c.CreateSpriteVisual()?;
        v.SetSize(Vector2 { X: r.w, Y: r.h })?;
        v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        let b = c.CreateSurfaceBrushWithSurface(&sheet)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetHorizontalAlignmentRatio(0.0)?;
        b.SetVerticalAlignmentRatio(0.0)?;
        b.SetOffset(Vector2 { X: 0.0, Y: -(i as f32 * high) })?;
        v.SetBrush(&b)?;
        // It is uncovered in the direction it goes.
        let (a, z) = (l[0], l[l.len() - 1]);
        let (dx, dy) = (z.0 - a.0, z.1 - a.1);
        let (side, far) = match dx.abs() > dy.abs() {
            true => (if dx > 0.0 { h!("RightInset") } else { h!("LeftInset") }, r.w),
            false => (if dy > 0.0 { h!("BottomInset") } else { h!("TopInset") }, r.h),
        };
        let cover = c.CreateInsetClip()?;
        kit.follow(&cover, side, &format!("{{{name}out}} > 0 ? 0 : {far} * (1 - Clamp({{{name}}} - {i}, 0, 1))"))?;
        v.SetClip(&cover)?;
        // Of whole pieces, those parts that belong together are as bright.
        let ago = format!("(Floor({{{name}}} / {}) - {})", is.parts, i / is.parts);
        let now = format!("({{{name}}} > {i} ? {} + {} * Pow(Clamp(1 - {ago} / {}, 0, 1), 2) : 0)", is.least, 1.0 - is.least, is.reach);
        kit.follow(&v, h!("Opacity"), &format!("Max({now}, {} * {{{name}out}})", is.least))?;
        kit.show(&v)?;
    }
    Ok(())
}
/// As bright as that, and without a size while it is dark: the compositor would go on drawing it, seen or not.
fn shines(kit: &Kit, v: &ShapeVisual, much: &str) -> Result<()> {
    kit.follow(v, h!("Opacity"), much)?;
    kit.follow(v, h!("Size.X"), &format!("({much}) > 0 ? {} : 0", kit.w * kit.k()))
}
fn shapes(kit: &Kit) -> Result<ShapeVisual> {
    let v = kit.c().CreateShapeVisual()?;
    v.SetSize(Vector2 { X: kit.w * kit.k(), Y: kit.h * kit.k() })?;
    Ok(v)
}
/// Where the end of the stroke is, as numbers: `x` and `y`, in pixels. Every line and every bend of the track adds what of it
/// has been gone.
fn head_at(kit: &Kit, lap: &Lap) -> Result<()> {
    let (r, k) = (lap.r, kit.k());
    let (q, w, h) = (lap.q * k, (r.w - 2.0 * lap.q) * k, (r.h - 2.0 * lap.q) * k);
    let bend = q * PI / 2.0;
    kit.number("d", &format!("Mod({{s}} + 1, 1) * {}", lap.long * k))?;
    let mut from = 0.0;
    for (i, len) in [w / 2.0, bend, h, bend, w, bend, h, bend, w / 2.0].into_iter().enumerate() {
        // Of a bend the angle.
        let by = if i % 2 == 1 { q } else { 1.0 };
        kit.number(&format!("g{i}"), &format!("Clamp({{d}} - {from}, 0, {len}) / {by}"))?;
        from += len;
    }
    kit.number("x", &format!("{} + {{g0}} + {q} * Sin({{g1}}) - {q} * (1 - Cos({{g3}})) - {{g4}} - {q} * Sin({{g5}}) + {q} * (1 - Cos({{g7}})) + {{g8}}", r.cx() * k))?;
    kit.number("y", &format!("{} + {q} * (1 - Cos({{g1}})) + {{g2}} + {q} * Sin({{g3}}) - {q} * (1 - Cos({{g5}})) - {{g6}} - {q} * Sin({{g7}})", r.y * k))
}
pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let gfx = kit.cx.gfx;
    kit.layer(all, |p| {
        ground(p, all, l, 1.0);
        date(p, all, l);
    })?;
    let lap = Lap::new(all, 0, 1.0);
    let outer = Track::new(gfx, (lap.r.x * k, lap.r.y * k, lap.r.w * k, lap.r.h * k), TRACKS[0].1 * k)?;
    // How many parts are full. Once a second is as often as anybody could see them grow. One that is full does not vanish as
    // the next lap begins.
    kit.number("m", "Floor(Clamp([m] + [mo], 0, 3600)) / 60")?;
    kit.number("h", "Floor(Clamp(Mod([h], 43200) + [ho], 0, 43200) / 12) / 75")?;
    for (i, is, name, since, color) in [(1, MINUTE, "m", "[m]", l.c.text), (2, HOUR, "h", "Mod([h], 43200)", l.c.dim)] {
        kit.number(&format!("{name}out"), &format!("[still] > 0.5 || Abs([{name}o]) > 0.01 ? 0 : Pow(Clamp(1 - {since} / {GOES}, 0, 1), 2)"))?;
        fills(kit, &Lap::new(all, i, 1.0), &is, name, color)?;
    }

    // Everything on the outer track hangs on where its head is.
    kit.number("s", "([s] + [so]) / 60")?;
    let on = |s: &smooth_compose::track::Stroke, long: f32| {
        s.piece.SetTrimStart(0.0)?;
        s.piece.SetTrimEnd(long)?;
        kit.follow(&s.piece, h!("TrimOffset"), &format!("Mod({{s}} - {long} + 1, 1)"))
    };
    let flash = shapes(kit)?;
    outer.stroke(&flash, 3.0 * k, l.hand, false)?;
    shines(kit, &flash, &format!("Abs([so]) < 0.01 && [still] < 0.5 ? 0.7 * Pow(Clamp(1 - [s] / {FLASH}, 0, 1), 2) : 0"))?;
    kit.show(&flash)?;
    let trail = shapes(kit)?;
    let mut was = 0.0;
    for i in 0..STROKES {
        let part = |i: usize| (i as f32 / STROKES as f32).sqrt();
        let at = part(i + 1);
        let much = at * at * 0.95;
        let s = outer.stroke(&trail, (THICK.0 + (THICK.1 - THICK.0) * at) * k, l.hand.alpha((much - was) / (1.0 - was)), false)?;
        was = much;
        on(&s, TRAIL * (1.0 - part(i)))?;
    }
    kit.show(&trail)?;
    // The head, and the light around it that beats with the seconds. They are painted, and go where the stroke ends.
    head_at(kit, &Lap::new(all, 0, 1.0))?;
    let point = |kit: &mut Kit, reach: f32, draw: &dyn Fn(&Painter, f32, f32)| -> Result<SpriteVisual> {
        // Around the corner of the box, and put there by its middle.
        let v = kit.layer(rect(0.0, 0.0, reach * 2.0, reach * 2.0), |p| draw(p, reach, reach))?;
        kit.follow(&v, h!("Offset"), &format!("Vector3({{x}} - {0}, {{y}} - {0}, 0)", reach * k))?;
        Ok(v)
    };
    let light = point(kit, LIGHT, &|p, x, y| p.glow(x, y, LIGHT, &[(0.0, l.hand.alpha(0.62)), (0.35, l.hand.alpha(0.17)), (1.0, l.hand.alpha(0.0))]))?;
    light.SetCenterPoint(Vector3 { X: LIGHT * k, Y: LIGHT * k, Z: 0.0 })?;
    kit.follow(&light, h!("Opacity"), "[still] > 0.5 ? 0.75 : 0.6 + 0.4 * Pow(1 - ([s] - [S]), 2)")?;
    kit.follow(&light, h!("Scale"), "[still] > 0.5 ? Vector3(1, 1, 1) : Vector3(1, 1, 1) * (0.85 + 0.15 * Pow(1 - ([s] - [S]), 2))")?;
    point(kit, 5.0, &|p, x, y| p.circle(x, y, 3.3, l.hand.mix(l.c.text, 0.75)))?;

    LINE.build(kit)?;
    // The seconds with their word, all sixty on one picture.
    let (wide, high) = ((200.0 * k).round(), (26.0 * k).round());
    let sheet = kit.sheet(wide / k, high * 60.0 / k, |p| (0..60).for_each(|n| seconds(p, rect(0.0, n as f32 * high / k, wide / k, high / k), n, l)))?;
    let words = Digits { sheet, wide, high, much: "1".into() };
    let place = Place { now: "[S]", before: "Mod([S] + 59, 60)", since: "([s] - [S])" };
    kit.show(&words.place(kit, (all.cx() * k - wide / 2.0).round(), ((all.cy() + SECS) * k - high / 2.0).round(), place, false)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_lap_begins_at_the_top_and_goes_around_evenly() {
        let lap = Lap::new(rect(0.0, 0.0, 365.0, 318.0), 0, 1.0);
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1) < 0.05;
        assert!(near(lap.at(0.0), (182.5, 13.0)) && near(lap.at(0.5), (182.5, 305.0)) && near(lap.at(0.99999), (182.5, 13.0)));
        let step = lap.long / 1000.0;
        for i in 0..1000 {
            let (a, b) = (lap.at(i as f32 / 1000.0), lap.at((i + 1) as f32 / 1000.0));
            let d = (a.0 - b.0).hypot(a.1 - b.1);
            assert!((d - step).abs() < 0.05, "{i}: {d} and not {step}");
        }
    }
    #[test]
    fn what_was_filled_last_is_the_brightest() {
        assert_eq!((MINUTE.bright(0.0), MINUTE.bright(59.0)), (1.0, 0.55));
        assert!((0..59).all(|i| MINUTE.bright(i as f32) >= MINUTE.bright(i as f32 + 1.0)));
    }
}
