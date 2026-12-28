//! Half of a line that swings like a string while somebody speaks, and lies perfectly still while nobody does.
//!
//! The waves are worked out once, as a few outlines the compositor goes through again and again. How far they reach is one number
//! that scales them, and only that is set from here. The stroke is not scaled with it, so the line is as fine at a whisper as at
//! a shout, and flat it is just a line.
use crate::gfx::Gfx;
use crate::glass::{recolor, run, span, ui_color};
use smooth_motion::{Animated, Spring};
use smooth_shapes::color::Color;
use std::cell::Cell;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// How far a wave reaches up and down when somebody shouts.
pub const REACH: f32 = 13.0;
const THICK: f32 = 1.8;
/// From one crest to the next.
const LONG: f32 = 37.0;
/// A crest has gone as far as the next one was, in this time.
const TURN: Duration = Duration::from_millis(1070);
/// So many outlines make a turn. In between the compositor goes straight from one to the next, which takes a fiftieth off the crests.
const POSES: usize = 16;
/// Curves for one wave.
const FINE: f32 = 6.0;

/// The compositor draws nothing of an outline that is scaled to nothing. So much of the waves is left in a line that lies still: not a
/// fiftieth of a pixel.
const FLAT: f32 = 0.001;

/// How strong the waves are at `x` in a half that is `w` wide: most in the middle, and nothing at its ends, where the other half or the
/// edge of the card is.
fn strength(x: f32, w: f32) -> f32 {
    let t = (x / w * 2.0 - 1.0).clamp(-1.0, 1.0);
    (-(t / 0.56).powi(2)).exp() * (1.0 - t.powi(4))
}
/// The line, from its left end to its right one: points `(x, y)` and how steep it is there. `at` goes from 0 to 1 while a crest goes on by
/// one wave: to the right in the half on the left, to the left in the other one, so both lead to the middle of the line.
pub(crate) fn wave(w: f32, tall: f32, right: bool, at: f32) -> Vec<(Vector2, f32)> {
    let n = (w / LONG * FINE).ceil().max(2.0) as usize;
    let turn = if right { at } else { -at } * TAU;
    let y = |x: f32| tall * strength(x, w) * (x / LONG * TAU + turn).sin();
    let e = 0.05;
    (0..=n).map(|i| w * i as f32 / n as f32).map(|x| (Vector2 { X: x, Y: y(x) }, (y(x + e) - y(x - e)) / (2.0 * e))).collect()
}
/// Through these points.
pub(crate) fn curve(s: &ID2D1GeometrySink, p: &[(Vector2, f32)], by: Vector2, k: f32) {
    let at = |x: f32, y: f32| Vector2 { X: by.X + x * k, Y: by.Y + y * k };
    unsafe {
        s.BeginFigure(at(p[0].0.X, p[0].0.Y), D2D1_FIGURE_BEGIN_HOLLOW);
        for w in p.windows(2) {
            let ((a, u), (b, v)) = (w[0], w[1]);
            let d = (b.X - a.X) / 3.0;
            s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: at(a.X + d, a.Y + u * d), point2: at(b.X - d, b.Y - v * d), point3: at(b.X, b.Y) });
        }
        s.EndFigure(D2D1_FIGURE_END_OPEN);
    }
}
/// The thickness in whole pixels, and where its middle has to be for sharp edges when it is still.
pub(crate) fn sharp(h: f32, scale: f32) -> (f32, f32) {
    let thick = (THICK * scale).round().max(1.0);
    (thick, (h / 2.0).floor() + if thick as i32 % 2 == 1 { 0.5 } else { 0.0 })
}
/// Where the colours of a half are: at its outer end, where the waves are strongest, and in the middle of the line.
pub(crate) fn stops(right: bool, [own, middle]: [Color; 2]) -> [(f32, Color); 3] {
    if right {
        [(0.0, middle), (0.56, own), (1.0, own.alpha(0.0))]
    } else {
        [(0.0, own.alpha(0.0)), (0.44, own), (1.0, middle)]
    }
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
pub(crate) struct Outline(pub(crate) ID2D1Geometry);
impl IGeometrySource2D_Impl for Outline_Impl {}
impl IGeometrySource2DInterop_Impl for Outline_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

pub struct Half {
    pub visual: ShapeVisual,
    shape: CompositionSpriteShape,
    geo: CompositionPathGeometry,
    waves: PathKeyFrameAnimation,
    stops: [CompositionColorGradientStop; 3],
    right: bool,
    level: Cell<Animated>,
    /// The waves go on. That costs a picture every time the screen shows one, so it is only so while they can be seen.
    runs: Cell<bool>,
}
impl Half {
    /// `size` in pixels.
    pub fn new(gfx: &Gfx, size: (f32, f32), scale: f32, right: bool, colors: [Color; 2]) -> Result<Half> {
        let c = &gfx.compositor;
        let (w, (thick, middle)) = (size.0, sharp(size.1, scale));
        let pose = |i: usize| -> Result<CompositionPath> {
            unsafe {
                let g = gfx.factory.CreatePathGeometry()?;
                let s = g.Open()?;
                curve(&s, &wave(w / scale, REACH, right, i as f32 / POSES as f32), Vector2::default(), scale);
                s.Close()?;
                CompositionPath::Create(&IGeometrySource2D::from(Outline(g.cast()?)))
            }
        };
        let waves = c.CreatePathKeyFrameAnimation()?;
        let line = c.CreateLinearEasingFunction()?;
        let first = pose(0)?;
        for i in 0..=POSES {
            let p = if i % POSES == 0 { first.clone() } else { pose(i)? };
            waves.InsertKeyFrameWithEasingFunction(i as f32 / POSES as f32, &p, &line)?;
        }
        waves.SetDuration(span(TURN))?;
        waves.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        let geo = c.CreatePathGeometryWithPath(&first)?;
        let brush = c.CreateLinearGradientBrush()?;
        brush.SetMappingMode(CompositionMappingMode::Absolute)?;
        brush.SetStartPoint(Vector2::default())?;
        brush.SetEndPoint(Vector2 { X: w, Y: 0.0 })?;
        let stops = stops(right, colors).map(|(at, col)| c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col)));
        let [a, b, d] = stops;
        let stops = [a?, b?, d?];
        for s in &stops {
            brush.ColorStops()?.Append(s)?;
        }
        let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
        shape.SetStrokeBrush(&brush)?;
        shape.SetStrokeThickness(thick)?;
        shape.SetStrokeLineJoin(CompositionStrokeLineJoin::Round)?;
        shape.SetIsStrokeNonScaling(true)?;
        shape.SetOffset(Vector2 { X: 0.0, Y: middle })?;
        shape.SetScale(Vector2 { X: 1.0, Y: FLAT })?;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(Vector2 { X: size.0, Y: size.1 })?;
        visual.Shapes()?.Append(&shape)?;
        Ok(Half { visual, shape, geo, waves, stops, right, level: Cell::new(Animated::new(FLAT)), runs: Cell::new(false) })
    }
    /// So loud it is now, from 0 to 1. Says when it lies still again, if it does.
    pub fn go(&self, level: f32, on: Option<Spring>, now: Instant) -> Result<Option<Instant>> {
        let (mut v, still) = (self.level.get(), level <= FLAT);
        let level = level.max(FLAT);
        if v.target() != level {
            if !still && !self.runs.replace(true) {
                self.geo.StartAnimation(h!("Path"), &self.waves)?;
            }
            run(&self.shape.Compositor()?, &self.shape.cast()?, h!("Scale.Y"), &mut v, level, on, now)?;
            self.level.set(v);
        }
        // The screen is a few pictures behind.
        Ok((still && self.runs.get()).then(|| now + v.left(now, 0.002) + Duration::from_millis(60)))
    }
    /// It lies still, and nothing moves any more.
    pub fn rest(&self) -> Result<()> {
        if self.level.get().target() == FLAT && self.runs.replace(false) {
            self.geo.StopAnimation(h!("Path"))?;
        }
        Ok(())
    }
    /// Where it is going.
    pub fn level(&self) -> f32 {
        self.level.get().target()
    }
    pub fn runs(&self) -> bool {
        self.runs.get()
    }
    pub fn color(&self, colors: [Color; 2], time: Duration) -> Result<()> {
        self.stops.iter().zip(stops(self.right, colors)).try_for_each(|(s, (_, col))| recolor(s, col, time))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_waves_die_away_before_the_other_half_and_the_edge() {
        for right in [false, true] {
            for i in 0..POSES {
                let p = wave(152.0, REACH, right, i as f32 / POSES as f32);
                assert_eq!((p[0].0.X, p.last().unwrap().0.X), (0.0, 152.0));
                for (a, steep) in [p[0], *p.last().unwrap()] {
                    assert!(a.Y.abs() < 0.01 && steep.abs() < 0.1, "the halves meet without a corner: {a:?} {steep}");
                }
                assert!(p.iter().all(|q| q.0.Y.abs() <= REACH));
            }
        }
        // After a turn all is as before, so nobody sees where it begins again.
        let ends = [0.0, 1.0].map(|at| wave(152.0, REACH, false, at));
        assert!(ends[0].iter().zip(&ends[1]).all(|(a, b)| (a.0.Y - b.0.Y).abs() < 0.01));
    }
    #[test]
    fn at_rest_it_has_sharp_edges() {
        for (scale, thick) in [(1.0, 2.0), (1.25, 2.0), (1.5, 3.0), (2.0, 4.0)] {
            let (t, middle) = sharp((34.0f32 * scale).round(), scale);
            assert_eq!((t, (middle - t / 2.0).fract()), (thick, 0.0), "at {scale}");
        }
    }
}
