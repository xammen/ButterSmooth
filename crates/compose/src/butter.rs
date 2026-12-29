//! A pat of butter that melts on its way: how far a download is. It leaves its butter behind as a trail along the lower edge and gets smaller
//! by that. At the end what is left of it sinks into the trail, and a light runs back along that and takes it with it. Five numbers move
//! all of it in the compositor. Every outline is made of them anew, so the corners stay round, and nothing here is painted while it moves.
use crate::gfx::Gfx;
use crate::glass::{along, fade, put, recolor, single, span, ui_color};
use crate::painter::Painter;
use crate::Layer;
use smooth_motion::{Animated, Curve, Spring, SOFT};
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// Butter is butter, whatever colour somebody has chosen for the rest. On something light it is darker, or nobody would see it.
#[derive(Clone, Copy, PartialEq)]
struct Ink {
    side: Color,
    top: [Color; 2],
    shine: Color,
    /// From where it began to where it is.
    trail: [Color; 3],
    light: Color,
}
/// Where the middle colour of the trail is.
const MIDDLE: f32 = 0.55;
/// `held`: nothing comes at the moment, and it has gone cold.
fn ink(dark: bool, held: bool) -> Ink {
    let mut i = if dark {
        Ink { side: rgb(0xeeb133), top: [rgb(0xffe9a6), rgb(0xffd66c)], shine: rgb(0xfffaf0), trail: [rgb(0xa06a1c), rgb(0xe2a636), rgb(0xffd36a)], light: rgb(0xfff6d8) }
    } else {
        Ink { side: rgb(0xb87a10), top: [rgb(0xffd568), rgb(0xf3b52c)], shine: rgb(0xfff4d2), trail: [rgb(0x8a5710), rgb(0xc48618), rgb(0xe3a326)], light: rgb(0xffe9b0) }
    };
    if held {
        let cold = if dark { rgb(0x4a4844) } else { rgb(0xc4c1b8) };
        let [a, b] = &mut i.top;
        let [c, d, e] = &mut i.trail;
        [&mut i.side, a, b, &mut i.shine, c, d, e].into_iter().for_each(|x| *x = x.mix(cold, 0.55));
    }
    i
}

/// Where the trail begins, from the sides; how far its foot is from the edge; and how thick it is.
const BEGINS: f32 = 9.0;
const FOOT: f32 = 2.0;
const TRAIL: f32 = 2.8;
/// How large the pat is at first and at the end.
type Size = [(f32, f32); 2];
const PAT: Size = [(18.0, 10.0), (8.0, 4.4)];
/// The same where there is only room for a picture.
const SMALL: Size = [(10.0, 7.6), (6.0, 4.0)];
/// It is as high as it is far, to the power of this.
const LOSES: f32 = 1.25;
/// By how much of its speed it stretches, at most so much; and what that makes of its width and its height.
const SPEED: (f32, f32) = (1.1, 0.34);
const STRETCH: (f32, f32) = (0.4, 0.14);
/// What has melted lies so far in front of it.
const AHEAD: f32 = 2.4;
/// The trail rises against it by so much at most, over so long a way, and only once there is so much room behind it.
const RISE: (f32, f32) = (3.0, 6.0);
const ROOM: f32 = 7.0;
/// How long the light is that takes the trail away.
const LIGHT: f32 = 34.0;
/// It gets as wide as this while it sinks.
const SPREADS: f32 = 0.7;

/// It rises out of nothing when it comes.
const COMES: Duration = Duration::from_millis(450);
const COMING: Curve = [(1.0 / 3.0, 1.0), (2.0 / 3.0, 1.0)];
/// It sinks; then the light sets out, and takes so long.
const SINKS: Duration = Duration::from_millis(200);
const WAITS: Duration = Duration::from_millis(240);
const RUNS: Duration = Duration::from_millis(520);
/// From when it sinks until the light is at the picture, and until nothing is left.
pub const REACHES: Duration = Duration::from_millis(240 + 416);
pub const OVER: Duration = Duration::from_millis(240 + 520);

/// All that can be seen of it, in the units of the interface, with the foot of the trail at 0 and up being less.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub left: f32,
    pub right: f32,
    pub high: f32,
    pub end: f32,
}
/// What one looks like that is so far and so fast, in something `wide`.
pub fn form(wide: f32, p: f32, speed: f32) -> Form {
    let ([a, b], last) = (size(wide), wide - BEGINS);
    let s = (speed * SPEED.0).clamp(0.0, SPEED.1);
    let w = a.0 + (b.0 - a.0) * p;
    let right = BEGINS + w + p * (last - BEGINS - w);
    let high = (a.1 + (b.1 - a.1) * p.max(0.0).powf(LOSES)) * (1.0 - s * STRETCH.1);
    Form { left: right - w * (1.0 + s * STRETCH.0), right, high, end: (right + AHEAD).min(last) }
}
fn size(wide: f32) -> Size {
    if wide < 100.0 {
        SMALL
    } else {
        PAT
    }
}
/// How round its corners are: at the top, and at the foot; and how high the light part is, and how round at its lower edge.
fn round(h: f32) -> (f32, f32) {
    ((h * 0.45).min(3.8), (h * 0.3).min(1.6))
}
fn top(h: f32) -> (f32, f32) {
    let t = h - (h * 0.27).min(2.4);
    (t, (t * 0.4).min(2.6))
}
/// So much of something is made a second time, with the corners it has at its foot.
const LOWER: f32 = 0.65;
/// The outline of something with two kinds of corners.
fn dome(r: Rect, q: f32, foot: f32) -> Vec<(f32, f32)> {
    let corner = |x: f32, y: f32, q: f32, from: f32| (0..=8).map(move |i| (from + i as f32 / 8.0) * std::f32::consts::FRAC_PI_2).map(move |a| (x + q * a.cos(), y + q * a.sin()));
    corner(r.x + q, r.y + q, q, 2.0)
        .chain(corner(r.right() - q, r.y + q, q, 3.0))
        .chain(corner(r.right() - foot, r.bottom() - foot, foot, 0.0))
        .chain(corner(r.x + foot, r.bottom() - foot, foot, 1.0))
        .collect()
}
fn bend(a: (f32, f32), c: (f32, f32), b: (f32, f32)) -> impl Iterator<Item = (f32, f32)> {
    (0..=10).map(|i| i as f32 / 10.0).map(move |t| {
        let f = |a: f32, c: f32, b: f32| (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * c + t * t * b;
        (f(a.0, c.0, b.0), f(a.1, c.1, b.1))
    })
}
/// How the trail rises against it, in a picture as large as `RISEN`, its corner at the pat being where `RISE.1` is.
const RISEN: (f32, f32) = (9.0, 3.4);
fn risen(p: &Painter, col: Color) {
    let (x, y) = (RISE.1, RISE.0);
    let mut all: Vec<_> = bend((0.0, y), (x - 0.6, y), (x + 1.2, 0.0)).collect();
    all.extend([(x + 3.0, y), (x + 3.0, y + 0.4), (0.0, y + 0.4)]);
    p.area_of(&all, col);
}
/// What has melted in front of it. Its lower left corner is under the pat.
const MELTED: (f32, f32) = (4.4, TRAIL + 1.5);
fn melted(p: &Painter, col: Color) {
    let (w, h) = MELTED;
    let mut all: Vec<_> = bend((0.0, 0.0), (2.0, h - 1.2), (w, h - 0.6)).collect();
    all.extend([(w, h - 0.4), (w - 1.0, h), (0.0, h)]);
    p.area_of(&all, col);
}

/// Where nothing moves. `r`: what it lies in.
pub fn paint(p: &Painter, r: Rect, part: Option<f32>, held: bool, dark: bool) {
    let (i, foot) = (ink(dark, held), r.bottom() - FOOT);
    let f = form(r.w, part.unwrap_or(0.0), 0.0);
    if part.is_some() {
        let long = f.end - BEGINS;
        let (near, m) = (((f.left - BEGINS) / ROOM).clamp(0.0, 1.0), (f.high - TRAIL).clamp(0.0, RISE.0) / RISE.0);
        let light = ((f.left - (RISE.1 - 1.0) * near - BEGINS) / long).clamp(0.05, 1.0);
        p.fill_gradient(rect(r.x + BEGINS, foot - TRAIL, long, TRAIL), TRAIL / 2.0, &[(0.0, i.trail[0]), (MIDDLE * light, i.trail[1]), (light, i.trail[2])], true);
        if near * m > 0.02 {
            let (x, y) = (r.x + f.left, foot - TRAIL);
            let mut all: Vec<_> = bend((x - RISE.1 * near, y), (x - 0.6 * near, y), (x + 1.2 * near, y - RISE.0 * m * near)).collect();
            all.extend([(x + 3.0, y), (x + 3.0, y + 0.4), (x - RISE.1 * near, y + 0.4)]);
            p.area_of(&all, i.trail[2]);
        }
        let (x, h) = (r.x + f.right - 2.0, TRAIL + RISE.0 * m * 0.5 * ((r.w - BEGINS - f.right) / AHEAD).clamp(0.0, 1.0));
        let mut all: Vec<_> = bend((x, foot - h), (x + 2.0, foot - 1.2), (r.x + f.end, foot - 0.6)).collect();
        all.push((x, foot));
        p.area_of(&all, i.trail[2]);
    }
    let a = rect(r.x + f.left, foot - f.high, f.right - f.left, f.high);
    let ((q, low), (t, soft)) = (round(a.h), top(a.h));
    p.area_of(&dome(a, q, low), i.side);
    let upper = dome(rect(a.x, a.y, a.w, t), q, soft);
    p.area_of(&upper, i.top[0].mix(i.top[1], 0.5));
    let shine = i.shine.alpha(((a.h - 4.6) / 2.0).clamp(0.0, 1.0));
    p.fill(rect(a.x + 2.6, a.y + 1.4, a.w * 0.34, 1.1), 0.55, shine);
}

pub struct Butter {
    pub visual: ContainerVisual,
    pat: ContainerVisual,
    trail: ContainerVisual,
    props: CompositionPropertySet,
    side: CompositionColorBrush,
    shine: CompositionColorBrush,
    top: Vec<CompositionColorGradientStop>,
    along: Vec<CompositionColorGradientStop>,
    light: Vec<CompositionColorGradientStop>,
    /// What rises behind it, and what has melted in front of it.
    bits: [Layer; 2],
    size: (f32, f32),
    scale: f32,
    /// Which surge it is on.
    surge: Cell<Option<u32>>,
    known: Cell<Option<bool>>,
    ink: Cell<Option<(bool, bool)>>,
    ends: Cell<bool>,
}
impl Butter {
    /// `size`: of what it lies in.
    pub fn new(gfx: &Rc<Gfx>, size: (f32, f32), scale: f32) -> Result<Butter> {
        let (c, k) = (&gfx.compositor, scale);
        let visual = c.CreateContainerVisual()?;
        // They are its own, so it goes on when nobody here holds it any more.
        let props = visual.Properties()?;
        // How far it is and what that follows, on a spring as fast as `o`; how much has come of it, how far it has sunk, and how far the
        // light has run.
        for n in [h!("p"), h!("u"), h!("n"), h!("s"), h!("b")] {
            props.InsertScalar(n, 0.0)?;
        }
        props.InsertScalar(h!("o"), 1.0)?;
        let tie = |v: &dyn Fn() -> Result<CompositionObject>, name: &HSTRING, e: String| -> Result<()> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("b"), &props)?;
            v()?.StartAnimation(name, &x)
        };
        let ([a, z], last, foot) = (self::size(size.0), size.0 - BEGINS, size.1 - FOOT);
        // A spring that swings no more is one that follows another one that only draws near: what lies between the two is its speed.
        let stretch = format!("Clamp({} * b.o * (b.u - b.p), 0, {})", SPEED.0, SPEED.1);
        let plain = format!("({} + b.p * {})", a.0, z.0 - a.0);
        let wide = format!("({plain} * (1 + {stretch} * {}) * (1 + {SPREADS} * b.s))", STRETCH.0);
        let full = format!("(({} + {} * Pow(Max(b.p, 0), {LOSES})) * (1 - {stretch} * {}))", a.1, z.1 - a.1, STRETCH.1);
        let high = format!("Lerp(Lerp({TRAIL}, {full}, b.n), {TRAIL}, b.s)");
        let right = format!("Lerp({BEGINS} + {plain} + b.p * ({} - {plain}), {last}, b.s)", last - BEGINS);
        let left = format!("({right} - {wide})");
        let end = format!("Min({last}, {right} + {AHEAD})");
        // Where the light is, and with it the end of the trail.
        let light = format!("Lerp({last}, {BEGINS}, b.b)");
        let gone = "(b.b > 0 ? 0 : 1)";

        // A rectangle with round corners, all of it following the numbers. The outline may begin further to the left than what is seen.
        let cut = |x: &str, y: &str, w: &str, h: &str, q: &str, before: f32| -> Result<SpriteVisual> {
            let (v, geo) = (c.CreateSpriteVisual()?, c.CreateRoundedRectangleGeometry()?);
            tie(&|| v.cast(), h!("Offset"), format!("Vector3(({x}) * {k}, ({y}) * {k}, 0)"))?;
            tie(&|| v.cast(), h!("Size"), format!("Vector2(({w}) * {k}, ({h}) * {k})"))?;
            tie(&|| geo.cast(), h!("Size"), format!("Vector2(({w} + {before}) * {k}, ({h}) * {k})"))?;
            tie(&|| geo.cast(), h!("CornerRadius"), format!("Vector2(({q}) * {k}, ({q}) * {k})"))?;
            geo.SetOffset(Vector2 { X: -before * k, Y: 0.0 })?;
            v.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
            Ok(v)
        };
        let grade = |at: &[f32], across: bool| -> Result<(CompositionLinearGradientBrush, Vec<CompositionColorGradientStop>)> {
            let brush = c.CreateLinearGradientBrush()?;
            brush.SetEndPoint(if across { Vector2 { X: 1.0, Y: 0.0 } } else { Vector2 { X: 0.0, Y: 1.0 } })?;
            let stops = at.iter().map(|at| c.CreateColorGradientStopWithOffsetAndColor(*at, ui_color(Color::WHITE.alpha(0.0)))).collect::<Result<Vec<_>>>()?;
            stops.iter().try_for_each(|s| brush.ColorStops()?.Append(s))?;
            Ok((brush, stops))
        };
        let half = (TRAIL / 2.0).to_string();
        let line = foot - TRAIL;
        let long = format!("Max({TRAIL}, (b.b > 0 ? {light} : {end}) - {BEGINS})");
        let (from, line_, thick) = (BEGINS.to_string(), line.to_string(), TRAIL.to_string());
        let strip = cut(&from, &line_, &long, &thick, &half, 0.0)?;
        let (brush, along) = grade(&[0.0, MIDDLE, 1.0], true)?;
        strip.SetBrush(&brush)?;
        // It is as light as what rises where that begins.
        let near = format!("Clamp(({left} - {BEGINS}) / {ROOM}, 0, 1)");
        tie(&|| brush.cast(), h!("EndPoint"), format!("Vector2(Clamp(({left} - {} * {near} - {BEGINS}) / ({end} - {BEGINS}), 0.05, 1), 0)", RISE.1 - 1.0))?;

        let bits = [gfx.layer()?, gfx.layer()?];
        // How far up the trail comes behind it, in parts, and how much room there is for that.
        let up = format!("(Clamp({high} - {TRAIL}, 0, {0}) / {0})", RISE.0);
        // In front there is less of it where it has no more way to go.
        let front = format!("({up} * Clamp(({last} - {right}) / {AHEAD}, 0, 1))");
        let [behind, ahead] = &bits;
        behind.visual.SetCenterPoint(Vector3 { X: RISE.1 * k, Y: RISE.0 * k, Z: 0.0 })?;
        tie(&|| behind.visual.cast(), h!("Offset"), format!("Vector3(({left} - {}) * {k}, {}, 0)", RISE.1, (line - RISE.0) * k))?;
        tie(&|| behind.visual.cast(), h!("Scale"), format!("Vector3({near}, {near} * {up}, 1)"))?;
        ahead.visual.SetCenterPoint(Vector3 { X: 0.0, Y: MELTED.1 * k, Z: 0.0 })?;
        tie(&|| ahead.visual.cast(), h!("Offset"), format!("Vector3(({right} - 2) * {k}, {}, 0)", (foot - MELTED.1) * k))?;
        tie(&|| ahead.visual.cast(), h!("Scale"), format!("Vector3(({end} - {right} + 2) / {}, ({TRAIL} + 1.5 * {front}) / {}, 1)", MELTED.0, MELTED.1))?;
        for b in &bits {
            tie(&|| b.visual.cast(), h!("Opacity"), gone.into())?;
        }

        let [side, shine] = [0, 1].map(|_| c.CreateColorBrush());
        let (side, shine) = (side?, shine?);
        // Two of them one over the other are one with other corners at its foot than at its top. Where both are they have the same colour.
        let y = format!("({foot} - {high})");
        let (q, low) = (format!("Min(3.8, {high} * 0.45)"), format!("Min(1.6, {high} * 0.3)"));
        let body = [cut(&left, &y, &wide, &high, &q, 0.0)?, cut(&left, &format!("{y} + {high} * {}", 1.0 - LOWER), &wide, &format!("({high} * {LOWER})"), &low, 0.0)?];
        body.iter().try_for_each(|b| b.SetBrush(&side))?;
        let upper = format!("({high} - Min(2.4, {high} * 0.27))");
        let cap = [cut(&left, &y, &wide, &upper, &q, 0.0)?, cut(&left, &format!("{y} + {upper} * {}", 1.0 - LOWER), &wide, &format!("({upper} * {LOWER})"), &format!("Min(2.6, {upper} * 0.4)"), 0.0)?];
        let mut top = vec![];
        for b in &cap {
            let (brush, stops) = grade(&[0.0, 1.0], false)?;
            b.SetBrush(&brush)?;
            top.extend(stops);
        }
        let gleam = cut(&format!("({left} + 2.6)"), &format!("({y} + 1.4)"), &format!("({wide} * 0.34)"), "1.1", "0.55", 0.0)?;
        gleam.SetBrush(&shine)?;
        tie(&|| gleam.cast(), h!("Opacity"), format!("Clamp(({high} - 4.6) / 2, 0, 1)"))?;
        let pat = c.CreateContainerVisual()?;
        for v in body.iter().chain(&cap).chain([&gleam]) {
            pat.Children()?.InsertAtTop(v)?;
        }
        tie(&|| pat.cast(), h!("Opacity"), "1 - Clamp((b.s - 0.648) / 0.352, 0, 1)".into())?;

        // It ends round, like the trail, and begins with nothing.
        let shaft = cut(&format!("Max({BEGINS}, {light} - {LIGHT})"), &line_, &format!("Max(0.01, Min({LIGHT}, {light} - {BEGINS}))"), &thick, &half, TRAIL)?;
        let (brush, light) = grade(&[0.0, 1.0], true)?;
        shaft.SetBrush(&brush)?;
        tie(&|| shaft.cast(), h!("Opacity"), "(b.b > 0 ? 1 : 0)".into())?;

        let trail = c.CreateContainerVisual()?;
        for v in [&strip, &bits[0].visual, &bits[1].visual, &shaft] {
            trail.Children()?.InsertAtTop(v)?;
        }
        tie(&|| visual.cast(), h!("Opacity"), "(b.b > 0.999 ? 0 : 1)".into())?;
        visual.Children()?.InsertAtTop(&trail)?;
        visual.Children()?.InsertAtTop(&pat)?;
        visual.SetSize(Vector2 { X: size.0 * k, Y: size.1 * k })?;
        trail.SetOpacity(0.0)?;
        Ok(Butter { visual, pat, trail, props, side, shine, top, along, light, bits, size, scale, surge: Cell::new(None), known: Cell::new(None), ink: Cell::new(None), ends: Cell::new(false) })
    }
    pub fn size(&self) -> (f32, f32) {
        self.size
    }
    /// Its colours. `time`: how long it takes to get another one.
    fn dye(&self, dark: bool, held: bool, time: Duration) -> Result<()> {
        let was = self.ink.replace(Some((dark, held)));
        if was == Some((dark, held)) {
            return Ok(());
        }
        let (i, time) = (ink(dark, held), if was.is_none() { Duration::ZERO } else { time });
        crate::glass::tint(&self.side, i.side, time)?;
        crate::glass::tint(&self.shine, i.shine, time)?;
        for (s, c) in
            self.top.iter().zip([i.top[0], i.top[1], i.top[0].mix(i.top[1], 1.0 - LOWER), i.top[1]]).chain(self.along.iter().zip(i.trail)).chain(self.light.iter().zip([i.light.alpha(0.0), i.light]))
        {
            recolor(s, c, time)?;
        }
        let [behind, ahead] = &self.bits;
        behind.paint(RISEN.0, RISEN.1, self.scale, |p| risen(p, i.trail[2]))?;
        ahead.paint(MELTED.0, MELTED.1, self.scale, |p| melted(p, i.trail[2]))
    }
    /// `way` is how it moves, the `surge`-th time it has set out. `known`: whether anybody can say how far it is. `held`: nothing comes at the
    /// moment. `moves`: without that there is only the trail.
    #[expect(clippy::too_many_arguments, reason = "each of them is one thing about it")]
    pub fn show(&self, way: &Animated, surge: u32, known: bool, held: bool, dark: bool, moves: bool, now: Instant, time: Duration) -> Result<()> {
        self.dye(dark, held, time)?;
        if self.known.replace(Some(known)) != Some(known) {
            fade(&self.trail, None, known as u8 as f32, time, Duration::ZERO)?;
            self.pat.SetIsVisible(moves || !known)?;
        }
        let was = self.surge.replace(Some(surge));
        if was == Some(surge) {
            return Ok(());
        }
        if was.is_none() {
            if moves {
                self.run(h!("n"), 1.0, COMES, Duration::ZERO, COMING)?;
            } else {
                put(&self.props, h!("n"), 1.0)?;
            }
        }
        let ((x, v), to, s) = (way.at(now), way.target(), way.spring);
        if way.settled(now) || !moves {
            return [h!("p"), h!("u")].into_iter().try_for_each(|n| put(&self.props, n, to));
        }
        put(&self.props, h!("o"), s.omega)?;
        let ahead = x + v / s.omega;
        // One that is there already goes on from where it is on the screen.
        let first = was.is_none();
        self.spring(h!("p"), first.then_some(x), v, to, s)?;
        self.spring(h!("u"), first.then_some(ahead), s.omega * (to - ahead), to, s)
    }
    fn spring(&self, name: &HSTRING, from: Option<f32>, speed: f32, to: f32, s: Spring) -> Result<()> {
        let a = self.props.Compositor()?.CreateSpringScalarAnimation()?;
        a.SetDampingRatio(s.zeta)?;
        a.SetPeriod(span(s.period()))?;
        if let Some(f) = from {
            a.SetInitialValue(&single(f)?)?;
        }
        a.SetInitialVelocity(speed)?;
        a.SetFinalValue(&single(to)?)?;
        self.props.StartAnimation(name, &a)
    }
    fn run(&self, name: &HSTRING, to: f32, time: Duration, after: Duration, curve: Curve) -> Result<()> {
        let c = self.props.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &along(&c, curve)?)?;
        a.SetDuration(span(time))?;
        if !after.is_zero() {
            a.SetDelayTime(span(after))?;
        }
        self.props.StartAnimation(name, &a)
    }
    /// It is there, and all of it: it sinks into the trail, and the light takes that away. After `OVER` nothing is left.
    pub fn end(&self) -> Result<()> {
        if self.ends.replace(true) {
            return Ok(());
        }
        fade(&self.trail, None, 1.0, SINKS, Duration::ZERO)?;
        [h!("p"), h!("u")].into_iter().try_for_each(|n| put(&self.props, n, 1.0))?;
        self.run(h!("s"), 1.0, SINKS, Duration::ZERO, SOFT)?;
        self.run(h!("b"), 1.0, RUNS, WAITS, SOFT)
    }
    /// It is not wanted any more.
    pub fn leave(&self, time: Duration) -> Result<()> {
        for v in [&self.trail, &self.pat] {
            fade(v, None, 0.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_gets_smaller_and_stays_where_it_belongs() {
        for wide in [204.0, 34.0] {
            let all: Vec<Form> = (0..=100).map(|i| form(wide, i as f32 / 100.0, 0.0)).collect();
            assert!(all.windows(2).all(|w| w[1].right > w[0].right && w[1].high < w[0].high && w[1].left > w[0].left));
            assert!((all[0].left - BEGINS).abs() < 1e-3 && (all[100].right - (wide - BEGINS)).abs() < 1e-3);
            for f in &all {
                let fast = form(wide, 0.5, 9.0);
                let calm = form(wide, 0.5, 0.0);
                assert!((fast.right - fast.left) / (calm.right - calm.left) < 1.14 && fast.high / calm.high > 0.95);
                assert!(f.end <= wide - BEGINS + 1e-3);
            }
        }
        let (a, z) = (form(204.0, 0.0, 0.0), form(204.0, 1.0, 0.0));
        assert_eq!((a.right - a.left, a.high), (18.0, 10.0));
        assert!((z.right - z.left - 8.0).abs() < 1e-3 && (z.high - 4.4).abs() < 1e-3);
    }
}
