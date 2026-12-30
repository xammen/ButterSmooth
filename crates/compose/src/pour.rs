//! The very first opening, on its way: butter that runs over where the bar will be, the block that falls into it, and what is
//! said above it. All of it is handed over in one go and runs in the compositor. Sizes are physical pixels, times are seconds
//! since it began.
use crate::flip::Flip;
use crate::glass::{along, fade, put, span};
use crate::{Bitmap, Gfx, Layer, Painter};
use smooth_motion::Curve;
use smooth_shapes::Rect;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// Ever faster, as things fall; and gently from one place to another.
const FALLS: Curve = [(1.0 / 3.0, 0.0), (2.0 / 3.0, 1.0 / 3.0)];
const SOFT: Curve = [(1.0 / 3.0, 0.0), (2.0 / 3.0, 1.0)];
/// Between two pictures is a moment too short to be seen.
const JUMP: f32 = 2e-4;

pub struct Pour {
    /// The block and the butter: right over the ground of the bar.
    pub butter: ContainerVisual,
    /// The words, and the way out: over everything.
    pub air: ContainerVisual,
    gfx: Rc<Gfx>,
    /// Something is on it as long as this is there.
    layers: Vec<Layer>,
    block: Option<Flip>,
    lit: Option<Layer>,
}
/// All pictures of the butter on one sheet, one pixel for each of theirs. Only the right half is there.
pub struct Sheet<'a> {
    pub picture: &'a Bitmap,
    /// How large one of them is.
    pub size: (usize, usize),
    /// When each is shown, and where it lies.
    pub at: &'a [(f32, usize, usize)],
    /// When it begins to go, and is gone.
    pub clears: (f32, f32),
}
/// Something is seen from the first to the second, and goes from the third to the fourth.
pub type Seen = (f32, f32, f32, f32);

fn secs(t: f32) -> Duration {
    Duration::from_secs_f32(t.max(0.0))
}
impl Pour {
    pub fn new(gfx: &Rc<Gfx>) -> Result<Pour> {
        let c = &gfx.compositor;
        Ok(Pour { butter: c.CreateContainerVisual()?, air: c.CreateContainerVisual()?, gfx: gfx.clone(), layers: vec![], block: None, lit: None })
    }
    /// A number of something along these points: when, what, and how it gets there from the one before.
    fn keys(&self, v: &impl Interface, name: &HSTRING, all: &[(f32, f32, Curve)]) -> Result<()> {
        let (c, v) = (&self.gfx.compositor, v.cast::<CompositionObject>()?);
        let total = all.last().map_or(1.0, |k| k.0);
        let a = c.CreateScalarKeyFrameAnimation()?;
        for (t, to, how) in all {
            a.InsertKeyFrameWithEasingFunction((t / total).min(1.0), *to, &along(c, *how)?)?;
        }
        a.SetDuration(span(secs(total)))?;
        v.StartAnimation(name, &a)
    }
    fn seen(&self, v: &impl Interface, (a, b, c, d): Seen) -> Result<()> {
        self.keys(v, h!("Opacity"), &[(0.0, 0.0, SOFT), (a, 0.0, SOFT), (b, 1.0, SOFT), (c, 1.0, SOFT), (d, 0.0, SOFT)])
    }
    /// The butter: its right half lies in `right`, and its mirror image in `left`. They meet in the middle.
    pub fn butter(&mut self, s: &Sheet, left: Rect, right: Rect) -> Result<()> {
        let (Some(first), Some(last)) = (s.at.first(), s.at.last()) else { return Ok(()) };
        let c = self.gfx.compositor.clone();
        let l = self.gfx.layer()?;
        l.paint(s.picture.w as f32, s.picture.h as f32, 1.0, |p| p.pixels(s.picture, p.area(), 1))?;
        let brush = l.brush().clone();
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        let both = c.CreateContainerVisual()?;
        for (r, way) in [(right, 1.0), (left, -1.0)] {
            let v = c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: s.size.0 as f32, Y: s.size.1 as f32 })?;
            v.SetBrush(&brush)?;
            v.SetScale(Vector3 { X: way * r.w / s.size.0 as f32, Y: r.h / s.size.1 as f32, Z: 1.0 })?;
            v.SetOffset(Vector3 { X: if way > 0.0 { r.x } else { r.right() }, Y: r.y, Z: 0.0 })?;
            both.Children()?.InsertAtTop(&v)?;
        }
        // The brush jumps from one picture to the next.
        let place = |(_, x, y): &(f32, usize, usize)| Vector2 { X: -(*x as f32), Y: -(*y as f32) };
        let total = last.0 - first.0;
        let (a, even, step) = (c.CreateVector2KeyFrameAnimation()?, c.CreateLinearEasingFunction()?, c.CreateStepEasingFunction()?);
        a.InsertKeyFrameWithEasingFunction(0.0, place(first), &even)?;
        for w in s.at.windows(2) {
            let t = (w[1].0 - first.0) / total;
            a.InsertKeyFrameWithEasingFunction(t - JUMP, place(&w[0]), &even)?;
            a.InsertKeyFrameWithEasingFunction(t, place(&w[1]), &step)?;
        }
        a.SetDuration(span(secs(total)))?;
        a.SetDelayTime(span(secs(first.0)))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        brush.StartAnimation(h!("Offset"), &a)?;
        // It is there from one moment to the next: it lies behind the block then, and is no larger.
        self.keys(&both, h!("Opacity"), &[(0.0, 0.0, SOFT), (first.0 - 0.001, 0.0, SOFT), (first.0, 1.0, SOFT), (s.clears.0, 1.0, SOFT), (s.clears.1, 0.0, SOFT)])?;
        self.butter.Children()?.InsertAtTop(&both)?;
        self.layers.push(l);
        Ok(())
    }
    /// The block: pictures of `side` pixels, each for so long, painted `more` times finer. Its upper left corner stands at `at`; it
    /// falls from `far` above, lands at `lands`, and sinks by `down` from the first to the second of `sinks`.
    #[allow(clippy::too_many_arguments)]
    pub fn block(&mut self, side: f32, turns: &[Duration], at: (f32, f32), far: f32, lands: f32, down: f32, sinks: (f32, f32), draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let f = Flip::new(&self.gfx)?;
        f.paint((side, side), turns.len(), 1.0, draw)?;
        let all: Vec<(Duration, usize)> = turns.iter().copied().enumerate().map(|(i, t)| (t, i)).collect();
        f.play(&all, turns.len().saturating_sub(1))?;
        f.visual.SetOffset(Vector3 { X: at.0, Y: at.1, Z: 0.0 })?;
        self.keys(&f.visual, h!("Offset.Y"), &[(0.0, at.1 - far, SOFT), (lands, at.1, FALLS), (sinks.0, at.1, SOFT), (sinks.1, at.1 + down, SOFT)])?;
        self.keys(&f.visual, h!("Opacity"), &[(0.0, 0.0, SOFT), (0.12, 1.0, SOFT), (sinks.1, 1.0, SOFT), (sinks.1 + 0.05, 0.0, SOFT)])?;
        self.butter.Children()?.InsertAtBottom(&f.visual)?;
        self.block = Some(f);
        Ok(())
    }
    /// Words in the air. `k`: pixels for a unit of the interface, `up`: how far they rise while they come.
    pub fn words(&mut self, r: Rect, k: f32, up: f32, seen: Seen, draw: impl FnOnce(&mut Painter)) -> Result<Visual> {
        let c = self.gfx.compositor.clone();
        let l = self.gfx.layer()?;
        l.paint(r.w / k, r.h / k, k, draw)?;
        let shadow = c.CreateDropShadow()?;
        shadow.SetMask(l.brush())?;
        shadow.SetBlurRadius(7.0 * k)?;
        shadow.SetOffset(Vector3 { X: 0.0, Y: 1.0 * k, Z: 0.0 })?;
        shadow.SetOpacity(0.45)?;
        l.visual.SetShadow(&shadow)?;
        l.visual.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        if up != 0.0 {
            self.keys(&l.visual, h!("Offset.Y"), &[(0.0, r.y + up, SOFT), (seen.0, r.y + up, SOFT), (seen.1, r.y, SOFT)])?;
        }
        self.seen(&l.visual, seen)?;
        self.air.Children()?.InsertAtTop(&l.visual)?;
        let v = l.visual.cast()?;
        self.layers.push(l);
        Ok(v)
    }
    /// The way out of it. `lit`: what lies over it while it is pointed at.
    pub fn button(&mut self, r: Rect, k: f32, seen: Seen, draw: impl FnOnce(&mut Painter), lit: impl FnOnce(&mut Painter)) -> Result<()> {
        let (l, over) = (self.gfx.layer()?, self.gfx.layer()?);
        l.paint(r.w / k, r.h / k, k, draw)?;
        over.paint(r.w / k, r.h / k, k, lit)?;
        over.visual.SetOpacity(0.0)?;
        let v = self.gfx.compositor.CreateContainerVisual()?;
        v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        v.Children()?.InsertAtTop(&l.visual)?;
        v.Children()?.InsertAtTop(&over.visual)?;
        self.seen(&v, seen)?;
        self.air.Children()?.InsertAtTop(&v)?;
        self.layers.push(l);
        self.lit = Some(over);
        Ok(())
    }
    pub fn point(&self, on: bool, time: Duration) -> Result<()> {
        self.lit.as_ref().map_or(Ok(()), |l| fade(&l.visual, None, on as u8 as f32, time, Duration::ZERO))
    }
    /// It is not wanted any longer.
    pub fn leave(&self, time: Duration) -> Result<()> {
        [&self.butter, &self.air].into_iter().try_for_each(|v| fade(v, None, 0.0, time, Duration::ZERO))
    }
    /// Nothing of it is left.
    pub fn remove(self) -> Result<()> {
        for v in [&self.butter, &self.air] {
            put(v, h!("Opacity"), 0.0)?;
            v.Parent()?.Children()?.Remove(v)?;
        }
        Ok(())
    }
}
