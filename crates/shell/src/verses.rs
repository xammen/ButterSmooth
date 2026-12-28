//! The words of a song in the panel, going by. Every line is a small layer of its own, painted once: which one is sung,
//! how large and how bright each is and where it stands is all a matter of the compositor. Two pictures of a line lie on
//! each other, one for the small size and one for the large, so the letters are sharp in both.
//!
//! The page itself jumps to where it goes, and every line sets out from where it was and comes after it on a spring of its
//! own (`Motion::verse`): those further down a little later.
use crate::flow::Flow;
use crate::lyrics::{Plan, AIR, LARGE, SMALL, WEIGHT};
use crate::surface::Cx;
use crate::ui::Ui;
use smooth_compose::glass::{fade, fade_along, put, scale, span, steer};
use smooth_compose::pieces::Veil;
use smooth_compose::{Align, Layer, TextStyle};
use smooth_core::rect;
use smooth_motion::{Animated, Spring, SOFT};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// How soft the edges of the view are, where lines come and go.
const EDGE: f32 = 54.0;
/// Lines are there before they can be seen, so far beyond the view.
const BEFORE: f32 = 220.0;
/// Further than this nobody follows a line with the eyes: there the old ones go out and the new ones come up.
const FAR: f32 = 1.1;
/// The points that stand for a break, and how far they are from each other.
const DOT: f32 = 9.0;
const NEXT: f32 = 18.0;

struct Row {
    host: ContainerVisual,
    /// What gets larger and smaller, around the left end of the line.
    size: ContainerVisual,
    small: Option<Layer>,
    large: Option<Layer>,
    dots: Vec<Layer>,
    /// Where it stands on the page, and how far it still is from there.
    y: f32,
    way: Animated,
    light: f32,
    sung: bool,
}

pub struct Verses {
    turn: u64,
    plan: Rc<Plan>,
    root: ContainerVisual,
    veil: Veil,
    rows: BTreeMap<usize, Row>,
    pointed: Option<usize>,
    /// How far the page is scrolled.
    scroll: f32,
    /// What the points of the break were told last: which, whether the song goes on, and when it began by the clock.
    told: Option<(usize, bool, f64)>,
}

impl Verses {
    /// They lie on `scroller`, in the view `clip`, and are there when `wait` is over.
    pub fn new(cx: &Cx, clip: &ContainerVisual, scroller: &ContainerVisual, plan: Rc<Plan>, scroll: f32, wait: Option<Duration>) -> Result<Verses> {
        let root = cx.gfx.compositor.CreateContainerVisual()?;
        scroller.Children()?.InsertAtTop(&root)?;
        let veil = Veil::new(cx.gfx, clip, scroller, EDGE * cx.scale)?;
        veil.total(plan.total * cx.scale)?;
        let mut v = Verses { turn: cx.st.lyrics.turn, plan, root, veil, rows: BTreeMap::new(), pointed: None, scroll, told: None };
        v.fill(cx, scroll)?;
        v.light(cx, true)?;
        if let Some(wait) = wait {
            fade_along(&v.root, Some(0.0), 1.0, cx.motion.soft(), wait, SOFT)?;
        }
        Ok(v)
    }
    /// Whether these are the ones to be shown, in this place.
    pub fn are(&self, turn: u64, plan: &Rc<Plan>) -> bool {
        self.turn == turn && Rc::ptr_eq(&self.plan, plan)
    }
    /// They make room for others, and stay where they are to the eye while the page under them goes `by` so much.
    pub fn leave(self, cx: &Cx, flow: &mut Flow, scroller: &ContainerVisual, by: (f32, f32), time: Duration) -> Result<()> {
        if by != (0.0, 0.0) {
            self.root.SetOffset(Vector3 { X: by.0, Y: 0.0, Z: 0.0 })?;
            self.rows.values().try_for_each(|r| put(&r.host, h!("Offset.Y"), r.y + r.way.at(cx.now).0 + by.1))?;
        }
        flow.dismiss_with(self.root.cast()?, scroller, time, self.veil)
    }

    fn seen(&self, scroll: f32) -> RangeInclusive<usize> {
        let rows = &self.plan.rows;
        let from = rows.partition_point(|r| r.0 + r.1 < scroll - BEFORE);
        let to = rows.partition_point(|r| r.0 < scroll + self.plan.view + BEFORE);
        from..=to.saturating_sub(1)
    }
    /// Make the lines that are wanted there. A new one is as far from its place as the one beside it.
    fn fill(&mut self, cx: &Cx, scroll: f32) -> Result<()> {
        for i in self.seen(scroll) {
            if self.rows.contains_key(&i) || i >= self.plan.rows.len() {
                continue;
            }
            let beside = self.rows.range(..i).next_back().or_else(|| self.rows.range(i..).next()).map(|r| r.1.way);
            let mut r = self.row(cx, i)?;
            if let Some(w) = beside {
                r.way = w;
            }
            self.root.Children()?.InsertAtTop(&r.host)?;
            self.rows.insert(i, r);
        }
        Ok(())
    }
    fn row(&self, cx: &Cx, i: usize) -> Result<Row> {
        let (k, c) = (cx.scale, &cx.gfx.compositor);
        let (y, h) = self.plan.rows[i];
        let (y, w) = ((y * k).round(), self.plan.w);
        let (host, size) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        host.SetOffset(Vector3 { X: 0.0, Y: y, Z: 0.0 })?;
        // The small letters lie on whole pixels when it is small, and the large ones when it is large.
        let less = 1.0 - SMALL;
        let middle = (h * k / 2.0 * less).round() / less;
        size.SetCenterPoint(Vector3 { X: 0.0, Y: middle, Z: 0.0 })?;
        size.SetScale(Vector3 { X: SMALL, Y: SMALL, Z: 1.0 })?;
        host.Children()?.InsertAtTop(&size)?;
        let mut row = Row { host, size, small: None, large: None, dots: vec![], y, way: Animated::new(0.0), light: -1.0, sung: false };
        let on: Visual = row.host.cast()?;
        if cx.st.lyrics.verses[i].is_break() {
            for n in 0..3 {
                let l = cx.gfx.layer()?;
                l.paint(DOT, DOT, k, |p| p.circle(DOT / 2.0, DOT / 2.0, DOT / 2.0, cx.st.pal.text))?;
                let top = ((h - DOT) / 2.0 * k).round();
                l.visual.SetOffset(Vector3 { X: ((1.0 + NEXT * n as f32) * k).round(), Y: top, Z: 0.0 })?;
                l.visual.SetOpacity(DIM)?;
                self.veil.over_on(&l, top, &on)?;
                row.host.Children()?.InsertAtTop(&l.visual)?;
                row.dots.push(l);
            }
            return Ok(row);
        }
        let l = self.letters(cx, i, w, h, k * SMALL)?;
        l.visual.SetScale(Vector3 { X: 1.0 / SMALL, Y: 1.0 / SMALL, Z: 1.0 })?;
        self.veil.over_on(&l, (middle * less).round(), &on)?;
        row.size.Children()?.InsertAtTop(&l.visual)?;
        row.small = Some(l);
        Ok(row)
    }
    fn letters(&self, cx: &Cx, i: usize, w: f32, h: f32, scale: f32) -> Result<Layer> {
        let l = cx.gfx.layer()?;
        let style = TextStyle { wrap: true, ..Ui::style(LARGE, WEIGHT, cx.st.pal.text, Align::Left) };
        // Broken into rows for exactly the width of the plan, in both sizes alike. A last letter may lean over it.
        l.paint(w + 6.0, h, scale, |p| p.text(&self.plan.texts[i].0, rect(0.0, AIR, self.plan.texts[i].1, h - 2.0 * AIR + 2.0), style))?;
        Ok(l)
    }

    /// The page stands at `scroll` now, `by` pixels further on than before, and the lines come after it. `hand`: somebody
    /// scrolls, and all that is under a finger moves as one.
    pub fn go(&mut self, cx: &Cx, scroll: f32, by: f32, hand: Option<Option<Spring>>) -> Result<()> {
        let now = cx.now;
        let before = self.seen(self.scroll);
        self.scroll = scroll;
        if by.abs() > self.plan.view * cx.scale * FAR && hand.is_none() {
            return self.leap(cx, scroll, by);
        }
        // Those that nobody could see any more, wherever they are on their way.
        let seen = self.seen(scroll);
        let kids = self.root.Children()?;
        self.rows.retain(|i, r| {
            let stay = seen.contains(i) || before.contains(i) || !r.way.settled(now);
            if !stay {
                let _ = kids.Remove(&r.host);
            }
            stay
        });
        self.fill(cx, scroll)?;
        let near = cx.st.lyrics.near();
        for (i, r) in &mut self.rows {
            let on = match hand {
                Some(on) => on,
                // Back up they would run into each other.
                None if by < 0.0 => cx.motion.verse(0.0),
                None => cx.motion.verse(*i as f32 - near as f32),
            };
            let (x, speed) = r.way.at(now);
            r.way = Animated::launch(now, x + by, speed, 0.0, on);
            r.place(now)?;
        }
        Ok(())
    }
    /// Somewhere else in the song: what was there goes out where it stands, and what is there now comes up in its place.
    fn leap(&mut self, cx: &Cx, scroll: f32, by: f32) -> Result<()> {
        let (now, out) = (cx.now, cx.motion.content_out());
        let kids = self.root.Children()?;
        for (_, r) in std::mem::take(&mut self.rows) {
            kids.Remove(&r.host)?;
        }
        self.fill(cx, scroll)?;
        self.light(cx, true)?;
        let from = (30.0 * cx.scale).round() * by.signum();
        for r in self.rows.values_mut() {
            r.way = Animated::launch(now, if cx.motion.reduced { 0.0 } else { from }, 0.0, 0.0, cx.motion.verse(0.0));
            r.place(now)?;
        }
        fade_along(&self.root, Some(0.0), 1.0, cx.motion.soft(), out / 4, SOFT)
    }

    /// Give every line the light it has now. `still`: they were not there before.
    pub fn light(&mut self, cx: &Cx, still: bool) -> Result<()> {
        let l = &cx.st.lyrics;
        let near = l.near() as i32;
        let time = if still { Duration::ZERO } else { cx.motion.soft() };
        let on = if still { None } else { cx.motion.line() };
        for i in self.rows.keys().copied().collect::<Vec<_>>() {
            let sung = l.at == Some(i);
            let far = i as i32 - near;
            let light = l.light(i, self.pointed == Some(i), cx.st.pal.dark);
            // The next one is painted before it is wanted.
            let large = (sung || far == 1) && !l.verses[i].is_break() && self.rows[&i].large.is_none();
            let layer = if large { Some(self.letters(cx, i, self.plan.w, self.plan.rows[i].1, cx.scale)?) } else { None };
            let r = self.rows.get_mut(&i).unwrap();
            if let Some(layer) = layer {
                layer.visual.SetOpacity(0.0)?;
                self.veil.over_on(&layer, 0.0, &r.host.cast()?)?;
                r.size.Children()?.InsertAtTop(&layer.visual)?;
                r.large = Some(layer);
            }
            // One that has just been made has nothing to change from.
            let (time, on) = if r.light < 0.0 { (Duration::ZERO, None) } else { (time, on) };
            if r.light != light {
                r.light = light;
                fade_along(&r.host, None, light, time, Duration::ZERO, SOFT)?;
            }
            if r.sung != sung {
                r.sung = sung;
                r.grow(sung, on, time)?;
            }
        }
        self.points(cx)
    }
    /// The points of a break light up one after the other, each for a third of it.
    fn points(&mut self, cx: &Cx) -> Result<()> {
        let l = &cx.st.lyrics;
        let (Some(i), Some(t)) = (l.at.filter(|i| l.verses[*i].is_break()), &cx.st.track) else {
            if let Some(r) = self.told.take().and_then(|t| self.rows.get(&t.0)) {
                r.dots.iter().try_for_each(|d| fade(&d.visual, None, DIM, cx.motion.soft(), Duration::ZERO))?;
            }
            return Ok(());
        };
        let (v, now) = (&l.verses[i], l.now(t));
        let began = now - count(cx) * t.rate;
        if self.told.is_some_and(|(n, on, b)| n == i && on == t.playing && (!on || (b - began).abs() < 0.2)) {
            return Ok(());
        }
        let Some(r) = self.rows.get(&i) else { return Ok(()) };
        self.told = Some((i, t.playing, began));
        let third = (v.end - v.at) / r.dots.len() as f64;
        for (n, d) in r.dots.iter().enumerate() {
            let done = ((now - v.at - third * n as f64) / third) as f32;
            let light = DIM + (1.0 - DIM) * done.clamp(0.0, 1.0);
            if !t.playing || done >= 1.0 {
                fade(&d.visual, None, light, cx.motion.soft(), Duration::ZERO)?;
                continue;
            }
            let (wait, time) = ((-done).max(0.0) as f64 * third / t.rate, (1.0 - done.max(0.0)) as f64 * third / t.rate);
            fill(&d.visual, light, Duration::from_secs_f64(time), Duration::from_secs_f64(wait))?;
        }
        Ok(())
    }
    pub fn point(&mut self, cx: &Cx, on: Option<usize>) -> Result<()> {
        if std::mem::replace(&mut self.pointed, on) == on {
            return Ok(());
        }
        self.light(cx, false)
    }
}
/// How much light a point has before its time.
const DIM: f32 = 0.3;

/// Seconds since the program began to count, to compare two moments.
fn count(cx: &Cx) -> f64 {
    static FIRST: OnceLock<Instant> = OnceLock::new();
    cx.now.saturating_duration_since(*FIRST.get_or_init(|| cx.now)).as_secs_f64()
}
/// Evenly, for as long as it takes.
fn fill(v: &SpriteVisual, from: f32, time: Duration, wait: Duration) -> Result<()> {
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, from)?;
    a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &c.CreateLinearEasingFunction()?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    a.SetDelayTime(span(wait))?;
    a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    v.StartAnimation(h!("Opacity"), &a)
}

impl Row {
    fn place(&self, now: Instant) -> Result<()> {
        let (from, speed) = self.way.start();
        if self.way.settled(now) {
            return put(&self.host, h!("Offset.Y"), self.y);
        }
        steer(&self.host, h!("Offset.Y"), &Animated::launch(now, self.y + from, speed, self.y, Some(self.way.spring)), now)
    }
    /// It is sung now, or no longer.
    fn grow(&self, on: bool, spring: Option<Spring>, time: Duration) -> Result<()> {
        let Some((small, large)) = self.small.as_ref().zip(self.large.as_ref()) else { return Ok(()) };
        scale(&self.size, None, if on { 1.0 } else { SMALL }, spring, Duration::ZERO)?;
        // The one that comes is there before the other goes, or the line would grow pale in between.
        let (comes, goes) = if on { (large, small) } else { (small, large) };
        fade(&comes.visual, None, 1.0, time / 2, Duration::ZERO)?;
        fade(&goes.visual, None, 0.0, time / 2, time / 2)
    }
}
