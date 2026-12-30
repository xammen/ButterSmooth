// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How the bar comes when it is seen for the first time, and how it goes when the program is closed.
//!
//! One thing after the other. First the taskbar of Windows goes, and then the bar comes. How it does that depends on the
//! screen, and each has its own way:
//!
//! - Where a window reaches the edge the bar is a strip from one side to the other. Its bare ground comes to light over that
//!   taskbar and hides it, and also the windows behind while they find their new size. Once that is over, what lies on it
//!   rises into its place, from one end to the other.
//! - Over the free desktop nothing comes before the taskbar is gone. Then the block of butter falls into its place, the bar
//!   spreads out from it to both sides, one shape with its corners all the way, and what lies on it comes to light behind
//!   its edge.
//!
//! `refresh` puts everything into its place and `arrive` hides what is not to be seen yet; `enter` is the rest. Each hands all
//! of it to the compositor in one go, and it is over by itself. The bar already is where it belongs: clicks do not wait for
//! any of this, and neither does anybody else.
use super::*;
use smooth_compose::glass::{fade, fade_along};
use smooth_motion::GENTLE;

/// How the bar comes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    /// Over the edge, as always when it was away.
    #[default]
    Rise,
    /// It is only a moment since there was one: its ground is there at once, and what lies on it comes to light.
    Quiet,
    /// A picture of the one before is still there, see `hold`: it comes to light over that, all of it at once.
    Over,
    Full,
}
/// What there is of a bar that is still coming.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waits {
    Unseen,
    Ground,
}

/// The bar has come, but is not all there yet.
#[derive(Clone, Copy)]
pub(super) struct Spreading {
    /// What it spreads from, and since when.
    pub seed: Shape,
    pub begins: Instant,
    pub ends: Instant,
}
impl Spreading {
    /// How the block gets somewhere else before it lands.
    pub fn hurry(&self, now: Instant) -> Option<Spring> {
        let left = self.begins.saturating_duration_since(now).as_secs_f32();
        (left > 0.0).then(|| Spring::new((7.0 / left).min(60.0), 1.0))
    }
}
/// The way from the block to both ends of the bar.
struct Way {
    from: Rect,
    all: Rect,
    spring: Option<Spring>,
    /// When the bar sets out.
    after: Duration,
}
/// What is further out than this has the edge pass it in the end, but that takes a while.
const NEARLY: f32 = 0.985;
/// The others have moved up for a widget nobody knew of before.
pub(super) const MADE: Duration = Duration::from_millis(280);
/// Nothing is seen before there is something under it.
const BEHIND: Duration = Duration::from_millis(24);
impl Way {
    /// How much of its way an edge has gone when it gets to `x`.
    fn part(&self, x: f32) -> f32 {
        let (from, to) = if x < self.from.cx() { (self.from.x, self.all.x) } else { (self.from.right(), self.all.right()) };
        // Neither edge is ever further than where it began.
        if (to - from).abs() < 1.0 {
            0.0
        } else {
            ((x - from) / (to - from)).clamp(0.0, 1.0)
        }
    }
    fn when(&self, x: f32) -> Duration {
        self.after + reached(self.spring, self.part(x))
    }
    /// From when on something can be seen, and how far it comes from: the side of the block, a little.
    fn wake(&self, r: Rect, k: f32) -> (Duration, (f32, f32)) {
        let out = if r.cx() < self.from.cx() { r.x } else { r.right() };
        (self.when(out) + BEHIND, (if r.cx() < self.from.cx() { 8.0 } else { -8.0 } * k, 0.0))
    }
}
/// How long a spring takes for so much of its way.
fn reached(spring: Option<Spring>, part: f32) -> Duration {
    let Some(s) = spring else { return Duration::ZERO };
    let part = part.min(NEARLY);
    let (mut a, mut b) = (0.0f32, 2.0f32);
    for _ in 0..18 {
        let t = (a + b) / 2.0;
        if s.sample(0.0, 0.0, 1.0, t).0 < part {
            a = t;
        } else {
            b = t;
        }
    }
    Duration::from_secs_f32(if part <= 0.0 { 0.0 } else { b })
}

impl Overlay {
    /// How it is to come the first time, how tall the taskbar is that it takes the place of, in pixels, and how much later
    /// than on the main screen.
    pub fn comes(&mut self, how: Show, over: f32, after: Duration) {
        self.coming = (how, over, after);
    }
    /// What there is of it, if it has not come yet.
    pub fn waits(&self) -> Option<Waits> {
        self.waits
    }
    /// Whether a screen reader hears of the bar. As long as nothing is seen of it there is nothing to press: it waits for an answer, for its
    /// moment, or behind the butter.
    pub fn heard(&self) -> bool {
        self.waits != Some(Waits::Unseen) && !self.pours()
    }
    /// Its ground lies over the taskbar of Windows, or will in a moment.
    pub fn covers(&self) -> bool {
        self.waits.map_or(self.ctx.docked, |w| w == Waits::Ground)
    }
    /// The ground, as tall as it is while it hides something.
    pub(super) fn grown(&self, s: Shape) -> Shape {
        let more = if self.waits != Some(Waits::Unseen) && self.ctx.docked { self.tall } else { 0.0 };
        Shape { rect: Rect { y: s.rect.y - more, h: s.rect.h + more, ..s.rect }, ..s }
    }
    /// Whether windows end where it begins. As long as they do not, its ground stays as tall as it is.
    pub fn has_room(&mut self, yes: bool, motion: Motion) -> Result<()> {
        self.cramped = !yes;
        if self.cramped || self.waits.is_some() || std::mem::take(&mut self.tall) == 0.0 {
            return Ok(());
        }
        let Some(r) = self.dock.filter(|_| self.ctx.docked) else { return Ok(()) };
        let s = self.block.target();
        self.block.move_to(Shape { rect: px(r, self.scale), ..s }, motion.settle())
    }
    /// The square of the block, on the screen, in pixels.
    fn block_at(&self, cx: &Cx) -> Option<(Island, Rect)> {
        self.bar.iter().filter(|b| self.shows(b.0)).find_map(|(i, s)| {
            let at = s.glass.target().rect;
            Some((*i, s.page.mark(cx)?.offset(at.x, at.y)))
        })
    }
    /// The glass that is not only the ground of what lies on it: that of single widgets, and what several lie on.
    fn pieces<'a>(&'a self, cx: &'a Cx) -> impl Iterator<Item = &'a Glass> {
        let islands = !cx.st.cfg.bar.dock();
        let joined = |i: Island| self.grounds.iter().any(|g| g.run.who.contains(&i));
        let single = self.bar.iter().filter(move |b| islands && self.shows(b.0) && !joined(b.0)).map(|b| &b.1.glass);
        single.chain(self.grounds.iter().filter(move |g| islands && g.run.who.iter().any(|i| self.shows(*i))).map(|g| &g.glass))
    }
    /// Everything is painted and in its place. Hide what comes later.
    pub(super) fn arrive(&mut self, st: &State, motion: Motion) -> Result<()> {
        let (how, over, _) = self.coming;
        // As long as something is asked nothing is seen of it, whatever else.
        let asks = st.asked.is_some();
        if !asks && (how == Show::Rise || motion.reduced || self.side != Side::Here) {
            let there = motion.reduced || self.side != Side::Here;
            let spring = motion.sink().filter(|_| !there);
            if st.cfg.bar.dock() {
                let over = self.over_edge(st);
                go(&self.slab, h!("Offset.Y"), Some(over), if self.side == Side::Here { 0.0 } else { over }, spring, Duration::ZERO)?;
            }
            self.carry(st, motion, None, |i| self.shows(i).then_some(true));
            return Ok(());
        }
        let here = Away { x: 0.0, y: 0.0, scale: 1.0 };
        let carriers = self.carriers.iter().map(|c| &c.1).chain(self.grounds.iter().map(|g| &g.carrier));
        carriers.into_iter().try_for_each(|c| c.enter(here, None, Duration::ZERO, Duration::ZERO))?;
        let ground = !asks && st.cfg.bar.dock() && how != Show::Over && (self.ctx.docked || how == Show::Quiet);
        self.waits = Some(if ground { Waits::Ground } else { Waits::Unseen });
        fade(&self.bars, None, 0.0, Duration::ZERO, Duration::ZERO)?;
        if !ground {
            return fade(&self.slab, None, 0.0, Duration::ZERO, Duration::ZERO);
        }
        if how == Show::Full {
            // At the top it hides nothing: that taskbar is at the bottom.
            self.tall = if st.cfg.bar.edge == Edge::Bottom { (over - (layout::strip(st) * self.scale).round()).max(0.0) } else { 0.0 };
            self.block.move_to(self.grown(self.block.target()), None)?;
            fade_along(&self.slab, Some(0.0), 1.0, motion.ground(), Duration::ZERO, GENTLE)?;
        }
        Ok(())
    }
    /// Another copy has its bar just over this one, so nothing is to be seen of it but that it was there.
    pub fn fade_away(&self, time: Duration) -> Result<()> {
        [&self.slab, &self.bars].into_iter().try_for_each(|v| fade(v, None, 0.0, time, Duration::ZERO))
    }
    /// The rest of it. Does nothing if all is there.
    pub fn enter(&mut self, st: &State, motion: Motion) -> Result<()> {
        let (how, _, mut after) = std::mem::take(&mut self.coming);
        let Some(was) = self.waits.take() else { return Ok(()) };
        if !self.cramped {
            self.tall = 0.0;
        }
        let now = Duration::ZERO;
        if self.side != Side::Here {
            return [&self.slab, &self.bars].into_iter().try_for_each(|v| fade(v, None, 1.0, now, now));
        }
        if how != Show::Full {
            if was == Waits::Unseen {
                fade(&self.slab, Some(0.0), 1.0, motion.soft(), now)?;
            }
            return fade(&self.bars, Some(0.0), 1.0, motion.soft(), now);
        }
        fade(&self.bars, None, 1.0, now, now)?;
        if was == Waits::Unseen && !(st.cfg.bar.dock() && self.ctx.docked) {
            return self.spread(st, motion, after);
        }
        if was == Waits::Unseen {
            // A window has come down to the edge in the meantime.
            fade_along(&self.slab, Some(0.0), 1.0, motion.ground(), after, GENTLE)?;
            after += motion.ground();
        } else if let Some(r) = self.dock.filter(|_| self.ctx.docked) {
            let to = self.grown(Shape { rect: px(r, self.scale), ..self.block.target() });
            self.block.move_to(to, motion.settle())?;
        }
        self.tide(st, motion, after)
    }
    /// What lies on the bar rises into its place, from one end to the other.
    fn tide(&mut self, st: &State, motion: Motion, after: Duration) -> Result<()> {
        let k = self.scale;
        let gfx = self.gfx.clone();
        let cx = Cx { gfx: &gfx, st, motion, ctx: self.ctx, scale: k, lens: &self.lens, now: Instant::now() };
        let mark = self.block_at(&cx);
        let shown: Vec<Island> = self.bar.iter().map(|b| b.0).filter(|i| self.shows(*i)).collect();
        let places = || self.bar.iter().filter(|b| shown.contains(&b.0)).map(|b| b.1.glass.target().rect);
        let (from, to) = places().fold((f32::MAX, f32::MIN), |e, r| (e.0.min(r.x), e.1.max(r.right())));
        let (span, light, on) = motion.tide();
        self.rising = Some(cx.now + after + span + light);
        let at = |x: f32| after + span.mul_f32(((x - from) / (to - from).max(1.0)).clamp(0.0, 1.0));
        let below = if st.cfg.bar.edge == Edge::Bottom { 6.0 } else { -6.0 } * k;
        for (i, s) in self.bar.iter_mut().filter(|b| shown.contains(&b.0)) {
            let r = s.glass.target().rect;
            let pictures = mark.is_some_and(|m| m.0 == *i) || *i == Island::Apps;
            s.glass.uncover((0.0, below), on, at(r.x), light, !pictures)?;
            if pictures {
                s.arrive(&cx, None, (on, light), |p| (at(r.x + p.x), (0.0, below)))?;
            }
        }
        Ok(())
    }
    /// The block falls, and the bar spreads out from it.
    fn spread(&mut self, st: &State, motion: Motion, after: Duration) -> Result<()> {
        let k = self.scale;
        let (gfx, lens) = (self.gfx.clone(), &self.lens);
        let cx = Cx { gfx: &gfx, st, motion, ctx: self.ctx, scale: k, lens, now: Instant::now() };
        let whole = self.pieces(&cx).map(|g| g.target().rect).reduce(|a, b| rect(a.x.min(b.x), a.y, a.right().max(b.right()) - a.x.min(b.x), a.h));
        let Some(all) = self.dock.map(|r| px(r, k)).or(whole) else { return Ok(()) };
        let mark = self.block_at(&cx);
        // Without a block the bar comes out of its own middle.
        let square = mark.map_or(rect(all.cx() - 8.0 * k, all.cy() - 8.0 * k, 16.0 * k, 16.0 * k), |m| m.1);
        // It lies hidden under the block, which gives way as it lands and lets it out.
        let from = square.inset(square.w * 0.2, square.h * 0.25);
        let seed = Shape { rect: from, radius: from.h / 2.0 };
        let way = Way { from, all, spring: motion.spread().0, after: if mark.is_some() { after + motion.landing() } else { after } };
        // To both ends of all there is, also of what lies apart.
        let far = self.docks().iter().map(|d| px(d.1, k)).fold(all, |a, b| rect(a.x.min(b.x), a.y, a.right().max(b.right()) - a.x.min(b.x), a.h));
        let far = Way { all: far, ..way };
        let glimpse = motion.content_out();
        if st.cfg.bar.dock() {
            fade(&self.slab, Some(0.0), 1.0, glimpse, way.after)?;
            self.block.spread(seed, self.block.target(), motion.spread(), way.after)?;
        }
        // Each of them has its own way to go, and what lies on it waits for that.
        let mut ways = vec![];
        for w in self.wings.iter().filter(|w| st.cfg.bar.dock() && w.until.is_none()) {
            let to = w.glass.target();
            let r = to.rect;
            let (near, end) = if r.cx() < square.cx() { (r.right() - r.h, r.right()) } else { (r.x, r.x) };
            let (from, begins) = (rect(near, r.y, r.h.min(r.w), r.h), far.when(end));
            ways.push(Way { from, all: r, spring: way.spring, after: begins });
            w.glass.matter(false, Duration::ZERO, Duration::ZERO)?;
            w.glass.matter(true, glimpse, begins)?;
            w.glass.spread(Shape { rect: from, radius: to.radius }, to, motion.spread(), begins)?;
        }
        for g in self.pieces(&cx) {
            let to = g.target();
            let r = to.rect;
            // One after the other, each from the end where the butter gets to it.
            let (from, begins) = if r.x <= square.cx() && square.cx() <= r.right() {
                (seed, way.after)
            } else {
                let (near, end) = if r.cx() < square.cx() { (r.right() - r.h, r.right()) } else { (r.x, r.x) };
                (Shape { rect: rect(near, r.y, r.h, r.h), radius: to.radius }, way.when(end))
            };
            // What is in it hangs on the one point that does not move while it grows.
            let f = from.rect;
            let still = |by: f32, more: f32, else_: f32| if more.abs() < 1.0 { else_ } else { (by / more).clamp(0.0, 1.0) };
            g.set_anchor(still(f.x - r.x, r.w - f.w, 0.5), still(f.y - r.y, r.h - f.h, g.anchor().1))?;
            ways.push(Way { from: f, all: r, spring: way.spring, after: begins });
            g.matter(false, Duration::ZERO, Duration::ZERO)?;
            g.matter(true, glimpse, begins)?;
            g.spread(from, to, motion.spread(), begins)?;
        }
        // Long enough for the last of them to be at rest.
        let ends = cx.now + far.when(far.all.x).max(far.when(far.all.right())) * 2 + Duration::from_millis(500);
        self.spreading = Some(Spreading { seed, begins: cx.now + way.after, ends });
        let (on, light) = motion.wake();
        let hidden: Vec<Island> = self.bar.iter().map(|b| b.0).filter(|i| !self.side.shows(&self.out, *i)).collect();
        let islands = !st.cfg.bar.dock();
        for (i, s) in self.bar.iter_mut().filter(|b| !hidden.contains(&b.0)) {
            let r = s.glass.target().rect;
            let way = ways.iter().find(|w| w.all.x <= r.cx() && r.cx() <= w.all.right()).unwrap_or(&way);
            let (mut light_at, dx) = way.wake(r, k);
            let pictures = mark.is_some_and(|m| m.0 == *i) || *i == Island::Apps;
            if islands && !pictures && !self.grounds.iter().any(|g| g.run.who.contains(i)) {
                // It is cut off at the edge of its own glass, so it need not wait until that is open.
                light_at = way.after + reached(way.spring, 0.3);
            }
            s.glass.uncover(dx, on, light_at, light, !pictures)?;
            if pictures {
                s.arrive(&cx, Some(after), (on, light), |p| way.wake(p.offset(r.x, r.y), k))?;
            }
        }
        Ok(())
    }

    /// A widget nobody knew of before the bar began to spread: it comes to light like the others, when the edge has passed.
    pub(super) fn joins(&self, motion: Motion, s: &Surface, ground: bool, b: Spreading, now: Instant) -> Result<()> {
        let r = s.glass.target().rect;
        let on = self.docks().into_iter().map(|d| px(d.1, self.scale)).find(|d| d.x <= r.cx() && r.cx() <= d.right());
        let all = on.or(self.dock.map(|d| px(d, self.scale))).unwrap_or(r);
        let way = Way { from: b.seed.rect, all, spring: motion.spread().0, after: Duration::ZERO };
        let (at, dx) = way.wake(r, self.scale);
        let (on, light) = motion.wake();
        let at = (b.begins + at).saturating_duration_since(now).max(MADE);
        if ground {
            s.glass.matter(false, Duration::ZERO, Duration::ZERO)?;
            s.glass.matter(true, light, at)?;
        }
        s.glass.uncover(dx, on, at, light, true)
    }
    /// The bar goes back into the block, or, where it is a strip along the edge, what lies on it goes out, and then its
    /// ground. Says how long it takes.
    pub fn depart(&mut self, st: &State, motion: Motion) -> Duration {
        let time = motion.farewell();
        if time.is_zero() || self.side != Side::Here {
            return Duration::ZERO;
        }
        let _ = self.go_back(st, motion, time);
        time
    }
    fn go_back(&mut self, st: &State, motion: Motion, time: Duration) -> Result<()> {
        let k = self.scale;
        let gfx = self.gfx.clone();
        let cx = Cx { gfx: &gfx, st, motion, ctx: self.ctx, scale: k, lens: &self.lens, now: Instant::now() };
        for s in [&self.pop, &self.sheet, &self.menu, &self.tip].into_iter().flatten() {
            s.glass.pop_out(time.mul_f32(0.5))?;
        }
        if self.waits.is_some() || st.cfg.bar.dock() && self.ctx.docked {
            fade(&self.bars, None, 0.0, time.mul_f32(0.45), Duration::ZERO)?;
            return fade_along(&self.slab, None, 0.0, time.mul_f32(0.6), time.mul_f32(0.4), GENTLE);
        }
        let mark = self.block_at(&cx);
        for (i, s) in &self.bar {
            let with = mark.is_some_and(|m| m.0 == *i) || *i == Island::Apps;
            s.glass.cover(time.mul_f32(0.3), !with)?;
            if with {
                s.depart(time)?;
            }
        }
        let to = |r: Rect| mark.map_or(rect(r.cx() - r.h / 2.0, r.y, r.h, r.h), |m| m.1.inset(2.0 * k, 3.0 * k));
        // As fast as there is time for.
        let spring = Some(Spring::new(8.0 / time.as_secs_f32(), 1.0));
        if st.cfg.bar.dock() {
            let r = to(self.block.target().rect);
            self.block.move_to(Shape { rect: r, radius: r.h / 2.0 }, spring)?;
            for w in &self.wings {
                // Each closes towards the block.
                let s = w.glass.target();
                let x = if s.rect.x < r.x { s.rect.right() - s.rect.h } else { s.rect.x };
                w.glass.move_to(Shape { rect: rect(x, s.rect.y, s.rect.h.min(s.rect.w), s.rect.h), ..s }, spring)?;
            }
            fade(&self.slab, None, 0.0, time.mul_f32(0.35), time.mul_f32(0.5))?;
        }
        for g in self.pieces(&cx) {
            g.matter(false, time.mul_f32(0.6), Duration::ZERO)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn way(from: Rect, all: Rect) -> Way {
        Way { from, all, spring: Motion::default().spread().0, after: Duration::from_millis(100) }
    }
    #[test]
    fn what_is_further_out_comes_later_and_nothing_very_late() {
        let w = way(rect(400.0, 10.0, 20.0, 10.0), rect(100.0, 0.0, 900.0, 40.0));
        let at: Vec<u128> = [410.0, 500.0, 700.0, 900.0, 1000.0].map(|x| w.when(x).as_millis()).to_vec();
        assert!(at.windows(2).all(|p| p[0] < p[1]), "{at:?}");
        assert_eq!(at[0], 100);
        // Both ends are reached at the same moment.
        assert_eq!(w.when(100.0), w.when(1000.0));
        assert!(at[4] < 850, "{at:?}");
        let (l, r) = (w.wake(rect(150.0, 0.0, 30.0, 10.0), 1.0), w.wake(rect(900.0, 0.0, 30.0, 10.0), 1.0));
        assert!(l.1 .0 > 0.0 && r.1 .0 < 0.0, "from the side of the block");
    }
    #[test]
    fn a_block_at_the_end_of_the_bar_has_one_way_to_go() {
        let w = way(rect(100.0, 10.0, 20.0, 10.0), rect(100.0, 0.0, 900.0, 40.0));
        assert_eq!(w.when(100.0).as_millis(), 100);
        assert!(w.when(990.0) > w.when(300.0));
        assert_eq!(reached(None, 0.5), Duration::ZERO);
    }
}
