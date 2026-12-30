// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The large clock in its panel. What time it is lies in three numbers that go around in the compositor, a minute, an hour
//! and a day, each at an even rate and without an end. Everything on a face follows them: hands that glide, lines that come
//! to light, digits that roll. So nothing of ours runs while it is looked at, and nothing at all once the panel is closed.
//!
//! A face is a file of its own with two ways to be shown: painted, for pictures and small in the settings, and made of
//! layers that follow the time. A new one needs its file, its name in `Face`, and its line in `of` and in `views/layouts.rs`.
pub mod course;
mod dial;
mod disc;
mod dots;
mod fill;
#[cfg(test)]
mod film;
mod flaps;
mod ring;
mod rolls;
pub mod round;
mod strip;
mod tracks;
mod words;

use crate::fold::Gone;
use crate::surface::{px, Cx};
use smooth_compose::glass::{fade, scale, steer, LATE};
use smooth_compose::pace;
use smooth_compose::parts::Slide;
use smooth_compose::{Align, Layer, Painter, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::config::Face;
use smooth_core::moment::{Moment, ROUNDS};
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Spring};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What a face can say besides the time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Says {
    /// "Thursday, May 14", and the same in two lines: "Thursday 14", "May".
    pub date: String,
    pub day: (String, String),
    /// "week" and which one.
    pub week: (String, String),
    /// In the corner that is free: how to get another face.
    pub tip: Option<(String, String)>,
    /// "AM" or "PM", where hours are counted that way.
    pub half: Option<String>,
    /// The way the sun is on, for the face that shows it.
    pub sky: Option<course::Sky>,
}
/// The clock on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    pub face: Face,
    pub r: Rect,
    pub says: Says,
    /// How often the computer has slept or its clock was set: whatever was going on may have stood still.
    pub set: u32,
    /// How large everything on it is: 1 in its panel, and less where it is shown to be chosen. Then it has corners too.
    pub zoom: f32,
    pub corner: f32,
}
/// The colours and the words of a face.
pub struct Look<'a> {
    pub c: &'a Palette,
    /// What moves: the accent, and orange in a theme without a colour.
    pub hand: Color,
    pub says: &'a Says,
    pub h24: bool,
    /// So small that only its shape can be seen.
    pub small: bool,
}
impl<'a> Look<'a> {
    pub fn new(c: &'a Palette, says: &'a Says, h24: bool, small: bool) -> Look<'a> {
        Look { c, hand: if c.accent.hsl().1 > 0.2 { c.accent } else { c.warn }, says, h24, small }
    }
}

struct Of {
    draw: fn(&mut Painter, Rect, &Look, Moment),
    build: fn(&mut Kit) -> Result<()>,
    /// So many seconds behind the time each hand begins when the panel opens: seconds, minutes, hours.
    behind: fn(&Says, Moment) -> [f32; 3],
}
fn of(f: Face) -> Of {
    match f {
        Face::Dial => Of { draw: dial::draw, build: dial::build, behind: dial::behind },
        Face::Ring => Of { draw: ring::draw, build: ring::build, behind: ring::behind },
        Face::Fill => Of { draw: fill::draw, build: fill::build, behind: fill::behind },
        Face::Rolls => Of { draw: rolls::draw, build: rolls::build, behind: rolls::behind },
        Face::Dots => Of { draw: dots::draw, build: dots::build, behind: dots::behind },
        Face::Words => Of { draw: words::draw, build: words::build, behind: words::behind },
        Face::Flaps => Of { draw: flaps::draw, build: flaps::build, behind: flaps::behind },
        Face::Tracks => Of { draw: tracks::draw, build: tracks::build, behind: tracks::behind },
        Face::Disc => Of { draw: disc::draw, build: disc::build, behind: disc::behind },
        Face::Course => Of { draw: course::draw, build: course::build, behind: course::behind },
    }
}
/// The faces to choose from. The one in words needs a language it knows how to say the time in.
pub fn offered() -> Vec<Face> {
    let says = smooth_core::spoken::has(smooth_core::i18n::language_code());
    Face::ALL.iter().copied().filter(|f| *f != Face::Words || says).collect()
}
/// For pictures, and small in the settings.
pub fn draw(p: &mut Painter, f: Face, r: Rect, look: &Look, t: Moment) {
    (of(f).draw)(p, r, look, t)
}

/// The day on the left and the week on the right, over faces that are as wide as all of their part.
fn heading(p: &Painter, all: Rect, l: &Look) {
    const EDGE: f32 = 22.0;
    let r = rect(all.x + EDGE, all.y + 14.0, all.w - EDGE * 2.0, 22.0);
    let week = format!("{} {}", l.says.week.0, l.says.week.1);
    let day = match &l.says.half {
        Some(half) => format!("{}  ·  {half}", l.says.date),
        None => l.says.date.clone(),
    };
    let style = |weight, align, color| TextStyle { size: 13.0, weight, align, color, wrap: false };
    p.text(&day, r, style(600, Align::Left, l.c.text));
    if p.measure(&day, 13.0, 600) + p.measure(&week, 13.0, 500) + 16.0 < r.w {
        p.text(&week, r, style(500, Align::Right, l.c.dim));
    }
}

/// What a face is built with. Its box begins at nought and is `w` by `h`, in units of the interface: all of the panel
/// that is the clock's, up to the edges.
pub struct Kit<'a, 'b> {
    pub cx: &'a Cx<'b>,
    pub look: &'a Look<'a>,
    pub w: f32,
    pub h: f32,
    zoom: f32,
    host: ContainerVisual,
    time: CompositionPropertySet,
    layers: Vec<Layer>,
}
/// What was shown last lies in `parent` instead.
fn into(kit: &Kit, parent: &ContainerVisual, v: &impl Interface) -> Result<()> {
    let v: Visual = v.cast()?;
    kit.host.Children()?.Remove(&v)?;
    parent.Children()?.InsertAtTop(&v)
}
impl Kit<'_, '_> {
    pub fn k(&self) -> f32 {
        self.cx.scale * self.zoom
    }
    pub fn c(&self) -> &Compositor {
        &self.cx.gfx.compositor
    }
    /// Something painted, `r` in the box. `draw` has the same coordinates.
    pub fn layer(&mut self, r: Rect, draw: impl FnOnce(&Painter)) -> Result<SpriteVisual> {
        let (l, k, at) = (self.cx.gfx.layer()?, self.k(), px(r, self.k()));
        l.paint(at.w / k, at.h / k, k, |p| p.inner(rect(-at.x / k, -at.y / k, self.w, self.h), |p| draw(p)))?;
        l.visual.SetOffset(Vector3 { X: at.x, Y: at.y, Z: 0.0 })?;
        self.host.Children()?.InsertAtTop(&l.visual)?;
        let v = l.visual.clone();
        self.layers.push(l);
        Ok(v)
    }
    /// A picture that is not shown itself, but by many.
    pub fn sheet(&mut self, w: f32, h: f32, draw: impl FnOnce(&mut Painter)) -> Result<CompositionDrawingSurface> {
        let l = self.cx.gfx.layer()?;
        l.paint(w, h, self.k(), draw)?;
        let s = l.picture().ok_or_else(Error::empty)?;
        self.layers.push(l);
        Ok(s)
    }
    /// One picture seen only through another. The first is in the brush that is returned, and can turn behind the second.
    pub fn through(&mut self, r: Rect, holes: impl FnOnce(&Painter), light: impl FnOnce(&Painter)) -> Result<(SpriteVisual, CompositionSurfaceBrush)> {
        let (k, at) = (self.k(), px(r, self.k()));
        let c = self.c().clone();
        let all = rect(-at.x / k, -at.y / k, self.w, self.h);
        let plain = |s: Result<CompositionDrawingSurface>| -> Result<CompositionSurfaceBrush> {
            let b = c.CreateSurfaceBrushWithSurface(&s?)?;
            b.SetStretch(CompositionStretch::None)?;
            Ok(b)
        };
        let mask = plain(self.sheet(at.w / k, at.h / k, |p| p.inner(all, |p| holes(p))))?;
        let light = plain(self.sheet(at.w / k, at.h / k, |p| p.inner(all, |p| light(p))))?;
        let both = c.CreateMaskBrush()?;
        both.SetMask(&mask)?;
        both.SetSource(&light)?;
        let v = c.CreateSpriteVisual()?;
        v.SetSize(Vector2 { X: at.w, Y: at.h })?;
        v.SetOffset(Vector3 { X: at.x, Y: at.y, Z: 0.0 })?;
        v.SetBrush(&both)?;
        self.show(&v)?;
        light.SetCenterPoint(Vector2 { X: at.w / 2.0, Y: at.h / 2.0 })?;
        Ok((v, light))
    }
    pub fn show(&self, v: &impl Interface) -> Result<()> {
        self.host.Children()?.InsertAtTop(&v.cast::<Visual>()?)
    }
    /// Let a number of something follow the time. In `e` stand for themselves: `[s]` `[m]` `[h]`, the seconds of the minute, of
    /// the hour and of the day, with the parts of a second; `[S]` `[M]` `[H]`, what digits show of them, whole numbers;
    /// `[so]` `[mo]` `[ho]`, how far a hand is still from where it belongs; `[at]`, what somebody points at, and `[on]`, how much that counts; `[still]`, 1 where nothing may glide.
    pub fn follow(&self, o: &impl Interface, name: &HSTRING, e: &str) -> Result<()> {
        // The hour turns over with the minute and the minute with the second, whichever of the numbers is a hair ahead.
        let e = e
            .replace("[S]", "Floor([s])")
            .replace("[M]", "Mod(Round(([m] - [s]) / 60), 60)")
            .replace("[H]", "Mod(Round(([h] - [m]) / 3600), 24)")
            .replace("[s]", "Mod(t.s, 60)")
            .replace("[m]", "Mod(t.m, 3600)")
            .replace("[h]", "Mod(t.h, 86400)")
            .replace("[so]", "t.so")
            .replace("[mo]", "t.mo")
            .replace("[ho]", "t.ho")
            .replace("[at]", "t.at")
            .replace("[on]", "t.on")
            .replace("[still]", "t.still");
        let own = e.contains('{');
        let e = e.replace('{', "own.").replace('}', "");
        let a = self.c().CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        a.SetReferenceParameter(h!("t"), &self.time)?;
        if own {
            a.SetReferenceParameter(h!("own"), &self.host.Properties()?)?;
        }
        o.cast::<CompositionObject>()?.StartAnimation(name, &a)
    }
    /// A number of the face's own that follows the time. Others can say `{name}` then: an expression may only be so long, and
    /// what many of them need is worked out once.
    pub fn number(&self, name: &str, e: &str) -> Result<()> {
        let (own, name) = (self.host.Properties()?, HSTRING::from(name));
        own.InsertScalar(&name, 0.0)?;
        self.follow(&own, &name, e)
    }
}

const RUNS: [&HSTRING; 3] = [h!("s"), h!("m"), h!("h")];
const OFF: [&HSTRING; 3] = [h!("so"), h!("mo"), h!("ho")];
const AT: &HSTRING = h!("at");
const ON: &HSTRING = h!("on");
/// How far the next face comes from.
const STEP: f32 = 80.0;
/// Less than this nobody sees, and the clock of the computer is moved by as much all the time.
const SLACK: f64 = 0.04;
const AGAIN: Duration = Duration::from_secs(50);

/// The time as the compositor has it.
struct Time {
    props: CompositionPropertySet,
    /// What time it was when it began to run, when that was, and how fast the compositor's clock was said to go.
    from: Moment,
    since: Instant,
    pace: f64,
    off: [Animated; 3],
    still: bool,
    /// Where on the face somebody points, and 1 while they do.
    at: Animated,
    on: Animated,
}
impl Time {
    fn new(c: &Compositor) -> Result<Time> {
        let props = c.CreatePropertySet()?;
        for n in RUNS.iter().chain(&OFF).chain(&[h!("still"), AT, ON]) {
            props.InsertScalar(n, 0.0)?;
        }
        Ok(Time { props, from: Moment::new(0, 0), since: Instant::now(), pace: 1.0, off: [Animated::new(0.0); 3], still: false, at: Animated::new(0.0), on: Animated::new(0.0) })
    }
    fn at(&self, now: Instant) -> Moment {
        self.from.plus(now.saturating_duration_since(self.since).as_secs_f64() * pace::pace() / self.pace)
    }
    /// From here on it runs with the clock on the wall.
    fn run(&mut self, t: Moment, now: Instant, still: bool) -> Result<()> {
        (self.from, self.since, self.still, self.pace) = (t, now, still, pace::pace());
        self.props.InsertScalar(h!("still"), still as u8 as f32)?;
        let c = self.props.Compositor()?;
        let even = c.CreateLinearEasingFunction()?;
        for ((name, from), round) in RUNS.iter().zip(t.rounds()).zip(ROUNDS) {
            let round = round as f32;
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.SetDuration(pace::lasting(Duration::from_secs_f32(round)))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            if still {
                // From second to second, and between them it stands.
                steps(from, round, |at, v| a.InsertKeyFrameWithEasingFunction(at, v, &even))?;
            } else {
                a.InsertKeyFrame(0.0, from)?;
                a.InsertKeyFrameWithEasingFunction(1.0, from + round, &even)?;
            }
            self.props.StartAnimation(name, &a)?;
        }
        pace::measure(&c)
    }
    /// Somebody points at a part of the face, or no longer does.
    fn point(&mut self, at: Option<f32>, how: Option<Spring>, now: Instant) -> Result<()> {
        if at.is_none() && self.on.target() == 0.0 || at == Some(self.at.target()) && self.on.target() == 1.0 {
            return Ok(());
        }
        if let Some(at) = at {
            // Nobody sees where it was as long as nobody points.
            let how = how.filter(|_| self.on.value(now) > 0.01);
            self.at.go(now, at, how);
            steer(&self.props, AT, &self.at, now)?;
        }
        self.on.go(now, at.is_some() as u8 as f32, how);
        steer(&self.props, ON, &self.on, now)
    }
    /// The hands are so many seconds from where they belong, and go there.
    fn swing(&mut self, off: [f32; 3], on: Option<Spring>, now: Instant) -> Result<()> {
        for ((a, name), off) in self.off.iter_mut().zip(OFF).zip(off) {
            *a = Animated::launch(now, off, 0.0, 0.0, on);
            if on.is_none() {
                self.props.InsertScalar(name, 0.0)?;
            }
            steer(&self.props, name, a, now)?;
        }
        Ok(())
    }
}
fn time_of_day() -> Moment {
    let (local, ms) = smooth_platform::util::local_exact();
    let t = Moment::new(local, ms);
    #[cfg(test)]
    let t = t.plus(SHIFT.get());
    t
}
#[cfg(test)]
thread_local! {
    /// Films choose what time it is.
    static SHIFT: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}
/// For everything that is alive in a film it is so many seconds after midnight now.
#[cfg(test)]
pub fn pretend(time: f64) {
    let (local, ms) = smooth_platform::util::local_exact();
    SHIFT.set(time - (local.rem_euclid(86400) as f64 + ms as f64 / 1000.0));
}
/// Where a number has to be on its way around so that it only ever says whole seconds: the hand of a minute goes on every
/// second, the one of an hour or a day with it every minute.
fn steps(from: f32, round: f32, mut key: impl FnMut(f32, f32) -> Result<()>) -> Result<()> {
    let step = round / 60.0;
    let (first, into) = ((from / step).floor() * step, from.rem_euclid(step));
    const HAIR: f32 = 1e-5;
    key(0.0, first)?;
    for i in 1..=60 {
        let at = (i as f32 * step - into) / round;
        if at < 1.0 - 2.0 * HAIR && at > HAIR {
            key(at, first + (i - 1) as f32 * step)?;
            key(at + HAIR, first + i as f32 * step)?;
        }
    }
    if into <= HAIR * round {
        // It began on a step, so the last one ends with the round.
        key(1.0 - HAIR, first + round - step)?;
    }
    key(1.0, first + round)
}

struct Live {
    is: Clock,
    pal: Palette,
    h24: bool,
    slide: Slide,
    /// Holds all of the face, and is larger or smaller for a moment when it gets another size.
    body: ContainerVisual,
    layers: Vec<Layer>,
    time: Time,
}
#[derive(Default)]
pub struct Clocks(Option<Live>);
impl Clocks {
    pub fn is_there(&self) -> bool {
        self.0.is_some()
    }
    /// The pointer is there on the page, or no longer on it.
    pub fn point(&mut self, motion: &smooth_motion::Motion, p: Option<(f32, f32)>, now: Instant) -> Result<()> {
        let Some(l) = self.0.as_mut().filter(|l| l.is.face == Face::Course) else { return Ok(()) };
        // In the settings it is only looked at.
        let p = p.filter(|_| l.is.zoom == 1.0);
        let at = p.and_then(|(x, y)| course::pointed(rect(0.0, 0.0, l.is.r.w, l.is.r.h), x - l.is.r.x, y - l.is.r.y));
        l.time.point(at, motion.follow(), now)
    }
    /// Bring it to what the page says now. The rest is as with `Faces::update`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, is: Option<&Clock>, by: (f32, f32), on: Option<Spring>, now: Instant, first: bool, gone: &mut Gone) -> Result<()> {
        let k = cx.scale;
        let Some(is) = is else {
            let Some(l) = self.0.take() else { return Ok(()) };
            let time = cx.motion.content_out();
            l.slide.ride(l.slide.target(), by, on, now)?;
            fade(&l.slide.visual, None, 0.0, time, Duration::ZERO)?;
            gone.push((host.clone(), l.slide.visual.cast()?, now + time + LATE));
            return Ok(());
        };
        let (r, still) = (px(is.r, k), cx.motion.follow().is_none());
        let t = time_of_day();
        // Another face is another clock.
        let mut from = 0.0;
        if let Some(l) = self.0.take_if(|l| l.is.face != is.face) {
            // They lie in a row, and one goes from the one to the other.
            let place = |f: Face| Face::ALL.iter().position(|o| *o == f);
            // Where there are others beside it, it comes in its place.
            from = if is.corner > 0.0 {
                0.0
            } else if place(is.face) > place(l.is.face) {
                STEP * k
            } else {
                -STEP * k
            };
            l.slide.ride((r.x - from, r.y), by, on, now)?;
            fade(&l.slide.visual, None, 0.0, cx.motion.content_out(), Duration::ZERO)?;
            gone.push((host.clone(), l.slide.visual.cast()?, now + cx.motion.content_out() + LATE));
        }
        let Some(l) = &mut self.0 else {
            let mut time = Time::new(&cx.gfx.compositor)?;
            time.run(t, now, still)?;
            let behind = (of(is.face).behind)(&is.says, t).map(|s| -s);
            time.swing(behind, cx.motion.pour(), now)?;
            let slide = Slide::new(cx.gfx)?;
            if is.corner > 0.0 {
                let shape = cx.gfx.compositor.CreateRoundedRectangleGeometry()?;
                shape.SetSize(Vector2 { X: r.w, Y: r.h })?;
                shape.SetCornerRadius(Vector2 { X: is.corner * k, Y: is.corner * k })?;
                slide.visual.SetClip(&cx.gfx.compositor.CreateGeometricClipWithGeometry(&shape)?)?;
            }
            let (body, layers) = build(cx, is, &time)?;
            slide.visual.Children()?.InsertAtTop(&body)?;
            host.Children()?.InsertAtTop(&slide.visual)?;
            slide.go(r.x + from, r.y, None, now)?;
            slide.go(r.x, r.y, on, now)?;
            if !first {
                fade(&slide.visual, Some(0.0), 1.0, cx.motion.content_in(), Duration::ZERO)?;
            }
            self.0 = Some(Live { is: is.clone(), pal: cx.st.pal, h24: cx.st.h24(), slide, body, layers, time });
            return Ok(());
        };
        l.slide.ride((r.x, r.y), by, on, now)?;
        // It is set right only if it is wrong: whoever starts again would begin at the next picture of the screen, and that is a
        // jump too. Once in a while it is wrong in any case, by less than anybody sees: nobody knows the pace so exactly.
        let off = l.time.at(now).to(t);
        let wrong = off.abs() > SLACK || l.is.set != is.set || l.time.still != still;
        if wrong || now.saturating_duration_since(l.time.since) > AGAIN {
            l.time.run(t, now, still)?;
        }
        if wrong {
            let seen: [f32; 3] = std::array::from_fn(|i| l.time.off[i].value(now) - off as f32);
            // A hand goes the shorter way too, and not once around for every hour.
            let near = |v: f32, round: f32| (v + round / 2.0).rem_euclid(round) - round / 2.0;
            l.time.swing([near(seen[0], 60.0), near(seen[1], 3600.0), near(seen[2], 43200.0)], cx.motion.pour(), now)?;
        }
        let sized = (l.is.r.w, l.is.r.h) != (is.r.w, is.r.h);
        let other = l.pal != cx.st.pal || l.h24 != cx.st.h24() || l.is.says != is.says;
        if sized || other || l.layers.iter().any(Layer::stale) {
            let (body, layers) = build(cx, is, &l.time)?;
            l.slide.visual.Children()?.InsertAtTop(&body)?;
            if sized {
                // The same picture, only sharper. It goes on from the size it had.
                scale(&body, Some(l.is.r.w / is.r.w), 1.0, on, Duration::ZERO)?;
                l.slide.visual.Children()?.Remove(&l.body)?;
            } else {
                let time = cx.motion.turn();
                fade(&body, Some(0.0), 1.0, time, Duration::ZERO)?;
                gone.push((l.slide.visual.clone(), l.body.cast()?, now + time + LATE));
            }
            (l.body, l.layers) = (body, layers);
        }
        (l.is, l.pal, l.h24) = (is.clone(), cx.st.pal, cx.st.h24());
        Ok(())
    }
}
fn build(cx: &Cx, is: &Clock, time: &Time) -> Result<(ContainerVisual, Vec<Layer>)> {
    let host = cx.gfx.compositor.CreateContainerVisual()?;
    let r = px(is.r, cx.scale);
    host.SetSize(Vector2 { X: r.w, Y: r.h })?;
    let look = Look::new(&cx.st.pal, &is.says, cx.st.h24(), false);
    let mut kit = Kit { cx, look: &look, w: is.r.w / is.zoom, h: is.r.h / is.zoom, zoom: is.zoom, host, time: time.props.clone(), layers: vec![] };
    (of(is.face).build)(&mut kit)?;
    Ok((kit.host, kit.layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn without_movement_it_ticks_and_never_glides() {
        let keys = |from: f32, round: f32| {
            let mut v = vec![];
            steps(from, round, |at, x| {
                v.push((at, x));
                Ok(())
            })
            .unwrap();
            v
        };
        for (from, round) in [(0.0, 60.0), (37.25, 60.0), (59.999, 60.0), (12.0, 60.0), (3599.5, 3600.0), (86399.0, 86400.0)] {
            let (v, step) = (keys(from, round), round / 60.0);
            assert_eq!((v[0].0, v.last().unwrap().0), (0.0, 1.0));
            assert!(v.windows(2).all(|w| w[1].0 > w[0].0 && w[1].1 >= w[0].1), "{from} of {round}");
            // At any time it says the step that has begun.
            for i in 0..600 {
                let at = (i as f32 + 0.37) / 600.0;
                let n = v.partition_point(|k| k.0 <= at);
                let (a, b) = (v[n - 1], v[n]);
                let x = a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0);
                let real = from + at * round;
                assert!((x - (real / step).floor() * step).abs() < step * 0.05, "{from} of {round}: {x} at {real}");
            }
        }
    }
}
