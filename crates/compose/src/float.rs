// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A picture that floats over the screens. It is the same in the window of each screen it is on, so it goes from one to the next without
//! a jump. What moves are two boxes: the outer one is where the hand holds it, and it is turned around that; the inner one is the picture
//! around that point. All else hangs on the inner one. The compositor moves them by itself, and at rest nothing moves at all.
//! Sizes are physical pixels.
use crate::cut::nine;
use crate::gfx::{Gfx, Layer};
use crate::glass::{along, fade_along, span};
use smooth_motion::Curve;
use smooth_shapes::color::Color;
use smooth_shapes::Rect;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// The way of something that goes the same part of the rest in each moment, as what is thrown does.
pub const NEARING: Curve = [(0.1, 0.5), (0.3, 1.0)];
/// How far that goes in a moment at its beginning, as a part of all of it, if all of it took one.
pub const FIRST: f32 = 5.0;

/// How far a point is from the edge of a rounded box around the middle. Inside it is less than nothing.
fn beyond((x, y): (f32, f32), half: f32, round: f32) -> f32 {
    let (qx, qy) = (x.abs() - half + round, y.abs() - half + round);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - round
}
/// `c` over what is there, both with their transparency in them already.
fn over(under: [f32; 4], c: Color, much: f32) -> [f32; 4] {
    let a = c.a * much;
    let of = [c.b, c.g, c.r, 1.0];
    std::array::from_fn(|i| of[i] * a + under[i] * (1.0 - a))
}
/// A small picture that is stretched in its middle, so that it lies around a box of any size.
struct Edge {
    brush: CompositionNineGridBrush,
    _layer: Layer,
    /// So far it reaches out of the box.
    out: f32,
}
impl Edge {
    /// `reach`: how far out of the box it goes, `deep`: and how far into it, from its corners on. `paint` is told how far beyond the edge
    /// a point is, and the same for a box that lies `down` a bit.
    fn new(gfx: &Rc<Gfx>, round: f32, reach: f32, deep: f32, down: f32, paint: impl Fn(f32, f32) -> [f32; 4]) -> Result<Edge> {
        let inset = (reach + round + deep).ceil();
        let side = 2.0 * inset + 2.0;
        let (half, mid, n) = (side / 2.0 - reach, side / 2.0, side as usize);
        let mut px = Vec::with_capacity(n * n * 4);
        for y in 0..n {
            for x in 0..n {
                let (x, y) = (x as f32 + 0.5 - mid, y as f32 + 0.5 - mid);
                px.extend(paint(beyond((x, y), half, round), beyond((x, y - down), half, round)).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
            }
        }
        let layer = gfx.layer()?;
        layer.copy((n as u32, n as u32), &px, None)?;
        layer.stretch()?;
        Ok(Edge { brush: nine(&gfx.compositor, layer.brush(), [inset; 4])?, _layer: layer, out: reach })
    }
}
/// How much of a shadow is left so far from the edge of what casts it.
fn shade(d: f32, soft: f32) -> f32 {
    let t = (d / soft).clamp(-1.0, 1.0);
    // Nearly the curve of a blur, and it ends.
    0.5 - 0.5 * (t * (1.5 - 0.5 * t * t))
}
fn covers(d: f32, wide: f32) -> f32 {
    (wide - d + 0.5).clamp(0.0, 1.0)
}

/// What a picture has around it on a screen with `k` pixels for a unit.
pub struct Skin {
    pub k: f32,
    pub round: f32,
    /// So far into the picture it may reach from the corners on, or there is nothing left in the middle to stretch.
    pub deep: f32,
    shape: Edge,
    rest: Edge,
}
impl Skin {
    /// As far as it ever reaches into a picture.
    pub const DEEP: f32 = 22.0;
    pub fn new(gfx: &Rc<Gfx>, k: f32, (round, deep): (f32, f32)) -> Result<Skin> {
        let thin = k.round().max(1.0);
        let shape = Edge::new(gfx, round, 0.0, deep.min(2.0), 0.0, |d, _| [covers(d, 0.0); 4])?;
        let rest = Edge::new(gfx, round, (27.0 * k).ceil(), deep.min(14.0 * k), 7.0 * k, |d, low| {
            let s = over([0.0; 4], Color::BLACK.alpha(0.44), shade(low, 20.0 * k));
            let s = over(s, Color::BLACK.alpha(0.18), covers(d, thin + (0.5 * k).round().max(1.0)));
            over(s, Color::WHITE.alpha(0.22), covers(d, thin))
        })?;
        Ok(Skin { k, round, deep, shape, rest })
    }
}
/// The deeper shadow of what is in the hand. It is large, so it is there only that long.
pub struct Lift(Edge);
impl Lift {
    pub fn new(gfx: &Rc<Gfx>, s: &Skin) -> Result<Lift> {
        let k = s.k;
        Ok(Lift(Edge::new(gfx, s.round, (56.0 * k).ceil(), s.deep, 18.0 * k, |_, low| over([0.0; 4], Color::BLACK.alpha(0.5), shade(low, 38.0 * k)))?))
    }
}
/// The line around the field that a picture would go into.
pub struct Ring(Edge);
impl Ring {
    pub fn new(gfx: &Rc<Gfx>, k: f32, c: Color) -> Result<Ring> {
        let wide = (2.0 * k).round();
        Ok(Ring(Edge::new(gfx, 5.0 * k, wide + 1.0, 2.0, 0.0, |d, _| over([0.0; 4], c, covers(d, wide) * (1.0 - covers(d, 0.0))))?))
    }
    pub fn sprite(&self, gfx: &Gfx) -> Result<SpriteVisual> {
        let v = gfx.compositor.CreateSpriteVisual()?;
        v.SetBrush(&self.0.brush)?;
        v.SetOpacity(0.0)?;
        Ok(v)
    }
    pub fn put(&self, v: &SpriteVisual, r: Rect) -> Result<()> {
        let o = self.0.out;
        v.SetOffset(v3(r.x - o, r.y - o))?;
        v.SetSize(v2(r.w + 2.0 * o, r.h + 2.0 * o))
    }
}
fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

/// The pixels of a picture, in as many of them as it is shown in, and cut to its shape. Every screen shows the same.
pub struct Face {
    layer: Layer,
    brush: CompositionMaskBrush,
}
impl Face {
    pub fn new(gfx: &Rc<Gfx>) -> Result<Face> {
        let (layer, brush) = (gfx.layer()?, gfx.compositor.CreateMaskBrush()?);
        brush.SetSource(layer.brush())?;
        Ok(Face { layer, brush })
    }
    pub fn wear(&self, s: &Skin) -> Result<()> {
        self.brush.SetMask(&s.shape.brush)
    }
    /// Other pixels of the same picture. Until they are seen the old ones are.
    pub fn show(&self, size: (u32, u32), bgra: &[u8]) -> Result<()> {
        self.layer.afresh();
        self.layer.copy(size, bgra, None)?;
        self.layer.stretch()
    }
    pub fn stale(&self) -> bool {
        self.layer.stale()
    }
}

/// A picture on one screen.
pub struct Node {
    pub outer: ContainerVisual,
    inner: ContainerVisual,
    lift: SpriteVisual,
    rest: SpriteVisual,
    pub tools: ContainerVisual,
    /// Somebody else moves them now.
    flies: Cell<bool>,
    grows: Cell<bool>,
    turns: Cell<bool>,
}
fn begin(v: &impl Interface, name: &HSTRING, a: &impl Interface) -> Result<()> {
    v.cast::<CompositionObject>()?.StartAnimation(name, &a.cast::<CompositionAnimation>()?)
}
fn stop(v: &impl Interface, name: &HSTRING) -> Result<()> {
    v.cast::<CompositionObject>()?.StopAnimation(name)
}
fn send3(v: &ContainerVisual, (x, y): (f32, f32), time: Duration) -> Result<()> {
    let c = v.Compositor()?;
    let a = c.CreateVector3KeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(1.0, v3(x, y), &along(&c, NEARING)?)?;
    a.SetDuration(span(time))?;
    begin(v, h!("Offset"), &a)
}
impl Node {
    pub fn new(gfx: &Rc<Gfx>, face: &Face, skin: &Skin) -> Result<Node> {
        let c = &gfx.compositor;
        let (outer, inner, tools) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        outer.Children()?.InsertAtTop(&inner)?;
        let sprite = || -> Result<SpriteVisual> {
            let v = c.CreateSpriteVisual()?;
            v.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            inner.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        let (lift, rest, image) = (sprite()?, sprite()?, sprite()?);
        lift.SetOpacity(0.0)?;
        image.SetBrush(&face.brush)?;
        // Turned a little it has no steps along its edges.
        image.SetBorderMode(CompositionBorderMode::Soft)?;
        tools.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        tools.SetOpacity(0.0)?;
        inner.Children()?.InsertAtTop(&tools)?;
        let n = Node { outer, inner, lift, rest, tools, flies: Cell::new(false), grows: Cell::new(false), turns: Cell::new(false) };
        n.wear(skin)?;
        Ok(n)
    }
    fn hang(v: &SpriteVisual, e: &Edge) -> Result<()> {
        v.SetBrush(&e.brush)?;
        v.SetOffset(v3(-e.out, -e.out))?;
        v.SetSize(v2(2.0 * e.out, 2.0 * e.out))
    }
    pub fn wear(&self, s: &Skin) -> Result<()> {
        Self::hang(&self.rest, &s.rest)
    }
    /// It is in the hand: it casts a deeper shadow.
    pub fn lifted(&self, by: &Lift, time: Duration) -> Result<()> {
        Self::hang(&self.lift, &by.0)?;
        fade_along(&self.lift, None, 1.0, time, Duration::ZERO, NEARING)
    }
    pub fn lowered(&self, time: Duration) -> Result<()> {
        fade_along(&self.lift, None, 0.0, time, Duration::ZERO, NEARING)
    }
    /// The deeper shadow has gone, and what it was painted on may go as well.
    pub fn bare(&self) -> Result<()> {
        self.lift.SetBrush(None)
    }
    /// The hand is there.
    pub fn at(&self, (x, y): (f32, f32)) -> Result<()> {
        if self.flies.replace(false) {
            stop(&self.outer, h!("Offset"))?;
        }
        self.outer.SetOffset(v3(x, y))
    }
    pub fn fly(&self, to: (f32, f32), time: Duration) -> Result<()> {
        if time.is_zero() {
            return self.at(to);
        }
        self.flies.set(true);
        send3(&self.outer, to, time)
    }
    /// The picture lies like this around the hand.
    pub fn lies(&self, r: Rect) -> Result<()> {
        if self.grows.replace(false) {
            stop(&self.inner, h!("Offset"))?;
            stop(&self.inner, h!("Size"))?;
        }
        self.inner.SetOffset(v3(r.x, r.y))?;
        self.inner.SetSize(v2(r.w, r.h))
    }
    pub fn grow(&self, r: Rect, time: Duration) -> Result<()> {
        if time.is_zero() {
            return self.lies(r);
        }
        self.grows.set(true);
        send3(&self.inner, (r.x, r.y), time)?;
        let c = self.inner.Compositor()?;
        let a = c.CreateVector2KeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, v2(r.w, r.h), &along(&c, NEARING)?)?;
        a.SetDuration(span(time))?;
        begin(&self.inner, h!("Size"), &a)
    }
    /// It hangs a little behind the hand, and is straight again by itself once that rests.
    pub fn sway(&self, degrees: f32, time: Duration) -> Result<()> {
        self.turns.set(true);
        let c = self.outer.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let ease = along(&c, NEARING)?;
        a.InsertKeyFrameWithEasingFunction(0.3, degrees, &ease)?;
        a.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease)?;
        a.SetDuration(span(time))?;
        begin(&self.outer, h!("RotationAngleInDegrees"), &a)
    }
    pub fn straight(&self) -> Result<()> {
        if self.turns.replace(false) {
            stop(&self.outer, h!("RotationAngleInDegrees"))?;
            self.outer.SetRotationAngleInDegrees(0.0)?;
        }
        Ok(())
    }
    /// Something that hangs on the picture: at a part of its size, and so many pixels from there.
    pub fn hangs(&self, on: &ContainerVisual, what: &Layer, (rx, ry): (f32, f32), (x, y): (f32, f32)) -> Result<SpriteVisual> {
        let v = self.outer.Compositor()?.CreateSpriteVisual()?;
        v.SetBrush(what.brush())?;
        v.SetSize(what.visual.Size()?)?;
        v.SetRelativeOffsetAdjustment(v3(rx, ry))?;
        v.SetOffset(v3(x, y))?;
        on.Children()?.InsertAtTop(&v)?;
        Ok(v)
    }
    pub fn inner(&self) -> &ContainerVisual {
        &self.inner
    }
}
pub fn fade(v: &impl Interface, to: f32, time: Duration) -> Result<()> {
    fade_along(v, None, to, time, Duration::ZERO, NEARING)
}
/// The same after a while.
pub fn fade_late(v: &impl Interface, to: f32, time: Duration, late: Duration) -> Result<()> {
    fade_along(v, None, to, time, late, NEARING)
}
/// It comes, can be read for a moment, and goes: all by itself.
pub fn flash(v: &impl Interface, time: Duration, calm: bool) -> Result<()> {
    let c = v.cast::<CompositionObject>()?.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    let (come, go) = if calm { (0.001, 0.999) } else { (0.12, 0.86) };
    a.InsertKeyFrame(0.0, 0.0)?;
    a.InsertKeyFrame(come, 1.0)?;
    a.InsertKeyFrameWithEasingFunction(go, 1.0, &c.CreateLinearEasingFunction()?)?;
    a.InsertKeyFrame(1.0, 0.0)?;
    a.SetDuration(span(time))?;
    begin(v, h!("Opacity"), &a)
}

/// What goes to a program with the pointer: a small one of the picture, and a word under it.
pub struct Ghost {
    pub outer: ContainerVisual,
    says: [SpriteVisual; 2],
}
impl Ghost {
    pub fn new(gfx: &Rc<Gfx>, face: &Face, (w, h): (f32, f32), words: [&Layer; 2], gap: f32) -> Result<Ghost> {
        let c = &gfx.compositor;
        let outer = c.CreateContainerVisual()?;
        let image = c.CreateSpriteVisual()?;
        image.SetSize(v2(w, h))?;
        image.SetBrush(&face.brush)?;
        outer.Children()?.InsertAtTop(&image)?;
        let word = |l: &Layer| -> Result<SpriteVisual> {
            let (v, s) = (c.CreateSpriteVisual()?, l.visual.Size()?);
            v.SetBrush(l.brush())?;
            v.SetSize(s)?;
            v.SetOffset(v3(((w - s.X) / 2.0).round().max(0.0), h + gap))?;
            v.SetOpacity(0.0)?;
            outer.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        Ok(Ghost { says: [word(words[0])?, word(words[1])?], outer })
    }
    pub fn at(&self, x: f32, y: f32) -> Result<()> {
        self.outer.SetOffset(v3(x, y))
    }
    pub fn say(&self, n: usize, time: Duration) -> Result<()> {
        self.says.iter().enumerate().try_for_each(|(i, v)| fade(v, (i == n) as u32 as f32, time))
    }
    /// Nobody wanted it: back to where it came from.
    pub fn back(&self, to: (f32, f32), time: Duration) -> Result<()> {
        if !time.is_zero() {
            send3(&self.outer, to, time)?;
        }
        fade(&self.outer, 0.0, time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_shadow_goes_evenly_and_ends() {
        let all: Vec<f32> = (-30..=30).map(|d| shade(d as f32, 20.0)).collect();
        assert!(all.windows(2).all(|w| w[0] >= w[1]) && all[0] == 1.0 && all[60] == 0.0);
        assert!((shade(0.0, 20.0) - 0.5).abs() < 1e-6);
    }
    #[test]
    fn the_distance_to_a_round_box_is_right() {
        assert_eq!(beyond((20.0, 0.0), 10.0, 4.0), 10.0);
        assert_eq!(beyond((0.0, 0.0), 10.0, 4.0), -10.0);
        // Its corner is cut: straight across it is further than to a sharp one.
        assert!((beyond((10.0, 10.0), 10.0, 4.0) - (4.0 * 2f32.sqrt() - 4.0)).abs() < 1e-5);
    }
}
