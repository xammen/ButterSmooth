// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A thin line that fills, or that says it is stuck by being cut in two. Everything follows a few numbers that the compositor moves,
//! so that something new is a number and nothing is painted.
use crate::gfx::Gfx;
use crate::glass::{fade, go, put, span, tint, ui_color};
use smooth_motion::Spring;
use smooth_shapes::color::Color;
use std::cell::Cell;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// What it shows: both strokes and the part that is filled, in parts of its length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub strokes: [(f32, f32); 2],
    /// `None`: nobody knows how far it is, and a light passes along it.
    pub full: Option<f32>,
    pub track: Color,
    pub fill: Color,
}

pub struct Progress {
    pub visual: ContainerVisual,
    props: CompositionPropertySet,
    brushes: [CompositionColorBrush; 2],
    size: (f32, f32),
    is: Cell<Option<Look>>,
}
/// How long the light is that passes, in parts of the line, and how long it takes from one end to the other.
const LIGHT: f32 = 0.42;
const PASS: Duration = Duration::from_millis(1700);

impl Progress {
    /// `size` in pixels.
    pub fn new(gfx: &Gfx, size: (f32, f32)) -> Result<Progress> {
        let c = &gfx.compositor;
        let (visual, props) = (c.CreateContainerVisual()?, c.CreatePropertySet()?);
        for n in ["a0", "b0", "a1", "b1", "from", "to"] {
            props.InsertScalar(&HSTRING::from(n), 0.0)?;
        }
        let brush = || c.CreateColorBrushWithColor(ui_color(Color::WHITE.alpha(0.0)));
        let brushes = [brush()?, brush()?];
        let all = Vector2 { X: size.0, Y: size.1 };
        // Between two of the numbers, with round ends.
        let between = |a: &str, b: &str| -> Result<CompositionGeometricClip> {
            let g = c.CreateRoundedRectangleGeometry()?;
            g.SetCornerRadius(Vector2 { X: size.1 / 2.0, Y: size.1 / 2.0 })?;
            for (name, formula) in [(h!("Offset"), format!("Vector2(p.{a}, 0)")), (h!("Size"), format!("Vector2(Max(p.{b} - p.{a}, 0), {})", size.1))] {
                let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(formula))?;
                e.SetReferenceParameter(h!("p"), &props)?;
                g.StartAnimation(name, &e)?;
            }
            c.CreateGeometricClipWithGeometry(&g)
        };
        for (a, b) in [("a0", "b0"), ("a1", "b1")] {
            let stroke = c.CreateContainerVisual()?;
            stroke.SetSize(all)?;
            stroke.SetClip(&between(a, b)?)?;
            for (n, brush) in brushes.iter().enumerate() {
                let v = c.CreateSpriteVisual()?;
                v.SetSize(all)?;
                v.SetBrush(brush)?;
                if n == 1 {
                    v.SetClip(&between("from", "to")?)?;
                }
                stroke.Children()?.InsertAtTop(&v)?;
            }
            visual.Children()?.InsertAtTop(&stroke)?;
        }
        visual.SetSize(all)?;
        visual.SetOpacity(0.0)?;
        Ok(Progress { visual, props, brushes, size, is: Cell::new(None) })
    }
    pub fn size(&self) -> (f32, f32) {
        self.size
    }
    fn send(&self, name: &str, to: f32, on: Option<Spring>) -> Result<()> {
        go(&self.props, &HSTRING::from(name), None, to * self.size.0, on, Duration::ZERO)
    }
    /// It grows out of something in its middle that is `seed` of its length.
    pub fn show(&self, look: &Look, seed: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let was = self.is.replace(Some(*look));
        if was.as_ref() == Some(look) {
            return Ok(());
        }
        let [(a0, b0), (a1, b1)] = look.strokes;
        if was.is_none() {
            for (n, v) in [("a0", 0.5 - seed / 2.0), ("b0", 0.5 + seed / 2.0), ("a1", 1.0), ("b1", 1.0), ("from", 0.0), ("to", 0.0)] {
                put(&self.props, &HSTRING::from(n), v * self.size.0)?;
            }
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        }
        if was.is_none_or(|w| w.strokes != look.strokes) {
            [("a0", a0), ("b0", b0), ("a1", a1), ("b1", b1)].into_iter().try_for_each(|(n, v)| self.send(n, v, on))?;
        }
        let time = if was.is_none() { Duration::ZERO } else { time };
        tint(&self.brushes[0], look.track, time)?;
        tint(&self.brushes[1], look.fill, time)?;
        if was.is_some_and(|w| w.full == look.full) {
            return Ok(());
        }
        match look.full {
            Some(v) => {
                self.send("from", 0.0, on)?;
                // A beginning can be seen, too: a point.
                self.send("to", if v > 0.0 { v.max(self.size.1 / self.size.0) } else { 0.0 }, on)
            }
            None if on.is_none() => {
                self.send("from", 0.5 - LIGHT / 2.0, None)?;
                self.send("to", 0.5 + LIGHT / 2.0, None)
            }
            None => self.pass(),
        }
    }
    /// The light goes from one end to the other, again and again, until there is a number.
    fn pass(&self) -> Result<()> {
        let c = self.props.Compositor()?;
        let soft = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.45, Y: 0.05 }, Vector2 { X: 0.55, Y: 0.95 })?;
        for (name, from, to) in [("from", -LIGHT, 1.0), ("to", 0.0, 1.0 + LIGHT)] {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, from * self.size.0)?;
            a.InsertKeyFrameWithEasingFunction(1.0, to * self.size.0, &soft)?;
            a.SetDuration(span(PASS))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            self.props.StartAnimation(&HSTRING::from(name), &a)?;
        }
        Ok(())
    }
    /// It draws together into what it came from, and goes out there. Afterwards it can be thrown away.
    pub fn leave(&self, seed: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        self.is.set(None);
        for (n, v) in [("a0", 0.5 - seed / 2.0), ("b0", 0.5 + seed / 2.0), ("a1", 1.0), ("b1", 1.0)] {
            self.send(n, v, on)?;
        }
        // Nothing passes along it any more, or the compositor would never rest.
        for n in ["from", "to"] {
            self.props.StopAnimation(&HSTRING::from(n))?;
        }
        fade(&self.visual, None, 0.0, time, Duration::ZERO)
    }
}
