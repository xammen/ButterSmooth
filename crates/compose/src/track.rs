//! A track around a room with round corners, and strokes that go along it. The compositor draws them itself and only gets to know
//! where a stroke begins and ends, so something can run round and round and nobody has to paint it.
use crate::gfx::Gfx;
use crate::glass::ui_color;
use crate::swing::Outline;
use smooth_shapes::color::Color;
use windows::core::*;
use windows::Graphics::IGeometrySource2D;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

pub struct Track {
    c: Compositor,
    path: CompositionPath,
    /// How long it is once around.
    pub long: f32,
}
/// A piece of it. `line` has the thickness and the colour, `piece` where it is: from `TrimStart` to `TrimEnd`, on by `TrimOffset`,
/// all in parts of a lap that begins in the middle at the top.
pub struct Stroke {
    pub line: CompositionSpriteShape,
    pub piece: CompositionPathGeometry,
}
impl Track {
    /// All in pixels.
    pub fn new(gfx: &Gfx, (x, y, w, h): (f32, f32, f32, f32), radius: f32) -> Result<Track> {
        let q = radius.min(w / 2.0).min(h / 2.0);
        let p = |x: f32, y: f32| Vector2 { X: x, Y: y };
        let g = unsafe {
            let g = gfx.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            let corner = |to: Vector2| {
                s.AddArc(&D2D1_ARC_SEGMENT { point: to, size: D2D_SIZE_F { width: q, height: q }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL })
            };
            s.BeginFigure(p(x + w / 2.0, y), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddLine(p(x + w - q, y));
            corner(p(x + w, y + q));
            s.AddLine(p(x + w, y + h - q));
            corner(p(x + w - q, y + h));
            s.AddLine(p(x + q, y + h));
            corner(p(x, y + h - q));
            s.AddLine(p(x, y + q));
            corner(p(x + q, y));
            s.AddLine(p(x + w / 2.0, y));
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            s.Close()?;
            g
        };
        let path = CompositionPath::Create(&IGeometrySource2D::from(Outline(g.cast()?)))?;
        Ok(Track { c: gfx.compositor.clone(), path, long: 2.0 * (w + h) - 8.0 * q + std::f32::consts::TAU * q })
    }
    /// `round`: with round ends, so a piece of no length is a point.
    pub fn stroke(&self, on: &ShapeVisual, thick: f32, color: Color, round: bool) -> Result<Stroke> {
        let piece = self.c.CreatePathGeometryWithPath(&self.path)?;
        let line = self.c.CreateSpriteShapeWithGeometry(&piece)?;
        line.SetStrokeBrush(&self.c.CreateColorBrushWithColor(ui_color(color))?)?;
        line.SetStrokeThickness(thick)?;
        let cap = if round { CompositionStrokeCap::Round } else { CompositionStrokeCap::Flat };
        line.SetStrokeStartCap(cap)?;
        line.SetStrokeEndCap(cap)?;
        line.SetStrokeLineJoin(CompositionStrokeLineJoin::Round)?;
        on.Shapes()?.Append(&line)?;
        Ok(Stroke { line, piece })
    }
}
