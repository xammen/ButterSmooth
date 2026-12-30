// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Alt+Tab in the bar. The row of windows is painted before anybody asks for it, and kept out of sight: to show it, a few
//! things in the compositor change, all of them with one picture of the screen. See `views::switcher`.
use super::*;
use crate::views::switcher::{self, DIM};
use crate::views::topic;

/// How far something of the bar can be seen while the windows are there.
fn left(p: Option<&switcher::Place>, covered: bool) -> f32 {
    match p {
        None => 1.0,
        Some(p) if p.whole || covered => 0.0,
        Some(_) => DIM,
    }
}

impl Overlay {
    /// The widgets with what lies on one ground with them, from left to right, as far as they are to be seen.
    fn units(&self) -> Vec<(Vec<Island>, Rect)> {
        let mut out: Vec<(Vec<Island>, Rect)> = vec![];
        let seen = self.bar.iter().filter(|b| b.0 != Island::Tools && b.1.rect.w > 0.0 && self.shows(b.0));
        for (i, s) in seen {
            let run = self.grounds.iter().find(|g| !g.leaving && g.run.who.contains(i));
            match out.iter_mut().find(|o| run.is_some_and(|g| g.run.who.contains(&o.0[0]))) {
                Some((who, r)) => {
                    who.push(*i);
                    let x = r.x.min(s.rect.x);
                    // As high as an ordinary widget, not as the music.
                    *r = rect(x, r.y, r.right().max(s.rect.right()) - x, r.h);
                }
                None => out.push((vec![*i], s.rect)),
            }
        }
        out.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        out
    }
    fn room_for_windows(&self, st: &State) -> switcher::Place {
        let least = self.sheet.as_ref().map_or(0.0, |s| s.rect.w);
        let units = self.units();
        let bar = st.bar(self.m.id);
        if bar.spread() && !(st.cfg.bar.dock() && self.ctx.docked) {
            // It fits on what the apps lie on, or all of the bar makes room.
            let near: Vec<_> = units.iter().filter(|u| bar.zone(u.0[0]) == self.main).cloned().collect();
            let mut p = switcher::place(st, &self.gfx.shared, self.ctx, &near, true, least);
            if p.whole {
                p.covers = units.into_iter().flat_map(|u| u.0).collect();
            }
            return p;
        }
        switcher::place(st, &self.gfx.shared, self.ctx, &units, true, least)
    }
    /// The row for these windows, painted at its place and out of sight.
    fn row_of(&self, st: &State, motion: Motion, p: &switcher::Place, was: Option<Box<Surface>>) -> Result<Box<Surface>> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let s = match was {
            Some(mut s) => {
                // Out of sight nothing glides.
                s.page.unmark();
                s.update(&cx, &What::Switch, p.r, topic::VIEW, None)?;
                s
            }
            None => {
                let style = if st.cfg.bar.dock() { &self.block_style } else { &self.style };
                let s = Surface::new(&cx, style, (self.m.w as f32, self.m.h as f32), &What::Switch, p.r, (0.5, 0.5))?;
                s.glass.hide()?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s
            }
        };
        s.glass.matter(p.own, Duration::ZERO, Duration::ZERO)?;
        Ok(s)
    }
    /// Alt is down: have the row ready, in case Tab follows.
    pub fn ready(&mut self, st: &State, motion: Motion) -> Result<()> {
        if !self.centre.as_ref().is_some_and(|c| c.on) {
            if self.side == Side::Here && !st.switch.is_empty() {
                let p = self.room_for_windows(st);
                let was = self.kept.take();
                self.kept = Some(self.row_of(st, motion, &p, was)?);
            }
            self.centre(st, motion, topic::VIEW)?;
            self.wait_for_tab();
        }
        Ok(())
    }
    /// Show the windows here or not, or what is new about them. Nothing else on the screen is painted for it.
    pub fn switch(&mut self, st: &State, motion: Motion, on: bool, dirty: u32) -> Result<()> {
        if !on {
            if self.centre.as_ref().is_some_and(|c| c.on) {
                self.reveal(st, false).and(self.end_row(st.closing.calm.then(|| motion.folding())))?;
                self.catch(st);
            }
            return Ok(());
        }
        self.centre(st, motion, dirty)?;
        if self.side == Side::Here && !st.switch.is_empty() {
            self.row(st, motion, dirty)?;
        } else {
            // Without windows the bar has nothing to make room for: the panel says so, and once is enough.
            // Whoever has hidden the bar does not want a piece of it back for this. The pictures are enough.
            self.end_row(None)?;
        }
        self.reveal(st, true)?;
        self.catch(st);
        Ok(())
    }
    /// `calm`: the last window has gone, and nobody waits for anything.
    fn end_row(&mut self, calm: Option<Duration>) -> Result<()> {
        // Only a screen has a bar; the window of the settings has its page there.
        let Some(s) = self.sheet.take_if(|s| s.what == What::Switch) else { return Ok(()) };
        let calm = calm.unwrap_or_default();
        let done = s.glass.dim(calm);
        if std::mem::take(&mut self.lifted) || !calm.is_zero() {
            // It is another page since then, and the next time there would be a change to be seen on it.
            self.leaving.push((s, None));
        } else {
            self.kept = Some(s);
        }
        done.and(self.make_room(None, calm))
    }
    /// The windows in the bar.
    fn row(&mut self, st: &State, motion: Motion, dirty: u32) -> Result<()> {
        let p = self.room_for_windows(st);
        if let Some(s) = &mut self.sheet {
            let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
            if s.rect != p.r {
                s.page.unmark();
            }
            s.update(&cx, &What::Switch, p.r, dirty, None)?;
            s.glass.matter(p.own, Duration::ZERO, Duration::ZERO)?;
        } else {
            let was = self.kept.take();
            let s = self.row_of(st, motion, &p, was)?;
            s.glass.show()?;
            self.sheet = Some(s);
        }
        self.make_room(Some(p), Duration::ZERO)
    }
    /// Clicks go to what is there now.
    fn catch(&mut self, st: &State) {
        if self.talk.is_none() && self.glassy(st) != self.region {
            self.unmasked = Some(Instant::now() + SOON);
        }
    }
    fn make_room(&mut self, p: Option<switcher::Place>, time: Duration) -> Result<()> {
        if p.is_none() && self.windows_at.is_none() {
            return Ok(());
        }
        let show = |v: &ContainerVisual, to: f32| fade(v, None, to, time, Duration::ZERO);
        let covered = |who: &[Island]| p.as_ref().is_some_and(|p| who.iter().any(|i| p.covers.contains(i)));
        // What is not to be seen anyway has gone over the edge, and stays there.
        for (i, c) in self.carriers.iter().filter(|c| self.shows(c.0)) {
            show(&c.visual, left(p.as_ref(), covered(&[*i])))?;
        }
        for g in self.grounds.iter().filter(|g| !g.leaving && g.run.who.iter().any(|i| self.shows(*i))) {
            show(&g.carrier.visual, left(p.as_ref(), covered(&g.run.who)))?;
        }
        show(&self.slab, if p.as_ref().is_some_and(|p| p.whole) { 0.0 } else { 1.0 })?;
        self.windows_at = p;
        Ok(())
    }
    /// Let go of all that waits out of sight.
    pub fn forget_row(&mut self) {
        self.forget_centre();
        if let Some(s) = self.kept.take() {
            let _ = self.panels.Children().and_then(|c| c.Remove(&s.glass.root));
        }
    }
    /// The smallest change that can be seen, to compare with.
    #[cfg(test)]
    pub fn nudge(&self, to: f32) {
        self.slab.SetOpacity(to).unwrap();
    }
    #[cfg(test)]
    pub fn windows_at(&self) -> Option<&switcher::Place> {
        self.windows_at.as_ref()
    }
}
