//! What is seen of a voice: bars that follow it, and a place for words that is soft at both ends. The compositor moves all of it. It only
//! hears now and then how loud the voice is.
use crate::glass::{put, span, ui_color};
use crate::Gfx;
use smooth_shapes::color::Color;
use smooth_shapes::Rect;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

const BARS: usize = 17;
/// How wide a bar is, how far apart they are, and how high the lowest and the highest.
const WIDE: f32 = 2.0;
const STEP: f32 = 4.2;
const LOW: f32 = 2.0;
const HIGH: f32 = 21.0;
/// How much room they take.
pub const SIZE: (f32, f32) = (72.0, 28.0);
/// The longest it goes on by itself.
const LONGEST: f32 = 3600.0;

/// A number that follows another one, quickly at first: `rate` is how quickly.
pub struct Follows {
    at: f32,
    rate: f32,
    last: Instant,
}
impl Follows {
    pub fn new(rate: f32, now: Instant) -> Follows {
        Follows { at: 0.0, rate, last: now }
    }
    pub fn at(&self) -> f32 {
        self.at
    }
    /// It is after `to`. Returns where it is after a moment as long as the last one, and how long that is.
    pub fn step(&mut self, to: f32, now: Instant) -> (f32, Duration) {
        let gone = now.saturating_duration_since(self.last).clamp(Duration::from_millis(16), Duration::from_millis(80));
        self.last = now;
        self.at += (to - self.at) * (1.0 - (-self.rate * gone.as_secs_f32()).exp());
        if (to - self.at).abs() < 0.004 {
            self.at = to;
        }
        // A little longer than until the next one is expected, or it would stop in between.
        (self.at, gone + Duration::from_millis(12))
    }
}
/// Bring a number there evenly.
pub fn evenly(o: &impl Interface, name: &HSTRING, to: f32, time: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(1.0, to, &c.CreateLinearEasingFunction()?)?;
    a.SetDuration(span(time))?;
    o.StartAnimation(name, &a)
}

pub struct Wave {
    pub visual: ShapeVisual,
    props: CompositionPropertySet,
    level: Follows,
    /// Since when it swings, and where it was in its swing then. At rest it does not, or the screen would be drawn anew for nothing.
    swings: Option<Instant>,
    phase: f32,
}
impl Wave {
    pub fn new(gfx: &Gfx, at: (f32, f32), k: f32, col: Color, now: Instant) -> Result<Wave> {
        let c = &gfx.compositor;
        let (visual, props) = (c.CreateShapeVisual()?, c.CreatePropertySet()?);
        visual.SetSize(Vector2 { X: (SIZE.0 * k).ceil(), Y: (SIZE.1 * k).ceil() })?;
        visual.SetOffset(Vector3 { X: (at.0 * k).round(), Y: (at.1 * k).round(), Z: 0.0 })?;
        props.InsertScalar(h!("t"), 0.0)?;
        props.InsertScalar(h!("loud"), 0.0)?;
        let mid = SIZE.1 / 2.0 * k;
        for i in 0..BARS {
            let n = i as f32;
            // The middle is the highest, and the ends hardly move.
            let e = ((n + 0.5) / BARS as f32 * std::f32::consts::PI).sin();
            let geo = c.CreateRoundedRectangleGeometry()?;
            let (w, x) = ((WIDE * k).round().max(1.0), (n * STEP * k).round());
            geo.SetCornerRadius(Vector2 { X: w / 2.0, Y: w / 2.0 })?;
            let swing = format!("Abs(Sin(p.t * 8.5 + {}) * 0.6 + Sin(p.t * 14 - {}) * 0.4)", n * 0.83, n * 1.27);
            let tall = format!("({} + p.loud * {} * (0.25 + {swing} * 0.9))", LOW * k, HIGH * e * k);
            for (name, f) in [(h!("Size"), format!("Vector2({w}, {tall})")), (h!("Offset"), format!("Vector2({x}, {mid} - {tall} / 2)"))] {
                let f = c.CreateExpressionAnimationWithExpression(&HSTRING::from(f))?;
                f.SetReferenceParameter(h!("p"), &props)?;
                geo.StartAnimation(name, &f)?;
            }
            let s = c.CreateSpriteShapeWithGeometry(&geo)?;
            s.SetFillBrush(&c.CreateColorBrushWithColor(ui_color(col.alpha(col.a * (0.45 + 0.55 * e))))?)?;
            visual.Shapes()?.Append(&s)?;
        }
        Ok(Wave { visual, props, level: Follows::new(9.0, now), swings: None, phase: 0.0 })
    }
    pub fn loud(&mut self, to: f32, now: Instant) -> Result<()> {
        let was = self.level.at();
        let (at, time) = self.level.step(to, now);
        if at != was {
            evenly(&self.props, h!("loud"), at, time)?;
        }
        match self.swings {
            None if at > 0.01 => {
                self.swings = Some(now);
                put(&self.props, h!("t"), self.phase)?;
                evenly(&self.props, h!("t"), self.phase + LONGEST, Duration::from_secs_f32(LONGEST))?;
            }
            Some(since) if at == 0.0 && was == 0.0 => {
                self.phase = (self.phase + now.saturating_duration_since(since).as_secs_f32()) % LONGEST;
                self.swings = None;
                put(&self.props, h!("t"), self.phase)?;
            }
            _ => {}
        }
        Ok(())
    }
    pub fn is_still(&self) -> bool {
        self.swings.is_none()
    }
}

/// Whatever is in `inside` is seen in here, and fades at both ends: at the right always, at the left as far as `past` says, a formula in
/// which `s` is what moves it.
pub fn window(gfx: &Gfx, inside: &ContainerVisual, moves: &ContainerVisual, r: Rect, right: f32, past: &str) -> Result<SpriteVisual> {
    let c = &gfx.compositor;
    let size = Vector2 { X: r.w, Y: r.h };
    inside.SetSize(size)?;
    let surface = c.CreateVisualSurface()?;
    surface.SetSourceVisual(inside)?;
    surface.SetSourceSize(size)?;
    let picture = c.CreateSurfaceBrushWithSurface(&surface)?;
    picture.SetStretch(CompositionStretch::None)?;
    picture.SetHorizontalAlignmentRatio(0.0)?;
    picture.SetVerticalAlignmentRatio(0.0)?;
    picture.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
    let ends = c.CreateLinearGradientBrush()?;
    ends.SetMappingMode(CompositionMappingMode::Absolute)?;
    ends.SetStartPoint(Vector2::default())?;
    ends.SetEndPoint(Vector2 { X: r.w, Y: 0.0 })?;
    for (i, (at, a)) in [(0.0, 0.0), (0.0, 1.0), (1.0 - right / r.w, 1.0), (1.0, 0.0)].into_iter().enumerate() {
        let s = c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(Color::WHITE.alpha(a)))?;
        if i == 1 {
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("({past}) / {}", r.w)))?;
            e.SetReferenceParameter(h!("s"), moves)?;
            s.StartAnimation(h!("Offset"), &e)?;
        }
        ends.ColorStops()?.Append(&s)?;
    }
    let mask = c.CreateMaskBrush()?;
    mask.SetSource(&picture)?;
    mask.SetMask(&ends)?;
    let v = c.CreateSpriteVisual()?;
    v.SetSize(size)?;
    v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
    v.SetBrush(&mask)?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_level_follows_without_passing() {
        let mut now = Instant::now();
        let mut f = Follows::new(9.0, now);
        let mut last = 0.0;
        for _ in 0..60 {
            now += Duration::from_millis(33);
            let (at, time) = f.step(0.8, now);
            assert!(at >= last && at <= 0.8 && time > Duration::from_millis(33));
            last = at;
        }
        assert_eq!(last, 0.8);
        for _ in 0..40 {
            now += Duration::from_millis(33);
            last = f.step(0.0, now).0;
        }
        assert_eq!(last, 0.0);
    }
}
