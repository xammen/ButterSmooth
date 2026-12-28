//! Cutting things out along the outline of `smooth_shapes::corner`, so that the compositor can still move and resize them
//! by itself. It has no such shape. There are two ways to give it one:
//!
//! - What has a content of its own is clipped by three ordinary rounded boxes, one in the other (`Corner::boxes`). They
//!   follow numbers, so size and radius may move.
//! - What is one colour (a highlight, a ring, the rim and the shadow of glass) is a small picture of the outline, stretched
//!   in the middle. It is sharp wherever it rests, and one plain sprite.
use crate::gfx::Gfx;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Corner, Rect};
use std::rc::Rc;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// Transparent pixels around the picture: with them its edge stays soft between two pixels.
pub(crate) const PAD: f32 = 1.0;

/// The thickest line there is, in pixels.
const LEAST: f32 = 4.0;

/// As much of a box as shows all of its corners: the size, and where its middle begins and ends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Core {
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}
impl Core {
    pub fn new(w: f32, h: f32, radius: f32) -> Core {
        let c = Corner::new(w, h, radius);
        // Never less than a line on each side and something between them: what is stretched must not be a part of the line,
        // or the outline of a box without round corners fills all of it.
        let most = c.reach().ceil().max(LEAST) * 2.0 + 1.0;
        Core { w: w.ceil().min(most).max(1.0), h: h.ceil().min(most).max(1.0), radius: c.radius }
    }
    /// What must not be stretched on each side when `more` lies around it.
    pub fn insets(&self, more: f32) -> [f32; 4] {
        let side = |v: f32| {
            let a = ((v - 1.0) / 2.0).floor();
            (a + more, v - 1.0 - a + more)
        };
        let ((l, r), (t, b)) = (side(self.w), side(self.h));
        [l, t, r, b]
    }
}

/// A picture whose corners keep their size.
pub(crate) fn nine(c: &Compositor, picture: &CompositionSurfaceBrush, [l, t, r, b]: [f32; 4]) -> Result<CompositionNineGridBrush> {
    let nine = c.CreateNineGridBrush()?;
    nine.SetInsetsWithValues(l, t, r, b)?;
    nine.SetSource(picture)?;
    Ok(nine)
}
/// `less`: a formula for how large the corners are, 1 for as painted.
pub(crate) fn follow(nine: &CompositionNineGridBrush, less: &ExpressionAnimation) -> Result<()> {
    [h!("LeftInsetScale"), h!("TopInsetScale"), h!("RightInsetScale"), h!("BottomInsetScale")].into_iter().try_for_each(|n| nine.StartAnimation(n, less))
}

impl Gfx {
    /// The outline of a box, filled or `line` pixels thick, in white. The few there are, are painted once.
    pub(crate) fn outline(self: &Rc<Self>, core: Core, line: f32) -> Result<CompositionSurfaceBrush> {
        let key = (self.generation(), [core.w, core.h, (core.radius * 16.0).round(), (line * 16.0).round()].map(|v| v as u32));
        if let Some((_, b)) = self.outlines.borrow().iter().find(|o| o.0 == key) {
            return Ok(b.clone());
        }
        let layer = self.layer()?;
        layer.paint(core.w + 2.0 * PAD, core.h + 2.0 * PAD, 1.0, |p| {
            let r = rect(PAD, PAD, core.w, core.h);
            if line > 0.0 {
                p.stroke(r, core.radius, line, Color::WHITE)
            } else {
                p.fill(r, core.radius, Color::WHITE)
            }
        })?;
        layer.stretch()?;
        let mut all = self.outlines.borrow_mut();
        // Whoever uses one keeps it alive, so forgetting them only means to paint them again.
        if all.len() >= 48 {
            all.remove(0);
        }
        all.push((key, layer.brush().clone()));
        Ok(layer.brush().clone())
    }
}

/// Containers in each other that show only what lies in the shape.
pub(crate) struct Clip {
    pub outer: ContainerVisual,
    pub inner: ContainerVisual,
}
impl Clip {
    /// `shape` ties the three boxes to where they belong.
    pub fn new(c: &Compositor, shape: impl Fn(&CompositionRoundedRectangleGeometry, usize) -> Result<()>) -> Result<Clip> {
        let mut all: Vec<ContainerVisual> = vec![];
        for i in 0..3 {
            let (v, geo) = (c.CreateContainerVisual()?, c.CreateRoundedRectangleGeometry()?);
            shape(&geo, i)?;
            v.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
            if let Some(host) = all.last() {
                host.Children()?.InsertAtTop(&v)?;
            }
            all.push(v);
        }
        Ok(Clip { outer: all[0].clone(), inner: all[2].clone() })
    }
    /// For a shape that stays as it is.
    pub fn still(c: &Compositor, r: Rect, radius: f32) -> Result<Clip> {
        let boxes = Corner::new(r.w, r.h, radius).boxes();
        Clip::new(c, |geo, i| {
            geo.SetOffset(Vector2 { X: r.x, Y: r.y })?;
            geo.SetSize(Vector2 { X: r.w, Y: r.h })?;
            geo.SetCornerRadius(Vector2 { X: boxes[i].0, Y: boxes[i].1 })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The middle of the picture is stretched over all of a box. With a line in it the whole bar was a shade too light when it
    /// had joined the edge of the screen and lost its corners.
    #[test]
    fn no_line_lies_in_what_is_stretched() {
        for radius in [0.0, 0.4, 1.0, 5.0, 14.0, 21.0] {
            let core = Core::new(1500.0, 58.0, radius);
            let [l, t, r, b] = core.insets(PAD);
            assert!([l, t, r, b].iter().all(|i| *i >= PAD + LEAST), "{core:?}");
            assert_eq!((core.w + 2.0 * PAD - l - r, core.h + 2.0 * PAD - t - b), (1.0, 1.0), "{core:?}");
        }
    }
}
