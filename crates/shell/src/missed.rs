// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What came while the computer was locked is told once, when the bar can be seen again: one message as it is, several as a
//! number that leads to the list. Only which ones came is kept; what they say is in the list.
use crate::app::{App, Tick};
use crate::state::*;
use crate::views::topic;
use smooth_core::i18n::plural;
use smooth_platform::{notify, tray, util};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

/// Windows takes a moment to leave the lock screen.
const SETTLES: u64 = 900;

/// What is to be said now.
#[derive(Debug)]
pub enum Back {
    Nothing,
    One(Box<notify::Note>),
    Several(u64),
}

/// A balloon of the tray that came meanwhile: which words it had, not the words, when, from whom, and the icon that hears of a click.
pub type Balloon = (u64, i64, String, tray::Icon);

fn words(n: &notify::Note) -> u64 {
    let mut h = DefaultHasher::new();
    (&n.title, &n.body).hash(&mut h);
    h.finish()
}
/// A code is soon old, and is never shown late.
fn is_code(n: &notify::Note) -> bool {
    smooth_core::codes::find(&format!("{}\n{}", n.title, n.body)).is_some()
}
/// What to do now; `None`: wait for what is being said. Whether to drop it is decided first.
fn due(back: Back, hidden: bool, standing: bool) -> Option<Back> {
    match back {
        _ if hidden => Some(Back::Nothing),
        Back::Nothing => Some(Back::Nothing),
        _ if standing => None,
        back => Some(back),
    }
}
/// A message would have stood beside the clock, and nobody was there to see it.
fn remember(missed: &mut Vec<u32>, n: &notify::Note) {
    // Without a number it cannot be found again.
    if n.id != 0 && !missed.contains(&n.id) && !is_code(n) {
        missed.push(n.id);
    }
}

impl State {
    /// The icon of the balloon this message was made of, whichever of the two came first. Another app with the same words is not meant.
    fn heard(&self, balloons: &[Balloon], n: &notify::Note) -> Option<tray::Icon> {
        balloons.iter().rev().find(|b| b.0 == words(n) && (b.1 - n.at).abs() <= 4 && self.may_be_from(&b.2, n)).map(|b| b.3.clone())
    }
    /// Of those that came, what is still worth telling.
    pub fn back(&self, missed: &[u32]) -> Back {
        if !self.cfg.alerts.in_pill || self.quiet() {
            return Back::Nothing;
        }
        // Gone from the list: put away here or on another device. And it may say something else by now.
        let mut left = self.notes.iter().filter(|n| missed.contains(&n.id) && !self.seen.contains(&n.id) && !self.muted(n) && !is_code(n));
        match (left.next(), left.count() as u64) {
            (None, _) => Back::Nothing,
            (Some(n), 0) => Back::One(Box::new(n.clone())),
            (Some(_), more) => Back::Several(more + 1),
        }
    }
}

/// The one line for several.
pub fn line(n: u64) -> notify::Note {
    let title = plural(n, "message while you were away", "messages while you were away");
    notify::Note { id: 0, app: smooth_core::NAME.into(), aumid: String::new(), title, body: String::new(), at: util::now(), face: None, link: None, launch: None, tray: None }
}

impl App {
    pub fn missed_one(&mut self, n: &notify::Note) {
        remember(&mut self.missed, n);
    }
    pub fn missed_balloon(&mut self, n: &notify::Note) {
        let Some(icon) = n.tray.clone() else { return };
        // A program that goes on and on is not kept count of.
        if self.balloons.len() >= 16 {
            self.balloons.remove(0);
        }
        self.balloons.push((words(n), n.at, self.st.sender(n), icon));
    }
    /// Unlocked, or the screen is on: soon the bar can be seen.
    pub fn missed_soon(&mut self) {
        if self.locked {
            return;
        }
        if self.missed.is_empty() {
            self.balloons.clear();
        } else {
            self.later(Tick::Missed, SETTLES);
        }
    }
    pub fn tell_missed(&mut self) {
        // Locked again, or dark: the next time.
        if self.locked || !self.visible {
            return;
        }
        if self.missed.is_empty() {
            return self.balloons.clear();
        }
        // Over a game or a full screen nothing is said, and it is not said later either.
        let hidden = self.game || self.screens.iter().all(|s| self.covered.contains(&s.m.id));
        let standing = self.st.toast.as_ref().is_some_and(|t| t.until > Instant::now());
        // What is being said is not cut off.
        let Some(back) = due(self.st.back(&self.missed), hidden, standing) else { return self.later(Tick::Missed, 1000) };
        self.missed.clear();
        let balloons = std::mem::take(&mut self.balloons);
        let (note, to) = match back {
            Back::Nothing => return,
            Back::One(mut n) => {
                n.tray = self.st.heard(&balloons, &n).or(n.tray);
                (*n, To::Sender)
            }
            Back::Several(n) => (line(n), To::List),
        };
        if to == To::List {
            crate::uia::announce(self, &note.title);
        }
        self.st.toast = Some(Toast { note, until: Instant::now() + Duration::from_secs(self.st.cfg.alerts.seconds as u64), to });
        self.dirty |= topic::NOTES;
    }
    /// The list is open: the line that leads there has nothing left to say.
    pub fn missed_read(&mut self) {
        if self.st.toast.as_ref().is_some_and(|t| t.to == To::List) {
            self.st.toast = None;
            self.dirty |= topic::NOTES;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st() -> State {
        let mut st = crate::render::demo(true, None, None);
        (st.timer, st.cfg.alerts.do_not_disturb, st.cfg.alerts.in_pill) = (None, false, true);
        crate::notes::made(&mut st, "apps");
        st.seen = Default::default();
        st
    }
    /// What would be said about these, in short.
    fn says(st: &State, missed: &[u32]) -> (u32, u64) {
        match st.back(missed) {
            Back::Nothing => (0, 0),
            Back::One(n) => (n.id, 1),
            Back::Several(n) => (0, n),
        }
    }

    #[test]
    fn one_is_shown_and_several_are_counted() {
        let st = st();
        assert_eq!(says(&st, &[]), (0, 0));
        assert_eq!(says(&st, &[13]), (13, 1));
        assert_eq!(says(&st, &[11, 13, 14]), (0, 3));
    }
    #[test]
    fn what_is_gone_or_seen_or_muted_does_not_count() {
        let mut st = st();
        assert_eq!(says(&st, &[99]), (0, 0), "put away on another device");
        assert_eq!(says(&st, &[99, 13]), (13, 1));
        st.seen = [13].into();
        assert_eq!(says(&st, &[13, 14]), (14, 1));
        st.cfg.alerts.muted = vec![st.sender(&st.notes[3])];
        assert_eq!(says(&st, &[13, 14]), (0, 0));
    }
    #[test]
    fn nothing_is_said_to_somebody_who_wants_quiet() {
        let mut st = st();
        st.cfg.alerts.do_not_disturb = true;
        assert_eq!(says(&st, &[11, 13]), (0, 0));
        (st.cfg.alerts.do_not_disturb, st.cfg.alerts.in_pill) = (false, false);
        assert_eq!(says(&st, &[11, 13]), (0, 0));
    }
    #[test]
    fn only_numbers_are_kept_each_once_and_no_code() {
        let st = st();
        let mut missed = vec![];
        // Locked, told twice, unlocked for a moment too short to tell it, locked again.
        remember(&mut missed, &st.notes[0]);
        remember(&mut missed, &st.notes[0]);
        remember(&mut missed, &st.notes[2]);
        assert_eq!(missed, [11, 13]);
        let mut code = st.notes[1].clone();
        (code.title, code.body) = ("GitHub".into(), "Your verification code is 482913".into());
        assert!(smooth_core::codes::find(&format!("{}\n{}", code.title, code.body)).is_some());
        remember(&mut missed, &code);
        remember(&mut missed, &notify::Note { id: 0, ..st.notes[3].clone() });
        assert_eq!(missed, [11, 13]);
    }
    #[test]
    fn what_became_a_code_meanwhile_is_neither_shown_nor_counted() {
        let mut st = st();
        (st.notes[0].title, st.notes[0].body) = ("GitHub".into(), "Your verification code is 482913".into());
        assert_eq!(says(&st, &[11]), (0, 0));
        assert_eq!(says(&st, &[11, 13]), (13, 1));
    }
    #[test]
    fn dropping_is_decided_before_waiting() {
        let one = || st().back(&[13]);
        assert!(matches!(due(one(), true, true), Some(Back::Nothing)), "in a game, with something still standing");
        assert!(matches!(due(Back::Nothing, false, true), Some(Back::Nothing)));
        assert!(due(one(), false, true).is_none());
        assert!(matches!(due(one(), false, false), Some(Back::One(_))));
    }
    #[test]
    fn a_balloon_is_found_again_by_its_words_and_time_and_sender() {
        let st = st();
        let filed = st.notes[0].clone();
        let mut icon = tray::Icon::default();
        icon.hwnd = 7;
        let from = st.sender(&filed);
        assert!(st.app(&from).is_some(), "an app Windows knows");
        let kept = |at: i64, from: &str| [(words(&filed), at, from.to_string(), icon.clone())];
        assert_eq!(st.heard(&kept(filed.at + 4, &from), &filed).map(|i| i.hwnd), Some(7));
        assert_eq!(st.heard(&kept(filed.at - 4, &from), &filed).map(|i| i.hwnd), Some(7));
        assert!(st.heard(&kept(filed.at + 5, &from), &filed).is_none());
        assert!(st.heard(&kept(filed.at, &from), &st.notes[2]).is_none());
        assert!(st.heard(&kept(filed.at, "another.exe"), &filed).is_none(), "the same words of another app");
    }
}
