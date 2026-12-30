//! Small things that move on top of painted content. The compositor runs all of them; once
//! started they cost the program nothing. Sizes are physical pixels.
use crate::cut::{follow, nine, Core, PAD};
use crate::gfx::{Gfx, Layer};
use crate::glass::{drive, fade, go, put, run, span, steer, tint, ui_color};
use crate::pace;
use crate::painter::TextStyle;
use smooth_motion::{Animated, Spring, Stage};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3, Vector4};

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

/// Move a visual to a place, on a spring or at once.
pub fn glide(v: &impl Interface, x: f32, y: f32, on: Option<Spring>) -> Result<()> {
    let v: Visual = v.cast()?;
    match on {
        Some(s) => {
            go(&v, h!("Offset.X"), None, x, Some(s), Duration::ZERO)?;
            go(&v, h!("Offset.Y"), None, y, Some(s), Duration::ZERO)
        }
        None => {
            v.SetOffset(v3(x, y))?;
            put(&v, h!("Offset.X"), x)?;
            put(&v, h!("Offset.Y"), y)
        }
    }
}

/// Holds something that glides from place to place. It knows where that is at any moment, so that it can turn around
/// together with others.
pub struct Slide {
    pub visual: ContainerVisual,
    at: Cell<[Animated; 2]>,
}
impl Slide {
    pub fn new(gfx: &Gfx) -> Result<Slide> {
        Ok(Slide { visual: gfx.compositor.CreateContainerVisual()?, at: Cell::new([Animated::new(0.0); 2]) })
    }
    /// Those that set out at the same `now` on the same spring stay side by side. Being told again where it is going
    /// changes nothing.
    pub fn go(&self, x: f32, y: f32, on: Option<Spring>, now: Instant) -> Result<()> {
        let mut at = self.at.get();
        if on.is_none() {
            self.visual.SetOffset(v3(x, y))?;
        }
        let c = self.visual.Compositor()?;
        for ((a, name), to) in at.iter_mut().zip([h!("Offset.X"), h!("Offset.Y")]).zip([x, y]) {
            if a.target() != to || on.is_none() {
                run(&c, &self.visual.cast()?, name, a, to, on, now)?;
            }
        }
        self.at.set(at);
        Ok(())
    }
    /// What it lies on is now `by` further back than it was, so it stands as much further on. From there it goes to its place,
    /// as fast as it was.
    pub fn ride(&self, to: (f32, f32), by: (f32, f32), on: Option<Spring>, now: Instant) -> Result<()> {
        let mut at = self.at.get();
        for ((a, name), (to, by)) in at.iter_mut().zip([h!("Offset.X"), h!("Offset.Y")]).zip([(to.0, by.0), (to.1, by.1)]) {
            if on.is_some() && a.target() == to && by == 0.0 {
                continue;
            }
            let (x, speed) = a.at(now);
            *a = Animated::launch(now, x + by, speed, to, on);
            steer(&self.visual, name, a, now)?;
        }
        self.at.set(at);
        Ok(())
    }
    pub fn at(&self, now: Instant) -> (f32, f32) {
        let [x, y] = self.at.get();
        (x.value(now), y.value(now))
    }
    pub fn target(&self) -> (f32, f32) {
        let [x, y] = self.at.get();
        (x.target(), y.target())
    }
}

/// Where a line of words ends and what follows it begins. What follows can also step aside for something else, further
/// into the line, and then the words end before it there. They never move for that.
pub struct End {
    pub slide: Slide,
    /// Lies in there. `Morph::steps_aside` moves it, and what follows the words lies in it.
    pub aside: ContainerVisual,
}
impl End {
    pub fn new(gfx: &Gfx) -> Result<End> {
        let e = End { slide: Slide::new(gfx)?, aside: gfx.compositor.CreateContainerVisual()? };
        e.slide.visual.Children()?.InsertAtTop(&e.aside)?;
        Ok(e)
    }
}

/// An outline or highlight that glides from place to place.
pub struct Frame {
    pub visual: SpriteVisual,
    gfx: Rc<Gfx>,
    mask: CompositionMaskBrush,
    brush: CompositionColorBrush,
    line: f32,
    at: Cell<Option<Rect>>,
    core: Cell<Option<Core>>,
}

impl Frame {
    /// `line`: thickness of the outline; 0 for a filled highlight.
    pub fn new(gfx: &Rc<Gfx>, line: f32, col: Color) -> Result<Frame> {
        let c = &gfx.compositor;
        let visual = c.CreateSpriteVisual()?;
        visual.SetOpacity(0.0)?;
        let brush = c.CreateColorBrushWithColor(ui_color(col))?;
        let mask = c.CreateMaskBrush()?;
        mask.SetSource(&brush)?;
        visual.SetBrush(&mask)?;
        Ok(Frame { visual, gfx: gfx.clone(), mask, brush, line, at: Cell::new(None), core: Cell::new(None) })
    }
    pub fn color(&self, col: Color, time: Duration) -> Result<()> {
        tint(&self.brush, col, time)
    }
    pub fn at(&self) -> Option<Rect> {
        self.at.get()
    }
    /// Glides when it is already showing, otherwise appears in place.
    pub fn go(&self, r: Rect, radius: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let was = self.at.replace(Some(r));
        if was == Some(r) {
            return Ok(());
        }
        let core = Core::new(r.w, r.h, radius);
        if self.core.replace(Some(core)) != Some(core) {
            // On its way from something smaller, and under a finger, the corners are smaller too.
            let (w, h) = (core.w + 2.0 * PAD, core.h + 2.0 * PAD);
            let e = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Min(1, Min(v.Size.X / {w}, v.Size.Y / {h}))")))?;
            e.SetReferenceParameter(h!("v"), &self.visual)?;
            let nine = nine(&self.gfx.compositor, &self.gfx.outline(core, self.line)?, core.insets(PAD))?;
            follow(&nine, &e)?;
            self.mask.SetMask(&nine)?;
        }
        match on.filter(|_| was.is_some()) {
            Some(k) => self.shape_to(r, k)?,
            None => {
                let a = r.inset(-PAD, -PAD);
                self.visual.SetOffset(v3(a.x, a.y))?;
                self.visual.SetSize(v2(a.w, a.h))?;
                Self::parts(r).into_iter().try_for_each(|(n, v)| put(&self.visual, n, v))?;
            }
        }
        if was.is_none() {
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
    /// Be there at once, or out of sight until what it goes around has come.
    pub fn await_it(&self, wait: Duration, time: Duration) -> Result<()> {
        if wait.is_zero() {
            return fade(&self.visual, None, 1.0, Duration::ZERO, Duration::ZERO);
        }
        self.visual.SetOpacity(0.0)?;
        fade(&self.visual, Some(0.0), 1.0, time, wait)
    }
    fn shape_to(&self, a: Rect, on: Spring) -> Result<()> {
        Self::parts(a).into_iter().try_for_each(|(n, v)| go(&self.visual, n, None, v, Some(on), Duration::ZERO))
    }
    fn parts(r: Rect) -> [(&'static HSTRING, f32); 4] {
        let a = r.inset(-PAD, -PAD);
        [(h!("Offset.X"), a.x), (h!("Offset.Y"), a.y), (h!("Size.X"), a.w), (h!("Size.Y"), a.h)]
    }
    /// Draw in by `by` under a finger, and out again with 0.
    pub fn squeeze(&self, by: f32, on: Option<Spring>) -> Result<()> {
        match (self.at.get(), on) {
            (Some(r), Some(s)) => self.shape_to(r.inset(by, by), s),
            _ => Ok(()),
        }
    }
    /// Another point of the page around it counts from now on: it is where it was.
    pub fn shift(&self, dx: f32, dy: f32) -> Result<()> {
        let Some((r, c)) = self.at.get().zip(self.core.get()).filter(|_| (dx, dy) != (0.0, 0.0)) else { return Ok(()) };
        self.go(r.offset(dx, dy), c.radius, None, Duration::ZERO)
    }
    pub fn hide(&self, time: Duration) -> Result<()> {
        if self.at.take().is_some() {
            fade(&self.visual, None, 0.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
}

/// One content turning into another: every part of both follows one number between 0 and 1, each in its own stage.
/// So it can turn around at any moment, and nothing has to know how far the others are.
pub struct Morph {
    props: CompositionPropertySet,
    value: Cell<Animated>,
    /// How far something steps aside.
    far: Cell<Animated>,
}
impl Morph {
    pub fn new(gfx: &Gfx, on: bool) -> Result<Morph> {
        let props = gfx.compositor.CreatePropertySet()?;
        let at = on as u8 as f32;
        props.InsertScalar(h!("p"), at)?;
        props.InsertScalar(h!("far"), 0.0)?;
        Ok(Morph { props, value: Cell::new(Animated::new(at)), far: Cell::new(Animated::new(0.0)) })
    }
    fn follow(&self, v: &Visual, name: &HSTRING, e: String) -> Result<()> {
        let e = v.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        e.SetReferenceParameter(h!("m"), &self.props)?;
        v.StartAnimation(name, &e)
    }
    fn part(s: Stage) -> String {
        let t = format!("Clamp((m.p - {}) / {}, 0, 1)", s.from, s.to - s.from);
        format!("({t} * {t} * (3 - 2 * {t}))")
    }
    /// `v` appears at `at` in its stage, and comes from `by` beside it.
    pub fn comes(&self, v: &impl Interface, s: Stage, at: (f32, f32), by: (f32, f32)) -> Result<()> {
        let (v, e) = (v.cast::<Visual>()?, Self::part(s));
        self.follow(&v, h!("Opacity"), e.clone())?;
        self.follow(&v, h!("Offset"), format!("Vector3({} + ({}) * (1 - {e}), {} + ({}) * (1 - {e}), 0)", at.0, by.0, at.1, by.1))
    }
    /// `v` disappears in its stage and moves away by `by`.
    pub fn goes(&self, v: &impl Interface, s: Stage, by: (f32, f32)) -> Result<()> {
        let (v, e) = (v.cast::<Visual>()?, Self::part(s));
        self.follow(&v, h!("Opacity"), format!("1 - {e}"))?;
        self.follow(&v, h!("Offset"), format!("Vector3(({}) * {e}, ({}) * {e}, 0)", by.0, by.1))
    }
    /// `v` stays as it is, whatever it did before.
    pub fn stays(&self, v: &impl Interface) -> Result<()> {
        let v = v.cast::<Visual>()?;
        for (name, e) in [(h!("Opacity"), "1"), (h!("Offset"), "Vector3(0, 0, 0)"), (h!("Scale"), "Vector3(1, 1, 1)")] {
            v.StartAnimation(name, &v.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?)?;
        }
        Ok(())
    }
    /// `v` steps aside in its stage, as far as `far` says, and gets smaller towards `less` of its size, around the point `mid` on its left edge.
    pub fn steps_aside(&self, v: &impl Interface, s: Stage, less: f32, mid: f32) -> Result<()> {
        let (v, e) = (v.cast::<Visual>()?, Self::part(s));
        v.SetCenterPoint(v3(0.0, mid))?;
        self.follow(&v, h!("Offset"), format!("Vector3(m.far * {e}, 0, 0)"))?;
        self.follow(&v, h!("Scale"), format!("Vector3(1 - {0} * {e}, 1 - {0} * {e}, 1)", 1.0 - less))
    }
    /// Something else needs more room, or less, maybe while it is there.
    pub fn far(&self, by: f32, spring: Option<Spring>) -> Result<()> {
        let mut a = self.far.get();
        if a.target() == by {
            return Ok(());
        }
        let done = drive(&self.props.Compositor()?, &self.props, h!("far"), &mut a, by, spring, Instant::now());
        self.far.set(a);
        done
    }
    /// `v` gets longer in its stage, from `x` on.
    pub fn unrolls(&self, v: &impl Interface, s: Stage, x: f32) -> Result<()> {
        let v = v.cast::<Visual>()?;
        v.SetCenterPoint(v3(x, 0.0))?;
        self.follow(&v, h!("Scale.X"), Self::part(s))
    }
    /// Turn into the other content, or back, from wherever it is now.
    pub fn go(&self, on: bool, spring: Option<Spring>) -> Result<()> {
        let (mut a, to) = (self.value.get(), on as u8 as f32);
        if a.target() == to {
            return Ok(());
        }
        let done = drive(&self.props.Compositor()?, &self.props, h!("p"), &mut a, to, spring, Instant::now());
        self.value.set(a);
        done
    }
}

/// How far a song is, on a line in its colour. While it plays, a light goes along the part that is done now and then.
pub struct Timeline {
    pub visual: ContainerVisual,
    all: Frame,
    done: Frame,
    knob: Frame,
    /// As long as what is done.
    shine: ContainerVisual,
    light: SpriteVisual,
    /// Middle of the line, and how thick it is, in the page.
    r: Cell<Rect>,
    value: Cell<f32>,
    thick: Cell<f32>,
    /// Nothing of it shows before its beginning, also while it is on its way there.
    clip: InsetClip,
}
/// As little as this is always done, or the beginning would be a dot. In lines.
pub const BEGIN: f32 = 10.0 / 3.0;
/// How long the light is, in lines.
const LIGHT: f32 = 18.0;
const FAR: f32 = 1e5;
impl Timeline {
    /// On a page of that size.
    pub fn new(gfx: &Rc<Gfx>, area: (f32, f32), r: Rect, value: f32, track: Color, fill: Color) -> Result<Timeline> {
        let c = &gfx.compositor;
        let (visual, shine) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let frame = |c| Frame::new(gfx, 0.0, c);
        let (all, done, knob) = (frame(track)?, frame(fill)?, frame(fill)?);
        shine.SetSize(v2(area.0, area.1))?;
        // The light never leaves what is done, and has the same round ends.
        let geo = c.CreateRoundedRectangleGeometry()?;
        for (name, formula) in [
            (h!("Offset"), format!("Vector2(d.Offset.X + {PAD}, d.Offset.Y + {PAD})")),
            (h!("Size"), format!("Vector2(d.Size.X - 2 * {PAD}, d.Size.Y - 2 * {PAD})")),
            (h!("CornerRadius"), format!("Vector2(d.Size.Y / 2 - {PAD}, d.Size.Y / 2 - {PAD})")),
        ] {
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(formula))?;
            e.SetReferenceParameter(h!("d"), &done.visual)?;
            geo.StartAnimation(name, &e)?;
        }
        shine.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        let light = c.CreateSpriteVisual()?;
        let g = c.CreateLinearGradientBrush()?;
        for (at, a) in [(0.0, 0.0), (0.6, 0.62), (1.0, 0.0)] {
            g.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(Color::WHITE.alpha(a)))?)?;
        }
        light.SetBrush(&g)?;
        light.SetOpacity(0.0)?;
        light.SetSize(v2(LIGHT * r.h, area.1))?;
        shine.Children()?.InsertAtTop(&light)?;
        for v in [&all.visual.cast::<Visual>()?, &done.visual.cast()?, &shine.cast()?, &knob.visual.cast()?] {
            visual.Children()?.InsertAtTop(v)?;
        }
        // The page has no size of its own, so the other sides are far away.
        let clip = c.CreateInsetClip()?;
        clip.SetLeftInset(r.x)?;
        clip.SetTopInset(-FAR)?;
        clip.SetRightInset(-FAR)?;
        clip.SetBottomInset(-FAR)?;
        visual.SetClip(&clip)?;
        let t = Timeline { visual, all, done, knob, shine, light, r: Cell::new(r), value: Cell::new(value), thick: Cell::new(r.h), clip };
        t.place(None, Duration::ZERO)?;
        Ok(t)
    }
    pub fn resize(&self, w: f32, h: f32) -> Result<()> {
        self.shine.SetSize(v2(w, h))
    }
    /// It lies somewhere else from now on. In `time` there is nothing left of it before its new beginning, where a wider
    /// picture may be.
    pub fn lay(&self, r: Rect, value: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let was = self.r.replace(r);
        if was.x != r.x {
            let a = self.clip.Compositor()?.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(1.0, r.x)?;
            a.SetDuration(time.max(Duration::from_millis(1)).into())?;
            self.clip.StartAnimation(h!("LeftInset"), &a)?;
        }
        self.value.set(value);
        if self.thick.get() == was.h {
            self.thick.set(r.h);
        }
        self.light.SetSize(v2(LIGHT * r.h, self.shine.Size()?.Y))?;
        self.place(on, Duration::ZERO)
    }
    fn place(&self, on: Option<Spring>, time: Duration) -> Result<()> {
        let (r, thick) = (self.r.get(), self.thick.get());
        let all = rect(r.x, (r.cy() - thick / 2.0).round(), r.w, thick);
        // Not rounded along the line, or it would creep in jerks.
        let least = if thick > r.h { thick } else { r.h * BEGIN };
        let done = rect(all.x, all.y, (r.w * self.value.get()).max(least), thick);
        self.all.go(all, thick / 2.0, on, Duration::ZERO)?;
        self.done.go(done, thick / 2.0, on, Duration::ZERO)?;
        if thick > r.h {
            let d = (r.h * 3.0).round();
            self.knob.go(rect((done.right() - d / 2.0).clamp(all.x, all.right() - d), all.cy() - d / 2.0, d, d), d / 2.0, on, time)
        } else {
            self.knob.hide(time)
        }
    }
    /// Another song, or it has been moved.
    pub fn go(&self, value: f32, on: Option<Spring>) -> Result<()> {
        if self.value.replace(value) == value {
            return Ok(());
        }
        self.place(on, Duration::ZERO)
    }
    /// Under the pointer it is thicker and has something to take it by.
    pub fn near(&self, thick: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        if self.thick.replace(thick) == thick {
            return Ok(());
        }
        self.place(on, time)
    }
    pub fn color(&self, track: Color, fill: Color, time: Duration) -> Result<()> {
        self.all.color(track, time)?;
        self.done.color(fill, time)?;
        self.knob.color(fill, time)
    }
    /// It is paused, and the light fades wherever it is; or it may shine again.
    pub fn rest(&self, on: bool, time: Duration) -> Result<()> {
        fade(&self.shine, None, !on as u8 as f32, time, Duration::ZERO)
    }
    /// Once from the beginning to where the song is, and then nothing moves any more. The compositor has no work between
    /// two of these.
    pub fn shine(&self) -> Result<()> {
        let (r, w) = (self.r.get(), LIGHT * self.r.get().h);
        let far = r.w * self.value.get();
        if far < w * 0.4 {
            return Ok(());
        }
        let c = self.light.Compositor()?;
        // The longer the way, the quicker, but never in a hurry.
        let time = span(Duration::from_secs_f32(1.5 + 1.1 * self.value.get()));
        let soft = c.CreateCubicBezierEasingFunction(v2(0.42, 0.0), v2(0.4, 1.0))?;
        let x = c.CreateScalarKeyFrameAnimation()?;
        x.InsertKeyFrame(0.0, r.x - w)?;
        x.InsertKeyFrameWithEasingFunction(1.0, r.x + far, &soft)?;
        x.SetDuration(time)?;
        self.light.StartAnimation(h!("Offset.X"), &x)?;
        let o = c.CreateScalarKeyFrameAnimation()?;
        for (t, v) in [(0.0, 0.0), (0.2, 1.0), (0.8, 1.0), (1.0, 0.0)] {
            o.InsertKeyFrame(t, v)?;
        }
        o.SetDuration(time)?;
        self.light.StartAnimation(h!("Opacity"), &o)
    }
}

/// How loud the music is in five bands. The compositor keeps it once, and the waves of all screens go by it.
///
/// While a song plays there is something new fifteen times a second, without end. To begin an animation for that, and to hear
/// that it is over, woke this thread three times for each and cost four times as much as all else. So there is a clock that the
/// compositor runs by itself, and where the bars are is worked out from it: something new is a few numbers.
pub struct Dance {
    props: CompositionPropertySet,
    line: LinearEasingFunction,
    way: Cell<Way>,
    /// When the clock began, after how many seconds it stops by itself, and what was thought of its pace. It never runs for
    /// nothing.
    clock: Cell<Option<(Instant, f32, f64)>>,
}
/// From where the bars were at the time `at` to another place, and on to a third, `step` seconds each.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Way {
    at: f32,
    step: f32,
    by: [[f32; 5]; 3],
}
impl Way {
    fn end(&self) -> [f32; 5] {
        self.by[2]
    }
    /// What the compositor works out as well, see `Dance::new`.
    fn now(&self, clock: f32) -> [f32; 5] {
        let done = |n: f32| if self.step > 0.0 { ((clock - self.at) / self.step - n).clamp(0.0, 1.0) } else { 1.0 };
        let (first, then) = (done(0.0), done(1.0));
        std::array::from_fn(|i| {
            let mid = self.by[0][i] + (self.by[1][i] - self.by[0][i]) * first;
            mid + (self.by[2][i] - mid) * then
        })
    }
}
/// How many seconds the clock could run while the music goes on, and after how many it begins again: it is never quite ours, and
/// by then a few milliseconds off.
const LONG: f32 = 60.0;
const LEG: f32 = 10.0;

impl Dance {
    pub fn new(c: &Compositor) -> Result<Dance> {
        let props = c.CreatePropertySet()?;
        for four in [h!("from"), h!("by"), h!("to"), h!("fifth"), h!("four")] {
            props.InsertVector4(four, Vector4::default())?;
        }
        for (one, v) in [(h!("now"), 0.0), (h!("step"), 1.0), (h!("last"), 0.0)] {
            props.InsertScalar(one, v)?;
        }
        // `fifth` has the last of the five in all three places, and when they set out.
        let done = |n: u32| format!("Clamp((p.now - p.fifth.W) / p.step - {n}, 0, 1)");
        for (what, [a, b, c]) in [(h!("four"), ["p.from", "p.by", "p.to"]), (h!("last"), ["p.fifth.X", "p.fifth.Y", "p.fifth.Z"])] {
            let e = props.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Lerp(Lerp({a}, {b}, {}), {c}, {})", done(0), done(1))))?;
            e.SetReferenceParameter(h!("p"), &props)?;
            props.StartAnimation(what, &e)?;
        }
        Ok(Dance { props, line: c.CreateLinearEasingFunction()?, way: Cell::default(), clock: Cell::default() })
    }
    /// Two looks at the music in one go, each as far apart as `time`.
    pub fn steps(&self, two: &[[f32; 5]; 2], time: Duration) -> Result<()> {
        let was = self.way.get().end();
        let [a, mut b] = after(was, two);
        if two[1] == [0.0; 5] {
            // Silence is silence.
            b = two[1];
        }
        if still(&was, &a) && still(&was, &b) && (b != [0.0; 5] || was == b) {
            return Ok(());
        }
        // Nothing more is to come after silence.
        self.go([a, b], time, if b == [0.0; 5] { 2 } else { 0 })
    }
    /// Loudness of each bar, 0–1; it is reached in `time`.
    pub fn to(&self, levels: &[f32; 5], time: Duration) -> Result<()> {
        let (to, was) = (levels.map(|v| v.clamp(0.0, 1.0)), self.way.get().end());
        // Less than a third of a pixel, except that silence is silence.
        if still(&was, &to) && (to != [0.0; 5] || was == to) {
            // It stays where it is, and nothing more is to come.
            return if self.clock.get().is_some_and(|c| c.1 == LONG) { self.go([was, was], time, 1) } else { Ok(()) };
        }
        self.go([to, to], time, 1)
    }
    /// `steps`: after so many the clock stops. 0: something else will come.
    fn go(&self, [a, b]: [[f32; 5]; 2], time: Duration, steps: u32) -> Result<()> {
        let step = time.as_secs_f32().max(0.0005);
        let was = self.way.get();
        let now = self.clock.get().map(|c| c.0.elapsed().as_secs_f32().min(c.1));
        let from = now.map_or(was.end(), |t| was.now(t));
        // As long as nobody knows how fast it goes it begins with everything new. That costs twice as much.
        let runs = self.clock.get().filter(|c| steps == 0 && c.1 == LONG && pace::known() && c.2 == pace::pace()).and(now).filter(|t| *t < LEG);
        let at = runs.unwrap_or(0.0);
        let four = |v: [f32; 5]| Vector4 { X: v[0], Y: v[1], Z: v[2], W: v[3] };
        let p = &self.props;
        p.InsertVector4(h!("from"), four(from))?;
        p.InsertVector4(h!("by"), four(a))?;
        p.InsertVector4(h!("to"), four(b))?;
        p.InsertVector4(h!("fifth"), Vector4 { X: from[4], Y: a[4], Z: b[4], W: at })?;
        if was.step != step {
            p.InsertScalar(h!("step"), step)?;
        }
        self.way.set(Way { at, step, by: [from, a, b] });
        if runs.is_none() {
            let long = if steps == 0 { LONG } else { step * steps as f32 };
            let x = p.Compositor()?.CreateScalarKeyFrameAnimation()?;
            x.InsertKeyFrameWithEasingFunction(0.0, 0.0, &self.line)?;
            x.InsertKeyFrameWithEasingFunction(1.0, long, &self.line)?;
            x.SetDuration(pace::lasting(Duration::from_secs_f32(long)))?;
            p.StartAnimation(h!("now"), &x)?;
            self.clock.set(Some((Instant::now(), long, pace::pace())));
            if steps == 0 {
                pace::measure(&p.Compositor()?)?;
            }
        }
        Ok(())
    }
}
/// Less than a third of a pixel.
fn still(a: &[f32; 5], b: &[f32; 5]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02)
}

/// Where the bars are after each look: a good half of the way that is left, so they follow without twitching.
fn after(mut now: [f32; 5], two: &[[f32; 5]; 2]) -> [[f32; 5]; 2] {
    two.map(|v| {
        now = std::array::from_fn(|i| now[i] + (v[i].clamp(0.0, 1.0) - now[i]) * 0.55);
        now
    })
}

/// Bars that dance to the music.
pub struct Wave {
    pub visual: ShapeVisual,
    brush: CompositionColorBrush,
    bars: Vec<CompositionRoundedRectangleGeometry>,
    /// How wide one is, how high it can be, and how far apart they are.
    lies: (f32, f32, f32),
}
/// A made-up tune for a wave in a scene: the compositor plays it, and it ends by itself.
pub struct Hum(CompositionPropertySet);
impl Hum {
    pub fn new(gfx: &Gfx, time: Duration) -> Result<Hum> {
        const LEG: f32 = 2.0;
        let c = &gfx.compositor;
        let p = c.CreatePropertySet()?;
        p.InsertVector4(h!("four"), Vector4::default())?;
        p.InsertScalar(h!("last"), 0.0)?;
        let (four, last) = (c.CreateVector4KeyFrameAnimation()?, c.CreateScalarKeyFrameAnimation()?);
        // Whole swings in one leg, so that the next one goes on where this one ends.
        let at = |i: usize, u: f32| {
            let of = |n: f32, by: f32| (u * n * std::f32::consts::TAU + i as f32 * by).sin();
            (0.5 + 0.26 * of(3.0 + (i % 3) as f32, 1.9) + 0.18 * of(7.0 - (i % 2) as f32, 2.6)).clamp(0.08, 1.0)
        };
        if time.is_zero() {
            p.InsertVector4(h!("four"), Vector4 { X: at(0, 0.0), Y: at(1, 0.0), Z: at(2, 0.0), W: at(3, 0.0) })?;
            p.InsertScalar(h!("last"), at(4, 0.0))?;
            return Ok(Hum(p));
        }
        for n in 0..=24 {
            let u = n as f32 / 24.0;
            four.InsertKeyFrame(u, Vector4 { X: at(0, u), Y: at(1, u), Z: at(2, u), W: at(3, u) })?;
            last.InsertKeyFrame(u, at(4, u))?;
        }
        let legs = (time.as_secs_f32() / LEG).ceil().max(1.0) as i32;
        four.SetDuration(span(Duration::from_secs_f32(LEG)))?;
        four.SetIterationCount(legs)?;
        last.SetDuration(span(Duration::from_secs_f32(LEG)))?;
        last.SetIterationCount(legs)?;
        p.StartAnimation(h!("four"), &four)?;
        p.StartAnimation(h!("last"), &last)?;
        Ok(Hum(p))
    }
}
const BAR: [&str; 5] = ["four.X", "four.Y", "four.Z", "four.W", "last"];

impl Wave {
    pub fn new(gfx: &Gfx, r: Rect, col: Color) -> Result<Wave> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        let brush = c.CreateColorBrushWithColor(ui_color(col))?;
        let step = r.w / BAR.len() as f32;
        let w = (step * 0.62).round().max(2.0);
        let mut bars = vec![];
        for _ in BAR {
            let geo = c.CreateRoundedRectangleGeometry()?;
            geo.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
            let s = c.CreateSpriteShapeWithGeometry(&geo)?;
            s.SetFillBrush(&brush)?;
            visual.Shapes()?.Append(&s)?;
            bars.push(geo);
        }
        let wave = Wave { visual, brush, bars, lies: (w, r.h, step) };
        wave.follow(&gfx.dance.props)?;
        Ok(wave)
    }
    /// A tune of its own instead of what can be heard.
    pub fn hums(&self, to: &Hum) -> Result<()> {
        self.follow(&to.0)
    }
    fn follow(&self, p: &CompositionPropertySet) -> Result<()> {
        let (w, h, step) = self.lies;
        for (i, (geo, n)) in self.bars.iter().zip(BAR).enumerate() {
            let x = (i as f32 * step + (step - w) / 2.0).round();
            let tall = format!("({w} + ({h} - {w}) * p.{n})");
            for (name, e) in [(h!("Size"), format!("Vector2({w}, {tall})")), (h!("Offset"), format!("Vector2({x}, ({h} - {tall}) / 2)"))] {
                let e = p.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
                e.SetReferenceParameter(h!("p"), p)?;
                geo.StartAnimation(name, &e)?;
            }
        }
        Ok(())
    }
    pub fn color(&self, col: Color, time: Duration) -> Result<()> {
        tint(&self.brush, col, time)
    }
}

/// A line of text too long for its place. It moves on until its end can be read, rests, and begins again: beginning and
/// end are never there at once, and at either edge it fades.
pub struct Marquee {
    pub visual: ContainerVisual,
    _text: Layer,
}
impl Marquee {
    /// It ends `clear` before `end`, wherever that is.
    pub fn new(gfx: &Rc<Gfx>, end: &End, r: Rect, clear: f32, scale: f32, text: &str, style: TextStyle) -> Result<Marquee> {
        let c = &gfx.compositor;
        // The edge on the left lies before the text, so its first letter is whole at rest.
        const SOFT: f32 = 8.0;
        let r = rect(r.x - SOFT * scale, r.y, r.w + SOFT * scale, r.h);
        const END: f32 = 20.0;
        let one = gfx.shared.measure(text, style.size, style.weight, None).0.ceil() + 2.0;
        let (w, h) = (r.w / scale, r.h / scale);
        let line = gfx.layer()?;
        line.paint(SOFT + one + w, h, scale, |p| p.text(text, rect(SOFT, 0.0, one, h), style))?;
        let b = c.CreateMaskBrush()?;
        b.SetSource(line.brush())?;
        let edges = soft_right(end, r.x, r.w, clear, (SOFT * scale, END * scale), scale)?;
        b.SetMask(&edges)?;
        let (visual, face) = (c.CreateContainerVisual()?, c.CreateSpriteVisual()?);
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        face.SetSize(v2(r.w, r.h))?;
        face.SetBrush(&b)?;
        visual.Children()?.InsertAtTop(&face)?;
        // Until the last letter stands before the soft edge.
        let far = (one + SOFT + END - w).max(0.0);
        let (rest, go, read, turn) = (3.0, far / 32.0, 2.0, 0.22);
        let all = rest + go + read + 2.0 * turn;
        let (there, over) = ((rest + go) / all, (rest + go + read + turn) / all);
        let soft = c.CreateCubicBezierEasingFunction(v2((0.6 / go.max(0.6)).min(0.4), 0.0), v2(1.0 - (0.6 / go.max(0.6)).min(0.4), 1.0))?;
        let step = c.CreateStepEasingFunctionWithStepCount(1)?;
        let run = |a: &ScalarKeyFrameAnimation| {
            a.SetDuration(span(Duration::from_secs_f32(all)))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)
        };
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, 0.0)?;
        a.InsertKeyFrame(rest / all, 0.0)?;
        a.InsertKeyFrameWithEasingFunction(there, -(far * scale).round(), &soft)?;
        a.InsertKeyFrameWithEasingFunction(over, -(far * scale).round(), &step)?;
        // It goes back while it cannot be seen.
        a.InsertKeyFrameWithEasingFunction(over + 0.0005, 0.0, &step)?;
        a.InsertKeyFrame(1.0, 0.0)?;
        run(&a)?;
        line.brush().StartAnimation(h!("Offset.X"), &a)?;
        let o = c.CreateScalarKeyFrameAnimation()?;
        for (t, v) in [(0.0, 1.0), ((rest + go + read) / all, 1.0), (over, 0.0), (over + 0.001, 0.0), (1.0, 1.0)] {
            o.InsertKeyFrame(t, v)?;
        }
        run(&o)?;
        face.StartAnimation(h!("Opacity"), &o)?;
        // On the left it takes longer to fade while there is something that has gone by.
        let e = c.CreateScalarKeyFrameAnimation()?;
        let (short, long) = (SOFT / w, (SOFT * 2.5 / w).min(0.5));
        for (t, v) in [(0.0, short), (rest / all, short), ((rest + (go / 2.0).min(0.6)) / all, long), (over, long), (over + 0.0005, short), (1.0, short)] {
            e.InsertKeyFrame(t, v)?;
        }
        run(&e)?;
        edges.ColorStops()?.GetAt(1)?.StartAnimation(h!("Offset"), &e)?;
        Ok(Marquee { visual, _text: line })
    }
}

/// A mask for something `w` wide at `x`: it fades out `clear` before `end`, wherever that is, so what is there never runs
/// into what comes after it. `soft`: how long it takes to fade, on both sides. If what comes after it steps aside, as
/// much of it goes as is in the way.
fn soft_right(end: &End, x: f32, w: f32, clear: f32, soft: (f32, f32), scale: f32) -> Result<CompositionLinearGradientBrush> {
    /// How close what steps aside may come.
    const NEAR: f32 = 8.0;
    /// So much longer it takes to fade when something is cut that had its place.
    const MORE: f32 = 18.0;
    let c = end.slide.visual.Compositor()?;
    let g = c.CreateLinearGradientBrush()?;
    g.SetMappingMode(CompositionMappingMode::Absolute)?;
    g.SetStartPoint(v2(0.0, 0.0))?;
    g.SetEndPoint(v2(w, 0.0))?;
    let cut = format!("Min(0, a.Offset.X + {})", (clear - NEAR * scale).max(0.0));
    let begins = format!("Clamp((e.Offset.X - {} + {cut} + Max(-{}, {cut} / 2)) / {w}, 0, 1)", clear + x + soft.1, MORE * scale);
    let ends = format!("Clamp((e.Offset.X - {} + {cut}) / {w}, 0, 1)", clear + x);
    for (at, a, live) in [(0.0, (soft.0 <= 0.0) as u8 as f32, None), (soft.0 / w, 1.0, None), (1.0, 1.0, Some(begins)), (1.0, 0.0, Some(ends))] {
        let s = c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(Color::WHITE.alpha(a)))?;
        if let Some(e) = live {
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            e.SetReferenceParameter(h!("e"), &end.slide.visual)?;
            e.SetReferenceParameter(h!("a"), &end.aside)?;
            s.StartAnimation(h!("Offset"), &e)?;
        }
        g.ColorStops()?.Append(&s)?;
    }
    Ok(g)
}

/// One line of text or a glyph at `r` that lies still, and fades out like that when there is no room for it yet.
pub fn still_line(gfx: &Rc<Gfx>, end: &End, r: Rect, clear: f32, scale: f32, text: &str, style: TextStyle) -> Result<Layer> {
    // After the place for the words, so it touches none of them when there is room for all. Short, so that on the way
    // they are gone before the wave and never touch it.
    const SOFT: f32 = 6.0;
    let l = gfx.layer()?;
    l.paint(r.w + SOFT, r.h, scale, |p| p.words(text, rect(0.0, 0.0, r.w, r.h), style))?;
    let (x, y) = ((r.x * scale).round(), (r.y * scale).round());
    l.visual.SetOffset(v3(x, y))?;
    let b = gfx.compositor.CreateMaskBrush()?;
    b.SetSource(l.brush())?;
    b.SetMask(&soft_right(end, x, l.visual.Size()?.X, (clear - SOFT) * scale, (0.0, SOFT * scale), scale)?)?;
    l.visual.SetBrush(&b)?;
    Ok(l)
}

/// The blinking line in a text field.
pub struct Caret {
    pub visual: SpriteVisual,
}
impl Caret {
    /// The text it stands in is on its way, and has `dx` and `dy` to go.
    pub fn along(&self, dx: f32, dy: f32, on: Option<Spring>) -> Result<()> {
        let to = self.visual.Offset()?;
        go(&self.visual, h!("Offset.X"), Some(to.X - dx), to.X, on.filter(|_| dx != 0.0), Duration::ZERO)?;
        go(&self.visual, h!("Offset.Y"), Some(to.Y - dy), to.Y, on.filter(|_| dy != 0.0), Duration::ZERO)
    }
    pub fn new(gfx: &Gfx, col: Color) -> Result<Caret> {
        let visual = gfx.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&gfx.compositor.CreateColorBrushWithColor(ui_color(col))?)?;
        Ok(Caret { visual })
    }
    /// Every move starts the blink over, so it is always visible while typing. `after`: when it first shows.
    pub fn place(&self, r: Rect, after: Duration) -> Result<()> {
        glide(&self.visual, r.x.round(), r.y.round(), None)?;
        self.visual.SetSize(v2(r.w.max(1.0).round(), r.h.round()))?;
        let c = self.visual.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let step = c.CreateStepEasingFunctionWithStepCount(1)?;
        a.InsertKeyFrame(0.0, 1.0)?;
        a.InsertKeyFrameWithEasingFunction(0.5, 0.0, &step)?;
        a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &step)?;
        a.SetDuration(span(Duration::from_millis(1060)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        if !after.is_zero() {
            self.visual.SetOpacity(0.0)?;
            a.SetDelayTime(span(after))?;
        }
        self.visual.StartAnimation(h!("Opacity"), &a)
    }
}

/// How far the pointer reaches: icons near it grow. One per bar.
pub struct Lens {
    pub props: CompositionPropertySet,
}
impl Lens {
    pub fn new(gfx: &Gfx) -> Result<Lens> {
        let props = gfx.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("x"), 0.0)?;
        props.InsertScalar(h!("k"), 0.0)?;
        Ok(Lens { props })
    }
    /// Let `v` grow up to `max` times. It lies in `slide`, that lies on `page`, and the lens is where the pointer is on
    /// the screen: so nothing jumps under a pointer that rests while all of them are on their way.
    pub fn attach(&self, v: &Visual, slide: &Visual, page: &Visual, reach: f32, max: f32) -> Result<()> {
        let c = v.Compositor()?;
        let near = "Max(0, 1 - Abs(p.Offset.X + s.Offset.X + this.Target.Size.X / 2 - l.x) / r)";
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1)")))?;
        e.SetReferenceParameter(h!("l"), &self.props)?;
        e.SetReferenceParameter(h!("s"), slide)?;
        e.SetReferenceParameter(h!("p"), page)?;
        e.SetScalarParameter(h!("r"), reach)?;
        e.SetScalarParameter(h!("m"), max - 1.0)?;
        v.StartAnimation(h!("Scale"), &e)
    }
    pub fn follow(&self, x: f32) -> Result<()> {
        self.props.InsertScalar(h!("x"), x)
    }
    /// 1 while the pointer is over the bar, 0 otherwise.
    pub fn strength(&self, k: f32, time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, k)?;
        a.SetDuration(span(time.max(Duration::from_millis(1))))?;
        self.props.StartAnimation(h!("k"), &a)
    }
}

/// A thin ring that fills: how much of something is done.
pub struct Gauge {
    pub slide: Slide,
    shape: ShapeVisual,
    done: CompositionEllipseGeometry,
    brushes: [CompositionColorBrush; 2],
    value: Cell<Animated>,
}
impl Gauge {
    /// `side`: how large it is; `line`: how thick.
    pub fn new(gfx: &Gfx, side: f32, line: f32, value: f32, track: Color, fill: Color) -> Result<Gauge> {
        let c = &gfx.compositor;
        let (slide, shape) = (Slide::new(gfx)?, c.CreateShapeVisual()?);
        shape.SetSize(v2(side, side))?;
        slide.visual.SetSize(v2(side, side))?;
        slide.visual.SetCenterPoint(v3(side / 2.0, side / 2.0))?;
        let ring = |col: Color| -> Result<(CompositionEllipseGeometry, CompositionColorBrush)> {
            let (g, b) = (c.CreateEllipseGeometry()?, c.CreateColorBrushWithColor(ui_color(col))?);
            g.SetCenter(v2(side / 2.0, side / 2.0))?;
            g.SetRadius(v2((side - line) / 2.0, (side - line) / 2.0))?;
            let s = c.CreateSpriteShapeWithGeometry(&g)?;
            s.SetStrokeBrush(&b)?;
            s.SetStrokeThickness(line)?;
            s.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            s.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            // It begins at the top.
            s.SetCenterPoint(v2(side / 2.0, side / 2.0))?;
            s.SetRotationAngleInDegrees(-90.0)?;
            shape.Shapes()?.Append(&s)?;
            Ok((g, b))
        };
        let (_, under) = ring(track)?;
        let (done, over) = ring(fill)?;
        done.SetTrimEnd(value)?;
        slide.visual.Children()?.InsertAtTop(&shape)?;
        Ok(Gauge { slide, shape, done, brushes: [under, over], value: Cell::new(Animated::new(value)) })
    }
    pub fn go(&self, value: f32, on: Option<Spring>, now: Instant) -> Result<()> {
        let mut v = self.value.get();
        if v.target() == value {
            return Ok(());
        }
        let c = self.shape.Compositor()?;
        run(&c, &self.done.cast()?, h!("TrimEnd"), &mut v, value, on, now)?;
        self.value.set(v);
        Ok(())
    }
    pub fn color(&self, track: Color, fill: Color, time: Duration) -> Result<()> {
        tint(&self.brushes[0], track, time)?;
        tint(&self.brushes[1], fill, time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_looks_at_once_are_the_same_as_one_after_the_other() {
        let (v, w) = ([1.0, 0.5, 0.2, 0.0, 3.0], [0.0, 0.5, 0.9, 0.1, 0.4]);
        let [a, b] = after([0.3; 5], &[v, w]);
        assert_eq!(after(a, &[w, w])[0], b);
        // They follow, and never go past what they follow.
        assert!(a[0] > 0.3 && a[0] < 1.0 && a[4] < 1.0 && b[0] < a[0] && b[0] > 0.0);
    }
    #[test]
    fn what_is_new_begins_where_the_bars_are() {
        let w = Way { at: 2.0, step: 0.033, by: [[0.1; 5], [0.9, 0.2, 0.1, 0.0, 1.0], [0.5; 5]] };
        assert_eq!((w.now(1.0), w.now(2.0)), (w.by[0], w.by[0]));
        assert!(still(&w.now(2.033), &w.by[1]) && (w.now(2.0165)[0] - 0.5).abs() < 0.01);
        assert!((w.now(2.0495)[0] - 0.7).abs() < 0.01);
        assert_eq!((w.now(2.0661), w.now(9.0)), (w.end(), w.end()));
        // Nothing that has never moved is anywhere else than at its end.
        assert_eq!(Way::default().now(0.0), [0.0; 5]);
    }
}
