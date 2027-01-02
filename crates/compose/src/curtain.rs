// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What lies over a screen while a picture of it is taken: the screen as it was, darker, and what is chosen as bright as before.
//! It is painted once. Everything after that is a number the compositor is told: where the hole is, how dark the rest, which pixels the
//! magnifier shows. Sizes are physical pixels, counted from the corner of the screen.
use crate::cut::nine;
use crate::gfx::{Gfx, Layer};
use crate::glass::{along, fade_along, span, ui_color};
use crate::painter::Painter;
use crate::parts::Caret;
use smooth_motion::{Curve, Motion};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// The way of something that goes the same part of the rest in each moment: fast at once, and slower the nearer it is.
const NEARING: Curve = [(0.1, 0.5), (0.3, 1.0)];
/// The night behind the picture.
const NIGHT: Color = Color { r: 4.0 / 255.0, g: 5.0 / 255.0, b: 10.0 / 255.0, a: 1.0 };

fn v2((x, y): (f32, f32)) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3((x, y): (f32, f32)) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}
/// Send a pair of numbers somewhere, from wherever it is now.
fn send(o: &impl Interface, name: &HSTRING, to: (f32, f32), time: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    let a = c.CreateVector2KeyFrameAnimation()?;
    if time.is_zero() {
        a.InsertKeyFrame(0.0, v2(to))?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, v2(to), &along(&c, NEARING)?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    o.StartAnimation(name, &a)
}
fn carry(v: &SpriteVisual, r: Rect, time: Duration) -> Result<()> {
    let c = v.Compositor()?;
    let a = c.CreateVector3KeyFrameAnimation()?;
    if time.is_zero() {
        a.InsertKeyFrame(0.0, v3((r.x, r.y)))?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, v3((r.x, r.y)), &along(&c, NEARING)?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    v.StartAnimation(h!("Offset"), &a)?;
    send(v, h!("Size"), (r.w, r.h), time)
}
/// A brush for a surface that somebody else painted, pixel by pixel from the corner.
fn from_corner(c: &Compositor, l: &Layer) -> Result<CompositionSurfaceBrush> {
    let b = c.CreateSurfaceBrushWithSurface(&l.picture().ok_or(Error::empty())?)?;
    b.SetStretch(CompositionStretch::None)?;
    b.SetHorizontalAlignmentRatio(0.0)?;
    b.SetVerticalAlignmentRatio(0.0)?;
    Ok(b)
}

/// What the line around the hole looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// Drawn by hand: a thin line with corners to it.
    Area,
    /// The same when it is too small for corners.
    Thin,
    /// Around a window.
    Window,
    /// None at all.
    Bare,
}
const FRAMES: [Frame; 3] = [Frame::Area, Frame::Thin, Frame::Window];
/// Below this, in units of the interface, corners would meet.
const SMALL: f32 = 40.0;
/// Around the hole, for what lies outside of it.
const MARGIN: f32 = 4.0;
impl Frame {
    /// How much at each corner is not stretched.
    fn core(self) -> f32 {
        match self {
            Frame::Area => 15.0,
            Frame::Thin | Frame::Bare => 2.0,
            Frame::Window => 14.0,
        }
    }
    fn draw(self, p: &mut Painter) {
        let r = p.area().inset(MARGIN, MARGIN);
        let line = |p: &mut Painter, out: f32, radius: f32, thick: f32, c: Color| p.stroke(r.inset(-out - thick / 2.0, -out - thick / 2.0), radius, thick, c);
        match self {
            Frame::Window => line(p, 1.0, 11.0, 2.5, Color::WHITE.alpha(0.9)),
            Frame::Bare => {}
            f => {
                line(p, 0.5, 0.0, 1.5, Color::WHITE.alpha(0.9));
                if f == Frame::Area {
                    const LONG: f32 = 11.0;
                    const THICK: f32 = 3.5;
                    let o = r.inset(-1.0, -1.0);
                    let at = |x: f32, y: f32, w: f32, h: f32| rect(x - THICK / 2.0, y - THICK / 2.0, w + THICK, h + THICK);
                    for x in [o.x, o.right() - LONG] {
                        for y in [o.y, o.bottom()] {
                            p.fill(at(x, y, LONG, 0.0), THICK / 2.0, Color::WHITE);
                        }
                    }
                    for x in [o.x, o.right()] {
                        for y in [o.y, o.bottom() - LONG] {
                            p.fill(at(x, y, 0.0, LONG), THICK / 2.0, Color::WHITE);
                        }
                    }
                }
            }
        }
    }
}

/// Where something can be taken, and whether that is a round one.
pub type Grip = ((f32, f32), bool);
/// What lies on top of a picture that somebody draws on: how what is selected can be taken, and the caret. It is no part of the picture.
struct Over {
    all: ContainerVisual,
    grips: ContainerVisual,
    frame: SpriteVisual,
    corners: [SpriteVisual; 4],
    dots: [SpriteVisual; 3],
    here: Cell<bool>,
    writes: ContainerVisual,
    caret: Caret,
    /// The caret in its colour, on a ground that can be told from it.
    core: SpriteVisual,
    _drawn: [Layer; 3],
}
/// The frame around what is selected as it is painted, and how much at each corner is not stretched. All between is empty, or a haze would
/// lie on what is selected.
const HELD_CORE: f32 = MARGIN + 3.0;
const HELD: f32 = 2.0 * HELD_CORE + 2.0;
/// A light line along the edge with a dark one on each side of it, in whole pixels.
fn held_line(p: &mut Painter, k: f32) {
    let whole = |v: f32| (v * k).round().max(1.0) / k;
    let (light, dark) = (whole(1.25), whole(0.625));
    let r = p.area().inset(MARGIN, MARGIN);
    let out = ((dark + light / 2.0) * k).floor() / k;
    p.stroke(r.inset(-out, -out), 0.0, light + 2.0 * dark, Color::BLACK.alpha(0.42));
    p.stroke(r.inset(dark - out, dark - out), 0.0, light, Color::WHITE.alpha(0.88));
}
const DOT: f32 = 14.0;
impl Over {
    fn new(gfx: &Rc<Gfx>, size: (f32, f32), k: f32) -> Result<Over> {
        let c = &gfx.compositor;
        let holder = |on: Option<&ContainerVisual>| -> Result<ContainerVisual> {
            let v = c.CreateContainerVisual()?;
            v.SetSize(v2(size))?;
            on.map_or(Ok(()), |on| on.Children()?.InsertAtTop(&v))?;
            Ok(v)
        };
        let all = holder(None)?;
        let (grips, writes) = (holder(Some(&all))?, holder(Some(&all))?);
        grips.SetOpacity(0.0)?;
        writes.SetIsVisible(false)?;
        let (line, corner, dot) = (gfx.layer()?, gfx.layer()?, gfx.layer()?);
        line.paint(HELD, HELD, k, |p| held_line(p, k))?;
        line.stretch()?;
        for (l, wide, round) in [(&corner, 8.0, 2.5), (&dot, 9.5, 4.75)] {
            l.paint(DOT, DOT, k, |p| {
                let r = p.area().center(wide, wide);
                p.fill(r.inset(-0.625, -0.625), round + 0.625, Color::BLACK.alpha(0.46));
                p.fill(r.inset(0.625, 0.625), round - 0.625, Color::WHITE);
            })?;
        }
        let sprite = |b: &CompositionBrush| -> Result<SpriteVisual> {
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(b)?;
            grips.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        let frame = sprite(&nine(c, line.brush(), [(HELD_CORE * k).floor(); 4])?.cast()?)?;
        let one = |l: &Layer| -> Result<SpriteVisual> {
            let v = sprite(&l.brush().cast()?)?;
            v.SetSize(l.visual.Size()?)?;
            Ok(v)
        };
        let corners = [one(&corner)?, one(&corner)?, one(&corner)?, one(&corner)?];
        let dots = [one(&dot)?, one(&dot)?, one(&dot)?];
        let caret = Caret::new(gfx, Color::BLACK)?;
        let core = c.CreateSpriteVisual()?;
        caret.visual.Children()?.InsertAtTop(&core)?;
        Ok(Over { all, grips, frame, corners, dots, here: Cell::new(false), writes, caret, core, _drawn: [line, corner, dot] })
    }
}
/// Where the words are that somebody writes on the picture.
pub struct Writes<'a> {
    pub caret: Rect,
    pub ink: Color,
    pub rim: Color,
    /// What is selected, and what an input method has not settled on yet.
    pub marks: &'a [Rect],
    pub lines: &'a [Rect],
}

pub struct Curtain {
    pub root: ContainerVisual,
    gfx: Rc<Gfx>,
    size: (f32, f32),
    /// Pixels for a unit of the interface.
    k: f32,
    still: Option<Layer>,
    base: SpriteVisual,
    dim: SpriteVisual,
    hole: ContainerVisual,
    geo: CompositionRoundedRectangleGeometry,
    bright: SpriteVisual,
    /// Something else that is in the hole: a window by itself, or the picture somebody draws on.
    other: Option<Layer>,
    found: ContainerVisual,
    /// Around what is to be left of the picture, while somebody chooses that, and the line there. `gone`: the last one, on its way out.
    shades: ContainerVisual,
    edge: Option<SpriteVisual>,
    gone: Option<SpriteVisual>,
    over: Over,
    frames: Vec<(Layer, SpriteVisual)>,
    frame: Cell<Frame>,
    shown: Cell<bool>,
    glass: Option<Magnifier>,
}

impl Curtain {
    pub fn new(gfx: &Rc<Gfx>, size: (f32, f32), k: f32) -> Result<Curtain> {
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        let sprite = |on: &ContainerVisual| -> Result<SpriteVisual> {
            let v = c.CreateSpriteVisual()?;
            v.SetSize(v2(size))?;
            on.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        let (base, dim) = (sprite(&root)?, sprite(&root)?);
        dim.SetBrush(&c.CreateColorBrushWithColor(ui_color(NIGHT))?)?;
        dim.SetOpacity(0.0)?;
        let hole = c.CreateContainerVisual()?;
        hole.SetSize(v2(size))?;
        hole.SetOpacity(0.0)?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        hole.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        root.Children()?.InsertAtTop(&hole)?;
        let bright = sprite(&hole)?;
        let (found, shades) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        found.SetOpacity(0.0)?;
        shades.SetOpacity(0.0)?;
        for v in [&shades, &found] {
            v.SetSize(v2(size))?;
            hole.Children()?.InsertAtTop(v)?;
        }
        let mut frames = vec![];
        for f in FRAMES {
            let l = gfx.layer()?;
            let side = (f.core() + MARGIN) * 2.0 + 2.0;
            l.paint(side, side, k, |p| f.draw(p))?;
            l.stretch()?;
            let inset = ((f.core() + MARGIN) * k).floor();
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(&nine(c, l.brush(), [inset; 4])?)?;
            v.SetOpacity(0.0)?;
            root.Children()?.InsertAtTop(&v)?;
            frames.push((l, v));
        }
        let over = Over::new(gfx, size, k)?;
        root.Children()?.InsertAtTop(&over.all)?;
        Ok(Curtain {
            root,
            gfx: gfx.clone(),
            size,
            k,
            still: None,
            base,
            dim,
            hole,
            geo,
            bright,
            other: None,
            found,
            shades,
            edge: None,
            gone: None,
            over,
            frames,
            frame: Cell::new(Frame::Thin),
            shown: Cell::new(false),
            glass: None,
        })
    }
    /// The screen as it was a moment ago, in all of its pixels.
    pub fn freeze(&mut self, bgra: &[u8]) -> Result<()> {
        let l = self.gfx.layer()?;
        l.copy((self.size.0 as u32, self.size.1 as u32), bgra, None)?;
        let b = from_corner(&self.gfx.compositor, &l)?;
        self.base.SetBrush(&b)?;
        self.bright.SetBrush(&b)?;
        self.still = Some(l);
        Ok(())
    }
    /// The screen itself is there again behind it, and all that was kept of the picture is given back.
    pub fn thaw(&mut self) -> Result<()> {
        self.base.SetBrush(None)?;
        if self.other.is_none() {
            self.bright.SetBrush(None)?;
        }
        if let Some(m) = self.glass.take() {
            self.root.Children()?.Remove(&m.root)?;
        }
        self.still = None;
        Ok(())
    }
    pub fn dim(&self, how: f32, m: &Motion) -> Result<()> {
        fade_along(&self.dim, None, how, m.dusk(), Duration::ZERO, NEARING)
    }
    /// What stays bright, or nothing. `glide`: it goes there from where it was, if it was anywhere.
    pub fn show(&self, what: Option<(Rect, Frame)>, glide: bool, m: &Motion) -> Result<()> {
        let Some((r, frame)) = what else {
            if self.shown.replace(false) {
                self.light(false, m)?;
            }
            return Ok(());
        };
        let frame = if frame == Frame::Area && r.w.min(r.h) < SMALL * self.k { Frame::Thin } else { frame };
        let time = if glide && self.shown.get() { m.seek() } else { Duration::ZERO };
        let was = self.frame.get();
        let round = if frame == Frame::Window { 8.0 * self.k } else { 0.0 };
        send(&self.geo, h!("Offset"), (r.x, r.y), time)?;
        send(&self.geo, h!("Size"), (r.w, r.h), time)?;
        send(&self.geo, h!("CornerRadius"), (round, round), time)?;
        let out = MARGIN * self.k;
        // Where it was not seen it begins at its end.
        for (_, v) in self.frames.iter().filter(|_| frame != Frame::Bare) {
            carry(v, r.inset(-out, -out), if was == Frame::Bare { Duration::ZERO } else { time })?;
        }
        if self.frame.replace(frame) != frame || !self.shown.replace(true) {
            self.light(true, m)?;
        }
        Ok(())
    }
    /// The same without a fade: the picture that flew there lies exactly on it.
    pub fn show_at_once(&self, r: Rect, frame: Frame, m: &Motion) -> Result<()> {
        self.show(Some((r, frame)), false, m)?;
        self.lit(true, Duration::ZERO)
    }
    fn light(&self, on: bool, m: &Motion) -> Result<()> {
        self.lit(on, m.shine())
    }
    fn lit(&self, on: bool, time: Duration) -> Result<()> {
        let to = |v: &Visual, on: bool| fade_along(v, None, on as u32 as f32, time, Duration::ZERO, NEARING);
        to(&self.hole.cast()?, on)?;
        FRAMES.iter().zip(&self.frames).try_for_each(|(f, (_, v))| to(&v.cast()?, on && *f == self.frame.get()))
    }
    /// Another picture in the hole, `at` where on the screen, in as many pixels as it has. `None`: the screen again.
    pub fn instead(&mut self, what: Option<(&[u8], (u32, u32), Rect)>) -> Result<()> {
        let Some((bgra, size, at)) = what else {
            if self.other.take().is_some() {
                self.bright.SetSize(v2(self.size))?;
                self.bright.SetOffset(v3((0.0, 0.0)))?;
                match &self.still {
                    Some(l) => self.bright.SetBrush(&from_corner(&self.gfx.compositor, l)?)?,
                    None => self.bright.SetBrush(None)?,
                }
            }
            return Ok(());
        };
        let l = self.gfx.layer()?;
        l.copy(size, bgra, None)?;
        l.stretch()?;
        self.bright.SetBrush(l.brush())?;
        self.bright.SetSize(v2((at.w, at.h)))?;
        self.bright.SetOffset(v3((at.x, at.y)))?;
        self.other = Some(l);
        Ok(())
    }
    /// These parts of that picture have changed. With none of them it gets ready for the first.
    pub fn redo(&self, from: &mut dyn crate::Source, size: (u32, u32), squares: &[crate::Mosaic], parts: &[crate::Part]) -> Result<()> {
        self.other.as_ref().map_or(Ok(()), |l| l.patch(size, from, squares, parts))
    }
    /// Lines of text that were found, each with whether it lies on something dark.
    pub fn found(&self, lines: &[(Rect, bool)], m: &Motion) -> Result<()> {
        // What was there stays while it goes out.
        if !lines.is_empty() {
            let kids = self.found.Children()?;
            kids.RemoveAll()?;
            for (r, dark) in lines {
                let c = if *dark { Color { r: 1.0, g: 217.0 / 255.0, b: 120.0 / 255.0, a: 0.25 } } else { Color { r: 1.0, g: 207.0 / 255.0, b: 92.0 / 255.0, a: 0.45 } };
                let clip = crate::cut::Clip::still(&self.gfx.compositor, r.inset(-4.0 * self.k, -self.k), 5.0 * self.k)?;
                let v = self.gfx.compositor.CreateSpriteVisual()?;
                v.SetSize(v2(self.size))?;
                v.SetBrush(&self.gfx.compositor.CreateColorBrushWithColor(ui_color(c))?)?;
                clip.inner.Children()?.InsertAtTop(&v)?;
                clip.outer.SetSize(v2(self.size))?;
                kids.InsertAtTop(&clip.outer)?;
            }
        }
        fade_along(&self.found, None, !lines.is_empty() as u32 as f32, m.shine(), Duration::ZERO, NEARING)
    }

    /// Only `r` is to be left of what is in `all`, which is what the hole shows meanwhile. `None`: nobody asks for that any more.
    pub fn crop(&mut self, what: Option<(Rect, Rect)>, m: &Motion) -> Result<()> {
        let Some((all, r)) = what else {
            if let Some(v) = self.edge.take() {
                // What is around the picture is dark until the hole is as small as what is left.
                fade_along(&self.shades, None, 0.0, Duration::from_millis(1), m.seek(), NEARING)?;
                fade_along(&v, None, 0.0, m.shine(), Duration::ZERO, NEARING)?;
                self.gone = Some(v);
            }
            return Ok(());
        };
        let c = &self.gfx.compositor;
        if self.edge.is_none() {
            if let Some(v) = self.gone.take() {
                self.over.all.Children()?.Remove(&v)?;
            }
            let shade = c.CreateColorBrushWithColor(ui_color(NIGHT.alpha(0.66)))?;
            let kids = self.shades.Children()?;
            if kids.Count()? == 0 {
                for _ in 0..4 {
                    let v = c.CreateSpriteVisual()?;
                    v.SetBrush(&shade)?;
                    kids.InsertAtTop(&v)?;
                }
            }
            let v = c.CreateSpriteVisual()?;
            let inset = ((Frame::Area.core() + MARGIN) * self.k).floor();
            v.SetBrush(&nine(c, self.frames[0].0.brush(), [inset; 4])?)?;
            v.SetOpacity(0.0)?;
            self.over.all.Children()?.InsertAtBottom(&v)?;
            fade_along(&v, None, 1.0, m.shine(), Duration::ZERO, NEARING)?;
            fade_along(&self.shades, None, 1.0, Duration::from_millis(1), Duration::ZERO, NEARING)?;
            self.edge = Some(v);
        }
        let sides =
            [rect(all.x, all.y, all.w, r.y - all.y), rect(all.x, r.bottom(), all.w, all.bottom() - r.bottom()), rect(all.x, r.y, r.x - all.x, r.h), rect(r.right(), r.y, all.right() - r.right(), r.h)];
        for (v, s) in self.shades.Children()?.into_iter().zip(sides) {
            v.SetOffset(v3((s.x, s.y)))?;
            v.SetSize(v2((s.w.max(0.0), s.h.max(0.0))))?;
        }
        let out = MARGIN * self.k;
        let f = r.inset(-out, -out);
        let Some(line) = &self.edge else { return Ok(()) };
        line.SetOffset(v3((f.x, f.y)))?;
        line.SetSize(v2((f.w, f.h)))
    }
    /// How what is selected can be taken: a frame around it, and points, each with whether it is round. `None`: nothing is.
    pub fn held(&self, what: Option<(Option<Rect>, &[Grip])>) -> Result<()> {
        let o = &self.over;
        const SOON: Duration = Duration::from_millis(90);
        let Some((frame, points)) = what else {
            if o.here.replace(false) {
                fade_along(&o.grips, None, 0.0, SOON, Duration::ZERO, NEARING)?;
            }
            return Ok(());
        };
        let out = MARGIN * self.k;
        o.frame.SetIsVisible(frame.is_some())?;
        if let Some(r) = frame {
            let r = r.inset(-out, -out);
            o.frame.SetOffset(v3((r.x.round(), r.y.round())))?;
            o.frame.SetSize(v2((r.w.round(), r.h.round())))?;
        }
        for (all, round) in [(&o.corners[..], false), (&o.dots[..], true)] {
            let mut mine = points.iter().filter(|p| p.1 == round);
            for v in all {
                let p = mine.next();
                v.SetIsVisible(p.is_some())?;
                if let Some((p, _)) = p {
                    let half = v.Size()?.X / 2.0;
                    v.SetOffset(v3(((p.0 - half).round(), (p.1 - half).round())))?;
                }
            }
        }
        if !o.here.replace(true) {
            fade_along(&o.grips, None, 1.0, SOON, Duration::ZERO, NEARING)?;
        }
        Ok(())
    }
    /// Somebody writes on the picture, or not any more.
    pub fn writes(&self, what: Option<Writes>) -> Result<()> {
        let o = &self.over;
        o.writes.SetIsVisible(what.is_some())?;
        let kids = o.writes.Children()?;
        kids.RemoveAll()?;
        let Some(w) = what else { return Ok(()) };
        let c = &self.gfx.compositor;
        let choice = Color { r: 0.25, g: 0.55, b: 1.0, a: 0.4 };
        for (r, col) in w.marks.iter().map(|r| (r, choice)).chain(w.lines.iter().map(|r| (r, w.ink))) {
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(&c.CreateColorBrushWithColor(ui_color(col))?)?;
            v.SetOffset(v3((r.x.round(), r.y.round())))?;
            v.SetSize(v2((r.w.round().max(1.0), r.h.round().max(1.0))))?;
            kids.InsertAtTop(&v)?;
        }
        let edge = self.k.round().max(1.0);
        let r = w.caret.inset(-edge, -edge);
        o.caret.visual.SetBrush(&c.CreateColorBrushWithColor(ui_color(w.rim))?)?;
        o.core.SetBrush(&c.CreateColorBrushWithColor(ui_color(w.ink))?)?;
        o.core.SetOffset(v3((edge, edge)))?;
        o.core.SetSize(v2((r.w.round() - 2.0 * edge, r.h.round() - 2.0 * edge)))?;
        kids.InsertAtTop(&o.caret.visual)?;
        o.caret.place(r, Duration::ZERO)
    }

    /// The pixels around `at`, large. `corner`: where the card is; `label` is painted if it is `new`.
    pub fn magnify(&mut self, at: (i32, i32), corner: (f32, f32), new: bool, label: impl Fn(&mut Painter), m: &Motion) -> Result<()> {
        if self.glass.is_none() {
            let Some(still) = &self.still else { return Ok(()) };
            let g = Magnifier::new(&self.gfx, still, self.k)?;
            self.root.Children()?.InsertAtTop(&g.root)?;
            self.glass = Some(g);
        }
        let g = self.glass.as_ref().unwrap();
        g.root.SetOffset(v3((corner.0.round(), corner.1.round())))?;
        let z = g.zoom;
        g.brush.SetOffset(v2((-(at.0 - ACROSS.0 / 2) as f32 * z, -(at.1 - ACROSS.1 / 2) as f32 * z)))?;
        if new {
            g.label.paint(CARD.0, LABEL, self.k, label)?;
        }
        if !g.on.replace(true) {
            fade_along(&g.root, None, 1.0, m.glimpse(), Duration::ZERO, NEARING)?;
        }
        Ok(())
    }
    pub fn put_away(&self, m: &Motion) -> Result<()> {
        match &self.glass {
            Some(g) if g.on.replace(false) => fade_along(&g.root, None, 0.0, m.glimpse(), Duration::ZERO, NEARING),
            _ => Ok(()),
        }
    }
}

/// How large the card is, in units of the interface, and the part of it with words.
pub const CARD: (f32, f32) = (118.0, 111.0);
pub const LABEL: f32 = 22.0;
/// So many pixels of the screen it shows, each as large as this.
const ACROSS: (i32, i32) = (18, 14);
const ZOOM: f32 = 6.0;
const RIM: f32 = 5.0;

struct Magnifier {
    root: ContainerVisual,
    brush: CompositionSurfaceBrush,
    label: Layer,
    _card: Layer,
    _mark: Layer,
    zoom: f32,
    on: Cell<bool>,
}
impl Magnifier {
    fn new(gfx: &Rc<Gfx>, still: &Layer, k: f32) -> Result<Magnifier> {
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetOpacity(0.0)?;
        // Each pixel becomes whole pixels, or some of them would be larger than others.
        let zoom = (ZOOM * k).floor();
        let (w, h) = (ACROSS.0 as f32 * zoom, ACROSS.1 as f32 * zoom);
        let card = gfx.layer()?;
        let ground = Color { r: 11.0 / 255.0, g: 11.0 / 255.0, b: 12.0 / 255.0, a: 1.0 };
        card.paint(CARD.0, CARD.1, k, |p| {
            p.fill(p.area(), 13.0, ground);
            p.stroke(p.area(), 13.0, 1.0, Color::WHITE.alpha(0.12));
        })?;
        let shadow = c.CreateDropShadow()?;
        shadow.SetMask(card.brush())?;
        shadow.SetBlurRadius(28.0 * k)?;
        shadow.SetOffset(v3((0.0, 8.0 * k)))?;
        shadow.SetOpacity(0.4)?;
        card.visual.SetShadow(&shadow)?;
        root.Children()?.InsertAtTop(&card.visual)?;
        let at = rect(((CARD.0 * k - w) / 2.0).round(), (RIM * k).round(), w, h);
        let brush = from_corner(c, still)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        brush.SetScale(v2((zoom, zoom)))?;
        let v = c.CreateSpriteVisual()?;
        v.SetSize(v2((w, h)))?;
        v.SetBrush(&brush)?;
        let clip = crate::cut::Clip::still(c, rect(0.0, 0.0, w, h), 9.0 * k)?;
        clip.inner.Children()?.InsertAtTop(&v)?;
        clip.outer.SetOffset(v3((at.x, at.y)))?;
        clip.outer.SetSize(v2((w, h)))?;
        root.Children()?.InsertAtTop(&clip.outer)?;
        // The one that counts.
        let mark = gfx.layer()?;
        let one = zoom / k;
        mark.paint(one + 4.0, one + 4.0, k, |p| {
            let r = p.area().inset(2.0, 2.0);
            p.stroke(r.inset(-1.0, -1.0), 0.0, 2.0, Color::BLACK.alpha(0.6));
            p.stroke(r.inset(-0.5, -0.5), 0.0, 1.0, Color::WHITE);
        })?;
        let mid = |all: i32| (all / 2) as f32 * zoom - 2.0 * k;
        mark.visual.SetOffset(v3((at.x + mid(ACROSS.0), at.y + mid(ACROSS.1))))?;
        root.Children()?.InsertAtTop(&mark.visual)?;
        let label = gfx.layer()?;
        // In the middle of what is left under the pixels, however much that is after the rounding.
        label.visual.SetOffset(v3((0.0, ((at.bottom() + (CARD.1 - LABEL) * k) / 2.0).round())))?;
        root.Children()?.InsertAtTop(&label.visual)?;
        Ok(Magnifier { root, brush, label, _card: card, _mark: mark, zoom, on: Cell::new(false) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use windows::Win32::System::WinRT::*;

    /// What a frame lies around is seen as it is, on every screen.
    #[test]
    fn a_frame_is_empty_in_the_middle() {
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        let empty = |side: f32, core: f32, k: f32, draw: &dyn Fn(&mut Painter)| {
            let (n, from) = ((side * k).ceil() as usize, (core * k).floor() as usize);
            let px = gfx.offscreen(n as u32, n as u32, k, |p| draw(p)).unwrap();
            assert!(px.iter().any(|v| *v > 0));
            // One pixel more on each side, for what is between two of them.
            (from - 1..n - from + 1).all(|y| (from - 1..n - from + 1).all(|x| px[(y * n + x) * 4 + 3] == 0))
        };
        for k in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0] {
            assert!(empty(HELD, HELD_CORE, k, &|p| held_line(p, k)), "what is held, {k}");
            for f in [Frame::Area, Frame::Thin, Frame::Window] {
                let core = f.core() + MARGIN;
                assert!(empty(core * 2.0 + 2.0, core, k, &|p| f.draw(p)), "{core} {k}");
            }
        }
    }
    #[test]
    fn a_whole_screen_is_there_in_a_moment() {
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        let (w, h) = (2560u32, 1440u32);
        let px = vec![200u8; (w * h * 4) as usize];
        for _ in 0..3 {
            let begun = Instant::now();
            let mut c = Curtain::new(&gfx, (w as f32, h as f32), 1.25).unwrap();
            let made = begun.elapsed();
            c.freeze(&px).unwrap();
            println!("made in {made:?}, frozen after {:?}", begun.elapsed());
            let m = Motion::default();
            c.dim(0.46, &m).unwrap();
            c.show(Some((rect(10.0, 10.0, 500.0, 300.0), Frame::Area)), true, &m).unwrap();
            c.magnify((40, 40), (60.0, 60.0), true, |_| {}, &m).unwrap();
            let (all, r) = (rect(10.0, 10.0, 500.0, 300.0), rect(20.0, 20.0, 90.0, 50.0));
            c.crop(Some((all, r)), &m).unwrap();
            c.crop(None, &m).unwrap();
            c.crop(Some((all, r)), &m).unwrap();
            c.held(Some((Some(r), &[((20.0, 20.0), false), ((60.0, 20.0), true)]))).unwrap();
            c.held(None).unwrap();
            c.writes(Some(Writes { caret: r, ink: Color::WHITE, rim: Color::BLACK, marks: &[r], lines: &[r] })).unwrap();
            c.writes(None).unwrap();
            assert!(gfx.held()[0].1 >= (w * h) as u64);
            c.thaw().unwrap();
            assert!(gfx.held()[0].1 < 200_000, "the picture is given back: {:?}", gfx.held());
        }
    }
}
