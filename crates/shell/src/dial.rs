// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Sound and brightness, in the form of the chosen layout: a pill, a round gauge, a row of bars, a ruler, a block that
//! fills. While a value changes nothing is painted. Every part follows one number in the compositor, and the digits are
//! pictures of all ten that move behind a window as wide as one of them.
use crate::fold::Gone;
use crate::state::{Act, Slide};
use crate::surface::{px, Cx};
use crate::ui::{Out, Role, Spot, Ui};
use smooth_compose::glass::{drive, fade, go, put, steer, ui_color};
use smooth_compose::parts::Slide as Rider;
use smooth_compose::{Align, Layer, Painter, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Manner, Spring};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Pill,
    Gauge,
    Meter,
    Ruler,
    Block,
    /// A thin line with a knob, for a volume that stands in one line with its name. Its number never rolls.
    Line,
    /// The same beside something that counts for more: finer, in the ink of a remark, and with a knob only for whoever is
    /// about to turn it.
    Fine,
}
impl Form {
    /// How high the line is, and how large its knob, for the two that are one.
    fn line(self) -> Option<(f32, f32)> {
        match self {
            Form::Line => Some((THIN, KNOB)),
            Form::Fine => Some(FINE),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    pub r: Rect,
    pub size: f32,
    pub weight: u16,
    pub align: Align,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dial {
    pub slide: Slide,
    pub form: Form,
    /// What the value runs along, and what is taken hold of.
    pub r: Rect,
    pub value: f32,
    /// The sign, where it is, and its size. It may change with the value.
    pub sign: Option<(char, Rect, f32)>,
    pub number: Option<Number>,
    /// Words on a block. They are on the filled part too, in its colour.
    pub words: Vec<(String, Rect, f32, u16, Align)>,
    /// Muted: it says how loud it would be, but nothing of it is lit.
    pub quiet: bool,
    /// In the colour of the text and not in the accent, so that two blocks are not one.
    pub plain: bool,
    /// It stands on a ground with colours of its own.
    pub pal: Option<Palette>,
}

/// How much of a full turn a gauge takes, and where it begins, from twelve o'clock.
const SWEEP: f32 = 0.75;
const BEGIN: f32 = 0.625;
/// How thick it is.
const STROKE: f32 = 8.0;
/// One bar of a meter, and one with the gap after it.
const BAR: f32 = 5.0;
const STEP: f32 = 8.0;
/// The lines of a ruler: how many spaces between them, how high the short and the long ones are, and the pointer.
const SPACES: usize = 50;
const SHORT: f32 = 8.0;
const LONG: f32 = 14.0;
const PIN: (f32, f32) = (3.0, 20.0);
/// How high the line is, and how large its knob.
const THIN: f32 = 6.0;
pub const KNOB: f32 = 14.0;
pub const FINE: (f32, f32) = (3.0, 10.0);
/// The corners of a block.
pub const BLOCK: f32 = 16.0;
/// Two changes this close together are one movement: the digits change at once, as nobody could read them on their way.
const QUICK: Duration = Duration::from_millis(90);
/// Further than this the finger was not dragged but put down somewhere else.
const LEAP: f32 = 0.05;

impl Dial {
    pub fn new(slide: Slide, form: Form, r: Rect, value: f32) -> Dial {
        Dial { slide, form, r, value: value.clamp(0.0, 1.0), sign: None, number: None, words: vec![], quiet: false, plain: false, pal: None }
    }
    /// Apart from what may change without painting it.
    fn looks_like(&self, o: &Dial) -> bool {
        let still = |d: &Dial| Dial { value: 0.0, sign: d.sign.map(|s| (' ', s.1, s.2)), ..d.moved(-d.r.x, -d.r.y) };
        still(self) == still(o)
    }
    fn moved(&self, x: f32, y: f32) -> Dial {
        let mut d = self.clone();
        d.r = d.r.offset(x, y);
        d.sign = d.sign.map(|(g, r, s)| (g, r.offset(x, y), s));
        d.number.iter_mut().for_each(|n| n.r = n.r.offset(x, y));
        d.words.iter_mut().for_each(|w| w.1 = w.1.offset(x, y));
        d
    }
    fn fill(&self, c: &Palette) -> Color {
        match () {
            _ if self.quiet && self.form == Form::Block => c.track,
            // The knob lies on the line, so it lets nothing through.
            _ if self.quiet && self.form == Form::Line => c.level.mix(c.solid, 0.55),
            _ if self.quiet => c.faint,
            _ if self.form == Form::Fine => c.dim,
            _ if self.plain => c.text,
            _ => c.level,
        }
    }
    /// It lies on the line, so it lets nothing through.
    fn knob(&self, c: &Palette) -> Color {
        match self.form {
            Form::Fine => c.text.mix(c.solid, if self.quiet { 0.4 } else { 0.1 }).alpha(1.0),
            _ => self.fill(c),
        }
    }
    /// On the filled part.
    fn on(&self, c: &Palette) -> Color {
        match () {
            _ if self.quiet => c.dim,
            _ if self.plain => c.solid,
            _ => c.on_level,
        }
    }
    fn ink(&self, c: &Palette) -> Color {
        match self.form {
            _ if self.quiet => c.dim,
            Form::Meter => c.level,
            Form::Fine => c.dim,
            _ => c.text,
        }
    }
    fn sign_ink(&self, c: &Palette) -> Color {
        match self.form {
            Form::Pill => c.on_level,
            Form::Block | Form::Line => c.text,
            _ => c.dim,
        }
    }
    /// The corners of what shows that the keyboard is on it.
    fn corner(&self) -> f32 {
        match self.form {
            Form::Pill => self.r.h / 2.0,
            Form::Gauge => self.r.w / 2.0,
            Form::Block => BLOCK,
            _ => 10.0,
        }
    }
    fn hundredths(&self) -> u32 {
        (self.value * 100.0).round() as u32
    }
}
/// The corners of the frame around the slider `s`, if it is one of these.
pub fn corner(out: &Out, s: &Spot) -> Option<f32> {
    out.dials.iter().find(|d| matches!(&s.act, Act::Slide(x) if *x == d.slide)).map(Dial::corner)
}

impl Ui<'_, '_> {
    pub fn dial(&mut self, d: Dial, label: &str) -> &mut Spot {
        let (r, value, slide) = (d.r, d.value, d.slide.clone());
        if self.staged {
            self.out.dials.push(d);
        } else {
            still(self.p, &self.c, &d, 1.0);
        }
        let s = self.spot(r, label, 0.0, Act::Slide(slide));
        (s.role, s.glow, s.value) = (Role::Slider, None, value);
        s
    }
}

/// All of it as a picture. `k`: how large the finest lines are; in a miniature they would not be seen otherwise.
pub fn still(p: &mut Painter, c: &Palette, d: &Dial, k: f32) {
    base(p, c, d, k);
    let r = d.r;
    match d.form {
        Form::Pill | Form::Gauge | Form::Line | Form::Fine => filled(p, c, d, k),
        Form::Ruler => {
            let x = r.x + PIN.0 * k / 2.0 + (r.w - PIN.0 * k) * d.value;
            p.clip(rect(r.x, r.y, x - r.x, r.h));
            lit(p, c, d, k);
            p.unclip();
            p.fill(rect(x - PIN.0 * k / 2.0, r.cy() - PIN.1 * k / 2.0, PIN.0 * k, PIN.1 * k), PIN.0 * k / 2.0, d.ink(c));
        }
        Form::Meter => {
            let (n, step) = bars(r.w, k);
            let (whole, rest) = ((d.value * n as f32).floor(), (d.value * n as f32).fract());
            p.clip(rect(r.x, r.y, whole * step, r.h));
            lit(p, c, d, k);
            p.unclip();
            p.fill(rect(r.x + whole * step, r.y, BAR * k, if rest > 0.01 { r.h } else { 0.0 }), BAR * k / 2.0, d.fill(c).alpha(d.fill(c).a * rest));
        }
        Form::Block => {
            p.clip(rect(r.x, r.y, r.w * d.value, r.h));
            lit(p, c, d, k);
            front(p, d, d.on(c), d.on(c));
            p.unclip();
            p.clip(rect(r.x + r.w * d.value, r.y, r.w * (1.0 - d.value), r.h));
        }
    }
    front(p, d, d.sign_ink(c), d.ink(c));
    if d.form == Form::Block {
        p.unclip();
    }
}
/// As far as the value goes, where that is one shape.
fn filled(p: &Painter, c: &Palette, d: &Dial, k: f32) {
    let r = d.r;
    match d.form {
        Form::Pill => p.fill(rect(r.x, r.y, r.h + (r.w - r.h) * d.value, r.h), r.h / 2.0, d.fill(c)),
        Form::Gauge => p.arc(r.cx(), r.cy(), r.w / 2.0 - STROKE * k / 2.0, STROKE * k, BEGIN, BEGIN + SWEEP * d.value, d.fill(c)),
        Form::Line => {
            let x = r.x + KNOB * k / 2.0 + (r.w - KNOB * k) * d.value;
            p.fill(rect(r.x, r.cy() - THIN * k / 2.0, x - r.x, THIN * k), THIN * k / 2.0, d.fill(c));
            p.circle(x, r.cy(), KNOB * k / 2.0, d.knob(c));
        }
        Form::Fine => {
            let (thin, a) = (FINE.0 * k, r.inset(FINE.1 * k / 2.0, 0.0));
            p.fill(rect(a.x, a.cy() - thin / 2.0, a.w * d.value, thin), thin / 2.0, d.fill(c));
        }
        _ => {}
    }
}
/// The sign and the number.
fn front(p: &Painter, d: &Dial, sign: Color, ink: Color) {
    if let Some((g, r, size)) = d.sign {
        p.icon(g, r, size, sign);
    }
    if let Some(n) = &d.number {
        p.text(&d.hundredths().to_string(), n.r, TextStyle { size: n.size, weight: n.weight, align: n.align, color: ink, wrap: false });
    }
}
/// How many bars there are in `w`, and how far apart they begin.
fn bars(w: f32, k: f32) -> (usize, f32) {
    let way = w - BAR * k;
    let n = (way / (STEP * k)).round().max(1.0);
    (n as usize + 1, way / n)
}
/// What is there whatever the value is.
fn base(p: &Painter, c: &Palette, d: &Dial, k: f32) {
    let r = d.r;
    match d.form {
        Form::Pill => p.fill(r, r.h / 2.0, c.track),
        Form::Line => p.fill(rect(r.x, r.cy() - THIN * k / 2.0, r.w, THIN * k), THIN * k / 2.0, c.track),
        Form::Fine => {
            let thin = FINE.0 * k;
            p.fill(rect(r.x + FINE.1 * k / 2.0, r.cy() - thin / 2.0, r.w - FINE.1 * k, thin), thin / 2.0, c.track);
        }
        Form::Gauge => p.arc(r.cx(), r.cy(), r.w / 2.0 - STROKE * k / 2.0, STROKE * k, BEGIN, BEGIN + SWEEP, c.track),
        Form::Meter => row(p, r, k, c.track),
        Form::Ruler => lines(p, r, k, c.faint.alpha(c.faint.a * 0.55), c.faint),
        Form::Block => {
            p.fill(r, BLOCK * k, c.card);
            words(p, d, c.dim);
        }
    }
}
/// What shows as far as the value goes.
fn lit(p: &Painter, c: &Palette, d: &Dial, k: f32) {
    match d.form {
        Form::Meter => row(p, d.r, k, d.fill(c)),
        Form::Ruler => lines(p, d.r, k, d.fill(c), d.fill(c)),
        Form::Block => {
            p.fill(d.r, BLOCK * k, d.fill(c));
            words(p, d, d.on(c));
        }
        _ => {}
    }
}
fn words(p: &Painter, d: &Dial, color: Color) {
    for (s, r, size, weight, align) in &d.words {
        p.text(s, *r, TextStyle { size: *size, weight: *weight, align: *align, color, wrap: false });
    }
}
fn row(p: &Painter, r: Rect, k: f32, c: Color) {
    let (n, step) = bars(r.w, k);
    for i in 0..n {
        p.fill(rect(r.x + i as f32 * step, r.y, BAR * k, r.h), BAR * k / 2.0, c);
    }
}
fn lines(p: &Painter, r: Rect, k: f32, short: Color, long: Color) {
    let spaces = if k > 1.0 { SPACES / 2 } else { SPACES };
    let (w, way) = (1.4 * k, r.w - PIN.0 * k);
    for i in 0..=spaces {
        let ten = i % (spaces / 10).max(1) == 0;
        let (h, c) = if ten { (LONG * k, long) } else { (SHORT * k, short) };
        p.fill(rect(r.x + PIN.0 * k / 2.0 + way * i as f32 / spaces as f32 - w / 2.0, r.cy() - h / 2.0, w, h), 0.7 * k, c);
    }
}

/// Where the value of a gauge is under a finger at `(x, y)`, from the middle of it. Past an end it stays there: it never goes
/// around through the gap. `was`: the value now.
pub fn turned(x: f32, y: f32, was: Option<f32>) -> f32 {
    let at = (x.atan2(-y) / std::f32::consts::TAU - BEGIN).rem_euclid(1.0);
    let v = if at <= SWEEP {
        at / SWEEP
    } else if at < (1.0 + SWEEP) / 2.0 {
        1.0
    } else {
        0.0
    };
    match was {
        Some(w) if (v - w).abs() > 0.5 => w.round(),
        _ => v,
    }
}
/// How far from the middle, in parts of its radius, a gauge is taken by its ring.
pub const RING: f32 = 0.66;

/// What of it moves in the compositor. It is made anew when it looks different, and the number stays.
struct Seen {
    all: ContainerVisual,
    figures: Vec<Figures>,
    signs: Vec<(Layer, Color)>,
    /// The filled part, if the compositor draws it.
    shape: Option<ShapeVisual>,
    /// The knob, where it is not always there.
    knob: Option<ShapeVisual>,
    /// Painted in its place, see `Dials::hold`.
    held: Option<Layer>,
    _layers: Vec<Layer>,
}
struct One {
    dial: Dial,
    pal: Palette,
    slide: Rider,
    props: CompositionPropertySet,
    /// The value, and how far what is seen is still from it. Under a finger the value is there at once, and what it has to
    /// make up for goes by itself.
    value: Animated,
    off: Animated,
    seen: Seen,
    /// Somebody points at it, has the keyboard on it or turns it.
    near: bool,
    last: Instant,
    /// The finger it followed last, by when that came down.
    finger: Option<Instant>,
}
#[derive(Default)]
pub struct Dials {
    /// Above what is painted.
    host: Option<ContainerVisual>,
    all: Vec<One>,
    parting: Vec<(Rider, Instant)>,
}

impl Dials {
    /// While the page is shown through an effect, which is only for a moment. There the compositor draws the edges of its
    /// shapes in steps, so they are painted. One whose value changes goes back to its shape.
    pub fn hold(&mut self, cx: &Cx) -> Result<()> {
        self.all.iter_mut().try_for_each(|o| o.seen.hold(cx, &o.dial, &o.pal))
    }
    pub fn free(&mut self) -> Result<()> {
        self.all.iter_mut().try_for_each(|o| o.seen.free())
    }
    /// All of them, if there are any. The light under the pointer lies on it.
    pub fn over(&self) -> Option<&ContainerVisual> {
        self.host.as_ref()
    }
    /// Bring them to what the page says now; `by`, `on`, `first`: as with `Faces`. `late`: it is another page, and what is new
    /// on it comes like this.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        cx: &Cx,
        root: &ContainerVisual,
        under: &Visual,
        list: &[Dial],
        by: (f32, f32),
        on: Option<Spring>,
        now: Instant,
        first: bool,
        late: Option<Manner>,
        gone: &mut Gone,
    ) -> Result<()> {
        if list.is_empty() && self.all.is_empty() {
            return Ok(());
        }
        let host = match &self.host {
            Some(h) => h.clone(),
            None => {
                let h = cx.gfx.compositor.CreateContainerVisual()?;
                root.Children()?.InsertAbove(&h, under)?;
                self.host.insert(h).clone()
            }
        };
        let k = cx.scale;
        let mut old = std::mem::take(&mut self.all);
        for d in list {
            let r = px(d.r, k);
            let was = old.iter().position(|o| (&o.dial.slide, o.dial.form, o.dial.r.w, o.dial.r.h) == (&d.slide, d.form, d.r.w, d.r.h)).map(|i| old.remove(i));
            // On another page what is not there yet comes in its place, and does not go with the edge of the panel.
            let still = was.is_none() && late.is_some();
            let mut one = match was {
                Some(mut o) => {
                    if !o.dial.looks_like(d) || o.pal != d.pal.unwrap_or(cx.st.pal) || o.seen.stale() {
                        let new = Seen::new(cx, d, &o.props)?;
                        new.near(o.near, None)?;
                        o.slide.visual.Children()?.InsertAtTop(&new.all)?;
                        let time = cx.motion.content_in();
                        fade(&new.all, on.map(|_| 0.0), 1.0, time, Duration::ZERO)?;
                        fade(&o.seen.all, None, 0.0, time, Duration::ZERO)?;
                        gone.push((o.slide.visual.clone(), o.seen.all.cast()?, now + time));
                        (o.seen, o.pal) = (new, d.pal.unwrap_or(cx.st.pal));
                    }
                    o
                }
                None => {
                    let o = One::new(cx, d)?;
                    host.Children()?.InsertAtTop(&o.slide.visual)?;
                    o.slide.go(r.x, r.y, None, now)?;
                    if !first {
                        let (time, wait) = late.map_or((cx.motion.content_in(), Duration::ZERO), |m| (m.enter, m.gap));
                        fade(&o.slide.visual, on.map(|_| 0.0), 1.0, time, wait)?;
                    }
                    o
                }
            };
            if !still {
                one.slide.ride((r.x, r.y), by, on, now)?;
            }
            let (value, sign) = (d.value, d.sign.map(|s| s.0));
            one.dial = Dial { value: one.dial.value, sign: one.dial.sign.zip(d.sign).map(|(a, b)| (a.0, b.1, b.2)).or(d.sign), ..d.clone() };
            one.go(cx, value, sign, now)?;
            self.all.push(one);
        }
        self.parting.retain(|p| p.1 > now);
        for (s, _) in &self.parting {
            s.ride(s.target(), by, on, now)?;
        }
        for o in old {
            let v = &o.slide.visual;
            // It is large and bright: as quick as words are it would be a flash.
            let (x, y) = o.slide.target();
            match late {
                Some(_) => o.slide.go(x + by.0, y + by.1, None, now)?,
                None => o.slide.ride((x, y), by, on, now)?,
            }
            let time = on.map_or(Duration::ZERO, |_| late.map_or(cx.motion.content_out(), |m| m.leave * 2));
            fade(v, None, 0.0, time, Duration::ZERO)?;
            gone.push((host.clone(), v.cast()?, now + time));
            self.parting.push((o.slide, now + time));
        }
        Ok(())
    }
    /// Which of them somebody points at or has the keyboard on.
    pub fn point(&mut self, cx: &Cx, at: [Option<&Slide>; 2]) -> Result<()> {
        self.all.iter_mut().try_for_each(|o| o.point(cx, at.contains(&Some(&o.dial.slide))))
    }
    /// Another value, and nothing else. `level`: what each of them says now.
    pub fn set(&mut self, cx: &Cx, level: impl Fn(&Slide, Form) -> Option<(f32, char)>) -> Result<()> {
        let now = Instant::now();
        self.all.iter_mut().try_for_each(|o| match level(&o.dial.slide, o.dial.form) {
            Some((v, sign)) => o.go(cx, v, Some(sign), now),
            None => Ok(()),
        })
    }
}

impl One {
    fn new(cx: &Cx, d: &Dial) -> Result<One> {
        let props = cx.gfx.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("v"), d.value)?;
        props.InsertScalar(h!("o"), 0.0)?;
        let (slide, seen) = (Rider::new(cx.gfx)?, Seen::new(cx, d, &props)?);
        slide.visual.Children()?.InsertAtTop(&seen.all)?;
        let start = Instant::now();
        Ok(One {
            dial: d.clone(),
            pal: d.pal.unwrap_or(cx.st.pal),
            near: false,
            slide,
            props,
            value: Animated::new(d.value),
            off: Animated::new(0.0),
            seen,
            last: start.checked_sub(QUICK).unwrap_or(start),
            finger: None,
        })
    }
    fn point(&mut self, cx: &Cx, near: bool) -> Result<()> {
        if std::mem::replace(&mut self.near, near) == near {
            return Ok(());
        }
        self.seen.near(near, cx.motion.feedback())
    }
    fn go(&mut self, cx: &Cx, value: f32, sign: Option<char>, now: Instant) -> Result<()> {
        let held = cx.st.sliding.is_some();
        // Only where the finger comes down can be far away. From there on it is followed, however fast it goes.
        let first = std::mem::replace(&mut self.finger, cx.st.sliding) != cx.st.sliding;
        if (value - self.value.target()).abs() > 1e-5 {
            self.seen.free()?;
            if held {
                let x = self.value.value(now) + self.off.value(now);
                if !self.value.settled(now) || first && (value - x).abs() > LEAP {
                    self.off = Animated::launch(now, x - value, self.off.at(now).1, 0.0, cx.motion.ring());
                    steer(&self.props, h!("o"), &self.off, now)?;
                }
                self.value.set(value);
                self.props.InsertScalar(h!("v"), value)?;
                put(&self.props, h!("v"), value)?;
            } else {
                drive(&cx.gfx.compositor, &self.props, h!("v"), &mut self.value, value, cx.motion.feedback(), now)?;
            }
        }
        let was = self.dial.hundredths();
        self.dial.value = value;
        let to = self.dial.hundredths();
        if to != was {
            let roll = cx.motion.feedback().filter(|_| !held && self.dial.form.line().is_none() && now.saturating_duration_since(self.last) > QUICK);
            self.last = now;
            self.seen.figures.iter_mut().try_for_each(|f| f.go(cx, to, roll, now))?;
        }
        if let (Some(s), Some(g)) = (&mut self.dial.sign, sign) {
            if s.0 != g {
                s.0 = g;
                self.seen.sign(cx, &self.dial.moved(-self.dial.r.x, -self.dial.r.y))?;
            }
        }
        Ok(())
    }
}

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

impl Seen {
    fn new(cx: &Cx, d: &Dial, props: &CompositionPropertySet) -> Result<Seen> {
        let (c, pal, k) = (&cx.gfx.compositor, d.pal.unwrap_or(cx.st.pal), cx.scale);
        let at = px(d.r, k);
        let (w, h) = (at.w, at.h);
        // The same where the corner of the box is.
        let d = &d.moved(-d.r.x, -d.r.y);
        let all = c.CreateContainerVisual()?;
        let kids = all.Children()?;
        let mut out = Seen { all: all.clone(), figures: vec![], signs: vec![], shape: None, knob: None, held: None, _layers: vec![] };
        let follow = |o: &CompositionObject, name: &HSTRING, e: String| -> Result<()> {
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e.replace("[v]", "Clamp(m.v + m.o, 0, 1)")))?;
            e.SetReferenceParameter(h!("m"), props)?;
            o.StartAnimation(name, &e)
        };
        let layer = |draw: &dyn Fn(&mut Painter)| -> Result<Layer> {
            let l = cx.gfx.layer()?;
            l.paint(w / k, h / k, k, |p| draw(p))?;
            Ok(l)
        };
        let bottom = layer(&|p| base(p, &pal, d, 1.0))?;
        kids.InsertAtTop(&bottom.visual)?;
        out._layers.push(bottom);
        let fill = c.CreateColorBrushWithColor(ui_color(d.fill(&pal)))?;
        match d.form {
            Form::Pill | Form::Gauge => {
                let v = c.CreateShapeVisual()?;
                v.SetSize(v2(w, h))?;
                let shape = if d.form == Form::Pill {
                    let geo = c.CreateRoundedRectangleGeometry()?;
                    geo.SetCornerRadius(v2(h / 2.0, h / 2.0))?;
                    follow(&geo.cast()?, h!("Size"), format!("Vector2({h} + {} * [v], {h})", w - h))?;
                    let s = c.CreateSpriteShapeWithGeometry(&geo)?;
                    s.SetFillBrush(&fill)?;
                    s
                } else {
                    let geo = c.CreateEllipseGeometry()?;
                    let q = w / 2.0 - STROKE * k / 2.0;
                    geo.SetCenter(v2(w / 2.0, h / 2.0))?;
                    geo.SetRadius(v2(q, q))?;
                    follow(&geo.cast()?, h!("TrimEnd"), format!("{SWEEP} * [v]"))?;
                    let s = c.CreateSpriteShapeWithGeometry(&geo)?;
                    s.SetStrokeBrush(&fill)?;
                    s.SetStrokeThickness(STROKE * k)?;
                    s.SetStrokeStartCap(CompositionStrokeCap::Round)?;
                    s.SetStrokeEndCap(CompositionStrokeCap::Round)?;
                    s.SetCenterPoint(v2(w / 2.0, h / 2.0))?;
                    s.SetRotationAngleInDegrees(BEGIN * 360.0)?;
                    s
                };
                v.Shapes()?.Append(&shape)?;
                kids.InsertAtTop(&v)?;
                out.shape = Some(v);
            }
            Form::Line | Form::Fine => {
                let fine = d.form == Form::Fine;
                let (thin, knob) = d.form.line().map_or((0.0, 0.0), |(t, q)| ((t * k).round(), q * k));
                let at = format!("{} + {} * [v]", knob / 2.0, w - knob);
                // The fine one ends where its value does, and the knob reaches over that.
                let from = if fine { knob / 2.0 } else { 0.0 };
                let line = c.CreateRoundedRectangleGeometry()?;
                line.SetCornerRadius(v2(thin / 2.0, thin / 2.0))?;
                line.SetOffset(v2(from, (h - thin) / 2.0))?;
                follow(&line.cast()?, h!("Size"), format!("Vector2({at} - {from}, {thin})"))?;
                let round = c.CreateEllipseGeometry()?;
                round.SetRadius(v2(knob / 2.0, knob / 2.0))?;
                follow(&round.cast()?, h!("Center"), format!("Vector2({at}, {})", h / 2.0))?;
                let knob = c.CreateColorBrushWithColor(ui_color(d.knob(&pal)))?;
                let shapes = |all: &[(CompositionGeometry, &CompositionColorBrush)]| -> Result<ShapeVisual> {
                    let v = c.CreateShapeVisual()?;
                    v.SetSize(v2(w, h))?;
                    for (geo, brush) in all {
                        let s = c.CreateSpriteShapeWithGeometry(geo)?;
                        s.SetFillBrush(*brush)?;
                        v.Shapes()?.Append(&s)?;
                    }
                    kids.InsertAtTop(&v)?;
                    Ok(v)
                };
                let (line, round) = ((line.cast()?, &fill), (round.cast()?, &knob));
                if fine {
                    out.shape = Some(shapes(&[line])?);
                    let v = shapes(&[round])?;
                    v.SetOpacity(0.0)?;
                    out.knob = Some(v);
                } else {
                    out.shape = Some(shapes(&[line, round])?);
                }
            }
            Form::Meter | Form::Ruler | Form::Block => {
                let cut = c.CreateContainerVisual()?;
                cut.SetSize(v2(w, h))?;
                let clip = c.CreateInsetClip()?;
                let top = layer(&|p| lit(p, &pal, d, 1.0))?;
                cut.Children()?.InsertAtTop(&top.visual)?;
                out._layers.push(top);
                let (n, step) = bars(w / k, 1.0);
                let (step, pin) = (step * k, PIN.0 * k);
                let edge = match d.form {
                    Form::Meter => format!("{w} - Round(Floor([v] * {n} + 0.001) * {step})"),
                    Form::Ruler => format!("{w} - {pin} / 2 - {} * [v]", w - pin),
                    _ => format!("{w} * (1 - [v])"),
                };
                follow(&clip.cast()?, h!("RightInset"), edge)?;
                cut.SetClip(&clip)?;
                kids.InsertAtTop(&cut)?;
                match d.form {
                    Form::Meter => {
                        // The bar in which the value ends is as bright as it is far through it.
                        let l = cx.gfx.layer()?;
                        l.paint(BAR, h / k, k, |p| p.fill(rect(0.0, 0.0, BAR, h / k), BAR / 2.0, d.fill(&pal)))?;
                        follow(&l.visual.cast()?, h!("Offset.X"), format!("Round(Floor([v] * {n} + 0.001) * {step})"))?;
                        follow(&l.visual.cast()?, h!("Opacity"), format!("Clamp([v] * {n} - Floor([v] * {n} + 0.001), 0, 1)"))?;
                        kids.InsertAtTop(&l.visual)?;
                        out._layers.push(l);
                    }
                    Form::Ruler => {
                        let l = cx.gfx.layer()?;
                        l.paint(PIN.0, PIN.1, k, |p| p.fill(rect(0.0, 0.0, PIN.0, PIN.1), PIN.0 / 2.0, d.ink(&pal)))?;
                        l.visual.SetOffset(v3(0.0, ((h - PIN.1 * k) / 2.0).round()))?;
                        follow(&l.visual.cast()?, h!("Offset.X"), format!("{} * [v]", w - pin))?;
                        kids.InsertAtTop(&l.visual)?;
                        out._layers.push(l);
                    }
                    _ => out.front(cx, d, &cut, d.on(&pal), d.on(&pal))?,
                }
                if d.form == Form::Block {
                    // Below the filled part, which covers it.
                    let under = c.CreateContainerVisual()?;
                    kids.InsertBelow(&under, &cut)?;
                    out.front(cx, d, &under, d.sign_ink(&pal), d.ink(&pal))?;
                    return Ok(out);
                }
            }
        }
        out.front(cx, d, &all, d.sign_ink(&pal), d.ink(&pal))?;
        Ok(out)
    }
    /// The sign and the number in `host`.
    fn front(&mut self, cx: &Cx, d: &Dial, host: &ContainerVisual, sign: Color, ink: Color) -> Result<()> {
        if d.sign.is_some() {
            let l = cx.gfx.layer()?;
            host.Children()?.InsertAtTop(&l.visual)?;
            self.signs.push((l, sign));
            self.sign(cx, d)?;
        }
        if let Some(n) = &d.number {
            self.figures.push(Figures::new(cx, n, ink, d.hundredths(), host)?);
        }
        Ok(())
    }
    /// `d`: where it stands on the page, or in its own box; the sign is as far into it.
    fn sign(&self, cx: &Cx, d: &Dial) -> Result<()> {
        let (Some((g, r, size)), k) = (d.sign, cx.scale) else { return Ok(()) };
        let (r, o) = (px(r, k), px(d.r, k));
        self.signs.iter().try_for_each(|(l, c)| {
            l.paint(r.w / k, r.h / k, k, |p| p.icon(g, p.area(), size, *c))?;
            l.visual.SetOffset(v3(r.x - o.x, r.y - o.y))
        })
    }
    fn near(&self, near: bool, on: Option<Spring>) -> Result<()> {
        self.knob.as_ref().map_or(Ok(()), |v| go(v, h!("Opacity"), None, near as u8 as f32, on, Duration::ZERO))
    }
    fn hold(&mut self, cx: &Cx, d: &Dial, pal: &Palette) -> Result<()> {
        let Some(v) = &self.shape else { return Ok(()) };
        let (l, k, at) = (cx.gfx.layer()?, cx.scale, px(d.r, cx.scale));
        l.paint(at.w / k, at.h / k, k, |p| filled(p, pal, &d.moved(-d.r.x, -d.r.y), 1.0))?;
        self.all.Children()?.InsertAbove(&l.visual, v)?;
        v.SetIsVisible(false)?;
        self.held = Some(l);
        Ok(())
    }
    fn free(&mut self) -> Result<()> {
        if let (Some(l), Some(v)) = (self.held.take(), &self.shape) {
            v.SetIsVisible(true)?;
            self.all.Children()?.Remove(&l.visual)?;
        }
        Ok(())
    }
    fn stale(&self) -> bool {
        self._layers.iter().any(Layer::stale)
    }
}

/// A number from 0 to 100. Each digit has its place, as wide as any of them, so nothing beside it moves.
struct Figures {
    group: Rider,
    strip: Layer,
    props: CompositionPropertySet,
    cells: [SpriteVisual; 3],
    /// Where each of them is on an endless strip. It takes the shorter way.
    at: [Animated; 3],
    shown: usize,
    r: Rect,
    wide: f32,
    align: Align,
}
const DIGIT: [&HSTRING; 3] = [h!("a"), h!("b"), h!("c")];
/// Far enough from the beginning never to get there.
const MANY: f32 = 1000.0;

/// The digits of a number, and how many of them are written.
fn digits(n: u32) -> ([u32; 3], usize) {
    ([n / 100 % 10, n / 10 % 10, n % 10], if n >= 100 { 3 } else { 1 + (n >= 10) as usize })
}
/// From a place on the strip to the nearest one with this digit; `up`: which way if both are as far.
fn nearest(from: f32, digit: u32, up: bool) -> f32 {
    let d = (digit as f32 - from).rem_euclid(10.0);
    from + if d < 5.0 || d == 5.0 && up { d } else { d - 10.0 }
}

impl Figures {
    fn new(cx: &Cx, n: &Number, ink: Color, value: u32, host: &ContainerVisual) -> Result<Figures> {
        let (c, k) = (&cx.gfx.compositor, cx.scale);
        let wide = (cx.gfx.shared.measure("0", n.size, n.weight, None).0 * k).round();
        let high = (n.size * 1.36 * k).round();
        let strip = cx.gfx.layer()?;
        // A nine before the nought and a nought after the nine, so that it can go around.
        strip.paint(wide / k, high * 12.0 / k, k, |p| {
            for i in 0..12 {
                let one = rect(0.0, i as f32 * high / k, wide / k, high / k);
                p.text(&((i + 9) % 10).to_string(), one.inset(-2.0, 0.0), TextStyle { size: n.size, weight: n.weight, align: Align::Center, color: ink, wrap: false });
            }
        })?;
        let props = c.CreatePropertySet()?;
        let (shown, count) = digits(value);
        let at = shown.map(|d| Animated::new(MANY + d as f32));
        let group = Rider::new(cx.gfx)?;
        host.Children()?.InsertAtTop(&group.visual)?;
        let mut cells = vec![];
        for (i, name) in DIGIT.iter().enumerate() {
            props.InsertScalar(name, at[i].target())?;
            let face = c.CreateSurfaceBrushWithSurface(&strip.picture().ok_or_else(Error::empty)?)?;
            face.SetStretch(CompositionStretch::None)?;
            face.SetHorizontalAlignmentRatio(0.0)?;
            face.SetVerticalAlignmentRatio(0.0)?;
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("-{high} * (Mod(m.{name}, 10) + 1)")))?;
            e.SetReferenceParameter(h!("m"), &props)?;
            face.StartAnimation(h!("Offset.Y"), &e)?;
            let soft = c.CreateLinearGradientBrush()?;
            soft.SetStartPoint(v2(0.0, 0.0))?;
            soft.SetEndPoint(v2(0.0, 1.0))?;
            for (at, a) in [(0.0, 0.0), (0.2, 1.0), (0.8, 1.0), (1.0, 0.0)] {
                soft.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(Color::WHITE.alpha(a)))?)?;
            }
            let mask = c.CreateMaskBrush()?;
            mask.SetSource(&face)?;
            mask.SetMask(&soft)?;
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(&mask)?;
            v.SetSize(v2(wide, high))?;
            v.SetOffset(v3(i as f32 * wide, 0.0))?;
            v.SetOpacity((i + count >= 3) as u8 as f32)?;
            group.visual.Children()?.InsertAtTop(&v)?;
            cells.push(v);
        }
        let cells: [SpriteVisual; 3] = cells.try_into().map_err(|_| Error::empty())?;
        let f = Figures { group, strip, props, cells, at, shown: count, r: px(n.r, k), wide, align: n.align };
        let (x, y) = f.place(count, high);
        f.group.go(x, y, None, Instant::now())?;
        Ok(f)
    }
    /// Where the first of the three places is if so many are written.
    fn place(&self, count: usize, high: f32) -> (f32, f32) {
        let (r, w) = (self.r, self.wide);
        let empty = (3 - count) as f32 * w;
        let x = match self.align {
            Align::Left => r.x - empty,
            Align::Center => r.cx() - empty - count as f32 * w / 2.0,
            Align::Right => r.right() - 3.0 * w,
        };
        (x.round(), (r.cy() - high / 2.0).round())
    }
    fn go(&mut self, cx: &Cx, value: u32, roll: Option<Spring>, now: Instant) -> Result<()> {
        let (to, count) = digits(value);
        let up = to.iter().zip(&self.at).map(|(d, a)| *d as f32 - (a.target() - MANY).rem_euclid(10.0)).find(|d| *d != 0.0).is_none_or(|d| d > 0.0);
        for i in 0..3 {
            let there = nearest(self.at[i].target(), to[i], up);
            // One that was not there does not come from a nought.
            let seen = i + count >= 3 && i + self.shown >= 3;
            if there != self.at[i].target() {
                drive(&cx.gfx.compositor, &self.props, DIGIT[i], &mut self.at[i], there, roll.filter(|_| seen), now)?;
            }
        }
        if count != self.shown {
            let time = if roll.is_some() { cx.motion.content_out() } else { Duration::ZERO };
            for (i, v) in self.cells.iter().enumerate() {
                if (i + count >= 3) != (i + self.shown >= 3) {
                    fade(v, None, (i + count >= 3) as u8 as f32, time, Duration::ZERO)?;
                }
            }
            self.shown = count;
            let (x, y) = self.place(count, self.strip.visual.Size()?.Y / 12.0);
            self.group.go(x, y, roll, now)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gauge_never_goes_through_its_gap() {
        // A little to the left of the bottom it begins, a little to the right it ends.
        let on = |turn: f32| {
            let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
            (s * 50.0, -c * 50.0)
        };
        let at = |turn: f32, was: Option<f32>| {
            let (x, y) = on(turn);
            turned(x, y, was)
        };
        assert!((at(BEGIN, None)).abs() < 0.001 && (at(0.0, None) - 0.5).abs() < 0.001 && (at(0.375, None) - 1.0).abs() < 0.001);
        assert_eq!((at(0.55, None), at(0.45, None)), (0.0, 1.0));
        // Pulled on past an end it stays there, however far around the finger goes.
        assert_eq!(at(0.52, Some(1.0)), 1.0);
        assert_eq!(at(0.65, Some(1.0)), 1.0);
        assert_eq!(at(0.45, Some(0.02)), 0.0);
        assert!((at(0.9, Some(0.2)) - 0.3667).abs() < 0.01);
    }
    #[test]
    fn a_digit_takes_the_shorter_way() {
        assert_eq!(nearest(1009.0, 0, true), 1010.0);
        assert_eq!(nearest(1010.0, 9, false), 1009.0);
        assert_eq!(nearest(1002.0, 6, true), 1006.0);
        assert_eq!((nearest(1002.0, 7, true), nearest(1002.0, 7, false)), (1007.0, 997.0));
        assert_eq!(nearest(1004.0, 4, false), 1004.0);
        assert_eq!((digits(100), digits(62), digits(7), digits(0)), (([1, 0, 0], 3), ([0, 6, 2], 2), ([0, 0, 7], 1), ([0, 0, 0], 1)));
    }
    #[test]
    fn bars_fill_their_row_to_its_end() {
        for w in [120.0, 324.0, 320.0, 288.0] {
            let (n, step) = bars(w, 1.0);
            assert!(((n - 1) as f32 * step + BAR - w).abs() < 0.01 && (step - STEP).abs() < 0.3);
        }
    }
}
