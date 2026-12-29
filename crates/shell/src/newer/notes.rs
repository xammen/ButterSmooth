// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What is new in a version, once somebody looks at it: page after page by itself, until they touch anything.
use super::*;
use crate::showcase::STAYS;
use crate::views::update::{alone, page, pages};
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
        let moves = self.motion.follow().is_some();
        let u = &mut self.st.update;
        (u.page, u.turn, u.runs) = (0, 0, moves);
        self.later(Tick::Turn, STAYS.as_millis() as u64);
        self.later(Tick::Perform, 0);
    }
    /// The time of this one is over.
    pub fn next_page(&mut self) {
        let Some(n) = self.reads() else { return };
        let ctx = self.screens[n].ctx;
        let (at, reads) = page(&self.st, ctx);
        if self.st.update.runs && !reads && !alone(&self.st, ctx) && at + 1 < pages(&self.st, ctx) {
            self.turn_to(at + 1, false);
        }
    }
    /// `by_hand`: from now on nothing goes on by itself.
    pub fn turn_to(&mut self, i: usize, by_hand: bool) {
        let u = &mut self.st.update;
        (u.page, u.turn, u.runs) = (i, u.turn + 1, u.runs && !by_hand);
        self.dirty |= topic::UPDATE;
        self.later(Tick::Perform, 0);
        if self.st.update.runs {
            self.later(Tick::Turn, STAYS.as_millis() as u64);
        } else {
            self.cancel(Tick::Turn);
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
        if let Ok(Some(d)) = self.screens[n].perform(&self.st, self.motion) {
            self.later(Tick::Perform, d.as_millis().max(16) as u64);
        }
        if !self.st.wanted.borrow().is_empty() {
            self.dirty |= topic::PLACES;
        }
    }
}
