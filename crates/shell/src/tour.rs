// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The few questions of the very first start, on a card over the bar. Which there are is `core::tour`, how they look is
//! `views/welcome.rs`.
//!
//! The card stays until somebody answers or skips it. Whatever else is opened meanwhile takes its place, and it comes back when
//! that is closed: the keys that are asked about can be tried right there.
use crate::app::{App, Tick};
use crate::state::*;
use crate::surface::{Poke, STEP};
use smooth_core::i18n::tr;
use smooth_core::tour::{self, Choice, Moment};
use smooth_platform::taskbar;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[cfg(test)]
mod live;

/// How long the other screens are seen as they are before they get lighter. In milliseconds.
const MELTS: u64 = 1100;
/// How long the taskbar of Windows is there.
const PEEKS: u64 = 2800;
/// How long after something else has closed the card is back, and how often to look where it has to wait.
const BACK: u64 = 220;
const WAITS: u64 = 700;
const COVERED: u64 = 5000;
/// How long the last word stays.
const SAYS: u64 = 4500;

impl App {
    pub fn on_tour(&self) -> bool {
        self.st.tour.is_some() && matches!(self.panel(), Some(What::Welcome(_)))
    }
    /// Show the card, for the first time or again.
    pub fn tour_goes_on(&mut self) {
        if self.st.cfg.general.welcomed {
            return self.tour_said();
        }
        let main = self.st.main;
        let busy = self.first.is_some() || self.coming.is_some() || self.shown.menu.is_some() || self.panel().is_some_and(|p| !matches!(p, What::Welcome(_)));
        if self.covered.contains(&main) || self.game {
            // It would bring the bar back over it.
            return self.later(Tick::Tour, COVERED);
        }
        if busy {
            return self.later(Tick::Tour, WAITS);
        }
        let mut t = self.st.tour.unwrap_or(Tour { boot: true, ..Default::default() });
        if !t.at.applies(self.st.plugs.len()) {
            t.at = Moment::Ready;
        }
        self.st.tour = Some(t);
        let what = What::Welcome(t.at as u8);
        if self.panel() == Some(&what) {
            return;
        }
        self.open(what, Some(main), None);
        crate::uia::announce(self, crate::views::welcome::title_of(&self.st, t.at));
        self.cancel(Tick::Melt);
        if t.at == Moment::Screens && !t.touched && tour::others(&self.st.cfg.bar, &self.st.plugs) == Some(Choice::Same) {
            // First they are seen as they are.
            self.later(Tick::Melt, if self.motion.reduced { 0 } else { MELTS });
        }
    }
    /// The other screens get lighter before one's eyes. One click takes it back.
    pub fn tour_melts(&mut self) {
        if self.on_tour() && self.st.tour.is_some_and(|t| t.at == Moment::Screens && !t.touched) {
            self.others_get(Choice::Light);
        }
    }
    fn others_get(&mut self, to: Choice) {
        let plugs = self.st.plugs.clone();
        self.cancel(Tick::Melt);
        if let Some(t) = &mut self.st.tour {
            t.touched = true;
        }
        self.set(|c| tour::choose(&mut c.bar, &plugs, to));
    }

    pub fn tour(&mut self, go: Go) {
        let Some(t) = self.st.tour else { return };
        let n = self.st.plugs.len();
        let to = match go {
            Go::Next => match t.at.next(n) {
                Some(m) => Some(m),
                None => return self.tour_over(true),
            },
            Go::Back => t.at.back(n),
            Go::To(m) => Some(m).filter(|m| m.applies(n)),
            Go::Skip => return self.tour_over(false),
            Go::Put(i, on) => {
                self.set(|c| {
                    tour::put(&mut c.bar, i, on);
                    c.mail.offered |= i == smooth_core::config::Island::Mail;
                });
                None
            }
            Go::Others(c) => {
                self.others_get(c);
                None
            }
            Go::Turn(m) => {
                let plugs = self.st.plugs.clone();
                self.cancel(Tick::Melt);
                self.st.tour = Some(Tour { touched: true, ..t });
                self.set(|c| tour::turn(&mut c.bar, &plugs, m));
                None
            }
            Go::Boot => {
                self.st.tour = Some(Tour { boot: !t.boot, ..t });
                None
            }
            Go::Peek => {
                self.peek(!t.peeks);
                None
            }
        };
        self.dirty |= crate::views::topic::VIEW;
        if let Some(m) = to.filter(|m| *m != t.at) {
            self.peek(false);
            if let Some(t) = &mut self.st.tour {
                t.at = m;
            }
            self.tour_goes_on();
        }
    }
    /// `done`: to the end. Either way it is not shown again, and everything stays as it was left.
    fn tour_over(&mut self, done: bool) {
        self.peek(false);
        let Some(t) = self.st.tour.take() else { return };
        [Tick::Tour, Tick::Melt].into_iter().for_each(|t| self.cancel(t));
        self.set(|c| c.general.welcomed = true);
        if done && t.boot != self.st.autostart && !crate::install::borrowed() {
            self.act(Act::Autostart(t.boot), self.keyboard());
        }
        self.close(true);
        if done {
            // It has gone into the block of Start, which says so.
            self.poke(crate::views::bar::START, Poke::Hop(STEP));
        } else {
            let main = self.st.main;
            let from = self.screen(main).and_then(|s| s.island(smooth_core::config::Island::Status)).unwrap_or_default();
            self.shown.tip = Some(crate::overlay::Panel { what: What::Tip(last_word().into()), monitor: main, from });
            self.later(Tick::Tour, SAYS);
        }
    }
    /// The last word has been read.
    fn tour_said(&mut self) {
        if self.shown.tip.as_ref().is_some_and(|p| p.what == What::Tip(last_word().into())) {
            self.shown.tip = None;
            self.dirty |= crate::views::topic::VIEW;
        }
    }

    /// The taskbar of Windows for a moment, in the place of the bar, or away with it again. The strip of the bar goes as well, so
    /// this is the same as if somebody had quit; and should the program end meanwhile, there is nothing left to put back.
    pub fn peek(&mut self, on: bool) {
        let Some(t) = self.st.tour.as_mut().filter(|t| t.peeks != on) else { return };
        t.peeks = on;
        self.cancel(Tick::Peek);
        let real = !self.run.trial && self.st.cfg.general.replace_taskbar;
        if on {
            self.later(Tick::Peek, PEEKS);
            if real {
                let time = self.motion.soft();
                taskbar::give_back_softly(time.mul_f32(0.4), time.mul_f32(0.6));
            }
        } else if real {
            taskbar::hide(vec![], self.motion.ground(), || {});
            self.after(Tick::Cover, 500);
        }
        self.reserve();
        self.aside();
        self.dirty |= crate::views::topic::VIEW;
    }
    pub fn peeks(&self) -> bool {
        self.st.tour.is_some_and(|t| t.peeks)
    }

    /// The keys that mean something on the card. Says whether this was one.
    pub fn tour_key(&mut self, k: VIRTUAL_KEY, chosen: bool) -> bool {
        let Some(t) = self.st.tour.filter(|_| self.on_tour()) else { return false };
        let look = &self.st.cfg.look;
        match k {
            VK_ESCAPE => self.tour(Go::Skip),
            VK_BACK => self.tour(Go::Back),
            VK_RETURN if !chosen => self.tour(Go::Next),
            // The arrows choose as long as nothing is chosen with Tab.
            VK_LEFT | VK_RIGHT if !chosen && t.at == Moment::Style => {
                let now = tour::STYLES.iter().position(|s| *s == look.scheme);
                let to = now.map_or(0, |n| if k == VK_RIGHT { (n + 1).min(tour::STYLES.len() - 1) } else { n.saturating_sub(1) });
                if let Some(i) = smooth_core::theme::ALL.iter().position(|t| t.id == tour::STYLES[to]) {
                    self.wear(i, None);
                }
            }
            VK_LEFT | VK_RIGHT if !chosen && t.at == Moment::Screens => {
                let now = tour::others(&self.st.cfg.bar, &self.st.plugs).unwrap_or(Choice::Light);
                self.tour(Go::Others(now.step(k == VK_RIGHT)));
            }
            _ => return false,
        }
        true
    }
    /// Something is closed, or the screens are other ones now: the card has its place again.
    pub fn tour_may_come(&mut self) {
        if self.st.tour.is_some() {
            self.later(Tick::Tour, BACK);
        }
    }
}
fn last_word() -> &'static str {
    tr("You can change all of this in the settings")
}
