//! A piece of glass: backdrop, tint, rim, shadow and content that all follow one shape.
//!
//! The shape is five numbers in one property set. Springs run on those numbers inside the
//! compositor, and everything else is an expression of them, so no part can lag behind another.
use crate::cut::{follow, nine, Clip, Core, PAD};
use crate::effect::Effect;
use crate::gfx::Gfx;
use smooth_motion::{Animated, Curve, Spring, EASE, GENTLE};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::corner::{CIRCLE, LONG, SHORT, SMOOTH};
use smooth_shapes::{rect, Corner, Rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// How long what has faded away is kept, in case the last frames come late.
pub const LATE: Duration = Duration::from_millis(30);

pub fn ui_color(c: Color) -> windows::UI::Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    windows::UI::Color { A: q(c.a), R: q(c.r), G: q(c.g), B: q(c.b) }
}
pub fn single(v: f32) -> Result<IReference<f32>> {
    PropertyValue::CreateSingle(v)?.cast()
}
pub fn span(d: Duration) -> TimeSpan {
    TimeSpan { Duration: (d.as_nanos() / 100) as i64 }
}

/// How the glass is made; shared by all pieces on one screen.
#[derive(Clone)]
pub enum Backdrop {
    /// What is behind the window, blurred live by the compositor.
    Live,
    /// The wallpaper, blurred once. Placed at the origin of the overlay.
    Wallpaper(CompositionBrush),
    Solid,
    /// Nothing at all: the content lies on something opaque that is there already.
    Bare,
    /// One plain opaque colour with rim and shadow.
    Slab,
    /// A card on a slab: what is arranged there lies on it.
    Card,
}

pub struct GlassStyle {
    pub backdrop: Backdrop,
    pub shadow: Rc<Shadows>,
    /// How dark the shadow is, 1 for dark glass.
    strength: f32,
}

impl GlassStyle {
    pub fn new(gfx: &Rc<Gfx>, backdrop: Backdrop, scale: f32, strength: f32) -> Result<GlassStyle> {
        Ok(GlassStyle { backdrop, shadow: Rc::new(Shadows { gfx: gfx.clone(), scale, made: RefCell::default() }), strength })
    }
    /// Another one with the same shadows: their pictures are the dearest of all and do not depend on the colours.
    pub fn like(&self, backdrop: Backdrop, strength: f32) -> GlassStyle {
        GlassStyle { backdrop, shadow: self.shadow.clone(), strength }
    }
}

/// The shadow of glass, one picture for each corner: with the corners of another shape it would be dark in
/// them, or have gaps. They are small, few, and only painted when they are needed.
pub struct Shadows {
    gfx: Rc<Gfx>,
    scale: f32,
    made: RefCell<Vec<(Core, CompositionSurfaceBrush)>>,
}
/// Light from above and the light around: how far it is blurred, how far down it falls, how dark it is.
const CAST: (f32, f32, f32) = (10.0, 4.0, 0.21);
const AROUND: (f32, f32, f32) = (2.5, 0.5, 0.08);
impl Shadows {
    /// How far it can be seen around the glass.
    pub fn reach(&self) -> f32 {
        // Beyond that less than one step of brightness is left.
        ((CAST.0 * 2.8 + CAST.1) * self.scale).ceil()
    }
    fn picture(&self, core: Core) -> Result<CompositionSurfaceBrush> {
        if let Some((_, b)) = self.made.borrow().iter().find(|m| m.0 == core) {
            return Ok(b.clone());
        }
        let (w, h, px) = shadow_pixels(core, self.reach(), self.scale);
        let layer = self.gfx.layer()?;
        layer.paint(w as f32, h as f32, 1.0, |p| p.raw(w, h, &px))?;
        layer.stretch()?;
        self.made.borrow_mut().push((core, layer.brush().clone()));
        Ok(layer.brush().clone())
    }
}

/// How much of the light is taken `d` pixels outside an edge that is blurred by `sigma`: half of it right at the edge,
/// then less and less, without a place where it visibly ends.
fn dim(d: f32, sigma: f32) -> f32 {
    // The integral of the bell curve, to three digits (Abramowitz and Stegun 7.1.27).
    let x = d.abs() / (sigma * std::f32::consts::SQRT_2);
    let tail = 0.5 / (1.0 + x * (0.278393 + x * (0.230389 + x * (0.000972 + x * 0.078108)))).powi(4);
    if d < 0.0 {
        1.0 - tail
    } else {
        tail
    }
}
fn shadow_pixels(core: Core, reach: f32, scale: f32) -> (u32, u32, Vec<u8>) {
    let (w, h) = (core.w + 2.0 * reach, core.h + 2.0 * reach);
    let edge = Corner::new(core.w, core.h, core.radius).edge();
    let mut out = Vec::with_capacity((w * h * 4.0) as usize);
    for y in 0..h as u32 {
        let row = out.len();
        // The right half is the left one, turned around.
        for x in 0..(w as u32).div_ceil(2) {
            let (px, py) = (x as f32 + 0.5 - w / 2.0, y as f32 + 0.5 - h / 2.0);
            let part = |(sigma, down, dark): (f32, f32, f32)| {
                let (x, y) = (core.w / 2.0 - px.abs(), core.h / 2.0 - (py - down * scale).abs());
                // So far out it is less than a hundredth of a step.
                if x.min(y) < -4.0 * sigma * scale {
                    return 0.0;
                }
                let d = edge.distance(x, y);
                dim(d, sigma * scale) * dark
            };
            let a = 1.0 - (1.0 - part(CAST)) * (1.0 - part(AROUND));
            // Nothing at all at the rim of the picture, or its box could be made out on white.
            let rim = (w / 2.0 - px.abs()).min(h / 2.0 - py.abs()) / (reach * 0.25);
            out.extend_from_slice(&[0, 0, 0, (a * rim.clamp(0.0, 1.0) * 255.0).round() as u8]);
        }
        for x in (w as u32).div_ceil(2)..w as u32 {
            let from = row + (w as u32 - 1 - x) as usize * 4;
            out.extend_from_within(from..from + 4);
        }
    }
    (w as u32, h as u32, out)
}

/// Where a piece of glass is, in physical pixels of its overlay. `ax`/`ay` say which point of it
/// stays put while it grows: `(0.5, 1.0)` is the middle of the bottom edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    pub radius: f32,
}

/// How long it takes to go, and when that is over: known once everything has been painted and sets out.
struct Ghost {
    visual: ContainerVisual,
    time: Duration,
    until: Option<Instant>,
}

pub struct Glass {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    props: CompositionPropertySet,
    backdrop: SpriteVisual,
    tint: SpriteVisual,
    shadow: SpriteVisual,
    /// The shadow hangs in here, for how dark it is does not depend on what it does.
    shades: ContainerVisual,
    shadows: RefCell<Option<Rc<Shadows>>>,
    /// The corners the rim is made for, and those the shadow is.
    core: Cell<Option<Core>>,
    dark: Cell<Option<Core>>,
    /// What the formulas of the clip share: the radius there is room for, and how smooth the corners are.
    _bend: CompositionPropertySet,
    overlay: Cell<(f32, f32)>,
    /// Its ground is a picture of the whole screen, not something as large as the glass.
    scenic: Cell<bool>,
    shaded: Cell<bool>,
    matters: Cell<bool>,
    rim: SpriteVisual,
    line: CompositionMaskBrush,
    stops: [CompositionColorGradientStop; 2],
    /// Other glass that was here before and is still seen.
    ghosts: RefCell<Vec<Ghost>>,
    /// Clipped to the shape; its origin is the overlay's origin.
    pub content: ContainerVisual,
    /// Not clipped; its origin is the overlay's origin too.
    pub above: ContainerVisual,
    anchor: Cell<(f32, f32)>,
    /// It hangs on a pointer: no movement of its own is left in where it is along the bar.
    carried: Cell<bool>,
    values: RefCell<[Animated; 5]>,
    visible: Cell<bool>,
    pressed: Cell<bool>,
    lifted: Cell<f32>,
    fade_until: Cell<Option<Instant>>,
    /// Blurs what other glass of the same window shows underneath.
    frost: RefCell<Option<SpriteVisual>>,
}

/// How large a panel still is when it has faded away on its way back to its icon.
pub const FOLDED: f32 = 0.84;

/// The radius there is room for.
const ROOM: &str = "Min(g.r, Min(g.w, g.h) / 2)";

const NAMES: [&HSTRING; 5] = [h!("px"), h!("py"), h!("w"), h!("h"), h!("r")];

impl Glass {
    pub fn new(gfx: &Rc<Gfx>, overlay: (f32, f32)) -> Result<Glass> {
        let c = &gfx.compositor;
        let props = c.CreatePropertySet()?;
        for n in NAMES.iter().chain(&[h!("ax"), h!("ay")]) {
            props.InsertScalar(n, 0.0)?;
        }
        props.InsertScalar(h!("m"), 1.0)?;
        let expr = |e: &HSTRING| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(e)?;
            x.SetReferenceParameter(h!("g"), &props)?;
            Ok(x)
        };
        let pos3 = expr(&HSTRING::from("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?;
        let size = expr(h!("Vector2(g.w, g.h)"))?;
        let bend = c.CreatePropertySet()?;
        bend.InsertScalar(h!("r"), 0.0)?;
        bend.InsertScalar(h!("s"), 0.0)?;
        bend.StartAnimation(h!("r"), &expr(&HSTRING::from(ROOM))?)?;
        bend.StartAnimation(h!("s"), &expr(&HSTRING::from(format!("Clamp(Min(g.w, g.h) / (2 * Max({ROOM}, 0.01)) - 1, 0, {SMOOTH})")))?)?;
        // The same as `Corner::boxes`.
        let clip = Clip::new(c, |geo, i| {
            let side = |[a, b]: [f32; 2]| format!("b.r * ({a} + {b} * b.s)");
            let (x, y) = [(CIRCLE, CIRCLE), (LONG, SHORT), (SHORT, LONG)][i];
            let round = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector2({}, {})", side(x), side(y))))?;
            round.SetReferenceParameter(h!("b"), &bend)?;
            geo.StartAnimation(h!("Offset"), &expr(h!("Vector2(g.px - g.w * g.ax, g.py - g.h * g.ay)"))?)?;
            geo.StartAnimation(h!("Size"), &size)?;
            geo.StartAnimation(h!("CornerRadius"), &round)
        })?;

        let root = c.CreateContainerVisual()?;
        let shadow = c.CreateSpriteVisual()?;
        let body = clip.inner;
        let (backdrop, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        for v in [&backdrop, &tint] {
            v.StartAnimation(h!("Offset"), &pos3)?;
            v.StartAnimation(h!("Size"), &size)?;
            v.StartAnimation(h!("Opacity"), &expr(h!("g.m"))?)?;
            body.Children()?.InsertAtTop(v)?;
        }
        let content = c.CreateContainerVisual()?;
        body.Children()?.InsertAtTop(&content)?;
        let above = c.CreateContainerVisual()?;

        let (rim, line) = (c.CreateSpriteVisual()?, c.CreateMaskBrush()?);
        rim.SetBrush(&line)?;
        let (light, stops) = downwards(c)?;
        line.SetSource(&light)?;
        let shades = c.CreateContainerVisual()?;
        shades.Children()?.InsertAtTop(&shadow)?;

        let kids = root.Children()?;
        kids.InsertAtTop(&shades)?;
        kids.InsertAtTop(&clip.outer)?;
        kids.InsertAtTop(&rim)?;
        kids.InsertAtTop(&above)?;
        root.SetIsVisible(false)?;
        Ok(Glass {
            gfx: gfx.clone(),
            root,
            props,
            backdrop,
            tint,
            shadow,
            shades,
            shadows: RefCell::new(None),
            core: Cell::new(None),
            dark: Cell::new(None),
            _bend: bend,
            overlay: Cell::new(overlay),
            scenic: Cell::new(false),
            shaded: Cell::new(true),
            matters: Cell::new(true),
            rim,
            line,
            stops,
            ghosts: RefCell::default(),
            content,
            above,
            anchor: Cell::new((0.0, 0.0)),
            carried: Cell::new(false),
            values: RefCell::new([Animated::new(0.0); 5]),
            visible: Cell::new(false),
            pressed: Cell::new(false),
            lifted: Cell::new(0.0),
            fade_until: Cell::new(None),
            frost: RefCell::new(None),
        })
    }

    /// For glass that lies on other glass. The live backdrop only knows what is behind the window, so
    /// without this the text underneath would shine through. Call it before `style`.
    pub fn over(&self) -> Result<()> {
        let v = self.gfx.compositor.CreateSpriteVisual()?;
        v.StartAnimation(h!("Offset"), &self.expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
        v.StartAnimation(h!("Size"), &self.expr(h!("Vector2(g.w, g.h)"))?)?;
        v.StartAnimation(h!("Opacity"), &self.expr(h!("g.m"))?)?;
        self.backdrop.Parent()?.Children()?.InsertAbove(&v, &self.backdrop)?;
        self.frost.replace(Some(v));
        Ok(())
    }
    /// A formula in which `g` is the shape.
    fn expr(&self, e: &HSTRING) -> Result<ExpressionAnimation> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(e)?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        Ok(x)
    }

    /// `time`: how long the change takes, zero for at once.
    pub fn style(&self, s: &GlassStyle, p: &Palette, time: Duration) -> Result<()> {
        let c = &self.gfx.compositor;
        for g in self.ghosts.borrow_mut().drain(..) {
            g.visual.Parent()?.Children()?.Remove(&g.visual)?;
        }
        // What was there lies over what comes and goes away. Both let nothing through, so this is one colour turning into
        // the other.
        let time = if self.visible.get() && !matches!(s.backdrop, Backdrop::Bare) { time } else { Duration::ZERO };
        if !time.is_zero() {
            let ghost = c.CreateContainerVisual()?;
            for v in [&self.backdrop, &self.tint] {
                let was = c.CreateSpriteVisual()?;
                was.SetBrush(&v.Brush()?)?;
                was.SetIsVisible(v.IsVisible()?)?;
                if self.scenic.get() && v == &self.backdrop {
                    was.SetOffset(v.Offset()?)?;
                    was.SetSize(v.Size()?)?;
                } else {
                    self.fill(&was)?;
                }
                was.StartAnimation(h!("Opacity"), &self.expr(h!("g.m"))?)?;
                ghost.Children()?.InsertAtTop(&was)?;
            }
            self.tint.Parent()?.Children()?.InsertAbove(&ghost, &self.tint)?;
            fade_along(&ghost, Some(1.0), 0.0, time, Duration::ZERO, TURN)?;
            self.ghosts.borrow_mut().push(Ghost { visual: ghost, time, until: None });
        }
        let (bare, slab, card) = (matches!(s.backdrop, Backdrop::Bare), matches!(s.backdrop, Backdrop::Slab), matches!(s.backdrop, Backdrop::Card));
        self.backdrop.SetIsVisible(!bare)?;
        self.tint.SetIsVisible(!bare && !slab && !card)?;
        self.rim.SetIsVisible(!bare)?;
        self.shadow.SetIsVisible(!bare && !card)?;
        if bare {
            // What it was made of would lie around unseen, on a device of which perhaps nothing else is left.
            self.backdrop.SetBrush(&c.CreateColorBrush()?)?;
            self.unshade()?;
            self.shadows.take();
            return Ok(());
        }
        match &s.backdrop {
            Backdrop::Live => {
                if let Ok(behind) = c.CreateHostBackdropBrush() {
                    // Raw blur washes colours out; put some life back.
                    let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                    let src = src.cast::<IGraphicsEffectSource>()?;
                    let src = if p.veil.is_none() { src } else { Effect::veil(src, p.veil).cast()? };
                    let fx = Effect::saturation(src, if p.dark { 1.55 } else { 1.35 });
                    let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
                    brush.SetSourceParameter(h!("behind"), &behind)?;
                    self.backdrop.SetBrush(&brush)?;
                } else {
                    self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?;
                }
            }
            Backdrop::Wallpaper(b) => self.backdrop.SetBrush(b)?,
            Backdrop::Card => self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid.mix(p.card.alpha(p.solid.a), p.card.a)))?)?,
            Backdrop::Solid | Backdrop::Slab | Backdrop::Bare => self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?,
        }
        if let Some(f) = &*self.frost.borrow() {
            let live = matches!(s.backdrop, Backdrop::Live);
            if live {
                let src = CompositionEffectSourceParameter::Create(h!("below"))?;
                let blur = Effect::blur(src.cast::<IGraphicsEffectSource>()?, 20.0 * s.shadow.scale);
                let blur = if p.veil.is_none() { blur } else { Effect::veil(blur.cast()?, p.veil) };
                let brush = c.CreateEffectFactory(&blur)?.CreateBrush()?;
                brush.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
                f.SetBrush(&brush)?;
            }
            f.SetIsVisible(live)?;
        }
        // The wallpaper is drawn as if the sprite were the whole screen.
        let expr = |e: &HSTRING| self.expr(e);
        self.scenic.set(matches!(s.backdrop, Backdrop::Wallpaper(_)));
        if self.scenic.get() {
            self.backdrop.StopAnimation(h!("Offset"))?;
            self.backdrop.StopAnimation(h!("Size"))?;
            self.backdrop.SetOffset(Vector3::default())?;
            let (w, h) = self.overlay.get();
            self.backdrop.SetSize(Vector2 { X: w, Y: h })?;
        } else {
            self.fill(&self.backdrop)?;
        }
        let (tint, stops) = downwards(c)?;
        for (stop, color) in stops.iter().zip([p.tint.0, p.tint.1]) {
            stop.SetColor(ui_color(color))?;
        }
        self.tint.SetBrush(&tint)?;
        for (stop, to) in self.stops.iter().zip([p.rim, p.rim.alpha(p.rim.a * 0.5)]) {
            recolor(stop, to, time)?;
        }
        fade_along(&self.shades, None, s.strength, time, Duration::ZERO, TURN)?;

        if self.shadows.borrow().as_ref().is_some_and(|old| Rc::ptr_eq(old, &s.shadow)) {
            // The pictures of its corners are what they were.
            return self.cast(self.target());
        }
        self.shadows.replace(Some(s.shadow.clone()));
        // Where there is nothing to see now, those from before would lie around until there is.
        self.unshade()?;
        self.cast(self.target())?;
        let r = s.shadow.reach();
        self.shadow.StartAnimation(h!("Offset"), &expr(&HSTRING::from(format!("Vector3(g.px - g.w * g.ax - {r}, g.py - g.h * g.ay - {r}, 0)")))?)?;
        self.shadow.StartAnimation(h!("Size"), &expr(&HSTRING::from(format!("Vector2(g.w + {}, g.h + {})", r * 2.0, r * 2.0)))?)
    }

    /// Light that lies in it for a moment: over what it is made of and under all that is on it, cut off along its outline, which it follows.
    pub(crate) fn lit(&self, v: &SpriteVisual) -> Result<()> {
        self.content.Parent()?.Children()?.InsertBelow(v, &self.content)
    }

    /// Let go of the pictures of its shadow and its rim.
    fn unshade(&self) -> Result<()> {
        self.core.set(None);
        self.dark.set(None);
        self.shadow.SetBrush(None)?;
        self.line.SetMask(None)
    }

    /// As large as the glass, whatever that does.
    pub(crate) fn fill(&self, v: &SpriteVisual) -> Result<()> {
        v.StartAnimation(h!("Offset"), &self.expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
        v.StartAnimation(h!("Size"), &self.expr(h!("Vector2(g.w, g.h)"))?)
    }

    /// A shadow and a rim with the corners of this shape.
    fn cast(&self, s: Shape) -> Result<()> {
        if s.rect.w < 1.0 || s.rect.h < 1.0 {
            // It has no shape yet.
            return Ok(());
        }
        let core = Core::new(s.rect.w, s.rect.h, s.radius);
        self.darken(core)?;
        let shadows = self.shadows.borrow();
        if shadows.is_none() || self.core.replace(Some(core)) == Some(core) {
            return Ok(());
        }
        let c = &self.gfx.compositor;
        // While the glass is still too small for these corners, they are smaller.
        let fits = |more: f32| format!("Min((g.w + {0}) / {1}, (g.h + {0}) / {2})", 2.0 * more, core.w + 2.0 * more, core.h + 2.0 * more);
        let less = |e: String| self.expr(&HSTRING::from(e));

        let round = core.radius.max(0.01);
        // The radius grows and shrinks with that of the glass. Where the two cannot agree for a moment, the rim is not to be seen.
        let k = if core.radius < 0.5 { format!("Min(1, {})", fits(PAD)) } else { format!("Min(g.r / {round}, {})", fits(PAD)) };
        let nine = nine(c, &self.gfx.outline(core, 1.0)?, core.insets(PAD))?;
        follow(&nine, &less(k.clone())?)?;
        self.line.SetMask(&nine)?;
        self.rim.StartAnimation(h!("Offset"), &less(format!("Vector3(g.px - g.w * g.ax - {PAD} * {k}, g.py - g.h * g.ay - {PAD} * {k}, 0)"))?)?;
        self.rim.StartAnimation(h!("Size"), &less(format!("Vector2(g.w + 2 * {PAD} * {k}, g.h + 2 * {PAD} * {k})"))?)?;
        self.rim.StartAnimation(h!("Opacity"), &less(format!("g.m * Clamp(1.2 - Abs({round} * {k} - {ROOM}) / 4, 0, 1)"))?)
    }
    /// The picture of its shadow. It is the dearest of all to paint, so not before somebody can see it: most of what lies on
    /// a bar at the edge of the screen never has one.
    fn darken(&self, core: Core) -> Result<()> {
        let shadows = self.shadows.borrow();
        let Some(all) = shadows.as_ref().filter(|_| self.shaded.get() && self.dark.get() != Some(core) && self.shadow.IsVisible().unwrap_or(true)) else { return Ok(()) };
        self.dark.set(Some(core));
        let (r, w, h) = (all.reach(), core.w, core.h);
        let small = format!("Min(1, Min((g.w + {0}) / {1}, (g.h + {0}) / {2}))", 2.0 * r, w + 2.0 * r, h + 2.0 * r);
        let nine = nine(&self.gfx.compositor, &all.picture(core)?, core.insets(r))?;
        follow(&nine, &self.expr(&HSTRING::from(small))?)?;
        self.shadow.SetBrush(&nine)
    }
    /// With a shadow, or without: what has joined the edge of the screen lies on nothing.
    pub fn shade(&self, on: bool, time: Duration) -> Result<()> {
        if self.shaded.replace(on) == on {
            return Ok(());
        }
        self.core.get().map_or(Ok(()), |c| self.darken(c))?;
        fade(&self.shadow, None, on as u8 as f32, time, Duration::ZERO)
    }

    /// Glass, or nothing but what is in it: then it lies on the ground of others.
    /// `after`: how long it stays as it is before that.
    pub fn matter(&self, on: bool, time: Duration, after: Duration) -> Result<()> {
        if self.matters.replace(on) == on {
            return Ok(());
        }
        let to = on as u8 as f32;
        if time.is_zero() {
            self.props.StopAnimation(h!("m"))?;
            self.props.InsertScalar(h!("m"), to)?;
        } else {
            let a = self.gfx.compositor.CreateScalarKeyFrameAnimation()?;
            if !after.is_zero() {
                a.InsertExpressionKeyFrame(after.as_secs_f32() / (after + time).as_secs_f32(), h!("this.StartingValue"))?;
            }
            a.InsertKeyFrame(1.0, to)?;
            a.SetDuration(span(after + time))?;
            self.props.StartAnimation(h!("m"), &a)?;
        }
        if on != self.shaded.replace(on) {
            self.core.get().map_or(Ok(()), |c| self.darken(c))?;
            fade(&self.shadow, None, to, time, after)?;
        }
        Ok(())
    }
    pub fn resize_overlay(&self, w: f32, h: f32) -> Result<()> {
        self.overlay.set((w, h));
        Ok(())
    }

    /// Lay the picture of the wallpaper there, for glass in a window that is smaller than the screen.
    pub fn scene(&self, r: Rect) -> Result<()> {
        self.backdrop.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        self.backdrop.SetSize(Vector2 { X: r.w, Y: r.h })
    }

    /// Tie content of size `w`×`h` to the resting point: while the glass grows from its bottom
    /// edge the content stays on that edge and is only uncovered.
    pub fn pin(&self, v: &ContainerVisual, w: f32, h: f32) -> Result<()> {
        v.SetSize(Vector2 { X: w, Y: h })?;
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(g.px - {w} * g.ax, g.py - {h} * g.ay, 0)")))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("Offset"), &x)
    }

    /// Tie content to the edge on the left instead: in a row, where the glass only gets wider or narrower, what is in it
    /// must not start from somewhere else because its size is another.
    pub fn pin_left(&self, v: &ContainerVisual, w: f32, h: f32) -> Result<()> {
        v.SetSize(Vector2 { X: w, Y: h })?;
        v.StartAnimation(h!("Offset"), &self.expr(&HSTRING::from(format!("Vector3(g.px - g.w * g.ax, g.py - {h} * g.ay, 0)")))?)
    }

    fn numbers(&self, s: Shape) -> [f32; 5] {
        let (ax, ay) = self.anchor.get();
        [s.rect.x + s.rect.w * ax, s.rect.y + s.rect.h * ay, s.rect.w, s.rect.h, s.radius]
    }

    /// Change the resting point without moving anything.
    pub fn set_anchor(&self, ax: f32, ay: f32) -> Result<()> {
        if self.anchor.get() == (ax, ay) {
            return Ok(());
        }
        let now = Instant::now();
        let shape = self.shape(now);
        self.anchor.set((ax, ay));
        self.props.InsertScalar(h!("ax"), ax)?;
        self.props.InsertScalar(h!("ay"), ay)?;
        self.move_to(shape, None)
    }

    /// Head for a shape. `None` jumps there.
    pub fn move_to(&self, s: Shape, spring: Option<Spring>) -> Result<()> {
        self.move_at(s, spring, Instant::now())
    }
    /// The same, together with others that set out at `now`.
    pub fn move_at(&self, s: Shape, spring: Option<Spring>, now: Instant) -> Result<()> {
        self.cast(s)?;
        self.head_for(s, spring, now)
    }
    /// With the shadow and the rim it has.
    fn head_for(&self, s: Shape, spring: Option<Spring>, now: Instant) -> Result<()> {
        self.carried.set(false);
        let target = self.numbers(s);
        let mut vals = self.values.borrow_mut();
        for (i, a) in vals.iter_mut().enumerate() {
            if a.target() == target[i] && (spring.is_some() || a.settled(now)) {
                continue;
            }
            drive(&self.gfx.compositor, &self.props, NAMES[i], a, target[i], spring, now)?;
        }
        Ok(())
    }
    /// Lie at `from`, set out `after` a while, and get to `to`: along the bar with the first spring, and across it with the second.
    pub fn spread(&self, from: Shape, to: Shape, (along, across): (Option<Spring>, Option<Spring>), after: Duration) -> Result<()> {
        if along.is_none() {
            return self.move_to(to, None);
        }
        self.cast(to)?;
        self.carried.set(false);
        let (from, to, start) = (self.numbers(from), self.numbers(to), Instant::now() + after);
        for (i, v) in self.values.borrow_mut().iter_mut().enumerate() {
            let spring = if i % 2 == 0 && i < 4 { along } else { across };
            *v = Animated::launch(start, from[i], 0.0, to[i], spring);
            go(&self.props, NAMES[i], Some(from[i]), to[i], spring, after)?;
        }
        Ok(())
    }
    /// What is in it comes to light `after` a while, from so many pixels beside and below its place. The glass itself does not change.
    /// `all`: also what is not cut off at its edge.
    pub fn uncover(&self, (dx, dy): (f32, f32), on: Option<Spring>, after: Duration, time: Duration, all: bool) -> Result<()> {
        for v in [Some(&self.content), all.then_some(&self.above)].into_iter().flatten() {
            fade_along(v, Some(0.0), 1.0, time, after, GENTLE)?;
            for (name, from) in [(h!("Offset.X"), dx), (h!("Offset.Y"), dy)] {
                if from != 0.0 {
                    go(v, name, on.map(|_| from), 0.0, on, after)?;
                }
            }
        }
        Ok(())
    }
    /// Put what has arrived where it belongs once more. A spring that runs while the screen is off can get
    /// stuck on its way, and nothing tells.
    pub fn settle(&self) -> Result<()> {
        let now = Instant::now();
        for (a, name) in self.values.borrow_mut().iter_mut().zip(NAMES) {
            // What a pointer carries has no spring.
            if a.settled(now) && !self.carried.get() {
                let to = a.target();
                drive(&self.gfx.compositor, &self.props, name, a, to, None, now)?;
            }
        }
        Ok(())
    }
    /// There is no time left for any of that: all of it is in its place and in sight.
    pub fn hurry(&self, time: Duration) -> Result<()> {
        for v in [&self.content, &self.above] {
            fade(v, None, 1.0, time, Duration::ZERO)?;
            [h!("Offset.X"), h!("Offset.Y")].into_iter().try_for_each(|n| put(v, n, 0.0))?;
        }
        // It may have been told to come later.
        if self.matters.get() {
            self.matters.set(false);
            self.shaded.set(false);
            self.matter(true, time, Duration::ZERO)?;
        }
        Ok(())
    }
    /// And goes out again.
    pub fn cover(&self, time: Duration, all: bool) -> Result<()> {
        fade(&self.content, None, 0.0, time, Duration::ZERO)?;
        if all {
            fade(&self.above, None, 0.0, time, Duration::ZERO)
        } else {
            Ok(())
        }
    }

    /// Take it along with a pointer, to `x` pixels from the left. One number for the compositor and nothing else, so this can
    /// be done for every picture the screen shows.
    pub fn carry(&self, x: f32) -> Result<()> {
        let mut vals = self.values.borrow_mut();
        let px = x + vals[2].target() * self.anchor.get().0;
        if self.carried.get() && vals[0].target() == px {
            return Ok(());
        }
        crate::tally::add(crate::tally::What::Move, 1);
        if !self.carried.replace(true) {
            self.props.StopAnimation(NAMES[0])?;
        }
        vals[0].set(px);
        self.props.InsertScalar(NAMES[0], px)
    }
    /// Where it is on screen right now.
    pub fn shape(&self, now: Instant) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].value(now));
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn target(&self) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].target());
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    /// How long until nothing of it is more than a pixel from where it belongs.
    pub fn left(&self, now: Instant) -> Duration {
        self.values.borrow().iter().map(|v| v.left(now, 1.0)).max().unwrap_or_default()
    }
    pub fn settled(&self, now: Instant) -> bool {
        self.values.borrow().iter().all(|v| v.settled(now))
    }
    pub fn visible(&self) -> bool {
        self.visible.get()
    }
    pub fn show(&self) -> Result<()> {
        self.visible.set(true);
        self.fade_until.set(None);
        self.root.SetIsVisible(true)?;
        fade(&self.root, None, 1.0, Duration::ZERO, Duration::ZERO)?;
        scale(&self.root, None, 1.0, None, Duration::ZERO)
    }
    pub fn hide(&self) -> Result<()> {
        self.visible.set(false);
        self.fade_until.set(None);
        self.root.SetIsVisible(false)
    }
    /// Give way a little under the finger.
    pub fn press(&self, down: bool, on: Option<Spring>) -> Result<()> {
        if self.pressed.replace(down) == down {
            return Ok(());
        }
        let r = self.target().rect;
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, None, if down { 0.955 } else { 1.0 }, on, Duration::ZERO)
    }
    /// Rise towards the pointer by `dy` pixels; 0 to lie down again.
    pub fn lift(&self, dy: f32, on: Option<Spring>) -> Result<()> {
        if self.lifted.replace(dy) == dy {
            return Ok(());
        }
        go(&self.root, h!("Offset.Y"), None, dy, on, Duration::ZERO)
    }
    /// Let something of anything follow the shape: a formula in which `g.px`, `g.py`, `g.w`, `g.h` and `g.r` are its numbers.
    pub fn tie(&self, v: &impl Interface, name: &HSTRING, e: &str) -> Result<()> {
        v.cast::<CompositionObject>()?.StartAnimation(name, &self.expr(&HSTRING::from(e))?)
    }
    /// What does not lie on the glass is not to be seen of this either: a clip as large as the shape is at the moment.
    pub fn hem(&self) -> Result<CompositionGeometricClip> {
        let c = &self.gfx.compositor;
        let g = c.CreateRoundedRectangleGeometry()?;
        self.tie(&g, h!("Offset"), "Vector2(g.px - g.w * g.ax, g.py - g.h * g.ay)")?;
        self.tie(&g, h!("Size"), "Vector2(g.w, g.h)")?;
        self.tie(&g, h!("CornerRadius"), "Vector2(g.r, g.r)")?;
        c.CreateGeometricClipWithGeometry(&g)
    }
    /// The point that stays while the glass grows, for expressions about it.
    pub fn rest(&self, v: &Visual) -> Result<()> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(h!("Vector3(g.px, g.py, 0)"))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("CenterPoint"), &x)
    }
    pub fn anchor(&self) -> (f32, f32) {
        self.anchor.get()
    }
    /// Fade and scale in from the point nearest its owner.
    pub fn pop_in(&self, from: (f32, f32), time: Duration) -> Result<()> {
        self.show()?;
        if time.is_zero() {
            return Ok(());
        }
        self.root.SetCenterPoint(Vector3 { X: from.0, Y: from.1, Z: 0.0 })?;
        fade(&self.root, Some(0.0), 1.0, time, Duration::ZERO)?;
        zoom(&self.root, Some(0.93), 1.0, time)
    }
    /// Come and go in its place, with nothing but light.
    pub fn light(&self, time: Duration) -> Result<()> {
        self.show()?;
        if time.is_zero() {
            return Ok(());
        }
        // Evenly: the usual curve has half of it there with the first frame.
        fade_along(&self.root, Some(0.0), 1.0, time, Duration::ZERO, TURN)
    }
    pub fn dim(&self, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        fade_along(&self.root, None, 0.0, time, Duration::ZERO, TURN)
    }
    pub fn pop_out(&self, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        fade(&self.root, None, 0.0, time, Duration::ZERO)?;
        zoom(&self.root, None, 0.96, time)
    }
    /// Appear at `from` and grow into the shape it has. `s` is that shape.
    pub fn unfold(&self, from: Shape, s: Shape, spring: Option<Spring>, time: Duration) -> Result<()> {
        self.show()?;
        self.move_to(from, None)?;
        fade(&self.root, Some(0.0), 1.0, time, Duration::ZERO)?;
        // The shadow of something so small would be a dark spot on the icon.
        fade(&self.shadow, Some(0.0), 1.0, time * 2, time.mul_f32(0.5))?;
        self.move_to(s, spring)
    }
    /// Go back towards `to` in one piece: shape, content and shadow shrink and fade together, as one picture.
    /// As `to` stays where it is, nothing ever gets past it.
    pub fn fold(&self, to: (f32, f32), halt: Option<Spring>, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        let now = Instant::now();
        self.visible.set(false);
        // A little later than the end, so that a late frame does not cut it off.
        self.fade_until.set(Some(now + time + LATE));
        if !self.settled(now) {
            // They were made for the size it was to get, and have done for all those before that.
            self.head_for(self.shape(now), halt, now)?;
        }
        self.root.SetCenterPoint(Vector3 { X: to.0, Y: to.1, Z: 0.0 })?;
        sway(&self.root, 0.0, FOLDED, time)
    }
    /// Turn around on the way `fold` goes.
    pub fn back(&self, time: Duration) -> Result<()> {
        if time.is_zero() {
            return self.show();
        }
        self.visible.set(true);
        self.fade_until.set(None);
        sway(&self.root, 1.0, 1.0, time)
    }
    /// On its way out, but still to be seen.
    pub fn leaving(&self) -> bool {
        self.fade_until.get().is_some()
    }
    /// Finish a `pop_out` and a change of colours. Returns when to call again.
    pub fn tick(&self, now: Instant) -> Result<Option<Instant>> {
        let mut ghosts = self.ghosts.borrow_mut();
        for g in ghosts.extract_if(.., |g| now >= *g.until.get_or_insert(now + g.time + LATE)) {
            g.visual.Parent()?.Children()?.Remove(&g.visual)?;
        }
        let ghosts = ghosts.iter().filter_map(|g| g.until).min();
        let left = match self.fade_until.get() {
            Some(t) if now >= t => self.hide().map(|_| None)?,
            other => other,
        };
        Ok(left.into_iter().chain(ghosts).min())
    }
}

/// Run one number on a spring in the compositor, starting from where it is and how fast it moves.
pub fn drive(c: &Compositor, props: &CompositionPropertySet, name: &HSTRING, a: &mut Animated, target: f32, spring: Option<Spring>, now: Instant) -> Result<()> {
    crate::tally::add(crate::tally::What::Move, 1);
    if spring.is_none() {
        props.InsertScalar(name, target)?;
    }
    run(&c.clone(), &props.cast()?, name, a, target, spring, now)
}
/// The same for a number of anything.
pub fn run(c: &Compositor, o: &CompositionObject, name: &HSTRING, a: &mut Animated, target: f32, spring: Option<Spring>, now: Instant) -> Result<()> {
    // What moves already goes on from where it is on screen. The screen is behind the model, by 15 to 30 ms and never the same twice, so
    // to begin where the model is would be a jump, and the faster it goes the larger.
    let from = a.settled(now).then(|| a.value(now));
    let v = a.go(now, target, spring);
    match spring {
        Some(s) if !a.settled(now) => {
            let x = c.CreateSpringScalarAnimation()?;
            x.SetDampingRatio(s.zeta)?;
            x.SetPeriod(span(s.period()))?;
            if let Some(from) = from {
                x.SetInitialValue(&single(from)?)?;
            }
            x.SetInitialVelocity(v)?;
            x.SetFinalValue(&single(target)?)?;
            o.StartAnimation(name, &x)
        }
        _ => put(o, name, target),
    }
}

/// Move one number of something the way `a` says, from its beginning. Unlike `go` this knows where that is and how
/// fast it was, so it can go on from another movement.
pub fn steer(o: &impl Interface, name: &HSTRING, a: &Animated, now: Instant) -> Result<()> {
    if a.settled(now) {
        return put(o, name, a.target());
    }
    let o: CompositionObject = o.cast()?;
    let (from, speed) = a.start();
    let x = o.Compositor()?.CreateSpringScalarAnimation()?;
    x.SetDampingRatio(a.spring.zeta)?;
    x.SetPeriod(span(a.spring.period()))?;
    x.SetInitialValue(&single(from)?)?;
    x.SetInitialVelocity(speed)?;
    x.SetFinalValue(&single(a.target())?)?;
    o.StartAnimation(name, &x)
}

pub fn fade(v: &impl Interface, from: Option<f32>, to: f32, time: Duration, delay: Duration) -> Result<()> {
    fade_along(v, from, to, time, delay, EASE)
}
/// The same on another curve.
pub fn fade_along(v: &impl Interface, from: Option<f32>, to: f32, time: Duration, delay: Duration, curve: Curve) -> Result<()> {
    let v: Visual = v.cast()?;
    if time.is_zero() {
        v.SetOpacity(to)?;
        return put(&v, h!("Opacity"), to);
    }
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &along(&c, curve)?)?;
    a.SetDuration(span(time))?;
    if !delay.is_zero() {
        a.SetDelayTime(span(delay))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    v.StartAnimation(h!("Opacity"), &a)
}

/// Another colour, by and by.
pub fn tint(b: &CompositionColorBrush, to: Color, time: Duration) -> Result<()> {
    let c = b.Compositor()?;
    let a = c.CreateColorKeyFrameAnimation()?;
    a.InsertKeyFrame(1.0, ui_color(to))?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    b.StartAnimation(h!("Color"), &a)
}
/// How all colours of the program turn into others: on one curve, or the parts would not go together.
pub const TURN: Curve = smooth_motion::SOFT;
pub(crate) fn recolor(stop: &CompositionColorGradientStop, to: Color, time: Duration) -> Result<()> {
    if time.is_zero() {
        stop.StopAnimation(h!("Color"))?;
        return stop.SetColor(ui_color(to));
    }
    let c = stop.Compositor()?;
    let a = c.CreateColorKeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(1.0, ui_color(to), &along(&c, TURN)?)?;
    a.SetDuration(span(time))?;
    stop.StartAnimation(h!("Color"), &a)
}
/// A gradient from top to bottom.
fn downwards(c: &Compositor) -> Result<(CompositionLinearGradientBrush, [CompositionColorGradientStop; 2])> {
    let b = c.CreateLinearGradientBrush()?;
    b.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
    b.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
    let clear = ui_color(Color::WHITE.alpha(0.0));
    let stops = [c.CreateColorGradientStopWithOffsetAndColor(0.0, clear)?, c.CreateColorGradientStopWithOffsetAndColor(1.0, clear)?];
    for s in &stops {
        b.ColorStops()?.Append(s)?;
    }
    Ok((b, stops))
}

/// Opacity and size on one curve, from where they are: `Stage::WHOLE` in time.
pub fn sway(v: &ContainerVisual, opacity: f32, size: f32, time: Duration) -> Result<()> {
    let c = v.Compositor()?;
    let soft = c.CreateCubicBezierEasingFunction(Vector2 { X: 1.0 / 3.0, Y: 0.0 }, Vector2 { X: 2.0 / 3.0, Y: 1.0 })?;
    for (name, to) in [(h!("Opacity"), opacity), (SIDES[0], size), (SIDES[1], size)] {
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &soft)?;
        a.SetDuration(span(time))?;
        v.StartAnimation(name, &a)?;
    }
    Ok(())
}

/// Both sides of a visual's size, each animated on its own: other movements touch only one of them.
const SIDES: [&HSTRING; 2] = [h!("Scale.X"), h!("Scale.Y")];

pub fn zoom(v: &impl Interface, from: Option<f32>, to: f32, time: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    SIDES.iter().try_for_each(|n| v.StartAnimation(n, &a))
}

/// Set one number of something that may be moving, at once. An animation surely takes the place of
/// the one before. A value set after stopping that one can get lost, because the compositor skips
/// what it believes to be there already and does not know where the animation has got to.
pub fn put(o: &impl Interface, name: &HSTRING, v: f32) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let a = o.Compositor()?.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, v)?;
    a.InsertKeyFrame(1.0, v)?;
    a.SetDuration(span(Duration::from_millis(1)))?;
    o.StartAnimation(name, &a)
}

/// Send one number of something to a value: on a spring that starts from where it is, as fast as it
/// moves, or from `from`; without a spring at once. It sets out `after` a while.
pub fn go(o: &impl Interface, name: &HSTRING, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    // A spring without a way to go would not even start, and leave everything as it is.
    let Some(s) = on.filter(|_| from != Some(to)) else {
        return put(&o, name, to);
    };
    let a = c.CreateSpringScalarAnimation()?;
    a.SetDampingRatio(s.zeta)?;
    a.SetPeriod(span(s.period()))?;
    a.SetFinalValue(&single(to)?)?;
    if let Some(f) = from {
        a.SetInitialValue(&single(f)?)?;
    }
    if !after.is_zero() {
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    o.StartAnimation(name, &a)
}
pub fn scale(v: &impl Interface, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    SIDES.iter().try_for_each(|n| go(v, n, from, to, on, after))
}

/// Quick start, long soft landing.
pub fn ease(c: &Compositor) -> Result<CubicBezierEasingFunction> {
    along(c, EASE)
}
pub fn along(c: &Compositor, [a, b]: Curve) -> Result<CubicBezierEasingFunction> {
    c.CreateCubicBezierEasingFunction(Vector2 { X: a.0, Y: a.1 }, Vector2 { X: b.0, Y: b.1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_shadow_is_light_even_and_ends_without_an_edge() {
        for k in [1.0f32, 1.25, 1.5, 2.0] {
            let reach = ((CAST.0 * 2.8 + CAST.1) * k).ceil();
            for corner in [1.0, 11.0, 20.0, 42.0] {
                let (n, _, px) = shadow_pixels(Core::new(400.0, 400.0, corner), reach, k);
                let n = n as usize;
                let at = |x: usize, y: usize| px[(y * n + x) * 4 + 3] as i32;
                let (mid, r) = (n / 2, reach as usize);
                // From outside to the edge, on all sides and into the corner.
                let ways: [&dyn Fn(usize) -> i32; 4] = [&|i| at(i, mid), &|i| at(mid, i), &|i| at(mid, n - 1 - i), &|i| at(i, i)];
                for (w, way) in ways.iter().enumerate() {
                    assert!(way(0) <= 1, "a box can be seen: way {w}, {}", way(0));
                    for i in 1..r {
                        let step = way(i) - way(i - 1);
                        assert!((0..=9).contains(&step), "way {w} at {i} of {r}, scale {k}: {step}");
                    }
                }
                // It used to be 184 at the edge.
                assert!((20..60).contains(&at(r, mid)), "{}", at(r, mid));
                assert!(at(mid, n - 1 - r) > at(mid, r), "light comes from above");
            }
        }
    }
}
