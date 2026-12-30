// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What is new in a version, once somebody looks at it: page after page by itself, until they touch anything.
use super::*;
use crate::views::update::{page, pages, plays, stays};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

impl App {
    fn reads(&self) -> Option<usize> {
        let p = self.shown.panel.as_ref().filter(|p| p.what == What::Update)?;
        self.screens.iter().position(|s| s.m.id == p.monitor)
    }
    /// Somebody has opened them.
    pub fn notes_open(&mut self) {
        if self.st.update.newer().is_none() {
            self.news_seen();
        }
        self.st.update.asks = self.may_ask_again();
        let moves = self.motion.follow().is_some();
        let u = &mut self.st.update;
        (u.page, u.turn, u.runs) = (0, 0, moves);
        self.turns();
        self.later(Tick::Perform, 0);
    }
    /// How long this one stays, if it goes on by itself at all. While the panel is only being made ready, nobody knows its screen.
    fn turns(&mut self) {
        let long = match self.reads() {
            Some(n) => stays(&self.st, self.screens[n].ctx),
            None => self.screens.iter().find_map(|s| stays(&self.st, s.ctx)),
        };
        match long.filter(|_| self.st.update.runs) {
            Some(d) => self.later(Tick::Turn, d.as_millis() as u64),
            None => self.cancel(Tick::Turn),
        }
    }
    /// The time of this one is over.
    pub fn next_page(&mut self) {
        let Some(n) = self.reads() else { return };
        let ctx = self.screens[n].ctx;
        if self.st.update.runs && stays(&self.st, ctx).is_some() {
            self.turn_to(page(&self.st, ctx).0 + 1, false);
        }
    }
    /// `by_hand`: from now on nothing goes on by itself.
    pub fn turn_to(&mut self, i: usize, by_hand: bool) {
        let u = &mut self.st.update;
        (u.page, u.turn, u.runs) = (i, u.turn + 1, u.runs && !by_hand);
        self.dirty |= topic::UPDATE;
        self.later(Tick::Perform, 0);
        self.turns();
    }
    /// What they say to the question about the welcome. That is all they are asked: the next time it is not among the pages.
    pub fn notes_answered(&mut self, yes: bool) {
        self.rewelcomed();
        if yes {
            return self.tour_again();
        }
        let Some(n) = self.reads() else { return };
        let next = page(&self.st, self.screens[n].ctx).0 + 1;
        if next < pages(&self.st, self.screens[n].ctx) {
            self.turn_to(next, false);
        } else {
            self.close(true);
        }
    }
    /// Somebody looks at this one, and wants it to stay.
    pub fn notes_held(&mut self) {
        if self.st.update.runs && self.reads().is_some() {
            self.st.update.runs = false;
            self.cancel(Tick::Turn);
            self.dirty |= topic::UPDATE;
        }
    }
    /// Up and down, or left and right, lead through the pages. Whatever is pressed, it stays then.
    pub fn notes_key(&mut self, k: VIRTUAL_KEY) -> bool {
        let Some(n) = self.reads() else { return false };
        self.notes_held();
        let ctx = self.screens[n].ctx;
        let (all, (at, _)) = (pages(&self.st, ctx), page(&self.st, ctx));
        if all < 2 {
            return false;
        }
        let to = match k {
            VK_DOWN | VK_RIGHT => (at + 1).min(all - 1),
            VK_UP | VK_LEFT => at.saturating_sub(1),
            VK_HOME => 0,
            VK_END => all - 1,
            _ => return false,
        };
        if to != at {
            self.turn_to(to, true);
            self.focus = None;
            let says = crate::views::update::says(&self.st, ctx, to);
            crate::uia::announce(self, &says);
        }
        true
    }
    /// What goes on in the scene that is there. Nothing at all once the panel is closed.
    pub fn perform(&mut self) {
        let Some(n) = self.reads() else { return };
        match self.screens[n].perform(&self.st, self.motion) {
            Ok(Some(d)) => self.later(Tick::Perform, d.as_millis().max(16) as u64),
            // The panel is still unfolding, and what is on it is not there yet.
            Ok(None) if plays(&self.st, self.screens[n].ctx) && !self.screens[n].performs() => self.later(Tick::Perform, 30),
            _ => {}
        }
        if !self.st.wanted.borrow().is_empty() {
            self.dirty |= topic::PLACES;
        }
    }
}
