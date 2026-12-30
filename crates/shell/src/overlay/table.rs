// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The welcome on this screen: the bar grows a panel in its middle, in which the page lies (`views/welcome`), and the block of butter
//! stands on the edge of that. Panel and bar are one body: it is grown as the list of downloads is (`arrivals.rs`), and both go with
//! one spring. When the colours change, the panel that was there is cut away from above, and butter that runs down hides the cut; then
//! it goes along the bar to both sides. Beside the body nothing is covered, and a click goes to whatever is there.
use super::actor::{Actor, Pose, Stand};
use super::air::Air;
use super::arrivals::{beyond, Fan};
use super::*;
use crate::logo;
use crate::views::welcome::{self, Body, ROUND};
use smooth_compose::flip::Flip;
use smooth_compose::table::{place, run};
use smooth_core::butter::{actor::Cast, Grid};
use smooth_core::crumbs::{self, Dice, Ground};
use smooth_core::table::{self, ABOVE, BELOW, CUT, THICK};
use smooth_core::theme;
use smooth_core::tour::Moment;
use std::collections::VecDeque;

/// How long the butter takes from the upper end of the panel to the lower one, in milliseconds.
const POURS: u16 = 620;
/// How thick it is, how many units a pixel of it is, and how many pictures there are of it on its way.
const BAND: f32 = 64.0;
const CELL: f32 = 2.6;
const PICTURES: usize = 12;
/// How many milliseconds it takes for a unit along the bar.
const ALONG: f32 = 0.42;
/// The panel goes on so far under the edge of the bar, where nobody sees it.
const SKIRT: f32 = 40.0;
/// With islands it is an island too, and stands so far away from them.
pub(super) const APART: f32 = 8.0;
/// How long something falls onto the bar, and how high it jumps first.
const FALLS: u16 = 400;
const HOPS: f32 = 30.0;
/// How long the bar gives way under what lands on it, how far, and how fast that goes along it, in milliseconds for a unit.
const DIPS: u16 = 300;
const DEEP: f32 = 9.0;
const RIPPLE: f32 = 0.42;

/// How long nobody has to do anything until the block falls asleep, and how near the pointer has to be for it to lean over.
const SLEEPY: Duration = Duration::from_secs(9);
const NEAR: f32 = 330.0;
/// How long the chosen clock falls into the bar, and how large it is by then.
const SINKS: u16 = 430;
const SUNK: f32 = 0.14;
/// When it has passed what is written on the next step, which does not come before that.
const PASSED: u16 = 290;

/// When the butter has reached the bar, which then gets its new colours. It is at the bar first where that is at the top.
pub fn reaches(st: &State) -> u16 {
    if st.cfg.bar.edge == Edge::Top {
        0
    } else {
        540
    }
}

/// A panel and what is on it.
struct World {
    fan: Fan,
    page: Box<Surface>,
    look: smooth_core::color::Palette,
    until: Option<Instant>,
    /// It is on its way back into the bar.
    shuts: bool,
}
/// What is still seen for a moment, and has to be kept for as long.
#[allow(dead_code)]
enum Kept {
    Layer(Layer),
    Flip(Flip),
    Actor(Box<Actor>),
    Wash(Box<([Flip; 2], Glass)>),
}
pub struct Table {
    now: Option<World>,
    /// Those that are being poured over or have shut. The one that has gone last lies above the others.
    pasts: Vec<World>,
    /// The same shape once more, for what lies on every page: the blocks of the themes, and the butter.
    skin: Option<Glass>,
    /// Above the bar.
    over: ContainerVisual,
    actor: Option<Actor>,
    blocks: Vec<Actor>,
    /// What is still to be painted of them, one in each turn, and what for: their ground, the wallpaper, and how things move.
    due: VecDeque<Due>,
    due_for: (Color, Option<Rc<Bitmap>>, Motion),
    /// When they began to come.
    shows: Instant,
    gone: Vec<(Visual, Instant, Kept)>,
    at: Option<Moment>,
    /// The block is on its way back into Start, and is that from then on.
    home: Option<Instant>,
    /// All of the bar, and the panel, as they were the last time.
    bar: Rect,
    /// What lies on the bar and has not been tried in the colours that are on their way.
    untried: Vec<Island>,
    panel: Option<Rect>,
    /// How often there was butter: it never runs down in the same way.
    seed: f32,
    /// What flies: behind the bar and the panel, so that it never lies on anything that is read, or within the panel and below its words.
    air: Option<Air>,
    behind: ContainerVisual,
    within: ContainerVisual,
    dice: Dice,
    /// The paper that was torn off, rolled up beside the block.
    ball: Option<(Layer, Stand)>,
    /// The popper has gone off, and where the music comes from.
    was: (bool, Option<u8>),
    /// Since when nobody has done anything, whether the block sleeps, and whether anything may move at all.
    rest: Instant,
    sleeps: bool,
    still: bool,
    /// It was gone through to the end.
    cheers: bool,
}
/// A block of a theme that is not there yet, or whose paper has to fit another ground.
enum Due {
    Stands(&'static str, Stand, Pose, Duration),
    Wears(usize),
}
/// The block is about to come down.
struct Landing {
    at: Stand,
    much: f32,
    after: Duration,
    first: bool,
    /// And loses its paper by that.
    rips: bool,
}

/// What the welcome needs and takes a while to make: the drawings of the block in all the sizes it is seen in, and what flies.
#[derive(Default)]
pub(super) struct Warm {
    casts: Vec<Rc<Cast>>,
    air: Option<Air>,
}
impl Table {
    pub fn page(&self) -> Option<&Surface> {
        self.now.as_ref().map(|w| &*w.page)
    }
    pub fn page_mut(&mut self) -> Option<&mut Box<Surface>> {
        self.now.as_mut().map(|w| &mut w.page)
    }
}
/// It goes on where another copy has just stopped, with the same panel and the same block.
fn takes_over(st: &State) -> bool {
    st.tour.is_some_and(|t| t.fresh && !t.opened && t.at == Moment::Install) && !st.adrift
}
/// Where the lower edge of the butter is at `t`, 0 to 1, on something `high` pixels high. `u`: pixels for a unit of its drawing.
fn front(t: f32, high: f32, u: f32) -> f32 {
    // The drops are not that long yet when it sets out.
    let (a, b) = (-BELOW * u * 0.45, high + (THICK + ABOVE) * u);
    a + (b - a) * t.powf(1.16)
}
/// The butter on its way, one picture beside the other. `cell`: how many units of the drawing a pixel of it is.
fn pictures(wide: usize, count: usize, cell: f32, seed: f32) -> Vec<Grid> {
    let e = table::edge(wide, cell, seed);
    let high = ((ABOVE + THICK + BELOW) / cell).ceil() as usize;
    (0..count)
        .map(|i| {
            // The drops get longer the farther they have come.
            let grown = 0.55 + 0.6 * i as f32 / count.max(2) as f32;
            let mut px = vec![b'.'; wide * high];
            for x in 0..wide {
                let from = ((ABOVE / cell) - e.up[x] * grown).round() as i32;
                let to = ((ABOVE + THICK) / cell + e.low[x] * grown).round() as i32;
                for y in from.max(0)..to.min(high as i32) {
                    px[y as usize * wide + x] = table::cream(x, y, from, to);
                }
            }
            Grid { w: wide as i32, h: high as i32, px }
        })
        .collect()
}

impl Overlay {
    /// How much of the butter, the paper and the rest is in the air here.
    #[cfg(test)]
    pub fn in_the_air(&self) -> usize {
        self.table.as_ref().and_then(|t| t.air.as_ref()).map_or(0, |a| a.count())
    }
    /// The welcome is to be seen here.
    pub fn is_laid(&self) -> bool {
        self.table.as_ref().is_some_and(|t| t.now.is_some())
    }
    /// How the bar goes while it is one with the panel.
    pub(super) fn body_spring(&self, st: &State, motion: Motion) -> Option<Spring> {
        match Body::here(st, self.ctx) {
            Some(_) => motion.body(!self.is_laid()),
            None => motion.bodiless(),
        }
    }
    /// The place of the panel, and whether it is one with the bar. `bar`: all of that.
    fn body(&self, st: &State, bar: Rect) -> Option<(Rect, bool)> {
        let b = Body::here(st, self.ctx)?;
        let top = st.cfg.bar.edge == Edge::Top;
        let edge = match self.dock {
            Some(d) if top => d.bottom(),
            Some(d) => d.y,
            None if top => bar.bottom() + APART,
            None => bar.y - APART,
        };
        Some((rect((self.ctx.w - b.w) / 2.0, if top { edge } else { edge - b.h }, b.w, b.h), self.dock.is_some()))
    }
    /// The glass of it, in pixels: it goes on under the edge of the bar.
    fn hull(&self, r: Rect, joined: bool, top: bool) -> Shape {
        let (r, more) = (px(r, self.scale), if joined { (SKIRT * self.scale).round() } else { 0.0 });
        Shape { rect: rect(r.x, if top { r.y - more } else { r.y }, r.w, r.h + more), radius: ROUND * self.scale }
    }
    /// What of the screen the welcome has beside the bar.
    pub(super) fn body_area(&self, st: &State) -> Option<(i32, i32, i32, i32, i32)> {
        let t = self.table.as_ref().filter(|t| t.now.is_some())?;
        let s = self.hull(t.panel?, self.dock.is_some(), st.cfg.bar.edge == Edge::Top);
        Some((s.rect.x as i32, s.rect.y as i32, s.rect.right() as i32, s.rect.bottom() as i32, s.radius as i32))
    }
    /// The block that stands on the bar while everything else has made room for another window.
    pub fn on_actor(&self, x: f32, y: f32) -> bool {
        self.actor_area().is_some_and(|r| r.contains(x * self.scale, y * self.scale))
    }
    pub(super) fn actor_area(&self) -> Option<Rect> {
        let t = self.table.as_ref().filter(|t| t.now.is_none() && t.home.is_none())?;
        let s = t.actor.as_ref()?.target();
        Some(rect(s.x - s.size / 2.0, s.y - s.size, s.size, s.size))
    }
    #[cfg(test)]
    pub fn table_page(&self) -> Option<&Surface> {
        self.table.as_ref()?.page()
    }
    /// Nothing but the panel and the bar.
    #[cfg(test)]
    pub fn alone_with_the_bar(&self) {
        let t = self.table.as_ref().unwrap();
        [&t.over, &t.behind].into_iter().for_each(|v| v.SetIsVisible(false).unwrap());
    }
    /// Where the block belongs: on the edge of the panel, or in it where that hangs from the bar, or on the bar alone.
    fn stand_of(&self, st: &State, at: Moment, panel: Option<Rect>, bar: Rect) -> Stand {
        let (k, top) = (self.scale, st.cfg.bar.edge == Edge::Top);
        let z = Body::here(st, self.ctx).map_or(1.0, |b| b.z) * k;
        let Some(r) = panel.map(|r| px(r, k)) else {
            let (bar, q) = (px(bar, k), 44.0 * k);
            return Stand { x: (bar.x + 6.0 * k + q / 2.0).max(q / 2.0), y: if top { bar.bottom() + q + 8.0 * k } else { bar.y + 3.0 * k }, size: q };
        };
        let mid = |size: f32| Stand { x: r.cx(), y: if top { r.bottom() - 62.0 * z } else { r.y + size * z / 20.0 }, size: size * z };
        match at {
            Moment::Install => mid(116.0),
            Moment::Ready if !top => mid(88.0),
            _ if top => Stand { x: r.x + 36.0 * z, y: r.bottom() - 12.0 * z, size: 42.0 * z },
            _ => Stand { x: r.x + 48.0 * z, y: r.y + 4.0 * z, size: 58.0 * z },
        }
    }
    /// The mark of Start, in pixels.
    fn slot(&self) -> Option<Stand> {
        let (i, s) = self.bar.iter().map(|b| (b.0, &b.1)).find(|(_, s)| s.page.out.sprites.iter().any(|x| x.key == START))?;
        self.shows(i).then_some(())?;
        let r = s.page.out.sprites.iter().find(|x| x.key == START)?.r.offset(s.rect.x, s.rect.y);
        let r = px(r, self.scale);
        Some(Stand { x: r.cx(), y: r.bottom(), size: r.w })
    }
    /// The mark of Start is out and about.
    fn home(&self, on: bool) {
        for v in self.bar.iter().filter_map(|b| b.1.page.mascot()) {
            let _ = v.SetOpacity(on as u8 as f32);
        }
    }
    /// Make one of the things the welcome needs before it comes, so that nothing has to wait for them then. Says whether there is more.
    pub fn warms(&mut self, st: &State) -> bool {
        let sizes = [(Moment::Install, 116.0), (Moment::Ready, 88.0), (Moment::Style, if st.cfg.bar.edge == Edge::Top { 42.0 } else { 58.0 })];
        let n = self.warm.casts.len();
        if let Some((m, size)) = sizes.get(n) {
            let z = Body::of(st, self.ctx, *m).z;
            self.warm.casts.push(super::actor::drawn(Actor::fit(size * z * self.scale).0, false));
            return true;
        }
        if n == sizes.len() {
            let z = Body::of(st, self.ctx, Moment::Style).z;
            self.warm.casts.push(super::actor::drawn(Actor::fit((42.0 * z * self.scale).round()).0, true));
            return true;
        }
        if self.warm.air.is_none() && self.table.is_none() {
            self.warm.air = Air::new(&self.gfx, st.pal.accent).ok();
        }
        false
    }
    /// Bring the welcome in line with the state. `bar`: all of the bar.
    pub(super) fn set_table(&mut self, st: &State, motion: Motion, bar: Rect, dirty: u32) -> Result<()> {
        let tour = st.tour.filter(|_| st.main == self.m.id);
        if self.side == Side::Gone && self.table.is_some() {
            // Something has all of the screen, and it at once.
            self.home(true);
            self.clear_table();
        }
        if self.table.is_none() {
            if tour.is_none() || self.side == Side::Gone {
                return Ok(());
            }
            let over = self.gfx.compositor.CreateContainerVisual()?;
            let (behind, within) = (self.gfx.compositor.CreateContainerVisual()?, self.gfx.compositor.CreateContainerVisual()?);
            let kids = self.panels.Parent()?.Children()?;
            kids.InsertBelow(&over, &self.panels)?;
            kids.InsertBelow(&behind, &self.slab)?;
            let was = tour.map_or((false, None), |t| (t.fired, t.source));
            self.table = Some(Table {
                now: None,
                pasts: vec![],
                skin: None,
                over,
                actor: None,
                blocks: vec![],
                due: VecDeque::new(),
                due_for: (st.pal.solid, None, motion),
                shows: Instant::now(),
                gone: vec![],
                at: None,
                home: None,
                bar,
                untried: vec![],
                panel: None,
                seed: 0.0,
                air: self.warm.air.take(),
                behind,
                within,
                dice: Dice(crate::util::now() as u64),
                ball: None,
                was,
                rest: Instant::now(),
                sleeps: false,
                still: motion.reduced,
                cheers: false,
            });
        }
        let mut t = self.table.take().unwrap();
        t.bar = bar;
        let done = self.lay_table(&mut t, st, motion, tour, bar, dirty);
        self.table = Some(t);
        done
    }
    /// Only that, and nothing of the bar.
    pub fn pours_over(&mut self, st: &State, motion: Motion, dirty: u32) -> Result<()> {
        let shown: Vec<Island> = self.bar.iter().map(|b| b.0).filter(|i| self.shows(*i)).collect();
        let bar = self.table.as_mut().map(|t| {
            t.untried = shown;
            t.bar
        });
        bar.map_or(Ok(()), |bar| self.set_table(st, motion, bar, dirty))
    }
    /// While the butter runs over the panel: one part of the bar is tried in the new colours, so that none of them holds the others up
    /// when it is there. Says whether there are more.
    pub fn rehearses(&mut self, st: &State, motion: Motion) -> bool {
        let Some(i) = self.table.as_mut().and_then(|t| t.untried.pop()) else { return false };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let _ = self.bar.iter_mut().find(|b| b.0 == i).map(|b| b.1.rehearse(&cx));
        true
    }
    fn lay_table(&mut self, t: &mut Table, st: &State, motion: Motion, tour: Option<Tour>, bar: Rect, dirty: u32) -> Result<()> {
        let (gfx, now) = (self.gfx.clone(), Instant::now());
        let top = st.cfg.bar.edge == Edge::Top;
        let laid = tour.filter(|t| t.stands()).zip(self.body(st, bar));
        // The page.
        let what = laid.map(|l| What::Welcome(l.0.at as u8));
        let moved = laid.is_some_and(|l| t.panel != Some(l.1 .0));
        let before = std::mem::replace(&mut t.panel, laid.map(|l| l.1 .0));
        t.still = motion.reduced;
        let (mut turns, opens) = (false, t.now.is_none());
        match (laid, &what) {
            (Some((_, (r, joined))), Some(what)) => {
                let to = self.hull(r, joined, top);
                let cx = Cx { gfx: &gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now };
                turns = t.now.as_ref().is_some_and(|w| w.look != st.pal);
                if let Some(w) = t.now.as_mut().filter(|_| !turns) {
                    let spring = motion.body(false);
                    if !motion.reduced && (t.at, tour.map(|t| t.at)) == (Some(Moment::Clock), Some(Moment::Widgets)) {
                        w.page.page.holds = motion.frame(PASSED);
                    }
                    w.page.update(&cx, what, r, dirty, spring)?;
                    if moved {
                        // Painting is done by now, and all of it sets out together.
                        let now = Instant::now();
                        w.fan.go(to, spring, now)?;
                        t.skin.as_ref().map_or(Ok(()), |s| s.move_at(to, spring, now))?;
                    }
                } else {
                    self.open(t, &cx, what, r, joined)?;
                }
            }
            _ => self.shut(t, motion)?,
        }
        // What the blocks stand on. While butter runs over it they stay as they are; the bar gets its colours afterwards, and so do they.
        let look = crate::gallery::now(&st.cfg.look);
        let wall = st.wallpaper.clone();
        let ground = if top && laid.is_some() { st.pal.solid } else { Color::BLACK };
        if !turns {
            t.due_for = (st.pal.solid, wall.clone(), motion);
            t.due = (0..t.blocks.len()).map(Due::Wears).collect();
            t.actor.as_mut().map_or(Ok(()), |a| a.wears(ground, None))?;
        }
        // The blocks of the themes.
        if let Some((_, (r, _))) = laid.filter(|l| l.0.at == Moment::Style) {
            let (k, b) = (self.scale, Body::of(st, self.ctx, Moment::Style));
            if t.blocks.is_empty() && !t.due.iter().any(|d| matches!(d, Due::Stands(..))) {
                t.shows = now;
            }
            t.due.retain(|d| matches!(d, Due::Wears(_)));
            for (i, th) in theme::ALL.iter().enumerate() {
                let q = b.block(i).offset(r.x, r.y);
                let at = Stand { x: q.cx() * k, y: q.bottom() * k, size: q.w * k };
                let Some(a) = t.blocks.get_mut(i) else {
                    let wait = motion.frame(if opens { 180 } else { 110 } + 16 * i as u16);
                    t.due.push_back(Due::Stands(th.id, at, if i == look { Pose::Held } else { Pose::Rest }, wait));
                    continue;
                };
                a.choose(i == look, !motion.reduced)?;
                if a.target() != (Stand { x: at.x.round(), y: at.y.round(), size: a.target().size }) {
                    a.stand(at, wall.as_deref())?;
                }
            }
        } else {
            t.due.clear();
            for a in t.blocks.drain(..) {
                fade(&a.visual, None, 0.0, motion.frame(90), Duration::ZERO)?;
                t.gone.push((a.visual.cast()?, now + motion.frame(100), Kept::Actor(Box::new(a))));
            }
        }
        // The one that leads through it.
        match tour {
            Some(tour) => {
                let to = self.stand_of(st, tour.at, t.panel, bar);
                let steps = t.at != Some(tour.at);
                if steps {
                    (t.rest, t.sleeps) = (now, false);
                }
                if let Some(l) = self.lead(t, st, motion, tour, to, ground)? {
                    self.lands(t, st, motion, l)?;
                }
                if let (Some(Moment::Clock), Moment::Widgets, Some((_, (r, _)))) = (t.at, tour.at, laid) {
                    self.sinks(t, st, motion, r)?;
                }
                self.tells(t, st, motion, tour)?;
                self.rolls(t, st, motion, tour)?;
                t.at = Some(tour.at);
                self.home(false);
            }
            None if t.home.is_none() => {
                let time = motion.frame(560);
                t.home = Some(now);
                if let Some(r) = before.filter(|_| t.cheers) {
                    self.cheer(t, st, motion, r)?;
                }
                self.rolls(t, st, motion, Tour::default())?;
                if let Some(a) = &mut t.actor {
                    a.pose = Pose::Rest;
                    match self.slot().filter(|_| !motion.reduced) {
                        // Where the panel hangs from the bar it would go through all that is on it.
                        Some(to) if !top => {
                            a.fly(to, 150.0 * self.scale, time, true, None)?;
                            // It has another drawing than the mark, or stands beside it, only by a pixel.
                            t.home = Some(now + time + Duration::from_millis(190));
                            self.thud(motion, to.x, 1.1, time);
                        }
                        _ => {
                            fade(&a.visual, None, 0.0, motion.turn(), Duration::ZERO)?;
                            t.home = Some(now + motion.turn());
                        }
                    }
                }
            }
            None => {}
        }
        Ok(())
    }
    /// The block goes where it belongs on this step.
    fn lead(&self, t: &mut Table, st: &State, motion: Motion, tour: Tour, to: Stand, ground: Color) -> Result<Option<Landing>> {
        let lands = |much, after, first, rips| Ok(Some(Landing { at: to, much, after, first, rips }));
        let top = st.cfg.bar.edge == Edge::Top;
        let asks = st.adrift && tour.at == Moment::Install;
        let wraps = asks || takes_over(st);
        let large = matches!(tour.at, Moment::Install | Moment::Ready);
        let Some(a) = &mut t.actor else {
            let over = takes_over(st);
            let from = if over { to } else { self.slot().unwrap_or(to) };
            let mut a = Actor::new(&self.gfx, "butter", ground, from, if wraps { Pose::Wrapped } else { Pose::Rest })?;
            a.stand(from, None)?;
            t.over.Children()?.InsertAtTop(&a.visual)?;
            let mut done = None;
            if over {
                fade(&a.visual, Some(0.0), 1.0, motion.soft(), Duration::ZERO)?;
            } else if motion.reduced {
                a.stand(to, None)?;
                fade(&a.visual, Some(0.0), 1.0, motion.turn(), Duration::ZERO)?;
            } else if top {
                // On its way it would cross what is written in the panel.
                a.stand(to, None)?;
                a.pops(motion.frame(300), motion.frame(220))?;
            } else {
                a.fly(to, self.over_the_edge(from, to, 112.0), motion.frame(560), true, None)?;
                done = lands(1.0, motion.frame(560), true, false)?;
            }
            t.actor = Some(a);
            return Ok(done);
        };
        let unwraps = !wraps && a.pose == Pose::Wrapped;
        a.pose = if wraps { Pose::Wrapped } else { a.pose };
        let near = (a.target().y - to.y).abs() < 1.0 && (a.target().x - to.x).abs() < 1.0;
        let back = t.home.take().is_some();
        if t.at == Some(tour.at) && near && !back && !unwraps {
            return Ok(None);
        }
        if motion.reduced {
            a.pose = if wraps { Pose::Wrapped } else { Pose::Rest };
            a.stand(to, None)?;
            return fade(&a.visual, Some(0.0), 1.0, motion.turn(), Duration::ZERO).map(|_| None);
        }
        if unwraps && tour.at == Moment::Install {
            a.unwraps(to, motion.frame(230))?;
            return lands(1.25, motion.frame(230), false, true);
        }
        // Whoever only tries it goes on without that.
        a.pose = if wraps { Pose::Wrapped } else { Pose::Rest };
        let same = (a.target().size - to.size).abs() < 0.2 * to.size;
        if same && !back && (t.at == Some(tour.at) || top) {
            // It stands on the edge, wherever that goes.
            return a.rides(to, motion.body(false)).map(|_| None);
        }
        if top {
            a.stand(to, None)?;
            return a.pops(motion.frame(90), motion.frame(220)).map(|_| None);
        }
        let time = motion.frame(450);
        a.fly(to, self.over_the_edge(a.target(), to, if large { 80.0 } else { 100.0 }), time, true, None)?;
        lands(0.6, time, false, false)
    }
    /// How high it has to jump to be above the panel by the time it is over that. `least`: in units.
    fn over_the_edge(&self, from: Stand, to: Stand, least: f32) -> f32 {
        (least * self.scale).max((from.y - to.y) * 0.55 + 56.0 * self.scale)
    }
    /// A panel for this page: out of the bar, or in the place of the one that is there.
    fn open(&self, t: &mut Table, cx: &Cx, what: &What, r: Rect, joined: bool) -> Result<()> {
        let (st, motion, k, now) = (cx.st, cx.motion, self.scale, cx.now);
        let (top, over) = (st.cfg.bar.edge == Edge::Top, t.now.is_none() && takes_over(st));
        let to = self.hull(r, joined, top);
        let skirt = if joined { (SKIRT * k).round() } else { 0.0 };
        let anchor = (0.5, if top { 0.0 } else { 1.0 });
        // One that has not quite shut opens again from where it is.
        let old = t.now.take();
        let shuts = t.pasts.iter().position(|w| w.shuts).map(|i| t.pasts.remove(i));
        let from = match (&old, &shuts) {
            (Some(w), _) | (None, Some(w)) => w.fan.lines.shape(now),
            _ if over || motion.reduced || !joined => to,
            _ => {
                // It may not be wider than what it grows out of.
                let bar = self.block.shape(now).rect.w - 2.0 * welcome::ASIDE * k;
                let w = (to.rect.w * 0.7).min(bar).max(4.0 * to.radius).round();
                Shape { rect: rect(to.rect.cx() - w / 2.0, if top { to.rect.y } else { to.rect.bottom() - skirt }, w, skirt), ..to }
            }
        };
        let fan = self.grow(st, self.block.root.cast()?, !joined, (false, false), from, skirt, top)?;
        let mut page = Surface::new(cx, &self.bare, (self.m.w as f32, self.m.h as f32), what, r, anchor)?;
        fan.lines.content.Children()?.InsertAtTop(&page.glass.root)?;
        page.glass.show()?;
        page.fill_in(cx)?;
        let kids = self.shelf.Children()?;
        // What is poured over lies above it for as long.
        kids.InsertAtBottom(&fan.lines.root)?;
        if t.skin.is_none() {
            let skin = Glass::new(cx.gfx, (self.m.w as f32, self.m.h as f32))?;
            skin.style(&self.bare, &st.pal, Duration::ZERO)?;
            skin.set_anchor(anchor.0, anchor.1)?;
            if joined {
                skin.root.SetClip(&beyond(&cx.gfx.compositor, &skin, (-1.0e5, 1.0e5), skirt, top, self.lap())?)?;
            }
            skin.show()?;
            t.skin = Some(skin);
        }
        let skin = t.skin.as_ref().unwrap();
        skin.root.Parent().and_then(|p| p.Children()?.Remove(&skin.root)).ok();
        kids.InsertAtTop(&skin.root)?;
        let begins = Instant::now();
        let (first, spring) = (old.is_none(), motion.body(old.is_none()));
        skin.move_to(from, None)?;
        skin.move_at(to, spring, begins)?;
        fan.go(to, spring, begins)?;
        if let Some(mut w) = shuts {
            w.fan.remove();
            w.until = None;
        }
        let time = if over { Duration::ZERO } else { motion.popover() };
        if let Some(mut w) = old {
            let time = if motion.reduced { motion.turn() } else { motion.frame(POURS) };
            fan.shades(true, time)?;
            self.flood(t, st, motion, &w, to, skirt)?;
            w.until = Some(begins + time);
            t.pasts.push(w);
        } else {
            fan.shades(true, time)?;
        }
        if first {
            let named = self.hands_over(motion)?;
            if over || motion.reduced || !joined {
                // Over the one of the copy before it is the words that change.
                let time = if over { motion.soft() } else { motion.popover().max(motion.turn().mul_f32(0.5)) };
                for v in fan.sheets.iter().map(|s| &s.0.root).chain(&fan.joints).chain([&fan.lines.root]) {
                    fade(v, Some(0.0), 1.0, time, Duration::ZERO)?;
                }
            } else {
                // The name that is in the air must not be seen twice.
                let away = if named {
                    0.0
                } else if top {
                    -12.0
                } else {
                    12.0
                };
                page.glass.uncover((0.0, away * k), spring, motion.frame(70), motion.frame(200), true)?;
            }
        }
        t.now = Some(World { fan, page, look: st.pal, until: None, shuts: false });
        Ok(())
    }
    /// The panel goes back into the bar.
    fn shut(&self, t: &mut Table, motion: Motion) -> Result<()> {
        let Some(mut w) = t.now.take() else { return Ok(()) };
        let (now, all) = (Instant::now(), w.fan.lines.target());
        let (joined, spring) = (!w.fan.cuts.is_empty(), motion.bodiless());
        w.shuts = true;
        if spring.is_none() || !joined {
            let time = motion.popover().max(motion.turn().mul_f32(0.5));
            for v in w.fan.sheets.iter().map(|s| &s.0.root).chain(&w.fan.joints).chain([&w.fan.lines.root]) {
                fade(v, None, 0.0, time, Duration::ZERO)?;
            }
            w.until = Some(now + time);
        } else {
            let (h, wide) = ((SKIRT * self.scale).round(), (all.rect.w * 0.6).round());
            let y = if w.fan.lines.anchor().1 > 0.5 { all.rect.bottom() - h } else { all.rect.y };
            let to = Shape { rect: rect(all.rect.cx() - wide / 2.0, y, wide, h), ..all };
            w.fan.go(to, spring, now)?;
            t.skin.as_ref().map_or(Ok(()), |s| s.move_at(to, spring, now))?;
            w.fan.shades(false, motion.frame(260))?;
            fade(&w.page.glass.root, None, 0.0, motion.frame(120), Duration::ZERO)?;
            w.until = Some(now + w.fan.lines.left(now));
        }
        t.pasts.push(w);
        Ok(())
    }
    /// The panel `w` is poured over, and the next one is there already below it.
    fn flood(&self, t: &mut Table, st: &State, motion: Motion, w: &World, on: Shape, skirt: f32) -> Result<()> {
        // Whoever clicks fast does not have to wait for all of them.
        while t.pasts.len() > 1 {
            t.pasts.remove(0).fan.remove();
        }
        if motion.reduced {
            for v in w.fan.sheets.iter().map(|s| &s.0.root).chain(&w.fan.joints).chain([&w.fan.lines.root]) {
                fade(v, None, 0.0, motion.turn(), Duration::ZERO)?;
            }
            return Ok(());
        }
        let (k, top) = (self.scale, st.cfg.bar.edge == Edge::Top);
        let u = BAND * k / THICK;
        let (y0, high) = (on.rect.y + if top { skirt } else { 0.0 }, on.rect.h - skirt);
        let time = motion.frame(POURS);
        let points = |f: &dyn Fn(f32) -> f32| (0..=20).map(|i| f(y0 + front(i as f32 / 20.0, high, u))).collect::<Vec<_>>();
        let cut = points(&|y| (y - CUT * u).clamp(y0 - 40.0 * k, y0 + high + 40.0 * k));
        let clips = w.fan.sheets.iter().zip(&w.fan.cuts).map(|(s, c)| (&s.0, c)).chain(w.fan.cuts.last().map(|c| (&w.fan.lines, c)));
        for (_, c) in clips {
            run(c, h!("TopInset"), &cut, time, Duration::ZERO)?;
        }
        if w.fan.cuts.is_empty() {
            // An island of its own has no edge to end at, and gets one.
            for g in w.fan.sheets.iter().map(|s| &s.0).chain([&w.fan.lines]) {
                let c = self.gfx.compositor.CreateInsetClipWithInsets(-1.0e5, y0 - 40.0 * k, -1.0e5, -1.0e5)?;
                g.root.SetClip(&c)?;
                run(&c, h!("TopInset"), &cut, time, Duration::ZERO)?;
            }
        }
        for v in &w.fan.joints {
            // They are gone once the butter is there.
            fade(v, None, 0.0, motion.frame(1), motion.frame(if top { 20 } else { reaches(st) }))?;
        }
        t.seed += 1.0;
        let cell = (CELL * k).round().max(1.0);
        let all = pictures((on.rect.w / cell).ceil() as usize, PICTURES, cell / u, t.seed);
        let f = self.butter_of(st, &all, cell)?;
        let turns: Vec<_> = (0..all.len()).map(|i| (time / all.len() as u32, i)).collect();
        f.play(&turns, all.len() - 1)?;
        place(&f.visual, rect(on.rect.x, 0.0, all[0].w as f32, all[0].h as f32))?;
        run(&f.visual, h!("Offset.Y"), &points(&|y| y - (THICK + ABOVE) * u), time, Duration::ZERO)?;
        t.skin.as_ref().unwrap().content.Children()?.InsertAtTop(&f.visual)?;
        t.gone.push((f.visual.cast()?, Instant::now() + time, Kept::Flip(f)));
        Ok(())
    }
    /// Pictures of butter in the colours of the theme that comes, `cell` pixels for each of theirs.
    fn butter_of(&self, st: &State, all: &[Grid], cell: f32) -> Result<Flip> {
        let f = Flip::new(&self.gfx)?;
        let id = theme::ALL[crate::gallery::now(&st.cfg.look)].id;
        f.paint((all[0].w as f32, all[0].h as f32), all.len(), 1.0, |p| logo::cast(p, id, &logo::coat(id, Color::BLACK), None, all, 22))?;
        f.coarse()?;
        f.visual.SetScale(Vector3 { X: cell, Y: cell, Z: 1.0 })?;
        Ok(f)
    }
    /// The butter has come down to the bar, and goes along that to both sides while it takes on its new colours. Says for how long.
    pub(super) fn washes(&mut self, st: &State, motion: Motion) -> Result<Option<Duration>> {
        let Some(bar) = self.dock.filter(|_| self.is_laid() && !motion.reduced) else { return Ok(None) };
        let k = self.scale;
        let (all, screen) = (px(bar, k), self.m.w as f32);
        let r = rect(all.x.max(0.0), all.y, all.right().min(screen) - all.x.max(0.0), all.h);
        let (u, cell) = (BAND * k / THICK, (CELL * k).round().max(1.0));
        let time = motion.frame((r.w / 2.0 / k * ALONG) as u16 + 90);
        let mut t = self.table.take().unwrap();
        let mut make = || -> Result<()> {
            t.seed += 1.0;
            let pics = pictures((r.h / cell).ceil() as usize, 1, cell / u, t.seed);
            let flips = [self.butter_of(st, &pics, cell)?, self.butter_of(st, &pics, cell)?];
            let g = Glass::new(&self.gfx, (screen, self.m.h as f32))?;
            g.style(&self.bare, &st.pal, Duration::ZERO)?;
            g.move_to(Shape { rect: all, radius: self.block.target().radius }, None)?;
            g.show()?;
            for (f, left) in flips.iter().zip([true, false]) {
                f.stand(0)?;
                f.visual.SetRotationAngleInDegrees(if left { 90.0 } else { -90.0 })?;
                let at = |i: i32| front(i as f32 / 20.0, r.w / 2.0, u) - (THICK + ABOVE) * u;
                let points: Vec<f32> = (0..=20).map(|i| if left { r.cx() - at(i) } else { r.cx() + at(i) }).collect();
                place(&f.visual, rect(points[0], if left { r.y } else { r.bottom() }, pics[0].w as f32, pics[0].h as f32))?;
                run(&f.visual, h!("Offset.X"), &points, time, Duration::ZERO)?;
                g.content.Children()?.InsertAtTop(&f.visual)?;
            }
            t.over.Children()?.InsertAtBottom(&g.root)?;
            t.gone.push((g.root.cast()?, Instant::now() + time, Kept::Wash(Box::new((flips, g)))));
            Ok(())
        };
        let done = make();
        self.table = Some(t);
        done.map(|_| Some(time))
    }
    /// What there is to come down on, in units. Where the bar is at the top there is nothing.
    fn ground(&self, st: &State, panel: Option<Rect>) -> Ground {
        if st.cfg.bar.edge == Edge::Top {
            return Ground::default();
        }
        Ground { panel: panel.map(|r| (r.x, r.right(), r.y, ROUND)), bar: self.dock.map(|d| (d.x, d.right(), d.y)) }
    }
    /// These set out. `within`: the panel, and otherwise behind it.
    fn send(&self, t: &mut Table, st: &State, within: bool, all: Vec<crumbs::Flight>, after: Duration) -> Result<()> {
        if t.still || all.is_empty() {
            return Ok(());
        }
        let air = match &mut t.air {
            Some(a) => {
                a.wears(st.pal.accent)?;
                a
            }
            None => t.air.insert(Air::new(&self.gfx, st.pal.accent)?),
        };
        if within {
            // Below everything that is written there.
            let kids = self.shelf.Children()?;
            let _ = t.within.Parent().and_then(|p| p.Children()?.Remove(&t.within));
            kids.InsertAtBottom(&t.within)?;
        }
        air.send(if within { &t.within } else { &t.behind }, all, after, self.scale)
    }
    /// The block has come down.
    fn lands(&self, t: &mut Table, st: &State, motion: Motion, l: Landing) -> Result<()> {
        let (k, top) = (self.scale, st.cfg.bar.edge == Edge::Top);
        let (x, y, size) = (l.at.x / k, l.at.y / k, l.at.size / k);
        let g = self.ground(st, t.panel);
        if !top {
            // It is on the bar only where that is at the bottom.
            self.thud(motion, l.at.x, l.much, l.after);
            let n = if l.first { crumbs::SPLASH } else { crumbs::LANDS };
            let all = crumbs::drops(&mut t.dice, (x, y - 6.0), n, size * 0.42, 0.55 + l.much * 0.35, &g);
            self.send(t, st, false, all, l.after)?;
        }
        if l.rips {
            // The first tear once it stands again, and always from another corner.
            for (i, (dx, dy, side)) in [(30.0, 60.0, 0.6), (-6.0, 50.0, -0.7), (-40.0, 34.0, -1.0)].into_iter().enumerate() {
                let all = crumbs::scraps(&mut t.dice, (x + dx, y - dy), crumbs::SCRAPS[i], side, &g);
                self.send(t, st, top, all, l.after + motion.frame(180 + 165 * i as u16))?;
            }
        }
        Ok(())
    }
    /// What goes with an answer: the popper, and the notes that rise where the music is.
    fn tells(&self, t: &mut Table, st: &State, motion: Motion, tour: Tour) -> Result<()> {
        let was = std::mem::replace(&mut t.was, (tour.fired, tour.source));
        let Some(r) = t.panel else { return Ok(()) };
        let z = Body::of(st, self.ctx, tour.at).z;
        if tour.fired && !was.0 && tour.at == Moment::Extras {
            let g = self.ground(st, t.panel);
            let from = (r.cx() + 130.0 * z, r.y + 84.0 * z);
            let all = crumbs::confetti(&mut t.dice, from, crumbs::POPS, (60.0, -420.0), 150.0, &g);
            self.send(t, st, true, all, Duration::ZERO)?;
        }
        if tour.source.is_some_and(|s| s < 2) && was.1 != tour.source && st.cfg.bar.edge != Edge::Top {
            let widget = self.bar.iter().find(|b| b.0 == Island::Music).filter(|_| self.shows(Island::Music)).map(|b| b.1.rect.cx());
            let x = widget.unwrap_or(r.cx());
            let y = self.ground(st, t.panel).at(x).unwrap_or(r.y);
            let all = crumbs::notes(&mut t.dice, (x, y + 14.0));
            self.send(t, st, false, all, motion.frame(120))?;
        }
        Ok(())
    }
    /// All the paper that came off lies there as a ball until the download has gone where it belongs, and goes with it.
    fn rolls(&self, t: &mut Table, st: &State, motion: Motion, tour: Tour) -> Result<()> {
        let k = self.scale;
        let there = tour.at == Moment::Install && tour.fresh && tour.opened && tour.file == Leftover::There;
        let panel = t.panel.filter(|_| there);
        if let (Some(r), None) = (panel, &t.ball) {
            let z = Body::of(st, self.ctx, tour.at).z;
            let side = 24.0 * (1.8 * k * z).round().max(1.0);
            let top = st.cfg.bar.edge == Edge::Top;
            let y = if top { r.bottom() - 58.0 * z } else { r.y + 3.0 * z };
            let to = Stand { x: ((r.right() - 46.0 * z) * k).round(), y: (y * k).round(), size: side };
            let l = self.gfx.layer()?;
            l.paint(side, side, 1.0, |p| logo::ball(p, p.area(), st.pal.solid))?;
            place(&l.visual, rect(to.x - side / 2.0, to.y - side, side, side))?;
            l.visual.SetCenterPoint(Vector3 { X: side / 2.0, Y: side / 2.0, Z: 0.0 })?;
            if !motion.reduced && t.at.is_some() {
                // Out of the paper that flies.
                let from = t.actor.as_ref().map_or(to, |a| a.target());
                let (wait, time) = (motion.frame(820), motion.frame(430));
                let at = |f: &dyn Fn(f32) -> f32| (0..=20).map(|i| f(i as f32 / 20.0)).collect::<Vec<_>>();
                run(&l.visual, h!("Offset.X"), &at(&|u| from.x + (to.x - from.x) * u - side / 2.0), time, wait)?;
                run(&l.visual, h!("Offset.Y"), &at(&|u| to.y - side - 20.0 * k * (1.0 - u * u) - 84.0 * k * (std::f32::consts::PI * u).sin()), time, wait)?;
                for n in [h!("Scale.X"), h!("Scale.Y")] {
                    run(&l.visual, n, &at(&|u| 0.4 + 0.6 * u), time, wait)?;
                }
                fade(&l.visual, Some(0.0), 1.0, motion.frame(60), wait)?;
            }
            if top { &t.over } else { &t.behind }.Children()?.InsertAtTop(&l.visual)?;
            t.ball = Some((l, to));
        } else if panel.is_none() {
            let Some((l, at)) = t.ball.take() else { return Ok(()) };
            let thrown = tour.at == Moment::Install && tour.file != Leftover::There && !motion.reduced;
            let time = motion.frame(if thrown { 800 } else { 120 });
            if thrown {
                let secs = time.as_secs_f32();
                let at_ = |f: &dyn Fn(f32) -> f32| (0..=24).map(|i| f(i as f32 / 24.0 * secs)).collect::<Vec<_>>();
                run(&l.visual, h!("Offset.X"), &at_(&|s| at.x - at.size / 2.0 + (90.0 * s + 60.0 * s * s) * k), time, Duration::ZERO)?;
                run(&l.visual, h!("Offset.Y"), &at_(&|s| at.y - at.size + (-250.0 * s + 720.0 * s * s) * k), time, Duration::ZERO)?;
                // In quarters, as pixels turn.
                run(&l.visual, h!("RotationAngleInDegrees"), &at_(&|s| (s * 420.0 / 90.0).floor() * 90.0), time, Duration::ZERO)?;
                fade(&l.visual, None, 0.0, motion.frame(90), time.saturating_sub(motion.frame(90)))?;
            } else {
                fade(&l.visual, None, 0.0, time, Duration::ZERO)?;
            }
            t.gone.push((l.visual.cast()?, Instant::now() + time, Kept::Layer(l)));
        }
        Ok(())
    }
    /// The clock that was chosen falls out of the panel into the one in the bar. It lies below everything that is written there, and
    /// its way begins under the title. `r`: the panel of the next step.
    fn sinks(&self, t: &mut Table, st: &State, motion: Motion, r: Rect) -> Result<()> {
        let Some(s) = self.bar.iter().find(|b| b.0 == Island::Status).map(|b| &b.1).filter(|_| !motion.reduced) else { return Ok(()) };
        let (k, b) = (self.scale, Body::of(st, self.ctx, Moment::Clock));
        let y = if st.cfg.bar.edge == Edge::Top { r.y } else { r.bottom() - b.h };
        let q = b.face();
        let from = px(q.offset((self.ctx.w - b.w) / 2.0, y), k);
        let to = s.glass.target().rect;
        let l = self.gfx.layer()?;
        l.paint(q.w, q.h, k, |p| {
            let mut ui = crate::ui::Ui::new(p, st, self.ctx);
            crate::views::home::still(&mut ui, st.cfg.home.face, rect(0.0, 0.0, q.w, q.h), 18.0 * b.z);
        })?;
        place(&l.visual, from)?;
        l.visual.SetCenterPoint(Vector3 { X: from.w / 2.0, Y: from.h / 2.0, Z: 0.0 })?;
        let time = motion.frame(SINKS);
        let at = |f: &dyn Fn(f32) -> f32| (0..=20).map(|n| f(n as f32 / 20.0)).collect::<Vec<_>>();
        run(&l.visual, h!("Offset.X"), &at(&|u| from.x + (to.cx() - from.cx()) * u * (2.0 - u)), time, Duration::ZERO)?;
        run(&l.visual, h!("Offset.Y"), &at(&|u| from.y + (to.cy() - from.cy()) * u * u), time, Duration::ZERO)?;
        for n in [h!("Scale.X"), h!("Scale.Y")] {
            run(&l.visual, n, &at(&|u| 1.0 + (SUNK - 1.0) * (1.0 - (1.0 - u).powi(2))), time, Duration::ZERO)?;
        }
        // It is gone before it lies on what is written in the bar.
        fade(&l.visual, Some(1.0), 0.0, motion.frame(90), time.saturating_sub(motion.frame(100)))?;
        self.shelf.Children()?.InsertAtBottom(&l.visual)?;
        t.gone.push((l.visual.cast()?, Instant::now() + time, Kept::Layer(l)));
        self.thud(motion, to.cx(), 0.5, time.saturating_sub(motion.frame(40)));
        Ok(())
    }
    /// All of it was gone through: the party. `r`: where the panel was.
    fn cheer(&self, t: &mut Table, st: &State, motion: Motion, r: Rect) -> Result<()> {
        t.cheers = false;
        let (top, g) = (st.cfg.bar.edge == Edge::Top, self.ground(st, None));
        let up = if top { 90.0 } else { -430.0 };
        for (x, vx) in [(r.x + 40.0, -60.0), (r.right() - 40.0, 60.0)] {
            let y = if top { r.bottom() - 8.0 } else { r.y + 8.0 };
            let all = crumbs::confetti(&mut t.dice, (x, y), crumbs::CORNERS, (vx, up), 210.0, &g);
            self.send(t, st, false, all, Duration::ZERO)?;
        }
        if let Some((_, _, y)) = g.bar {
            let after = motion.frame(300);
            let mut all = crumbs::drops(&mut t.dice, (r.cx(), y - 2.0), crumbs::LAST, 90.0, 0.95, &g);
            for side in [-1.0, 1.0] {
                all.extend(crumbs::confetti(&mut t.dice, (r.cx() + side * 90.0, y), crumbs::BESIDE, (side * 40.0, -400.0), 170.0, &g));
            }
            self.send(t, st, false, all, after)?;
        }
        Ok(())
    }
    /// Paint one of the clocks of the next step. Says whether there may be more.
    pub fn prepares(&self, st: &State) -> bool {
        welcome::clock::prepare(&self.gfx, st, self.ctx, self.scale)
    }
    /// The last step is answered, and the welcome is about to go.
    pub fn cheers(&mut self) {
        self.table.iter_mut().for_each(|t| t.cheers = true);
    }
    /// Where the pointer is, if it is here at all: the block leans over to it, and wakes up.
    pub fn looks(&mut self, at: Option<(f32, f32)>) {
        let k = self.scale;
        let Some(t) = self.table.as_mut().filter(|t| !t.still && t.now.is_some()) else { return };
        t.rest = Instant::now();
        let Some(a) = &t.actor else { return };
        if std::mem::take(&mut t.sleeps) {
            let _ = a.wakes();
        }
        let s = a.target();
        let by = at.map_or(0.0, |(x, y)| {
            let (dx, dy) = (x - s.x / k, y - (s.y - s.size / 2.0) / k);
            let far = dx.hypot(dy);
            if far < NEAR {
                (dx / 60.0).clamp(-3.0, 3.0) * (1.0 - far / 420.0)
            } else {
                0.0
            }
        });
        let _ = a.leans(by.round() as i32);
    }
    /// Something has landed on the bar, at `x` in pixels, `after` a while: it gives way there, and that runs along it.
    pub fn thud(&self, motion: Motion, x: f32, much: f32, after: Duration) {
        if motion.reduced {
            return;
        }
        for s in self.bar.iter().map(|b| &b.1) {
            let far = (s.glass.target().rect.cx() - x).abs() / self.scale;
            let deep = DEEP * much * (-far / 330.0).exp() * self.scale * 0.6;
            let points: Vec<f32> = (0..=16).map(|i| i as f32 / 16.0).map(|t| deep * (t * std::f32::consts::PI).sin() * (1.0 - t) * 1.6).collect();
            let wait = after + motion.frame((20.0 + far * RIPPLE) as u16);
            for v in [&s.glass.content, &s.glass.above] {
                let _ = run(v, h!("Offset.Y"), &points, motion.frame(DIPS), wait);
            }
        }
        // All of it a little, as one piece.
        let deep: Vec<f32> = (0..=20).map(|i| i as f32 / 20.0).map(|t| 3.4 * much * self.scale * (t * 9.0).sin() * (-t * 4.0).exp()).chain([0.0]).collect();
        for v in [&self.slab, &self.bars, &self.shelf] {
            let _ = run(v, h!("Offset.Y"), &deep, motion.frame(420), after);
        }
    }
    /// A widget that was chosen falls onto the bar from `from`, and is on it from then on.
    pub fn drops(&mut self, st: &State, motion: Motion, i: Island, from: Rect) -> Result<()> {
        let Some(s) = self.bar.iter().find(|b| b.0 == i).map(|b| &b.1).filter(|_| !motion.reduced) else { return Ok(()) };
        let Some(t) = &mut self.table else { return Ok(()) };
        let k = self.scale;
        let to = s.glass.target().rect;
        let (l, c, side) = (self.gfx.layer()?, st.pal, (42.0 * k).round());
        l.paint(42.0, 42.0, k, |p| {
            p.fill(p.area(), 14.0, c.solid);
            p.stroke(p.area().inset(0.5, 0.5), 13.5, 1.0, c.rim);
            let mut ui = crate::ui::Ui::new(p, st, self.ctx);
            welcome::sign(&mut ui, i, rect(0.0, 0.0, 42.0, 42.0), 20.0, c.text);
        })?;
        place(&l.visual, rect(0.0, 0.0, side, side))?;
        l.visual.SetCenterPoint(Vector3 { X: side / 2.0, Y: side / 2.0, Z: 0.0 })?;
        let from = px(from, k);
        let time = motion.frame(FALLS);
        let at = |f: &dyn Fn(f32) -> f32| (0..=24).map(|n| f(n as f32 / 24.0)).collect::<Vec<_>>();
        run(&l.visual, h!("Offset.X"), &at(&|u| from.cx() + (to.cx() - from.cx()) * (1.0 - (1.0 - u).powi(3)) - side / 2.0), time, Duration::ZERO)?;
        let hop = |u: f32| HOPS * k * (std::f32::consts::PI * (u * 1.5).min(1.0)).sin() * (1.0 - u);
        run(&l.visual, h!("Offset.Y"), &at(&|u| from.cy() + (to.cy() - from.cy()) * u * u - hop(u) - side / 2.0), time, Duration::ZERO)?;
        for n in [h!("Scale.X"), h!("Scale.Y")] {
            run(&l.visual, n, &[1.12, 1.0], time, Duration::ZERO)?;
        }
        fade(&l.visual, Some(1.0), 0.0, motion.frame(70), time)?;
        t.over.Children()?.InsertAtTop(&l.visual)?;
        t.gone.push((l.visual.cast()?, Instant::now() + time + motion.frame(80), Kept::Layer(l)));
        s.glass.uncover((0.0, 0.0), None, time.saturating_sub(motion.frame(20)), motion.frame(90), true)?;
        if let Some(a) = &t.actor {
            a.nods(time)?;
        }
        self.thud(motion, to.cx(), 0.45, time);
        Ok(())
    }
    /// One of the blocks of the themes is painted. All of them in one turn would hold everything else up.
    fn next_block(&mut self) -> Result<()> {
        let gfx = self.gfx.clone();
        let Some(t) = &mut self.table else { return Ok(()) };
        let (ground, wall, motion) = t.due_for.clone();
        match (t.due.pop_front(), &t.skin) {
            (Some(Due::Wears(i)), _) => t.blocks.get_mut(i).map_or(Ok(()), |a| a.wears(ground, wall.as_deref())),
            (Some(Due::Stands(id, at, pose, wait)), Some(skin)) => {
                let mut a = Actor::small(&gfx, id, ground, at, pose)?;
                a.stand(at, wall.as_deref())?;
                skin.content.Children()?.InsertAtBottom(&a.visual)?;
                let wait = (t.shows + wait).saturating_duration_since(Instant::now());
                fade(&a.visual, Some(0.0), 1.0, motion.frame(140), wait)?;
                if !motion.reduced {
                    let (y, k) = (a.target().y, self.scale);
                    run(&a.visual, h!("Offset.Y"), &(0..=10).map(|n| y + (1.0 - n as f32 / 10.0).powi(3) * 14.0 * k).collect::<Vec<_>>(), motion.frame(320), wait)?;
                }
                t.blocks.push(a);
                Ok(())
            }
            _ => Ok(()),
        }
    }
    /// What has gone by is let go of. Says when to look again, if ever.
    pub(super) fn tick_table(&mut self, now: Instant) -> Option<Instant> {
        if self.table.as_ref().is_some_and(|t| !t.due.is_empty()) {
            let _ = self.next_block();
            return Some(now);
        }
        let t = self.table.as_mut()?;
        t.pasts.retain(|w| {
            let over = w.until.is_none_or(|u| now >= u);
            if over {
                w.fan.remove();
            }
            !over
        });
        t.gone.retain(|(v, until, _)| {
            if now >= *until {
                let _ = v.Parent().and_then(|p| p.Children()?.Remove(v));
            }
            now < *until
        });
        if t.now.is_none() && t.pasts.is_empty() && t.gone.is_empty() {
            if let Some(s) = t.skin.take() {
                let _ = s.root.Parent().and_then(|p| p.Children()?.Remove(&s.root));
            }
        }
        let mut next = t.pasts.iter().filter_map(|w| w.until).chain(t.gone.iter().map(|f| f.1)).min();
        if let Some(w) = &mut t.now {
            next = next.into_iter().chain(w.page.tick(now)).min();
        }
        next = next.into_iter().chain(t.air.as_mut().and_then(|a| a.tick(now))).min();
        if !t.still && !t.sleeps && t.now.is_some() && t.home.is_none() {
            if now < t.rest + SLEEPY {
                next = next.into_iter().chain([t.rest + SLEEPY]).min();
            } else if t.actor.as_ref().is_some_and(|a| a.pose == Pose::Rest && !a.flies(now)) {
                t.sleeps = true;
                let _ = self.dozes();
                return Some(now);
            }
        }
        let t = self.table.as_mut()?;
        let Some(home) = t.home else { return next };
        if now < home {
            return next.into_iter().chain([home]).min();
        }
        if let Some(a) = t.actor.take() {
            let _ = t.over.Children().and_then(|k| k.Remove(&a.visual));
        }
        let done = t.now.is_none() && next.is_none();
        self.home(true);
        if done {
            self.clear_table();
        }
        next
    }
    fn dozes(&mut self) -> Result<()> {
        let Some(mut t) = self.table.take() else { return Ok(()) };
        let k = self.scale;
        let done = t.actor.as_ref().map_or(Ok(()), |a| a.dozes());
        if let (Some(a), Some(air)) = (&t.actor, &mut t.air) {
            let s = a.target();
            for i in 0..crumbs::BREATHS {
                let all = crumbs::snores(&mut t.dice, ((s.x + s.size * 0.42) / k, (s.y - s.size * 0.9) / k));
                air.send(&t.behind, all, Duration::from_millis(500 + 2400 * i as u64), k)?;
            }
        }
        self.table = Some(t);
        done
    }
    /// Nothing of it is left. If its pictures were lost, all of it is made anew after this.
    pub fn clear_table(&mut self) {
        let Some(t) = self.table.take() else { return };
        if t.home.is_some() {
            // It does not come again.
            self.warm = Warm::default();
        }
        t.now.iter().chain(&t.pasts).for_each(|w| w.fan.remove());
        for v in [Some(&t.over), Some(&t.behind), Some(&t.within), t.skin.as_ref().map(|s| &s.root)].into_iter().flatten() {
            let _ = v.Parent().and_then(|p| p.Children()?.Remove(v));
        }
        self.unmasked = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_butter_begins_above_the_panel_and_ends_below_it() {
        for (h, u) in [(178.0, 0.54), (382.0, 0.68), (382.0, 1.08)] {
            assert!(front(0.0, h, u) + BELOW * u * 0.45 <= 0.01 && front(1.0, h, u) - (THICK + ABOVE) * u >= h - 0.01);
        }
        let all = pictures(300, 4, 4.8, 1.0);
        // Where the cut is there is butter, all along and always.
        for g in &all {
            let y = ((ABOVE + THICK - CUT) / 4.8) as i32;
            assert!((0..g.w).all(|x| g.at(x, y) != b'.' && g.at(x, y - 3) != b'.'));
        }
        assert!(all[0].px != all[3].px);
    }
}
