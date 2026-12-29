// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! La course du soleil: the sky as it is now, with the sun on its way from where it rose to where it sets, or the moon on its way
//! through the night. A ring around it is the minute. Point at another hour on the way and the sky is as it is then.
//!
//! Nothing is asked of the network and nobody is asked where they are, see `core/sun.rs`. The sky of every hour is one
//! small picture, a column each, of which one column is seen at a time as wide as the panel; so it changes without being painted.
use super::round::{arc, fan};
use super::strip::{Digits, Line, Place, SECONDS};
use super::{into, Kit, Look, Says};
use smooth_compose::glass::ui_color;
use smooth_compose::{Align, Bitmap, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::moment::Moment;
use smooth_core::sun::{altitude, Course};
use smooth_core::{rect, Rect};
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What the face has to know besides the time.
#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    pub place: smooth_core::sun::Place,
    pub is: Course,
    /// When this way began, in seconds of the day as the clock on the wall counts them now.
    pub from: f32,
    /// How old the moon is, from new to new.
    pub moon: f32,
    /// When it began and when it ends, to be read.
    pub ends: Option<(String, String)>,
    /// How long it still lasts.
    pub left: String,
}
impl Sky {
    fn long(&self) -> f32 {
        (self.is.to - self.is.from) as f32
    }
    /// How far it is, from 0 to 1.
    fn at(&self, t: Moment) -> f32 {
        ((t.rounds()[2] - self.from).rem_euclid(86400.0) / self.long()).min(1.0)
    }
    /// How high the sun is there, in degrees.
    fn high(&self, u: f32) -> f32 {
        altitude(self.place, self.is.from as f64 + (self.long() * u) as f64) as f32
    }
    /// For the small picture in the settings: a morning in spring.
    fn some() -> Sky {
        let from = 1_776_750_000;
        Sky { place: (48.86, 2.35), is: Course { up: true, from, to: from + 50400, whole: false }, from: 23000.0, moon: 0.3, ends: None, left: String::new() }
    }
}

/// Where everything is. It is made for a box this high, and in a lower one all of it is smaller.
const HIGH: f32 = 318.0;
struct Room {
    f: f32,
    /// The middle of the half circle, on the horizon, and how large it is.
    x: f32,
    y: f32,
    r: f32,
}
impl Room {
    fn new(all: Rect) -> Room {
        let f = (all.h / HIGH).min(1.0);
        Room { f, x: all.cx(), y: all.y + 252.0 * f, r: (152.0 * f).min(all.w / 2.0 - 22.0) }
    }
    fn at(&self, u: f32) -> (f32, f32) {
        (self.x - (u * PI).cos() * self.r, self.y - (u * PI).sin() * self.r)
    }
    /// The large digits, in the middle of the circle.
    fn line(&self, all: Rect) -> Line {
        let y = if self.roomy() { 182.0 } else { 196.0 };
        Line { y: all.y + y * self.f - all.cy(), size: 64.0 * if self.roomy() { self.f } else { self.f * 1.3 }, tight: 1.5, apart: 14.0 * self.f }
    }
    /// There is room for the day and the seconds too.
    fn roomy(&self) -> bool {
        self.f > 0.7
    }
}
/// How near the pointer has to be to the way.
const REACH: f32 = 30.0;
/// Which part of the way somebody points at.
pub fn pointed(all: Rect, x: f32, y: f32) -> Option<f32> {
    let m = Room::new(all);
    let (dx, dy) = (x - m.x, m.y - y);
    ((dx.hypot(dy.max(0.0)) - m.r).abs() < REACH && dy > -12.0).then(|| (1.0 - dy.max(0.0).atan2(dx) / PI).clamp(0.012, 0.988))
}

/// From where it began to where it is.
pub fn behind(says: &Says, t: Moment) -> [f32; 3] {
    let gone = says.sky.as_ref().map_or(0.0, |s| s.at(t) * s.long());
    [t.rounds()[0], 0.0, gone]
}

type Rgb = [f32; 3];
/// The sky above and at the horizon, for how high the sun is.
const SKY: [(f32, Rgb, Rgb); 8] = [
    (-90.0, [3.0, 5.0, 15.0], [13.0, 20.0, 50.0]),
    (-14.0, [4.0, 8.0, 24.0], [24.0, 34.0, 78.0]),
    (-7.0, [14.0, 22.0, 66.0], [104.0, 66.0, 112.0]),
    (-2.0, [30.0, 42.0, 104.0], [222.0, 108.0, 84.0]),
    (2.5, [44.0, 72.0, 146.0], [244.0, 154.0, 96.0]),
    (8.0, [34.0, 92.0, 176.0], [150.0, 176.0, 206.0]),
    (16.0, [24.0, 88.0, 180.0], [96.0, 160.0, 218.0]),
    (70.0, [18.0, 84.0, 186.0], [88.0, 158.0, 226.0]),
];
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// From 0 at `a` to 1 at `b`, slow at both.
fn soft(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn between(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| mix(a[i], b[i], t))
}
fn colors(high: f32) -> (Rgb, Rgb) {
    let i = SKY.iter().position(|s| high <= s.0).unwrap_or(SKY.len() - 1).max(1);
    let (a, b) = (SKY[i - 1], SKY[i]);
    let t = soft(a.0, b.0, high);
    (between(a.1, b.1, t), between(a.2, b.2, t))
}
fn solid(c: Rgb) -> Color {
    Color { r: c[0] / 255.0, g: c[1] / 255.0, b: c[2] / 255.0, a: 1.0 }
}
/// The sky in `r`, and below the horizon at `y` the water, which goes over into the panel. On a light one it stays dark: what is
/// written on it is white.
fn air(p: &Painter, r: Rect, y: f32, high: f32, dark: bool) {
    let (sky, water) = shades(high, dark);
    p.fill_gradient(rect(r.x, r.y, r.w, y - r.y), 0.0, &sky, false);
    p.fill_gradient(rect(r.x, y, r.w, r.bottom() - y), 0.0, &water, false);
}
type Stops<const N: usize> = [(f32, Color); N];
fn shades(high: f32, dark: bool) -> (Stops<3>, Stops<2>) {
    let (top, low) = colors(high);
    let sky = [(0.0, solid(top)), (0.55, solid(between(top, low, 0.4))), (1.0, solid(low))];
    let water = solid(between([9.0, 9.0, 11.0], between(top, low, 0.45), 0.26));
    let end = if dark { water.alpha(0.0) } else { solid([12.0, 13.0, 18.0]) };
    (sky, [(0.0, water), (1.0, end)])
}
/// The same as `air` for every hour, a pixel wide each, for a sky so many pixels high with the horizon at `y`. Two hundred
/// gradients would take the painter longer than all the rest of the face.
fn all_day(s: &Sky, high: usize, y: f32, dark: bool) -> Rc<Bitmap> {
    let mut bgra = vec![0; COLUMNS * high * 4];
    for i in 0..COLUMNS {
        // The first and the last are there twice, so there is something beside them.
        let u = ((i as f32 - 1.0) / (COLUMNS - 3) as f32).clamp(0.0, 1.0);
        let (sky, water) = shades(s.high(u), dark);
        for row in 0..high {
            let at = row as f32 + 0.5;
            let (stops, t) = if at < y { (&sky[..], at / y) } else { (&water[..], (at - y) / (high as f32 - y)) };
            let n = stops.iter().skip(1).position(|s| t <= s.0).unwrap_or(stops.len() - 2);
            let (a, b) = (stops[n], stops[n + 1]);
            let t = (t - a.0) / (b.0 - a.0);
            let is = |f: fn(&Color) -> f32| f(&a.1) + (f(&b.1) - f(&a.1)) * t;
            let alpha = is(|c| c.a);
            let to = (row * COLUMNS + i) * 4;
            for (n, v) in [is(|c| c.b) * alpha, is(|c| c.g) * alpha, is(|c| c.r) * alpha, alpha].into_iter().enumerate() {
                bgra[to + n] = (v * 255.0).round() as u8;
            }
        }
    }
    Bitmap::new(COLUMNS as u32, high as u32, bgra)
}
/// Always the same number for the same two.
fn chance(i: usize, k: usize) -> f32 {
    let v = (i as f64 * 127.1 + k as f64 * 311.7).sin() * 43758.5453;
    (v - v.floor()) as f32
}
/// A third of the stars, each its own light.
fn stars(p: &Painter, r: Rect, horizon: f32, third: usize) {
    for i in (third..110).step_by(3) {
        let [x, y, b, z] = [1, 2, 3, 4].map(|k| chance(i, k));
        let y = y.powf(1.3) * (horizon - r.y - 10.0);
        let c = if z > 0.7 { solid([255.0, 231.0, 201.0]) } else { solid([230.0, 237.0, 255.0]) };
        p.circle(r.x + x * r.w, r.y + y, 0.4 + b * b * b * 1.15, c.alpha((0.2 + 0.8 * b * b) * (1.0 - y / (horizon - r.y) * 0.55)));
    }
}
/// Two rows of hills, dark against whatever sky is behind them. `behind`: only as far as they hide what is there, in this colour.
fn hills(p: &Painter, r: Rect, y: f32, f: f32, behind: Option<Color>) {
    for (high, s, much) in [(HILLS, 1.2, 0.5), (17.0, 4.1, 0.55)] {
        let mut line = vec![(r.x, y)];
        for i in 0..=(r.w / 3.0).ceil() as usize {
            let x = (i as f32 * 3.0).min(r.w);
            let side = ((x / r.w - 0.5).abs() * 2.0).powf(1.3);
            line.push((r.x + x, y - high * f * side * (0.62 + 0.25 * (x / 31.0 + s).sin() + 0.13 * (x / 11.0 + s * 3.0).sin())));
        }
        line.push((r.right(), y));
        p.area_of(&line, behind.unwrap_or(solid([8.0, 9.0, 16.0]).alpha(much)));
    }
}
/// How high they are at most.
const HILLS: f32 = 30.0;
/// The light around the sun, high and low, and around the moon: how far, its colour, and how much.
type Light = [(f32, Rgb, f32); 2];
const NOON: Light = [(210.0, [255.0, 226.0, 170.0], 0.42), (60.0, [255.0, 240.0, 210.0], 0.5)];
const DUSK: Light = [(210.0, [255.0, 150.0, 70.0], 0.75), (60.0, [255.0, 226.0, 180.0], 0.5)];
const NIGHT: Light = [(150.0, [120.0, 150.0, 255.0], 0.3), (44.0, [200.0, 214.0, 255.0], 0.35)];
fn shine(p: &Painter, (x, y): (f32, f32), light: Light, much: f32) {
    for (reach, c, a) in light {
        let at = |k: f32| solid(c).alpha(a * k * much);
        p.glow(x, y, reach, &[(0.0, at(1.0)), (0.25, at(0.4)), (0.6, at(0.09)), (1.0, at(0.0))]);
    }
}
const BODY: f32 = 10.5;
/// How far the halo of the sun reaches.
const HALO: f32 = 30.0;
fn sun(p: &Painter, (x, y): (f32, f32), low: bool, much: f32) {
    let (halo, edge) = if low { ([255.0, 154.0, 74.0], [255.0, 190.0, 114.0]) } else { ([255.0, 226.0, 160.0], [255.0, 239.0, 189.0]) };
    let on = |c: Rgb, a: f32| solid(c).alpha(a * much);
    p.glow(x, y, HALO, &[(0.0, on(halo, 0.9)), (0.33, on(halo, 0.62)), (0.6, on(halo, 0.2)), (1.0, on(halo, 0.0))]);
    p.circle(x, y, BODY, on(edge, 1.0));
    p.glow(x, y, BODY, &[(0.0, on([255.0, 254.0, 246.0], 1.0)), (1.0, on(edge, 1.0))]);
}
fn moon(p: &Painter, (x, y): (f32, f32), age: f32) {
    // Even a new one keeps a thin edge, or nobody would know it.
    let age = age.clamp(0.07, 0.93);
    let lit = (1.0 - (age * TAU).cos()) / 2.0;
    let halo = |a: f32| solid([185.0, 202.0, 255.0]).alpha(a * (0.35 + 0.65 * lit));
    p.glow(x, y, 26.0, &[(0.0, halo(0.6)), (0.4, halo(0.45)), (0.7, halo(0.12)), (1.0, halo(0.0))]);
    p.circle(x, y, BODY, solid([39.0, 49.0, 90.0]).alpha(0.62 + 0.38 * lit));
    let turned = |dx: f32, dy: f32| {
        let (s, c) = (-0.35f32).sin_cos();
        (x + dx * c - dy * s, y + dx * s + dy * c)
    };
    // The lit side is half a circle, and the shadow ends on half an ellipse.
    let (side, bulge) = (if age < 0.5 { 1.0 } else { -1.0 }, (age * TAU).cos());
    let mut line = vec![];
    line.extend((0..=24).map(|i| i as f32 / 24.0 * PI).map(|a| turned(side * a.sin() * BODY, -a.cos() * BODY)));
    line.extend((0..=24).rev().map(|i| i as f32 / 24.0 * PI).map(|a| turned(side * bulge * a.sin() * BODY, -a.cos() * BODY)));
    p.area_of(&line, solid([241.0, 244.0, 255.0]));
    for (dx, dy, r) in [(-3.0, -3.0, 2.5), (-4.0, 3.0, 1.8), (1.0, -5.0, 1.3), (0.0, 1.5, 1.6)] {
        let (x, y) = turned(-side * dx, dy);
        p.circle(x, y, r, solid([74.0, 90.0, 140.0]).alpha(0.17 * lit));
    }
}
/// How low the sun is, and how dark the night.
fn low(high: f32) -> f32 {
    soft(14.0, 1.0, high)
}
fn dark(high: f32) -> f32 {
    soft(-3.0, -12.0, high)
}
/// The full hours on the way: how far each is, and whether it is one of the four of a day.
fn hours(s: &Sky) -> Vec<(f32, bool)> {
    let first = (s.from / 3600.0).ceil();
    (0..=24).map(|i| first + i as f32).map(|h| ((h * 3600.0 - s.from) / s.long(), h as u32 % 6 == 0)).filter(|h| h.0 < 1.0).collect()
}
/// A cloud: where it drifts, how long and how flat it is, and how fast it is.
fn cloud(i: usize) -> (f32, f32, f32, f32) {
    let flat = [0.055, 0.075, 0.095, 0.065, 0.085][i];
    ([70.0, 206.0, 112.0, 186.0, 40.0][i], 90.0 + chance(i, 8) * 110.0, flat, 1.6 + i as f32 * 0.5)
}
fn cloud_color(up: bool, low: f32) -> Color {
    let much = if up { mix(0.2, 0.34, low) } else { 0.05 };
    if up && low > 0.3 { solid([255.0, 206.0, 170.0]) } else { Color::WHITE }.alpha(much)
}
/// Rays on the water under it: how wide, how far down, and how bright.
fn rays() -> impl Iterator<Item = (usize, f32, f32, f32)> {
    (0..7).map(|i| (i, i as f32 / 7.0)).map(|(i, f)| (i, 8.0 + f * 26.0, 3.0 + f * f * 24.0 + f * 4.0, (1.0 - f) * 0.5))
}
fn ray_color(up: bool) -> Color {
    solid(if up { [255.0, 205.0, 150.0] } else { [205.0, 218.0, 255.0] })
}

const WHITE: (Color, Color) = (Color::WHITE, Color { r: 0.945, g: 0.953, b: 0.973, a: 1.0 });
fn say(p: &Painter, s: &str, r: Rect, size: f32, align: Align, much: f32) {
    p.text(s, r, TextStyle { size, weight: 600, align, color: Color::WHITE.alpha(much), wrap: false });
}
/// A breath of shade behind the digits, or white ones are lost before a white cloud.
fn shade(p: &Painter, m: &Room) {
    let c = solid([0.0, 10.0, 40.0]);
    for (x, a) in [(-0.45, 0.11), (0.0, 0.14), (0.45, 0.11)] {
        p.glow(m.x + x * m.r, m.y - 62.0 * m.f, m.r * 0.62, &[(0.0, c.alpha(a)), (0.45, c.alpha(a * 0.6)), (1.0, c.alpha(0.0))]);
    }
}
fn date(p: &Painter, all: Rect, m: &Room, l: &Look) {
    if m.roomy() {
        let s = match &l.says.half {
            Some(half) => format!("{}  ·  {half}", l.says.date),
            None => l.says.date.clone(),
        };
        say(p, &s, rect(all.x, all.y + 135.0 * m.f - 10.0, all.w, 20.0), 13.0, Align::Center, 0.92);
    }
}
fn foot(all: Rect, m: &Room) -> Rect {
    let mid = m.y + (all.bottom() - m.y) * 0.55;
    rect(all.x + 20.0, mid - 10.0, all.w - 40.0, 20.0)
}
fn ends(p: &Painter, all: Rect, m: &Room, s: &Sky) {
    if let Some((a, b)) = &s.ends {
        say(p, a, foot(all, m), 12.5, Align::Left, 0.68);
        say(p, b, foot(all, m), 12.5, Align::Right, 0.68);
    }
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    let some = Sky::some();
    let s = l.says.sky.as_ref().unwrap_or(&some);
    let u = s.at(t);
    let high = s.high(u);
    if l.small {
        let y = all.y + all.h * 0.76;
        let (r, x) = (all.h * 0.6, all.cx());
        p.within(all, 5.0);
        air(p, all, y, high, l.c.dark);
        for i in 0..=24 {
            let a = i as f32 / 24.0 * PI;
            p.circle(x - a.cos() * r, y - a.sin() * r, 0.8, Color::WHITE.alpha(if i as f32 / 24.0 < u { 0.9 } else { 0.35 }));
        }
        p.circle(x - (u * PI).cos() * r, y - (u * PI).sin() * r, 3.4, solid([255.0, 239.0, 189.0]));
        hills(p, all, y, 0.4, None);
        p.out();
        let [a, b, m, n] = t.digits(l.h24);
        let hours = if a == 0 && !l.h24 { b.to_string() } else { format!("{a}{b}") };
        let style = TextStyle { size: all.h * 0.3, weight: 650, align: Align::Center, color: Color::WHITE, wrap: false };
        return p.text(&format!("{hours} {m}{n}"), rect(all.x - 20.0, y - all.h * 0.38, all.w + 40.0, all.h * 0.34), style);
    }
    let m = Room::new(all);
    let (at, dusk, up) = (m.at(u), low(high), s.is.up);
    air(p, all, m.y, high, l.c.dark);
    p.clip(rect(all.x, all.y, all.w, m.y - all.y));
    if up {
        shine(p, at, NOON, 1.0 - dusk);
        shine(p, at, DUSK, dusk);
    } else {
        // Nothing twinkles in a picture.
        if dark(high) > 0.5 {
            (0..3).for_each(|i| stars(p, all, m.y, i));
        }
        shine(p, at, NIGHT, 1.0);
    }
    for i in 0..5 {
        let (y, wide, flat, _) = cloud(i);
        let (x, c) = (all.x + chance(i, 9) * (all.w + 260.0) - 130.0, cloud_color(up, dusk));
        p.taller(rect(x - wide, all.y + y * m.f - wide, wide * 2.0, wide * 2.0), flat, |p| {
            let a = p.area();
            p.glow(a.cx(), a.cy(), wide, &[(0.0, c), (1.0, c.alpha(0.0))]);
        });
    }
    let way = |from: f32, to: f32| (0..=80).map(|i| m.at(mix(from, to, i as f32 / 80.0))).collect::<Vec<_>>();
    p.trace(&way(0.0, 1.0), 1.2, true, Color::WHITE.alpha(0.2));
    let first = m.at(0.0);
    // It ends where the sun or the moon begins: one can see through a new moon.
    p.trace_fading(&way(0.0, (u - BODY / m.r / PI).max(0.0)), 2.0, first, at, &[(0.0, Color::WHITE.alpha(0.25)), (1.0, Color::WHITE.alpha(0.95))]);
    for (h, big) in hours(s) {
        let far = ((h - u).abs() * s.long() / 3600.0 - 0.4) / 0.3;
        let (x, y) = m.at(h);
        p.circle(x, y, if big { 2.5 } else { 1.5 }, Color::WHITE.alpha(far.clamp(0.0, 1.0) * if h < u { 0.95 } else { 0.5 }));
    }
    if up {
        sun(p, at, false, 1.0 - dusk);
        sun(p, at, true, dusk);
    } else {
        moon(p, at, s.moon);
    }
    p.ring(at.0, at.1, 16.5, 1.8, t.rounds()[0] / 60.0, Color::WHITE, Color::WHITE.alpha(0.22));
    hills(p, all, m.y, m.f, Some(solid(colors(high).1)));
    hills(p, all, m.y, m.f, None);
    p.unclip();
    p.fill(rect(all.x, m.y, all.w, 1.0), 0.0, Color::WHITE.alpha(0.16));
    let near = (1.0 - (m.y - at.1) / m.r).clamp(0.0, 1.0);
    for (_, wide, y, much) in rays() {
        p.fill(rect(at.0 - wide / 2.0, m.y + y * m.f, wide, 1.1), 0.55, ray_color(up).alpha(much * (0.25 + 0.75 * near)));
    }
    shade(p, &m);
    date(p, all, &m, l);
    m.line(all).draw_in(p, all, WHITE, l, t);
    if m.roomy() {
        say(p, &format!("{:02}", t.second()), rect(all.x, all.y + (227.0 - 16.0) * m.f, all.w, 32.0 * m.f), 23.0 * m.f, Align::Center, 0.86);
    }
    ends(p, all, &m, s);
    say(p, &s.left, foot(all, &m), 13.0, Align::Center, 0.95);
}

/// Something that is the same at both ends of the way and another in its middle, as the number `name`.
fn ramp(kit: &Kit, name: &str, of: impl Fn(f32) -> f32) -> Result<()> {
    let (edge, mid) = (of(0.0), of(0.5));
    let part = |u: f32| (of(u) - edge) / (mid - edge);
    if (mid - edge).abs() < 0.01 {
        return kit.number(name, &format!("{mid} + 0 * {{u}}"));
    }
    let when = |much: f32| (0..=200).map(|i| i as f32 / 400.0).find(|u| part(*u) >= much).unwrap_or(0.5);
    let (a, b) = (when(0.02), when(0.98));
    kit.number(&format!("{name}t"), &format!("Clamp((Min({{u}}, 1 - {{u}}) - {a}) / {}, 0, 1)", (b - a).max(0.001)))?;
    kit.number(name, &format!("{edge} + {} * {{{name}t}} * {{{name}t}} * (3 - 2 * {{{name}t}})", mid - edge))
}
/// The hours and the minutes of what is pointed at.
const THEN: [Place; 4] = [
    Place { now: "Floor({ph} / 10)", before: "Floor({ph} / 10)", since: "99" },
    Place { now: "Mod({ph}, 10)", before: "Mod({ph}, 10)", since: "99" },
    Place { now: "Floor({pm} / 10)", before: "Floor({pm} / 10)", since: "99" },
    Place { now: "Mod({pm}, 10)", before: "Mod({pm}, 10)", since: "99" },
];
/// How many hours of sky there are on the picture, and how wide one is made: so wide that beside the middle it is nearly the same.
const COLUMNS: usize = 96;
const WIDE: f32 = 6000.0;

pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let Some(s) = l.says.sky.as_ref() else { return Ok(()) };
    let (c, m, up) = (kit.c().clone(), Room::new(all), s.is.up);
    let (w, h) = (kit.w * k, kit.h * k);
    let horizon = (m.y * k).round() / k;

    // How far it is, and how far what is shown is.
    let long = s.long();
    kit.number("now", &format!("Clamp(Mod([h] - {} + 86400, 86400) + [ho], 0, {long}) / {long}", s.from))?;
    kit.number("u", "{now} + ([at] - {now}) * Clamp([on], 0, 1)")?;
    kit.number("x", &format!("{} - Cos({{u}} * {PI}) * {}", m.x * k, m.r * k))?;
    kit.number("y", &format!("{} - Sin({{u}} * {PI}) * {}", m.y * k, m.r * k))?;
    if up {
        ramp(kit, "low", |u| low(s.high(u)))?;
    } else {
        ramp(kit, "dark", |u| dark(s.high(u)))?;
    }

    let high = (h.ceil() as usize).max(1);
    let day = all_day(s, high, horizon * k, l.c.dark);
    let sheet = kit.sheet(COLUMNS as f32 / k, high as f32 / k, |p| p.image(&day, p.area(), 0.0, 1.0))?;
    let plain = |s: &CompositionDrawingSurface| -> Result<CompositionSurfaceBrush> {
        let b = c.CreateSurfaceBrushWithSurface(s)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetHorizontalAlignmentRatio(0.0)?;
        b.SetVerticalAlignmentRatio(0.0)?;
        Ok(b)
    };
    // The sky from so many pixels down.
    let sky = |kit: &Kit, down: f32| -> Result<CompositionSurfaceBrush> {
        let b = plain(&sheet)?;
        b.SetScale(Vector2 { X: WIDE, Y: 1.0 })?;
        b.SetOffset(Vector2 { X: 0.0, Y: -down })?;
        kit.follow(&b, h!("Offset.X"), &format!("{} - ({{u}} * {} + 1.5) * {WIDE}", w / 2.0, COLUMNS - 3))?;
        Ok(b)
    };
    let v = c.CreateSpriteVisual()?;
    v.SetSize(Vector2 { X: w, Y: h })?;
    v.SetBrush(&sky(kit, 0.0)?)?;
    kit.show(&v)?;

    // All that is above the horizon and is gone behind it.
    let above = c.CreateContainerVisual()?;
    above.SetSize(Vector2 { X: w, Y: horizon * k })?;
    above.SetClip(&c.CreateInsetClip()?)?;
    kit.show(&above)?;
    if !up {
        for i in 0..3 {
            let v = kit.layer(rect(0.0, 0.0, kit.w, horizon), |p| stars(p, all, horizon, i))?;
            let beat = [7, 11, 13][i];
            kit.follow(&v, h!("Opacity"), &format!("{{dark}} * ([still] > 0.5 ? 0.8 : 0.72 + 0.28 * Sin([s] * {} + {}))", TAU * beat as f32 / 60.0, i * 2))?;
            into(kit, &above, &v)?;
        }
        shooting(kit, &above)?;
    }
    // Something that goes along with it.
    let follows = |kit: &mut Kit, reach: f32, much: &str, draw: &dyn Fn(&Painter, (f32, f32))| -> Result<()> {
        let v = kit.layer(rect(0.0, 0.0, reach * 2.0, reach * 2.0), |p| draw(p, (reach, reach)))?;
        kit.follow(&v, h!("Offset"), &format!("Vector3({{x}} - {0}, {{y}} - {0}, 0)", reach * k))?;
        kit.follow(&v, h!("Opacity"), much)?;
        into(kit, &above, &v)
    };
    let lights: &[(&str, Light)] = if up { &[("1 - {low}", NOON), ("{low}", DUSK)] } else { &[("1", NIGHT)] };
    for (much, light) in lights {
        follows(kit, light[0].0, much, &|p, at| shine(p, at, *light, 1.0))?;
    }
    clouds(kit, &above, &m, cloud_color(up, low(s.high(s.at(super::time_of_day())))))?;
    way(kit, &above, &m, s)?;
    if up {
        follows(kit, HALO, "1 - {low}", &|p, at| sun(p, at, false, 1.0))?;
        follows(kit, HALO, "{low}", &|p, at| sun(p, at, true, 1.0))?;
    } else {
        follows(kit, HALO, "1", &|p, at| moon(p, at, s.moon))?;
    }
    minute(kit, &above)?;
    // The hills hide what is behind them with the sky of that hour, and then they are dark.
    let top = ((horizon - HILLS * m.f) * k).floor();
    let strip = rect(0.0, top / k, kit.w, horizon - top / k);
    let holes = kit.sheet(strip.w, strip.h, |p| hills(p, rect(0.0, 0.0, all.w, strip.h), strip.h, m.f, Some(Color::WHITE)))?;
    let both = c.CreateMaskBrush()?;
    both.SetMask(&plain(&holes)?)?;
    both.SetSource(&sky(kit, top)?)?;
    let v = c.CreateSpriteVisual()?;
    v.SetSize(Vector2 { X: w, Y: strip.h * k })?;
    v.SetOffset(Vector3 { X: 0.0, Y: top, Z: 0.0 })?;
    v.SetBrush(&both)?;
    above.Children()?.InsertAtTop(&v)?;
    let v = kit.layer(strip, |p| hills(p, all, horizon, m.f, None))?;
    into(kit, &above, &v)?;

    // The water: the light of it lies there in lines that never keep still.
    for (i, wide, y, much) in rays() {
        let v = c.CreateSpriteVisual()?;
        let (wide, high) = (wide * k, (1.1 * k).round());
        v.SetSize(Vector2 { X: wide, Y: high })?;
        v.SetBrush(&c.CreateColorBrushWithColor(ui_color(ray_color(up).alpha(much)))?)?;
        v.SetCenterPoint(Vector3 { X: wide / 2.0, Y: 0.0, Z: 0.0 })?;
        kit.follow(&v, h!("Offset"), &format!("Vector3({{x}} - {}, {}, 0)", wide / 2.0, ((horizon + y * m.f) * k).round()))?;
        kit.follow(&v, h!("Scale"), &format!("Vector3([still] > 0.5 ? 1 : 0.75 + 0.25 * Sin([s] * {} + {}), 1, 1)", TAU * 18.0 / 60.0, i as f32 * 1.9))?;
        kit.follow(&v, h!("Opacity"), &format!("1 - 0.75 * Clamp(({} - {{y}}) / {}, 0, 1)", m.y * k, m.r * k))?;
        kit.show(&v)?;
    }
    kit.layer(all, |p| {
        p.fill(rect(0.0, horizon, all.w, 1.0), 0.0, Color::WHITE.alpha(0.16));
        shade(p, &m);
        date(p, all, &m, l);
        ends(p, all, &m, s);
    })?;

    // What time it is, or was, or will be there.
    let here = "1 - Clamp([on] * 2, 0, 1)";
    let there = "Clamp([on] * 2 - 1, 0, 1)";
    let line = m.line(all);
    let digits = line.digits(kit, WHITE)?;
    let hours = if l.h24 { super::strip::HOURS } else { super::strip::HOURS_12 };
    line.lay(kit, &digits.dimmed(here), [hours[0], hours[1], super::strip::MINUTES[0], super::strip::MINUTES[1]])?;
    kit.number("then", &format!("Mod(Floor(({} + {{u}} * {long}) / 60), 1440)", s.from))?;
    kit.number("ph", if l.h24 { "Floor({then} / 60)" } else { "Mod(Floor({then} / 60) + 11, 12) + 1" })?;
    kit.number("pm", "Mod({then}, 60)")?;
    line.lay(kit, &digits.dimmed(there), THEN)?;
    if m.roomy() {
        let digits = Digits::new(kit, 23.0 * m.f, 650, (WHITE.0.alpha(0.86), WHITE.0.alpha(0.86)), 0.0)?.dimmed(here);
        for (i, p) in SECONDS.into_iter().enumerate() {
            let x = (m.x * k + (i as f32 - 1.0) * digits.wide).round();
            kit.show(&digits.place(kit, x, (227.0 * m.f * k - digits.high / 2.0).round(), p, false)?)?;
        }
    }
    let words = foot(all, &m);
    let left = kit.layer(words, |p| say(p, &s.left, words, 13.0, Align::Center, 0.95))?;
    kit.follow(&left, h!("Opacity"), here)?;
    let [was, will] = if up { [tr("It was light"), tr("It will be light")] } else { [tr("It was dark"), tr("It will be dark")] };
    for (word, when) in [(was, "{u} < {now} ? 1 : 0"), (will, "{u} < {now} ? 0 : 1")] {
        let v = kit.layer(words, |p| say(p, word, words, 13.0, Align::Center, 0.95))?;
        kit.follow(&v, h!("Opacity"), &format!("({when}) * {there}"))?;
    }
    Ok(())
}
/// Three times a minute one of the stars falls.
fn shooting(kit: &mut Kit, above: &ContainerVisual) -> Result<()> {
    let k = kit.k();
    let (long, high) = (58.0, 22.0);
    let v = kit.layer(rect(0.0, 0.0, long, high), |p| p.line_fading((2.0, 2.0), (long - 2.0, high - 3.0), 1.4, &[(0.0, Color::WHITE.alpha(0.0)), (1.0, Color::WHITE)]))?;
    kit.number("fall", "Clamp(Mod([s] + 13, 20) / 0.7, 0, 1)")?;
    kit.follow(&v, h!("Offset"), &format!("Vector3({} + {{fall}} * {}, {} + {{fall}} * {}, 0)", (kit.w * 0.18 - long) * k, 150.0 * k, 8.0 * k, 52.0 * k))?;
    kit.follow(&v, h!("Opacity"), &format!("[still] > 0.5 ? 0 : 0.9 * {{dark}} * Max(Sin({{fall}} * {PI}), 0)"))?;
    into(kit, above, &v)
}
/// They drift by, and come back on the other side.
fn clouds(kit: &mut Kit, above: &ContainerVisual, m: &Room, color: Color) -> Result<()> {
    const SOFT: f32 = 40.0;
    let (c, k) = (kit.c().clone(), kit.k());
    let sheet = kit.sheet(SOFT * 2.0, SOFT * 2.0, |p| p.glow(SOFT, SOFT, SOFT, &[(0.0, color), (1.0, color.alpha(0.0))]))?;
    let round = kit.w + 260.0;
    for i in 0..5 {
        let (y, wide, flat, speed) = cloud(i);
        let v = c.CreateSpriteVisual()?;
        v.SetSize(Vector2 { X: wide * 2.0 * k, Y: wide * 2.0 * flat * k })?;
        let b = c.CreateSurfaceBrushWithSurface(&sheet)?;
        b.SetStretch(CompositionStretch::Fill)?;
        v.SetBrush(&b)?;
        // So many times across in a day that it is where it was as the next one begins.
        let speed = (speed * 86400.0 / round).round() * round / 86400.0;
        kit.follow(&v, h!("Offset"), &format!("Vector3((Mod({} + [h] * {speed}, {round}) - {}) * {k}, {}, 0)", chance(i, 9) * round, 130.0 + wide, (y * m.f - wide * flat) * k))?;
        kit.show(&v)?;
        into(kit, above, &v)?;
    }
    Ok(())
}
/// The way: all of it, what is behind, and the full hours. A light that turns behind the half circle shows how far it is. The
/// compositor could draw such a line by itself, but one line it draws costs more than all the pictures of this face.
fn way(kit: &mut Kit, above: &ContainerVisual, m: &Room, s: &Sky) -> Result<()> {
    let (mid, half) = ((m.x, m.y), (-PI / 2.0, PI / 2.0));
    let r = rect(m.x - m.r - 3.0, m.y - m.r - 3.0, m.r * 2.0 + 6.0, m.r * 2.0 + 6.0);
    let all = kit.layer(rect(r.x, r.y, r.w, r.h / 2.0 + 1.0), |p| p.trace(&arc(mid, m.r, half), 1.2, false, Color::WHITE.alpha(0.2)))?;
    into(kit, above, &all)?;
    let lit = |p: &Painter| fan(p, mid, (m.r - 3.0, m.r + 3.0), (-PI, 0.0), 60, |a| Color::WHITE.alpha(mix(0.95, 0.25, -a / PI)));
    let (gone, light) = kit.through(r, |p| p.trace(&arc(mid, m.r, half), 2.0, false, Color::WHITE), lit)?;
    // As far as the body, so its edge stays clean.
    kit.follow(&light, h!("RotationAngleInDegrees"), &format!("{{u}} * 180 - {}", 90.0 + (BODY / m.r).to_degrees()))?;
    into(kit, above, &gone)?;
    for (h, big) in hours(s) {
        let (r, (x, y)) = (if big { 2.5 } else { 1.5 }, m.at(h));
        let dot = kit.layer(rect(x - 4.0, y - 4.0, 8.0, 8.0), |p| p.circle(x, y, r, Color::WHITE))?;
        kit.follow(&dot, h!("Opacity"), &format!("Clamp((Abs({{u}} - {h}) * {} - 0.4) / 0.3, 0, 1) * ({{u}} > {h} ? 0.95 : 0.5)", s.long() / 3600.0))?;
        into(kit, above, &dot)?;
    }
    Ok(())
}
/// The minute, once around it: two halves, and a light that turns behind each, as in `ring.rs`. With a new one it runs back.
fn minute(kit: &mut Kit, above: &ContainerVisual) -> Result<()> {
    const HALF: f32 = 20.0;
    const R: f32 = 16.5;
    let (k, r, mid) = (kit.k(), rect(0.0, 0.0, HALF * 2.0, HALF * 2.0), (HALF, HALF));
    kit.number("gone", "360 * Clamp(Max(([s] + [so]) / 60, [still] > 0.5 || Abs([so]) > 0.01 ? 0 : Pow(1 - Clamp([s] / 0.7, 0, 1), 3)), 0, 1)")?;
    let put = |kit: &Kit, v: &SpriteVisual, seen: &str| -> Result<()> {
        kit.follow(v, h!("Offset"), &format!("Vector3({{x}} - {0}, {{y}} - {0}, 0)", HALF * k))?;
        kit.follow(v, h!("Opacity"), &format!("(1 - Clamp([on], 0, 1)) * ({seen})"))?;
        into(kit, above, v)
    };
    let all = kit.layer(r, |p| p.trace(&arc(mid, R, (0.0, TAU)), 1.8, false, Color::WHITE.alpha(0.22)))?;
    put(kit, &all, "1")?;
    for (from, turn, seen) in [(0.0, "Clamp({gone}, 0, 180)", "{gone} > 0.5 ? 1 : 0"), (PI, "Clamp({gone}, 180, 360)", "{gone} > 180 ? 1 : 0")] {
        let half = |p: &Painter| p.trace(&arc(mid, R, (from, from + PI)), 1.8, false, Color::WHITE);
        let (v, light) = kit.through(r, half, |p| p.trace(&arc(mid, R, (-PI, 0.0)), 6.0, false, Color::WHITE))?;
        kit.follow(&light, h!("RotationAngleInDegrees"), turn)?;
        put(kit, &v, seen)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointing_at_the_way_says_which_part_of_it() {
        let all = rect(0.0, 0.0, 365.0, 318.0);
        let m = Room::new(all);
        for u in [0.1, 0.25, 0.5, 0.8, 0.95] {
            let (x, y) = m.at(u);
            assert!((pointed(all, x, y).unwrap() - u).abs() < 0.001);
        }
        // Not in the middle, where the time is, nor out in the sky or on the water.
        assert!([(182.0, 182.0), (10.0, 10.0), (182.0, 300.0)].iter().all(|p| pointed(all, p.0, p.1).is_none()));
        assert_eq!(pointed(all, m.x - m.r, m.y + 5.0), Some(0.012));
    }
    #[test]
    fn the_sky_has_no_steps() {
        for i in -900..900 {
            let (a, b) = (colors(i as f32 / 10.0), colors(i as f32 / 10.0 + 0.1));
            let far = (0..3).map(|c| (a.0[c] - b.0[c]).abs().max((a.1[c] - b.1[c]).abs())).fold(0.0, f32::max);
            assert!(far < 5.0, "at {} it jumps by {far}", i as f32 / 10.0);
        }
        assert_eq!((dark(0.0), dark(-15.0), low(0.0), low(30.0)), (0.0, 1.0, 1.0, 0.0));
    }
    #[test]
    fn the_hours_are_where_they_belong() {
        let mut s = Sky::some();
        s.from = 23000.0;
        let all = hours(&s);
        assert_eq!(all.len(), 14, "from seven in the morning to eight in the evening");
        assert!(all.iter().all(|h| (0.0..1.0).contains(&h.0)));
        assert_eq!(all.iter().filter(|h| h.1).count(), 2, "noon and six");
        assert!((s.at(Moment::new(23000 + 25200, 0)) - 0.5).abs() < 1e-4);
    }
}
