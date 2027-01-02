// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The dock in up to three pieces, when its widgets stand at the left, in the middle and at the right.
//!
//! The one with the apps is `block`, with all it does when the bar comes and goes. The others are wings: of the same glass, in the same
//! `slab`, and just below it. Along the edge of the screen all of it is one strip, and they are out of sight. A new piece sets out
//! from where its widgets are, and one that is no longer wanted goes along with those it had.
use super::*;
use smooth_core::zones::Zone;

pub(super) struct Wing {
    pub zone: Zone,
    pub glass: Glass,
    pub rect: Rect,
    /// When it is out of sight.
    pub until: Option<Instant>,
}

impl Overlay {
    /// The grounds of the dock that float or lie along the edge, from left to right.
    pub(super) fn docks(&self) -> Vec<(&Glass, Rect)> {
        let wings = self.wings.iter().filter(|w| w.until.is_none() && !self.ctx.docked).map(|w| (&w.glass, w.rect));
        let mut all: Vec<_> = self.dock.map(|r| (&self.block, r)).into_iter().chain(wings).collect();
        all.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        all
    }
    /// The bar stands at its sides, too.
    pub(super) fn spread_out(&self) -> bool {
        !self.wings.is_empty() || self.main != Zone::Centre
    }
    /// Where the widgets of this list are at this moment, as far as nobody has them in the hand.
    fn live(&self, who: impl Fn(Island) -> bool, hand: &[Island], now: Instant) -> Option<Rect> {
        let mine = self.bar.iter().filter(|b| b.0 != Island::Tools && who(b.0) && !hand.contains(&b.0));
        mine.map(|b| b.1.glass.shape(now).rect).reduce(|a, b| rect(a.x.min(b.x), a.y, a.right().max(b.right()) - a.x.min(b.x), a.h))
    }
    /// Which piece is whose, before the block finds its place. A group that is left without the apps keeps the glass it has.
    pub(super) fn lay_wings(&mut self, st: &State, motion: Motion, places: &[Lies], hand: &[Island], now: Instant) -> Result<()> {
        let to = layout::wings(st, self.ctx, places);
        let main = layout::main(st, self.ctx);
        if to.is_empty() && self.wings.is_empty() {
            self.main = main;
            return Ok(());
        }
        let bar = st.bar(self.m.id).into_owned();
        let k = self.scale;
        let shape = |r: Rect| Shape { rect: px(r, k), radius: layout::DOCK_ROUND * k };
        let anchor = (0.5, if st.cfg.bar.edge == Edge::Bottom { 1.0 } else { 0.0 });
        let quiet = self.bar.is_empty() || self.waits == Some(Waits::Unseen);
        let time = if quiet { Duration::ZERO } else { motion.popover() };
        let on = match self.spreading {
            _ if quiet => None,
            Some(b) => b.hurry(now).or(motion.spread().0),
            None if self.morph => motion.dock(),
            None => motion.room(),
        };
        if main != self.main && self.dock.is_some() && to.iter().any(|w| w.0 == self.main) {
            // The apps have gone to another group and left others behind: those keep the glass, and the apps get the one there or a new one.
            let there = self.wings.iter().position(|w| w.zone == main);
            let glass = match there {
                Some(n) => self.wings.remove(n).glass,
                None => {
                    let g = self.piece(st, anchor)?;
                    let live = self.live(|i| bar.zone(i) == main, hand, now);
                    let at = layout::dock(st, self.ctx, places).map(|d| d.0);
                    if let Some(r) = live.map(|r| self.around(r)).or(at.map(|r| px(r, k))) {
                        g.move_to(Shape { rect: r, radius: layout::DOCK_ROUND * k }, None)?;
                    }
                    g
                }
            };
            glass.matter(true, Duration::ZERO, Duration::ZERO)?;
            self.slab.Children()?.Remove(&glass.root)?;
            self.slab.Children()?.InsertAtTop(&glass.root)?;
            let old = std::mem::replace(&mut self.block, glass);
            self.wings.push(Wing { zone: self.main, glass: old, rect: Rect::default(), until: None });
        }
        self.main = main;
        for (zone, r) in &to {
            let found = self.wings.iter().position(|w| w.zone == *zone);
            let seen = !self.ctx.docked && st.turned(self.m.id).is_none();
            let n = match found {
                Some(n) => {
                    let w = &self.wings[n];
                    // It comes out of the strip as that gets shorter, and goes into it once that is under it.
                    let after = if seen { Duration::ZERO } else { time };
                    w.glass.matter(seen, time, after)?;
                    w.glass.move_at(shape(*r), on, now)?;
                    n
                }
                None => {
                    let glass = self.piece(st, anchor)?;
                    // Out of what its widgets lie on now, or in its place if they are in the hand or were not there.
                    match self.live(|i| bar.zone(i) == *zone, hand, now).filter(|_| on.is_some()) {
                        Some(live) if seen => {
                            glass.move_to(Shape { rect: self.around(live), radius: layout::DOCK_ROUND * k }, None)?;
                            glass.move_at(shape(*r), on, now)?;
                        }
                        _ => {
                            glass.move_to(shape(*r), None)?;
                            glass.matter(false, Duration::ZERO, Duration::ZERO)?;
                            glass.matter(seen, time, Duration::ZERO)?;
                        }
                    }
                    self.wings.push(Wing { zone: *zone, glass, rect: *r, until: None });
                    self.wings.len() - 1
                }
            };
            (self.wings[n].rect, self.wings[n].until) = (*r, None);
        }
        for w in self.wings.iter_mut().filter(|w| w.until.is_none() && !to.iter().any(|t| t.0 == w.zone)) {
            // Its widgets go to another piece. It takes them there, and is gone when they lie on that.
            // Until then it stays whole, or they would lie bare on the way. Only what hung on the hand leaves nothing that has to lie on something.
            let mine = |r: &Rect| w.rect.x <= r.cx() && r.cx() <= w.rect.right();
            let empty = !self.bar.iter().any(|b| !hand.contains(&b.0) && mine(&b.1.rect));
            let stays = if quiet || empty { time.mul_f32(0.4) } else { motion.making_room() };
            w.until = Some(now + stays + time);
            w.glass.matter(false, time, stays)?;
            let had = self.bar.iter().filter(|b| mine(&b.1.rect) && !hand.contains(&b.0)).filter_map(|b| places.iter().find(|p| p.0 == b.0));
            let goes = had.map(|p| p.1).reduce(|a, b| rect(a.x.min(b.x), a.y, a.right().max(b.right()) - a.x.min(b.x), a.h));
            if let Some(g) = goes {
                w.glass.move_at(shape(Rect { x: g.x, w: g.w, ..w.rect }), on, now)?;
            }
        }
        Ok(())
    }
    /// What lies under widgets that are at `r` now, in pixels.
    fn around(&self, r: Rect) -> Rect {
        let b = self.block.target().rect;
        let side = self.scale;
        rect(r.x - side, b.y, r.w + 2.0 * side, b.h)
    }
    fn piece(&self, st: &State, anchor: (f32, f32)) -> Result<Glass> {
        let g = Glass::new(&self.gfx, (self.m.w as f32, self.m.h as f32))?;
        g.style(&self.block_style, &st.pal, Duration::ZERO)?;
        g.set_anchor(anchor.0, anchor.1)?;
        self.slab.Children()?.InsertAtBottom(&g.root)?;
        g.show()?;
        Ok(g)
    }
    /// Those that are out of sight are let go of. Says when to look again.
    pub(super) fn tick_wings(&mut self, now: Instant) -> Option<Instant> {
        let slab = &self.slab;
        self.wings.retain(|w| {
            let gone = w.until.is_some_and(|t| now >= t);
            if gone {
                let _ = slab.Children().and_then(|k| k.Remove(&w.glass.root));
            }
            !gone
        });
        let ends = self.wings.iter().filter_map(|w| w.until);
        ends.chain(self.wings.iter().filter_map(|w| w.glass.tick(now).ok().flatten())).min()
    }
}
