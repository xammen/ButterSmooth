//! Two small things that go with a new version: the bubble in which the packet says something, and the line of butter that runs
//! along the bar once the version is there. Both are painted once, and then everything about them is the compositor's. Sizes are
//! physical pixels.
use crate::cut::Clip;
use crate::glass::{along, fade, go, put, scale, span, ui_color};
use crate::play::jump;
use crate::{Gfx, Glass, Layer, Painter};
use smooth_motion::{Curve, Spring};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// How large one of its pixels is, how many of them it is high, and where its tail comes out, from the nearer end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cells {
    pub k: f32,
    pub high: i32,
    pub tail: i32,
    /// Pixels for a unit of the interface.
    unit: f32,
}
/// Rows of the tail, and what each corner leaves out, row by row.
const TAIL: i32 = 2;
const CUT: [i32; 2] = [2, 1];
/// So much of the end with the tail stays where it is.
const END: i32 = 4;

impl Cells {
    /// `scale`: pixels for a unit of the interface. It is always about 22 units high and always made of whole pixels.
    pub fn new(scale: f32) -> Cells {
        let k = (2.0 * scale).floor().max(1.0);
        Cells { k, high: (22.0 * scale / k).round() as i32, tail: (15.0 * scale / k).round() as i32, unit: scale }
    }
    pub fn height(&self) -> f32 {
        (self.high + TAIL) as f32 * self.k
    }
    /// The width that has room for so much and is made of whole pixels.
    pub fn width(&self, room: f32) -> f32 {
        ((room / self.k).ceil() * self.k).max((2 * self.tail) as f32 * self.k)
    }
    /// With just enough room for the dots it stands with its middle on its tail.
    pub fn least(&self) -> f32 {
        (2 * self.tail) as f32 * self.k
    }
    /// The first and the last pixel of a row in the body that is `w` wide, the last one not included.
    fn row(&self, y: i32, w: i32) -> (i32, i32) {
        let c = CUT.get(y.min(self.high - 1 - y) as usize).copied().unwrap_or(0);
        (c, w - c)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub fill: Color,
    /// Its lowest row: all the shade there is.
    pub low: Color,
    pub dot: Color,
}
/// How it is said.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// For how long it writes, and how often the dots go round meanwhile. Without any it says it at once.
    pub writes: Duration,
    pub rounds: i32,
    pub widens: Duration,
    /// `None`: nothing moves, it only fades.
    pub pop: Option<Spring>,
    pub fades: Duration,
}

/// Which way it opens from its tail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// To the right, because on the left there is no room.
    pub right: bool,
    /// It hangs under a bar at the upper edge.
    pub below: bool,
}
pub struct Bubble {
    pub root: ContainerVisual,
    cells: Cells,
    way: Way,
    pub width: f32,
    left: f32,
    /// How it moves when it has to. `None`: it does not.
    on: Option<Spring>,
    _keep: Vec<Layer>,
}
impl Bubble {
    /// `tip`: where its tail ends. `words`: how wide they are, and `write` paints them into a layer that wide and as high as the
    /// body. `pad`: the air beside them.
    #[allow(clippy::too_many_arguments)]
    pub fn new(gfx: &Rc<Gfx>, tip: (f32, f32), cells: Cells, way: Way, words: f32, pad: f32, ink: Ink, pace: Pace, write: impl Fn(&mut Painter)) -> Result<Bubble> {
        let c = &gfx.compositor;
        let Cells { k, high, tail, unit } = cells;
        let (w, h) = (cells.width(words + 2.0 * pad), cells.height());
        let (body, least) = (high as f32 * k, if pace.writes.is_zero() { w } else { cells.least() });
        let wide = (w / k) as i32;
        let more = w - least;
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2 { X: w, Y: h })?;
        // Everything is drawn as if it opened to the left and stood above, and mirrored where it does not.
        let x = |x: f32, w2: f32| if way.right { w - x - w2 } else { x };
        let top = if way.below { TAIL as f32 * k } else { 0.0 };
        // `all`: how wide what is painted here is, and it begins at pixel 0 of the bubble.
        let rows = |p: &mut Painter, from: i32, to: i32, all: i32| {
            for y in 0..high {
                let (a, b) = cells.row(y, wide);
                let (a, b) = (a.max(from), b.min(to));
                if a < b {
                    let shade = y == high - 1;
                    p.fill(rect(x_of(way.right, a, b - a, all) as f32 * k, top + y as f32 * k, (b - a) as f32 * k, k), 0.0, if shade { ink.low } else { ink.fill });
                }
            }
        };
        // The end with the tail and all of what is between the ends. A window onto it opens as it widens.
        let main = gfx.layer()?;
        main.paint(w, h, 1.0, |p| {
            // One pixel of it lies under the other end, or a line would show between them on their way.
            rows(p, END - 1, wide, wide);
            for (i, (from, n)) in [(0, (1, 3)), (1, (0, 1))] {
                let y = if way.below { TAIL - 1 - i } else { high + i };
                let left = wide - tail - from;
                p.fill(rect(x_of(way.right, left, n, wide) as f32 * k, y as f32 * k, n as f32 * k, k), 0.0, ink.fill);
            }
        })?;
        let window = c.CreateContainerVisual()?;
        window.SetSize(Vector2 { X: w, Y: h })?;
        let clip = c.CreateInsetClip()?;
        window.SetClip(&clip)?;
        window.Children()?.InsertAtTop(&main.visual)?;
        root.Children()?.InsertAtTop(&window)?;
        // The other end, which goes out.
        let cap = gfx.layer()?;
        let end = END as f32 * k;
        cap.paint(end, h, 1.0, |p| rows(p, 0, END, END))?;
        root.Children()?.InsertAtTop(&cap.visual)?;
        let inset = if way.right { h!("RightInset") } else { h!("LeftInset") };
        let toward = |v: f32| if way.right { -v } else { v };
        let widen = |o: &CompositionObject, name: &HSTRING, from: f32, to: f32| move_to(o, name, from, to, pace.widens, pace.writes, OUT);
        widen(&clip.cast()?, inset, more + end - k, end - k)?;
        widen(&cap.visual.cast()?, h!("Offset.X"), x(more, end), x(0.0, end))?;

        // The words go out with that end, and what has no room yet is not seen.
        let text = gfx.layer()?;
        text.paint(words / unit, body / unit, unit, write)?;
        let page = c.CreateContainerVisual()?;
        page.SetSize(Vector2 { X: w, Y: h })?;
        let hem = c.CreateInsetClip()?;
        page.SetClip(&hem)?;
        page.Children()?.InsertAtTop(&text.visual)?;
        root.Children()?.InsertAtTop(&page)?;
        let left = ((w - words) / 2.0).floor();
        text.visual.SetOffset(Vector3 { X: left, Y: top, Z: 0.0 })?;
        if way.right {
            // They begin where they stay, and are uncovered from there.
            widen(&hem.cast()?, h!("RightInset"), more + (pad / 2.0).floor(), 0.0)?;
        } else {
            hem.SetRightInset((pad / 2.0).floor())?;
            widen(&text.visual.cast()?, h!("Offset.X"), left + more, left)?;
        }
        let keep = vec![main, cap, text];
        if !pace.writes.is_zero() {
            fade(&keep[2].visual, Some(0.0), 1.0, pace.widens.mul_f32(0.6), pace.writes + pace.widens.mul_f32(0.15))?;
            // Three dots, one after the other.
            let size = (3.0 * k / 2.0).round();
            let step = 2.0 * size;
            let from = (least - 2.0 * step - size) / 2.0;
            for i in 0..3 {
                let dot = c.CreateSpriteVisual()?;
                dot.SetBrush(&c.CreateColorBrushWithColor(ui_color(ink.dot))?)?;
                dot.SetSize(Vector2 { X: size, Y: size })?;
                let at = (if way.right { 0.0 } else { more }) + (from + i as f32 * step).round();
                let y = top + ((body - size) / 2.0).round();
                dot.SetOffset(Vector3 { X: at, Y: y, Z: 0.0 })?;
                root.Children()?.InsertAtTop(&dot)?;
                let round = pace.writes / pace.rounds.max(1) as u32;
                let a = c.CreateScalarKeyFrameAnimation()?;
                let (rise, fall) = (along(c, [(0.33, 0.67), (0.67, 1.0)])?, along(c, [(0.33, 0.0), (0.67, 0.33)])?);
                let begin = 0.06 + i as f32 * 0.24;
                a.InsertKeyFrame(0.0, y)?;
                a.InsertKeyFrame(begin, y)?;
                a.InsertKeyFrameWithEasingFunction(begin + 0.18, y - size, &rise)?;
                a.InsertKeyFrameWithEasingFunction(begin + 0.36, y, &fall)?;
                a.InsertKeyFrame(1.0, y)?;
                a.SetDuration(span(round))?;
                a.SetIterationCount(pace.rounds.max(1))?;
                dot.StartAnimation(h!("Offset.Y"), &a)?;
                // They go along a little, and become the words.
                move_to(&dot.cast()?, h!("Offset.X"), at, at - toward(more * 0.4), pace.widens, pace.writes, OUT)?;
                fade(&dot, Some(1.0), 0.0, pace.widens.mul_f32(0.4), pace.writes)?;
            }
        }

        let foot = (x(w - tail as f32 * k + k / 2.0, 0.0), if way.below { 0.0 } else { h });
        root.SetCenterPoint(Vector3 { X: foot.0, Y: foot.1, Z: 0.0 })?;
        let left = (tip.0 - foot.0).round();
        root.SetOffset(Vector3 { X: left, Y: (tip.1 - foot.1).round(), Z: 0.0 })?;
        fade(&root, Some(0.0), 1.0, pace.fades, Duration::ZERO)?;
        scale(&root, pace.pop.map(|_| 0.62), 1.0, pace.pop, Duration::ZERO)?;
        Ok(Bubble { root, cells, way, width: w, left, on: pace.pop.map(|_| Spring { omega: 26.0, zeta: 1.0 }), _keep: keep })
    }
    /// Where it can be clicked: as wide as it is with the dots, or with the words.
    pub fn place(&self, says: bool) -> Result<Rect> {
        let (left, top, h) = (self.left, self.root.Offset()?.Y, self.cells.high as f32 * self.cells.k);
        let w = if says { self.width } else { self.cells.least() };
        Ok(rect(if self.way.right { left } else { left + self.width - w }, top + if self.way.below { TAIL as f32 * self.cells.k } else { 0.0 }, w, h))
    }
    /// Its tail goes there: what it belongs to has moved.
    pub fn follow(&mut self, x: f32) -> Result<()> {
        let to = (x - self.root.CenterPoint()?.X).round();
        if to == std::mem::replace(&mut self.left, to) {
            return Ok(());
        }
        go(&self.root, h!("Offset.X"), None, to, self.on, Duration::ZERO)
    }
    /// Back into what it came out of.
    pub fn leave(&self, on: Option<Spring>, time: Duration) -> Result<()> {
        if on.is_some() {
            scale(&self.root, None, 0.55, on, Duration::ZERO)?;
        }
        fade(&self.root, None, 0.0, time, Duration::ZERO)
    }
}
/// Where `n` pixels from `at` on lie in a row of `all` when it is mirrored.
fn x_of(mirrored: bool, at: i32, n: i32, all: i32) -> i32 {
    if mirrored {
        all - at - n
    } else {
        at
    }
}
/// Fast at first, and it comes to rest.
const OUT: Curve = [(0.22, 0.75), (0.3, 1.0)];
fn move_to(o: &CompositionObject, name: &HSTRING, from: f32, to: f32, time: Duration, after: Duration, curve: Curve) -> Result<()> {
    if time.is_zero() || from == to {
        return put(o, name, to);
    }
    let c = o.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, from)?;
    a.InsertKeyFrameWithEasingFunction(1.0, to, &along(&c, curve)?)?;
    a.SetDuration(span(time))?;
    a.SetDelayTime(span(after))?;
    a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    o.StartAnimation(name, &a)
}

/// How long the line is on a bar of up to `BAR`, in units of the interface.
const LONG: f32 = 290.0;
const BAR: f32 = 1100.0;
/// Begins and ends gently.
const PASS: Curve = [(0.455, 0.03), (0.515, 0.955)];

/// The line of butter on its way.
pub struct Line {
    pub root: ContainerVisual,
    _strip: Layer,
    from: f32,
    to: f32,
    time: Duration,
    after: Duration,
    /// How much longer than usual it is.
    long: f32,
}
/// Always the same for the same number, 0 to 1.
fn chance(i: i32) -> f32 {
    let s = (i as f32 * 127.1 + 3.7).sin() * 43758.547;
    s - s.floor()
}
/// How high it is `d` units behind its head, in its own pixels.
fn swell(d: f32, i: i32) -> i32 {
    let left = 1.0 - d / LONG;
    // Its thick part, and where it begins to thin out, go by how long it is.
    match () {
        _ if left < 0.3 && chance(i) > left * 3.2 => 0,
        _ if d < 4.0 => 1,
        _ if d < 8.0 => 2,
        _ if d < 55.0 * left => 3,
        _ if left > 0.42 + 0.12 * chance(i >> 2) => 2,
        _ => 1,
    }
}
impl Line {
    /// How much longer than usual it is on a bar that is `wide`, and how much more time it takes there: it is not faster on a wide one, up to
    /// a point, because what rushes by at the edge of a large screen is not seen.
    fn drawn_out(wide: f32) -> (f32, f32) {
        let long = (wide / BAR).clamp(1.0, 1.6);
        (long, ((wide + LONG * long) / (BAR + LONG)).clamp(1.0, 1.8))
    }
    /// Along the lower edge of each of `beds`, which have round corners, from the right end of all of them to the left.
    /// `cols`: its upper edge at the head and behind it, what is below, and its lowest row. `time` is what it takes on a bar of the usual width.
    pub fn new(gfx: &Rc<Gfx>, beds: &[(Rect, f32)], unit: f32, cols: [Color; 4], time: Duration, after: Duration) -> Result<Line> {
        let c = &gfx.compositor;
        let left = beds.iter().map(|b| b.0.x).fold(f32::MAX, f32::min);
        let right = beds.iter().map(|b| b.0.right()).fold(f32::MIN, f32::max);
        let (long, slow) = Self::drawn_out((right - left) / unit);
        let time = time.mul_f32(slow);
        let k = (2.5 * unit).round().max(1.0);
        let n = (LONG * long * unit / k) as i32;
        let (w, h) = (n as f32 * k, 3.0 * k);
        let strip = gfx.layer()?;
        strip.paint(w, h, 1.0, |p| {
            for i in 0..n {
                let d = i as f32 * k / unit / long;
                let high = swell(d, i);
                for q in 0..high {
                    let col = match q {
                        _ if q == high - 1 => cols[(d > 16.0) as usize],
                        0 => cols[3],
                        _ => cols[2],
                    };
                    p.fill(rect(i as f32 * k, h - (q + 1) as f32 * k, k, k), 0.0, col);
                }
            }
        })?;
        let root = c.CreateContainerVisual()?;
        let (from, to) = (right - 18.0 * unit, left - w - 20.0 * unit);
        for (r, radius) in beds {
            let clip = Clip::still(c, *r, *radius)?;
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(strip.brush())?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: from, Y: r.bottom() - h, Z: 0.0 })?;
            clip.inner.Children()?.InsertAtTop(&v)?;
            root.Children()?.InsertAtTop(&clip.outer)?;
            v.StartAnimation(h!("Offset.X"), &pass(c, from, to, time, after)?)?;
        }
        // Until it sets out nothing of it is there.
        root.SetOpacity(0.0)?;
        fade(&root, Some(0.0), 1.0, Duration::from_millis(60), after)?;
        Ok(Line { root, _strip: strip, from, to, time, after, long })
    }
    pub fn time(&self) -> Duration {
        self.time
    }
    /// When its head is at `x`, counted from when it sets out.
    pub fn passes(&self, x: f32) -> Duration {
        let e = ((self.from - x) / (self.from - self.to)).clamp(0.0, 1.0);
        self.time.mul_f32(if e < 0.5 { (e / 2.0).sqrt() } else { 1.0 - ((1.0 - e) / 2.0).sqrt() })
    }
}
/// The way of the line, which its light takes as well.
fn pass(c: &Compositor, from: f32, to: f32, time: Duration, after: Duration) -> Result<ScalarKeyFrameAnimation> {
    let a = c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, from)?;
    a.InsertKeyFrameWithEasingFunction(1.0, to, &along(c, PASS)?)?;
    a.SetDuration(span(time))?;
    a.SetDelayTime(span(after))?;
    Ok(a)
}

/// Light in the ground of a bar, while the butter passes. It has no picture: the compositor works it out.
pub struct Light {
    visual: SpriteVisual,
    /// It goes along with the line. Otherwise it stays where it is, and is one beat.
    pub sweeps: bool,
    /// For how long there is something to see of it, counted from now.
    pub time: Duration,
}
/// How far the light reaches ahead of the tip and behind it, and up from the lower edge of the bar, in units of the interface.
const AHEAD: f32 = 130.0;
const BEHIND: f32 = 280.0;
const UP: f32 = 92.0;
/// The part of a beat in which it gets brighter.
const RISE: f32 = 0.26;
impl Light {
    fn new(glass: &Glass, col: Color, sweeps: bool, time: Duration) -> Result<(Light, CompositionRadialGradientBrush)> {
        let c = glass.root.Compositor()?;
        let (visual, g) = (c.CreateSpriteVisual()?, c.CreateRadialGradientBrush()?);
        // Round on top, and without an edge where it ends.
        const STEPS: i32 = 10;
        for i in 0..=STEPS {
            let at = i as f32 / STEPS as f32;
            let a = (at * std::f32::consts::FRAC_PI_2).cos().powi(2);
            g.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col.alpha(col.a * a)))?)?;
        }
        visual.SetBrush(&g)?;
        visual.SetOpacity(0.0)?;
        Ok((Light { visual, sweeps, time }, g))
    }
    /// Around the tip of the line all the way, brightest right at it. `bed`: what the line runs along in this glass.
    pub fn sweep(glass: &Glass, line: &Line, bed: Rect, unit: f32, col: Color, rises: Duration) -> Result<Light> {
        let (light, g) = Light::new(glass, col, true, line.after + line.time)?;
        let (ahead, all, up) = (AHEAD * line.long * unit, (AHEAD + BEHIND) * line.long * unit, UP * unit);
        // It is higher than the bar on both sides, so there is enough of it if the bar gets another shape meanwhile.
        light.visual.SetSize(Vector2 { X: all, Y: 2.0 * up })?;
        light.visual.SetOffset(Vector3 { X: line.from - ahead, Y: bed.bottom() - up, Z: 0.0 })?;
        g.SetEllipseCenter(Vector2 { X: 0.5, Y: 0.5 })?;
        g.SetEllipseRadius(Vector2 { X: 0.5, Y: 0.5 })?;
        g.SetGradientOriginOffset(Vector2 { X: AHEAD / (AHEAD + BEHIND) - 0.5, Y: 0.0 })?;
        glass.lit(&light.visual)?;
        let c = glass.root.Compositor()?;
        light.visual.StartAnimation(h!("Offset.X"), &pass(&c, line.from - ahead, line.to - ahead, line.time, line.after)?)?;
        fade(&light.visual, Some(0.0), 1.0, rises, line.after)?;
        Ok(light)
    }
    /// One beat `after` a while, `time` long. It begins at `at`, 0 to 1 along the glass, and spreads over all of it.
    pub fn beat(glass: &Glass, at: f32, col: Color, time: Duration, after: Duration) -> Result<Light> {
        let (light, g) = Light::new(glass, col, false, after + time)?;
        let c = glass.root.Compositor()?;
        glass.fill(&light.visual)?;
        // From below, where the butter lies.
        g.SetEllipseCenter(Vector2 { X: at, Y: 1.0 })?;
        glass.lit(&light.visual)?;
        let wide = |x: f32| Vector2 { X: x, Y: 2.0 };
        let spreads = c.CreateVector2KeyFrameAnimation()?;
        spreads.InsertKeyFrame(0.0, wide(0.35))?;
        spreads.InsertKeyFrameWithEasingFunction(1.0, wide(2.4), &along(&c, OUT)?)?;
        spreads.SetDuration(span(time))?;
        spreads.SetDelayTime(span(after))?;
        spreads.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        let beats = c.CreateScalarKeyFrameAnimation()?;
        beats.InsertKeyFrame(0.0, 0.0)?;
        beats.InsertKeyFrameWithEasingFunction(RISE, 1.0, &along(&c, [(0.33, 0.0), (0.4, 1.0)])?)?;
        beats.InsertKeyFrameWithEasingFunction(1.0, 0.0, &along(&c, [(0.35, 0.0), (0.55, 1.0)])?)?;
        beats.SetDuration(span(time))?;
        beats.SetDelayTime(span(after))?;
        beats.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        g.StartAnimation(h!("EllipseRadius"), &spreads)?;
        light.visual.StartAnimation(h!("Opacity"), &beats)?;
        Ok(light)
    }
    pub fn end(&self) -> Result<()> {
        self.visual.Parent()?.Children()?.Remove(&self.visual)
    }
}
/// What stands on it gives way as it passes, and comes down again.
pub fn lift(v: &Visual, up: f32, time: Duration, when: Duration) -> Result<()> {
    jump(v, up, time, when.saturating_sub(time / 2))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn made_of_whole_pixels_at_every_size() {
        for s in [1.0, 1.1, 1.25, 1.35, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0] {
            let c = Cells::new(s);
            assert_eq!(c.k.fract(), 0.0);
            let high = c.high as f32 * c.k / s;
            assert!((20.4..=23.6).contains(&high), "{s}: {high}");
            assert!((13.0..=17.0).contains(&(c.tail as f32 * c.k / s)), "{s}");
            assert_eq!(c.width(101.3) % c.k, 0.0);
            assert!(c.width(1.0) == c.least() && c.width(200.0) >= 200.0);
        }
    }
    #[test]
    fn the_line_is_thick_behind_its_head_and_thins_out() {
        let of = |from: f32, to: f32| (from as i32..to as i32).map(|i| swell(i as f32, i)).sum::<i32>() as f32 / (to - from);
        assert!(of(8.0, 45.0) == 3.0 && of(0.0, 4.0) == 1.0);
        assert!(of(60.0, 110.0) > of(140.0, 170.0) && of(140.0, 170.0) > of(240.0, 290.0));
    }
    #[test]
    fn the_line_takes_its_time_on_a_wide_bar() {
        assert_eq!(Line::drawn_out(700.0), (1.0, 1.0));
        let ((a, s), (b, t)) = (Line::drawn_out(1556.0), Line::drawn_out(2560.0));
        assert!(1.3 < a && a < b && b <= 1.6 && 1.3 < s && s < t && t <= 1.8, "{a} {s} {b} {t}");
    }
}
