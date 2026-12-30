// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Closing a window from Alt+Tab: with the cross on its picture, a key, or the button of the wheel. Its picture goes first, then the
//! window is asked to close as its own cross would ask it, and whoever stays after all gets its picture back. Nothing is ever ended by force.
use crate::app::{App, Tick};
use crate::input::Grab;
use crate::overlay::Slot;
use crate::state::{Act, What};
use crate::win::Button;
use smooth_core::i18n::tr;
use smooth_core::tips::Tip;
use smooth_platform::{frames, keys, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

/// Whoever is still there after that has something against it, or takes its time.
const PATIENCE: Duration = Duration::from_millis(1500);
/// How often to look whether it is gone.
const LOOK: u64 = 40;
/// While the pictures glide, a pointer that lies still closes nothing: another window has come to lie under it. And the second half of
/// a double click goes nowhere.
const GLIDES: Duration = Duration::from_millis(300);
const TWICE: Duration = Duration::from_millis(500);
/// A picture that has so little of its way left is where it belongs.
const NEAR: f32 = 0.0005;

/// How a window was closed from Alt+Tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Cross,
    Key,
    Wheel,
}
/// Why a window is still there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stays {
    /// It has a question, most likely whether to save.
    Asks,
    /// It has said nothing.
    Open,
    Hung,
    /// It runs as administrator and does not listen to us.
    Admin,
    /// Its own cross is greyed out.
    Fixed,
}
impl Stays {
    pub fn says(self) -> &'static str {
        match self {
            Stays::Asks => tr("Is waiting for your answer"),
            Stays::Open => tr("Still open"),
            Stays::Hung => tr("Not responding"),
            Stays::Admin => tr("Runs as administrator: close it from its own window"),
            Stays::Fixed => tr("Cannot be closed"),
        }
    }
    /// Asking it again leads nowhere, so there is no cross.
    fn for_good(self) -> bool {
        matches!(self, Stays::Admin | Stays::Fixed)
    }
}

/// What the panel has to know about it.
#[derive(Default)]
pub struct Closing {
    /// The only one there was is going: the panel stays as it is until that is certain.
    pub last: Option<isize>,
    /// A window has gone since the panel opened. From then on nothing of a window is painted on the panel, for it could not glide.
    pub lifted: bool,
    /// Those that were to close and did not.
    pub stay: Vec<(isize, Stays)>,
    /// The panel has nothing left to show, and goes softly.
    pub calm: bool,
    /// One short line at the foot of the panel, at its right. The pictures do not make room for it: the title does.
    pub foot: Option<String>,
}
impl Closing {
    pub fn why(&self, h: isize) -> Option<Stays> {
        self.stay.iter().find(|s| s.0 == h).map(|s| s.1)
    }
    pub fn can(&self, h: isize) -> bool {
        !self.why(h).is_some_and(Stays::for_good)
    }
}

/// One that is on its way.
pub struct Parting {
    h: isize,
    /// Whose it was when it was listed, and when that process began.
    pub whose: Option<wins::Whose>,
    began: u64,
    /// Where it was in the list, and how often something had been chosen by then.
    at: usize,
    choice: u32,
    begun: Instant,
    asked: bool,
}

impl Parting {
    /// It is still that window, and not another one that has got its number since.
    fn same(&self) -> bool {
        self.whose.as_ref().is_some_and(|w| wins::whose(self.h).as_ref() == Some(w) && wins::began(w.pid) == self.began)
    }
}

#[cfg(test)]
thread_local!(
    /// This one is to refuse, as one that runs as administrator would.
    pub static REFUSES: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
);
fn ask(h: isize) -> bool {
    #[cfg(test)]
    if REFUSES.get() == h {
        return false;
    }
    wins::close(h)
}

impl App {
    /// The one place that hears of every window that is closed from Alt+Tab, and how. Whoever has tips to give listens here.
    fn closed_from_switch(&mut self, how: How) {
        self.closed_how = Some(how);
        self.tip_known(Tip::Close);
    }
    /// Close a window that Alt+Tab shows.
    pub fn close_in_switch(&mut self, h: isize, how: How) {
        let Some(at) = self.st.switch.iter().position(|x| *x == h).filter(|_| !self.parting.iter().any(|p| p.h == h)) else { return };
        self.hide_tip();
        self.closed_at = Some(Instant::now());
        self.choices = self.choices.wrapping_add(1);
        let whose = self.makers.get(&h).cloned();
        let began = whose.as_ref().map_or(0, |w| wins::began(w.pid));
        let mut p = Parting { h, whose, began, at, choice: self.choices, begun: Instant::now(), asked: false };
        if !p.same() {
            // The one on the picture has gone already. Nobody is asked, only the picture goes.
            p.asked = true;
            return self.sets_out(p);
        }
        // Those that cannot go do not pretend to.
        if !frames::look(h).can_close {
            return self.stays(h, Stays::Fixed);
        }
        if wins::asks(h) {
            return self.stays(h, Stays::Asks);
        }
        if wins::hung(h) {
            // It hears of it when it is back.
            ask(h);
            return self.stays(h, Stays::Hung);
        }
        self.closed_from_switch(how);
        self.sets_out(p);
    }
    /// Its picture leaves, and the others close up.
    fn sets_out(&mut self, p: Parting) {
        let (h, at) = (p.h, p.at);
        self.st.closing.stay.retain(|s| s.0 != h);
        self.parting.push(p);
        if self.st.switch.len() > 1 {
            self.st.switch.remove(at);
            // The next one takes its place, and the one before if there is none.
            self.st.selected = (self.st.selected - (at < self.st.selected) as usize).min(self.st.switch.len() - 1);
            self.st.closing.lifted = true;
            self.pictures_glide();
        } else {
            self.st.closing.last = Some(h);
        }
        // What lies under the pointer now was not pointed at.
        self.switch_cursor = Some(self.pointer());
        self.switching = true;
        self.after(Tick::Parting, self.motion.folding().as_millis() as u64);
    }
    /// It is still there, and says why. Asked for the answer to its question, it is the one that is chosen, unless somebody has gone on.
    fn stays(&mut self, h: isize, why: Stays) {
        let st = &mut self.st;
        st.closing.stay.retain(|s| s.0 != h);
        st.closing.stay.push((h, why));
        if st.closing.last == Some(h) {
            st.closing.last = None;
        }
        if let Some(p) = self.parting.iter().position(|p| p.h == h).map(|i| self.parting.remove(i)) {
            if !st.switch.contains(&h) {
                let at = p.at.min(st.switch.len());
                st.switch.insert(at, h);
                if p.choice == self.choices {
                    st.selected = at;
                } else if at <= st.selected && st.switch.len() > 1 {
                    st.selected += 1;
                }
                self.switch_cursor = Some(self.pointer());
                self.pictures_glide();
            }
        }
        self.switching = true;
    }
    /// Ask those whose picture has gone, and see what has become of the others.
    pub fn partings(&mut self) {
        let (now, time) = (Instant::now(), self.motion.folding());
        let mut back = vec![];
        let was = self.parting.len();
        self.parting.retain_mut(|p| {
            let gone = now.saturating_duration_since(p.begun);
            if !p.asked {
                if gone + Duration::from_millis(2) < time {
                    return true;
                }
                p.asked = true;
                if !p.same() {
                    return false;
                }
                if !ask(p.h) {
                    back.push((p.h, Stays::Admin));
                    return true;
                }
            }
            if !wins::there(p.h) || !p.same() {
                return false;
            }
            if wins::asks(p.h) {
                back.push((p.h, Stays::Asks));
            } else if gone > PATIENCE {
                back.push((p.h, if wins::hung(p.h) { Stays::Hung } else { Stays::Open }));
            }
            true
        });
        if self.parting.len() < was {
            self.windows();
        }
        back.into_iter().for_each(|(h, why)| self.stays(h, why));
        if self.st.closing.last.is_some_and(|h| !self.parting.iter().any(|p| p.h == h)) {
            // That was the last one. There is nothing left to choose, whether Alt is held or not.
            self.st.closing.calm = true;
            keys::SWITCHING.store(false, Relaxed);
            self.end_switch(true);
        }
        if !self.parting.is_empty() {
            self.after(Tick::Parting, LOOK);
        }
    }
    /// The panel goes. Whoever was still to be asked is asked now.
    pub fn end_partings(&mut self) {
        let all = std::mem::take(&mut self.parting);
        for p in all.iter().filter(|p| !p.asked && p.same()) {
            ask(p.h);
        }
        if !all.is_empty() {
            self.after(Tick::Windows, 200);
        }
        self.cancel(Tick::Parting);
        let calm = self.st.closing.calm;
        self.st.closing = Closing { calm, ..Default::default() };
        (self.closed_at, self.glided) = (None, None);
    }
    /// The pictures are on their way to other places. What is pressed now is let go of: it would be another one when the button comes up.
    pub fn pictures_glide(&mut self) {
        self.glided = Some(Instant::now());
        if matches!(self.grab, Grab::Press { slot: Slot::Centre | Slot::Sheet, .. }) {
            self.let_go();
        }
    }
    /// A place in the panel is where a picture is going to, and not yet what is seen there.
    fn gliding(&self) -> bool {
        let time = self.motion.shut().map_or(Duration::ZERO, |s| Duration::from_secs_f32(s.settle(NEAR)));
        self.glided.is_some_and(|t| t.elapsed() < time)
    }
    /// Where letting go of Alt leads: not to one that is going.
    pub fn window_chosen(&self) -> Option<isize> {
        self.st.switch.get(self.st.selected).copied().filter(|h| self.st.closing.last != Some(*h))
    }

    /// Whether a press in the panel, or where it was until then, comes too soon after a window was closed to be meant for what lies there now.
    pub fn too_soon(&self, slot: Slot, act: &Act, button: Button) -> bool {
        if self.panel() != Some(&What::Switch) || !matches!(slot, Slot::Centre | Slot::Sheet) {
            return false;
        }
        let closes = button == Button::Middle || matches!(act, Act::CloseWindow(_));
        // However far the pointer has come: only what is really shown under it is closed.
        if closes && self.gliding() {
            return true;
        }
        if self.switch_cursor.is_none() {
            return false;
        }
        self.closed_at.is_some_and(|t| t.elapsed() < if closes { GLIDES } else { TWICE })
    }
    /// What a click in the panel does. Where no cross can be seen it is a click on the picture.
    pub fn as_seen(&self, slot: Slot, act: Act) -> Act {
        match act {
            Act::CloseWindow(h) if slot == Slot::Centre && !self.screens.iter().any(|s| s.crossed(h)) => Act::Window(h),
            act => act,
        }
    }
    /// The cross is on the chosen picture: plain under the pointer, and faint a moment later for those who go by keys.
    pub fn show_cross(&mut self) {
        let at = self.shown.panel.as_ref().filter(|p| p.what == What::Switch).map(|p| p.monitor);
        let Some(n) = at.and_then(|m| self.screens.of_monitor(m)) else { return };
        let on = self.window_chosen().filter(|h| self.st.closing.can(*h));
        let s = &self.screens[n];
        let hit = self.hover.filter(|h| h.0 == s.input && h.1 == Slot::Centre && self.switch_cursor.is_none()).and_then(|h| s.spot(h.1, h.2?));
        let (here, lit) = match hit.map(|(s, _)| &s.act) {
            Some(Act::Window(h)) => (Some(*h) == on, false),
            Some(Act::CloseWindow(h)) => (Some(*h) == on, Some(*h) == on),
            _ => (false, false),
        };
        let (st, motion) = (&self.st, self.motion);
        self.screens[n].cross(st, motion, on, here, lit);
    }
}
