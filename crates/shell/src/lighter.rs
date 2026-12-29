// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Asked once, in the place of the music on one of the other screens: could those do with less? Nothing changes by itself,
//! and whoever does not answer is not asked again.
use crate::app::{App, Tick};
use crate::overlay::Side;
use crate::resume::{Ask, Asked};
use crate::views::topic;
use smooth_core::guest::Steps;
use smooth_platform::util;

/// First somebody comes to see the bar as they know it. In milliseconds.
const FIRST: u64 = 3 * 60_000;
/// Not a good moment: look again after so long.
const AGAIN: u64 = 60_000;
/// Nobody has said anything for so long, so that is an answer.
const STAYS: u64 = 10 * 60_000;

impl App {
    /// The screens or their widgets are other ones now.
    pub fn think_of_others(&mut self) {
        let bar = &self.st.cfg.bar;
        let at = bar.could_be_lighter(&self.st.plugs);
        if self.st.guests.others.as_ref().is_some_and(|o| at != Some(o.0)) {
            return self.others_answered();
        }
        if at.is_some() && !bar.others_offered && !self.waiting(Tick::Others) {
            self.after(Tick::Others, FIRST);
        }
    }
    /// It is time to ask, or that was for nothing.
    pub fn about_others(&mut self) {
        if self.st.guests.others.is_some() {
            return self.others_answered();
        }
        let bar = &self.st.cfg.bar;
        let Some(m) = bar.could_be_lighter(&self.st.plugs).filter(|_| !bar.others_offered) else { return };
        let seen = self.screen(m).is_some_and(|s| s.side == Side::Here) && !self.covered.contains(&m) && !self.game;
        let busy = self.st.guests.first().is_some() || self.shown.panel.is_some() || self.shown.menu.is_some() || self.st.arranging.is_some();
        if !seen || busy || !self.st.cfg.general.welcomed || util::idle_seconds() >= 20 && !self.run.hands_off {
            return self.after(Tick::Others, AGAIN);
        }
        let steps = if self.motion.reduced { Steps::all() } else { Steps::default() };
        self.st.guests.others = Some((m, Asked { what: Ask::Others, apps: vec![], steps }));
        // Once is once, also if the computer is shut down now.
        self.set(|c| c.bar.others_offered = true);
        crate::uia::announce(self, &crate::views::resume::question(Ask::Others));
        self.later(Tick::Steps, Steps::begins());
        self.later(Tick::Others, STAYS);
        self.dirty |= topic::PILL;
    }
    pub fn lightened(&mut self, yes: bool) {
        self.others_answered();
        if yes {
            let plugs = self.st.plugs.clone();
            self.set(|c| c.bar.lighten(&plugs));
        }
    }
    fn others_answered(&mut self) {
        self.cancel(Tick::Others);
        if self.st.guests.others.take().is_some() {
            self.dirty |= topic::PILL;
        }
    }
}
