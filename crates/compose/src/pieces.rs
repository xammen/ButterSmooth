//! A painted page in pieces. While a page changes, pieces of what is painted already move and fade on their own; plates
//! are the plain boxes under it, which can also change their size. Sizes are physical pixels.
use crate::cut::{follow, nine, Core, PAD};
use crate::gfx::Gfx;
use crate::glass::{span, steer, ui_color};
use smooth_motion::{Animated, Spring, SOFT};
use smooth_shapes::color::Color;
use smooth_shapes::Rect;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

/// Lets scrolled content fade out at the edges of its view instead of being cut off. Everything is an expression of where
/// the scrolling is and how large the view is, so it holds whatever moves.
pub struct Veil {
    view: Visual,
    props: CompositionPropertySet,
    ways: [ExpressionAnimation; 5],
}
impl Veil {
    /// `view` is what cuts the content off, `scroller` moves it in there.
    pub fn new(gfx: &Gfx, view: &impl Interface, scroller: &impl Interface, soft: f32) -> Result<Veil> {
        let props = gfx.compositor.CreatePropertySet()?;
        for name in [h!("total"), h!("above"), h!("below"), h!("shift")] {
            props.InsertScalar(name, 0.0)?;
        }
        let (scroller, view) = (scroller.cast::<Visual>()?, view.cast::<Visual>()?);
        let expr = |e: String| -> Result<ExpressionAnimation> {
            let e = gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            e.SetReferenceParameter(h!("s"), &scroller)?;
            e.SetReferenceParameter(h!("v"), &view)?;
            e.SetReferenceParameter(h!("p"), &props)?;
            Ok(e)
        };
        let ways = [
            expr("Vector2(0, Max(v.Size.Y + p.above + p.below, 1))".into())?,
            // Nothing fades at an end that has been reached.
            expr(format!("Clamp(-s.Offset.Y - p.shift, 0, {soft}) / Max(v.Size.Y + p.above + p.below, 1)"))?,
            expr(format!("1 - Clamp(p.total - v.Size.Y + s.Offset.Y + p.shift, 0, {soft}) / Max(v.Size.Y + p.above + p.below, 1)"))?,
            expr("Vector2(0, -s.Offset.Y - p.shift - p.above - y)".into())?,
            expr("Vector2(0, -s.Offset.Y - p.shift - p.above - y - o.Offset.Y)".into())?,
        ];
        Ok(Veil { view, props, ways })
    }
    /// How tall all of the content is.
    pub fn total(&self, h: f32) -> Result<()> {
        self.props.InsertScalar(h!("total"), h)
    }
    /// What lies under it stays where it is to the eye, although the scroller has jumped: it was moved `y` on it.
    pub fn shift(&self, y: f32) -> Result<()> {
        self.props.InsertScalar(h!("shift"), y)
    }
    /// For this long there is something to see that far above and below the view.
    pub fn open(&self, above: f32, below: f32, time: Duration) -> Result<()> {
        for (name, over) in [(h!("above"), above), (h!("below"), below)] {
            self.props.StopAnimation(name)?;
            self.props.InsertScalar(name, 0.0)?;
            hold(&self.props, name, over, time)?;
        }
        Ok(())
    }
    /// `col` within the view and nothing outside, for something `y` below the top of `on`, which lies on the scroller.
    fn brush(&self, col: Color, y: f32, on: Option<&Visual>) -> Result<CompositionLinearGradientBrush> {
        let c = self.view.Compositor()?;
        let g = c.CreateLinearGradientBrush()?;
        g.SetMappingMode(CompositionMappingMode::Absolute)?;
        g.SetStartPoint(v2(0.0, 0.0))?;
        let [end, top, bottom, still, moving] = &self.ways;
        g.StartAnimation(h!("EndPoint"), end)?;
        let stops = g.ColorStops()?;
        for (at, a, way) in [(0.0, 0.0, None), (0.0, 1.0, Some(top)), (0.0, 1.0, Some(bottom)), (1.0, 0.0, None)] {
            let s = c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col.alpha(col.a * a)))?;
            if let Some(e) = way {
                s.StartAnimation(h!("Offset"), e)?;
            }
            stops.Append(&s)?;
        }
        let way = if on.is_some() { moving } else { still };
        way.SetScalarParameter(h!("y"), y)?;
        if let Some(o) = on {
            way.SetReferenceParameter(h!("o"), o)?;
        }
        g.StartAnimation(h!("Offset"), way)?;
        Ok(g)
    }
    /// Put it over a layer that lies `y` below the top of the scroller.
    pub fn over(&self, l: &crate::Layer, y: f32) -> Result<()> {
        l.visual.SetBrush(&self.mask(l.brush(), y, None)?)
    }
    /// The same for one that lies `y` below the top of something that moves on the scroller by itself.
    pub fn over_on(&self, l: &crate::Layer, y: f32, on: &Visual) -> Result<()> {
        l.visual.SetBrush(&self.mask(l.brush(), y, Some(on))?)
    }
    /// The same for any picture, as a brush of its own.
    pub fn mask(&self, source: &impl Interface, y: f32, on: Option<&Visual>) -> Result<CompositionMaskBrush> {
        let b = self.view.Compositor()?.CreateMaskBrush()?;
        b.SetSource(&source.cast::<CompositionBrush>()?)?;
        b.SetMask(&self.brush(Color::WHITE, y, on)?)?;
        Ok(b)
    }
}

/// Keep `name` at `over` for this long, and then let it be nothing.
pub fn hold(on: &impl Interface, name: &HSTRING, over: f32, time: Duration) -> Result<()> {
    if over == 0.0 || time.is_zero() {
        return Ok(());
    }
    let on = on.cast::<CompositionObject>()?;
    let a = on.Compositor()?.CreateScalarKeyFrameAnimation()?;
    for (t, v) in [(0.0, over), (0.99, over), (1.0, 0.0)] {
        a.InsertKeyFrame(t, v)?;
    }
    a.SetDuration(span(time))?;
    on.StartAnimation(name, &a)
}

/// Something painted, and where it lies on its page.
pub struct Picture {
    pub surface: CompositionDrawingSurface,
    pub at: Rect,
}

/// What of the `cut` pieces is in these pictures, on a layer whose origin is `from`.
pub fn assemble(gfx: &Gfx, pictures: &[Picture], cut: &[Rect], from: (f32, f32), veil: Option<&Veil>) -> Result<ContainerVisual> {
    let c = &gfx.compositor;
    let host = c.CreateContainerVisual()?;
    // Pieces next to each other must not show a seam between two pixels.
    host.SetBorderMode(CompositionBorderMode::Hard)?;
    let (kids, on) = (host.Children()?, host.cast::<Visual>()?);
    for r in cut {
        for p in pictures {
            let (x, y) = (r.x.max(p.at.x), r.y.max(p.at.y));
            let (w, h) = (r.right().min(p.at.right()) - x, r.bottom().min(p.at.bottom()) - y);
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            let b = c.CreateSurfaceBrushWithSurface(&p.surface)?;
            b.SetStretch(CompositionStretch::None)?;
            b.SetHorizontalAlignmentRatio(0.0)?;
            b.SetVerticalAlignmentRatio(0.0)?;
            b.SetOffset(v2(p.at.x - x, p.at.y - y))?;
            let v = c.CreateSpriteVisual()?;
            v.SetSize(v2(w, h))?;
            v.SetOffset(v3(x - from.0, y - from.1))?;
            match veil {
                Some(s) => v.SetBrush(&s.mask(&b, y - from.1, Some(&on))?)?,
                None => v.SetBrush(&b)?,
            }
            kids.InsertAtTop(&v)?;
        }
    }
    Ok(host)
}

/// Show no more of `v`, which is so large, than there is of the plate it lies on, which may still be growing, and
/// nothing below `next`, which comes after it: something on its way, and how far below its origin the end is.
pub fn within(v: &impl Interface, size: Option<(f32, f32)>, on: Option<&SpriteVisual>, next: Option<(&Visual, f32)>) -> Result<()> {
    let v: Visual = v.cast()?;
    if on.is_none() && next.is_none() {
        return v.SetClip(None);
    }
    if let Some((w, h)) = size {
        v.SetSize(v2(w, h))?;
    }
    let c = v.Compositor()?;
    let clip = c.CreateInsetClip()?;
    let set = |side: &HSTRING, e: String| -> Result<()> {
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Clamp({e}, 0, v.Size.Y)")))?;
        e.SetReferenceParameter(h!("v"), &v)?;
        if let Some(p) = on {
            e.SetReferenceParameter(h!("p"), p)?;
        }
        if let Some((n, _)) = next {
            e.SetReferenceParameter(h!("n"), n)?;
        }
        clip.StartAnimation(side, &e)
    };
    let end = match (on, next) {
        (Some(_), Some((_, y))) => format!("Min(p.Offset.Y + p.Size.Y - {PAD:?}, n.Offset.Y + {y:?})"),
        (None, Some((_, y))) => format!("(n.Offset.Y + {y:?})"),
        _ => format!("(p.Offset.Y + p.Size.Y - {PAD:?})"),
    };
    set(h!("BottomInset"), format!("v.Offset.Y + v.Size.Y - {end}"))?;
    if on.is_some() {
        set(h!("TopInset"), format!("p.Offset.Y + {PAD:?} - v.Offset.Y"))?;
    }
    v.SetClip(&clip)
}

enum Tint {
    Plain(CompositionColorBrush),
    Veiled(CompositionLinearGradientBrush),
}

/// A plain box with round corners. The compositor gives it its place, size and colour.
pub struct Plate {
    pub visual: SpriteVisual,
    brush: CompositionMaskBrush,
    tint: Tint,
    col: Color,
    /// What its corners are cut by, and whether they get smaller together with it.
    core: Core,
    nine: CompositionNineGridBrush,
    follows: bool,
    sides: [Animated; 4],
}
const SIDES: [&HSTRING; 4] = [h!("Offset.X"), h!("Offset.Y"), h!("Size.X"), h!("Size.Y")];

impl Plate {
    pub fn new(gfx: &Rc<Gfx>, r: Rect, radius: f32, col: Color, veil: Option<&Veil>) -> Result<Plate> {
        let c = &gfx.compositor;
        let (visual, brush) = (c.CreateSpriteVisual()?, c.CreateMaskBrush()?);
        let tint = match veil {
            Some(v) => Tint::Veiled(v.brush(col, 0.0, Some(&visual.cast()?))?),
            None => Tint::Plain(c.CreateColorBrushWithColor(ui_color(col))?),
        };
        match &tint {
            Tint::Plain(b) => brush.SetSource(b)?,
            Tint::Veiled(b) => brush.SetSource(b)?,
        }
        visual.SetBrush(&brush)?;
        let core = Core::new(r.w, r.h, radius);
        let nine = nine(c, &gfx.outline(core, 0.0)?, core.insets(PAD))?;
        brush.SetMask(&nine)?;
        visual.SetOffset(v3(r.x - PAD, r.y - PAD))?;
        visual.SetSize(v2(r.w + 2.0 * PAD, r.h + 2.0 * PAD))?;
        let mut p = Plate { visual, brush, tint, col, core, nine, follows: false, sides: [r.x, r.y, r.w, r.h].map(Animated::new) };
        if r.w < core.w || r.h < core.h {
            p.follow()?;
        }
        Ok(p)
    }
    /// Its size changes. On the way from something smaller the corners are smaller too. Most never do that, and each of these
    /// takes its time.
    fn follow(&mut self) -> Result<()> {
        if std::mem::replace(&mut self.follows, true) {
            return Ok(());
        }
        let (w, h) = (self.core.w + 2.0 * PAD, self.core.h + 2.0 * PAD);
        let e = self.visual.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Min(1, Min(v.Size.X / {w}, v.Size.Y / {h}))")))?;
        e.SetReferenceParameter(h!("v"), &self.visual)?;
        follow(&self.nine, &e)
    }
    /// Cut it as something of the size of `r` is, with corners of this radius.
    pub fn corners(&mut self, gfx: &Rc<Gfx>, r: Rect, radius: f32) -> Result<()> {
        let core = Core::new(r.w, r.h, radius);
        if std::mem::replace(&mut self.core, core) == core {
            return Ok(());
        }
        (self.nine, self.follows) = (nine(&gfx.compositor, &gfx.outline(core, 0.0)?, core.insets(PAD))?, false);
        self.follow()?;
        self.brush.SetMask(&self.nine)
    }
    pub fn color(&mut self, col: Color, time: Duration) -> Result<()> {
        self.color_after(col, time, Duration::ZERO)
    }
    /// The same, but not before a while has passed.
    pub fn color_after(&mut self, col: Color, time: Duration, wait: Duration) -> Result<()> {
        if std::mem::replace(&mut self.col, col) == col {
            return Ok(());
        }
        let c = self.visual.Compositor()?;
        let to = |o: &CompositionObject, col: Color| -> Result<()> {
            let a = c.CreateColorKeyFrameAnimation()?;
            // The other way round the circle of colours, blue turns grey by way of pink.
            a.SetInterpolationColorSpace(CompositionColorSpace::Rgb)?;
            a.InsertKeyFrameWithEasingFunction(1.0, ui_color(col), &crate::glass::along(&c, SOFT)?)?;
            a.SetDuration(span(time.max(Duration::from_millis(1))))?;
            if !wait.is_zero() {
                a.SetDelayTime(span(wait))?;
            }
            o.StartAnimation(h!("Color"), &a)
        };
        match &self.tint {
            Tint::Plain(b) => to(&b.cast()?, col),
            Tint::Veiled(b) => {
                for (i, s) in b.ColorStops()?.into_iter().enumerate() {
                    to(&s.cast()?, if i == 1 || i == 2 { col } else { col.alpha(0.0) })?;
                }
                Ok(())
            }
        }
    }
    /// Light up in `with` and settle in the own colour again.
    pub fn gleam(&self, with: Color, wait: Duration, time: Duration) -> Result<()> {
        if time.is_zero() {
            return Ok(());
        }
        let c = self.visual.Compositor()?;
        let soft = crate::glass::along(&c, SOFT)?;
        let light = |o: &CompositionObject| -> Result<()> {
            let a = c.CreateColorKeyFrameAnimation()?;
            a.SetInterpolationColorSpace(CompositionColorSpace::Rgb)?;
            for (at, col) in [(0.0, self.col), (0.3, with), (1.0, self.col)] {
                a.InsertKeyFrameWithEasingFunction(at, ui_color(col), &soft)?;
            }
            a.SetDelayTime(span(wait))?;
            a.SetDuration(span(time))?;
            o.StartAnimation(h!("Color"), &a)
        };
        match &self.tint {
            Tint::Plain(b) => light(&b.cast()?),
            Tint::Veiled(b) => b.ColorStops()?.into_iter().skip(1).take(2).try_for_each(|s| light(&s.cast()?)),
        }
    }
    pub fn at(&self, now: Instant) -> Rect {
        let [x, y, w, h] = [0, 1, 2, 3].map(|i| self.sides[i].value(now));
        Rect { x, y, w, h }
    }
    /// It neither goes up or down nor gets another height.
    pub fn stands(&self, now: Instant) -> bool {
        self.sides[1].settled(now) && self.sides[3].settled(now)
    }
    /// The same for how wide it is alone, which may take its own time.
    pub fn widen(&mut self, w: f32, on: Option<Spring>, now: Instant) -> Result<()> {
        self.follow()?;
        let (x, v) = self.sides[2].at(now);
        self.sides[2] = Animated::launch(now, x, v, w, on);
        steer(&self.visual, SIDES[2], &Animated::launch(now, x + 2.0 * PAD, v, w + 2.0 * PAD, on), now)
    }
    /// Head for `r`, from wherever it is. The page may count from another point now, `by` further on.
    pub fn go(&mut self, r: Rect, by: (f32, f32), on: Option<Spring>, now: Instant) -> Result<()> {
        if self.sides[2..].iter().zip([r.w, r.h]).any(|(a, to)| a.target() != to) {
            self.follow()?;
        }
        for (i, (((a, to), by), name)) in self.sides.iter_mut().zip([r.x, r.y, r.w, r.h]).zip([by.0, by.1, 0.0, 0.0]).zip(SIDES).enumerate() {
            if on.is_some() && a.target() == to && by == 0.0 {
                continue;
            }
            let (x, v) = a.at(now);
            *a = Animated::launch(now, x + by, v, to, on);
            // With the soft edge around it.
            let edge = if i < 2 { -PAD } else { 2.0 * PAD };
            steer(&self.visual, name, &Animated::launch(now, x + by + edge, v, to + edge, on), now)?;
        }
        Ok(())
    }
}
