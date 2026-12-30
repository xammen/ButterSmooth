// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Small tips about gestures nobody would guess: which there are, what has to happen before one is worth its line, and when all of them
//! keep quiet. Each is there twice in a life at most, and never once somebody has done what it says. What is kept is how often each was
//! seen and what is known; what was counted on the way there is forgotten with the program.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// As long as the program runs.
const SESSION: i64 = i64::MAX;

/// How often one is shown, and how long after the first time the second one may be.
pub const TIMES: u8 = 2;
const APART: i64 = 3 * DAY;
/// How long all of them are quiet after the welcome, and after each other. A little less than a day, for those who come at nine and then
/// at half past eight.
const WELCOMED: i64 = 4 * HOUR;
const EACH: i64 = 20 * HOUR;
/// Whoever only passes through Alt+Tab this often has seen the line there, however short each time was.
pub const GLANCES: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tip {
    /// Del closes a window in Alt+Tab.
    Close,
    /// A download can be dragged out of the bar.
    Take,
    /// The wheel over the clock is the volume.
    Volume,
    /// The wheel over an app is the volume of that app.
    Mixer,
    /// Several copied things at once.
    Several,
    /// The clock has ten faces.
    Faces,
    /// The picture of a window can be dragged to another screen.
    Across,
    /// The notifications of an app can be muted.
    Mute,
}
/// The table of all there is to say.
pub struct Row {
    pub tip: Tip,
    /// Its name in the file. Never changes.
    pub id: &'static str,
    /// The sentence, and a shorter one for where that has no room. `{}` is the name of a key.
    pub says: [&'static str; 2],
    /// This has to happen so often (`what counts` stands with each), within so many seconds, and no longer ago than that.
    need: (usize, i64, i64),
    /// How long it has to stand there until it was seen, in milliseconds.
    pub seen: u64,
}
#[rustfmt::skip]
pub const ALL: [Row; 8] = [
    // Always, with two windows or more. Known: a window was closed there, in any way.
    Row { tip: Tip::Close, id: "close", says: ["{} closes the window", "{} closes it"], need: (0, SESSION, SESSION), seen: 1200 },
    // Always, a moment after a file has come. Known: one was dragged out.
    Row { tip: Tip::Take, id: "take", says: ["Drag it into an app", "Drag it out"], need: (0, SESSION, SESSION), seen: 1500 },
    // The control centre was opened for the volume and nothing else. Known: the wheel was turned over the bar.
    Row { tip: Tip::Volume, id: "volume", says: ["The wheel on the clock turns the volume", "Volume: wheel on the clock"], need: (3, SESSION, SESSION), seen: 1500 },
    // The volume of the same app was moved in the mixer. Known: the wheel was turned over an app.
    Row { tip: Tip::Mixer, id: "mixer", says: ["Quicker: the wheel on its icon", "Or the wheel on its icon"], need: (2, SESSION, SESSION), seen: 1500 },
    // A text was pasted on its own. Known: two were chosen.
    Row { tip: Tip::Several, id: "several", says: ["{} + click to paste several", "{} + click: several"], need: (3, 2 * MINUTE, 10 * MINUTE), seen: 1500 },
    // The panel of the clock was opened, this time included. Known: the menu with the faces was open, or another one is chosen.
    Row { tip: Tip::Faces, id: "faces", says: ["Right click: ten faces", "Right click: ten faces"], need: (3, SESSION, SESSION), seen: 1500 },
    // A window was moved to another screen by its title. Known: its picture was dragged, or the menu has done it.
    Row { tip: Tip::Across, id: "across", says: ["Drag the preview to the other screen", "Drag it to the other screen"], need: (2, DAY, DAY), seen: 1500 },
    // A notification of the same app was put away. Known: an app was muted.
    Row { tip: Tip::Mute, id: "mute", says: ["Right click: mute the app", "Right click to mute"], need: (3, DAY, DAY), seen: 1500 },
];
impl Tip {
    pub fn row(self) -> &'static Row {
        &ALL[self as usize]
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Told {
    times: u8,
    last: i64,
    known: bool,
}
/// What is kept on the disk.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    tips: BTreeMap<String, Told>,
    /// None of them before that. 0: this has never been here.
    quiet_until: i64,
}
impl Memory {
    /// The program starts. Whether that is anything new to keep.
    pub fn begin(&mut self, now: i64) -> bool {
        let new = self.quiet_until == 0;
        if new {
            self.welcomed(now);
        }
        new
    }
    /// The welcome is over: that was enough for now.
    pub fn welcomed(&mut self, now: i64) {
        self.quiet_until = now + WELCOMED;
    }
    fn told(&self, tip: Tip) -> Told {
        self.tips.get(tip.row().id).cloned().unwrap_or_default()
    }
    /// Nobody was shown it yet.
    pub fn first(&self, tip: Tip) -> bool {
        self.told(tip).times == 0
    }
    /// Whether there is any chance for it: asked first, for it costs nothing.
    pub fn open(&self, tip: Tip) -> bool {
        let t = self.told(tip);
        !t.known && t.times < TIMES
    }
    /// Whether it may be shown at this time. The first one in Alt+Tab does not wait: it stands where nothing else is, and there is no
    /// better moment for it than the first.
    pub fn may(&self, tip: Tip, now: i64) -> bool {
        let t = self.told(tip);
        // A clock that was set back must not silence them for years.
        let quiet = now < self.quiet_until && self.quiet_until - now <= EACH;
        self.open(tip) && (t.times == 0 || (now - t.last).abs() >= APART) && (!quiet || tip == Tip::Close && t.times == 0)
    }
    pub fn seen(&mut self, tip: Tip, now: i64) {
        let t = self.tips.entry(tip.row().id.into()).or_default();
        (t.times, t.last) = (t.times.saturating_add(1), now);
        self.quiet_until = now + EACH;
    }
    /// Somebody has done it. Whether that is news.
    pub fn knows(&mut self, tip: Tip) -> bool {
        let t = self.tips.entry(tip.row().id.into()).or_default();
        !std::mem::replace(&mut t.known, true)
    }
}

/// More than that is never needed of one of them.
const KEPT: usize = 16;
/// What has happened since the program runs, and with which app.
#[derive(Debug, Default)]
pub struct Tally(Vec<(Tip, String, i64)>);
impl Tally {
    pub fn count(&mut self, tip: Tip, of: &str, now: i64) {
        self.0.push((tip, of.into(), now));
        if self.0.iter().filter(|e| e.0 == tip).count() > KEPT {
            let i = self.0.iter().position(|e| e.0 == tip).unwrap();
            self.0.remove(i);
        }
    }
    /// When the same thing went on until a moment ago it is still the first time.
    pub fn count_apart(&mut self, tip: Tip, of: &str, now: i64) {
        match self.0.iter_mut().rfind(|e| e.0 == tip && e.1 == of) {
            Some(e) if (0..=3).contains(&(now - e.2)) => e.2 = now,
            _ => self.count(tip, of, now),
        }
    }
    /// Whether it has happened often enough with this app.
    pub fn due(&self, tip: Tip, of: &str, now: i64) -> bool {
        let (n, within, fresh) = tip.row().need;
        let at: Vec<i64> = self.0.iter().filter(|e| e.0 == tip && e.1 == of).map(|e| e.2).collect();
        n == 0 || at.windows(n).any(|w| w[n - 1] - w[0] <= within && now - w[n - 1] <= fresh)
    }
    /// It was said. For the second time all of it has to happen again.
    pub fn clear(&mut self, tip: Tip) {
        self.0.retain(|e| e.0 != tip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_800_000_000;

    #[test]
    fn the_table_is_in_the_order_of_the_names() {
        for (i, r) in ALL.iter().enumerate() {
            assert_eq!((r.tip as usize, r.tip.row().id), (i, r.id));
            assert!(ALL.iter().filter(|x| x.id == r.id).count() == 1 && r.says[1].len() <= r.says[0].len());
        }
    }
    #[test]
    fn twice_three_days_apart_and_never_again() {
        let mut m = Memory { quiet_until: NOW, ..Default::default() };
        assert!(m.may(Tip::Faces, NOW) && m.first(Tip::Faces));
        m.seen(Tip::Faces, NOW);
        assert!(!m.first(Tip::Faces));
        assert!(!m.may(Tip::Faces, NOW + 3 * DAY - 1) && m.may(Tip::Faces, NOW + 3 * DAY));
        m.seen(Tip::Faces, NOW + 3 * DAY);
        assert!(!m.open(Tip::Faces) && !m.may(Tip::Faces, NOW + 900 * DAY));
        assert!(m.may(Tip::Volume, NOW + 4 * DAY), "the others are not used up with it");
    }
    #[test]
    fn one_a_day_whichever_it_is() {
        let mut m = Memory { quiet_until: NOW, ..Default::default() };
        m.seen(Tip::Take, NOW);
        assert!(ALL.iter().filter(|r| r.tip != Tip::Close).all(|r| !m.may(r.tip, NOW + 20 * HOUR - 1)));
        assert!(m.may(Tip::Mute, NOW + 20 * HOUR));
    }
    #[test]
    fn four_hours_after_the_welcome() {
        let mut m = Memory::default();
        assert!(m.begin(NOW) && !m.begin(NOW + 60), "the first start counts as one");
        assert!(!m.may(Tip::Several, NOW + 4 * HOUR - 1) && m.may(Tip::Several, NOW + 4 * HOUR));
        m.welcomed(NOW + DAY);
        assert!(!m.may(Tip::Several, NOW + DAY + 4 * HOUR - 1) && m.may(Tip::Several, NOW + DAY + 4 * HOUR));
    }
    #[test]
    fn the_first_in_alt_tab_does_not_wait_but_the_others_do() {
        let mut m = Memory::default();
        m.begin(NOW);
        assert!(m.may(Tip::Close, NOW));
        m.seen(Tip::Close, NOW);
        assert!(!m.may(Tip::Take, NOW + 5 * HOUR), "it counts as the one of this day");
        m.seen(Tip::Take, NOW + 3 * DAY - HOUR);
        assert!(!m.may(Tip::Close, NOW + 3 * DAY), "and its second time waits like all others");
        assert!(m.may(Tip::Close, NOW + 4 * DAY));
    }
    #[test]
    fn what_is_known_is_never_said() {
        let mut m = Memory { quiet_until: NOW, ..Default::default() };
        assert!(m.knows(Tip::Mixer) && !m.knows(Tip::Mixer));
        assert!(!m.open(Tip::Mixer) && !m.may(Tip::Mixer, NOW + 30 * DAY));
        assert!(m.may(Tip::Volume, NOW));
        m.seen(Tip::Volume, NOW);
        m.knows(Tip::Volume);
        assert!(!m.may(Tip::Volume, NOW + 30 * DAY), "also after the first time");
    }
    #[test]
    fn a_clock_set_back_does_not_silence_them() {
        let mut m = Memory::default();
        m.seen(Tip::Take, NOW + 400 * DAY);
        assert!(m.may(Tip::Faces, NOW) && m.may(Tip::Take, NOW));
    }
    #[test]
    fn it_is_kept_and_read_again() {
        let mut m = Memory::default();
        m.begin(NOW);
        m.seen(Tip::Across, NOW);
        m.knows(Tip::Mute);
        let text = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<Memory>(&text).unwrap(), m);
        let other: Memory = serde_json::from_str(r#"{"tips":{"mute":{"known":true},"later":{"times":1}},"quiet_until":5}"#).unwrap();
        assert!(!other.open(Tip::Mute) && other.open(Tip::Close), "one of another version does no harm");
    }
    #[test]
    fn what_has_to_happen_first() {
        let mut t = Tally::default();
        for tip in [Tip::Close, Tip::Take] {
            assert!(t.due(tip, "", NOW));
        }
        for (tip, n) in [(Tip::Volume, 3), (Tip::Mixer, 2), (Tip::Several, 3), (Tip::Faces, 3), (Tip::Across, 2), (Tip::Mute, 3)] {
            for i in 0..n {
                assert!(!t.due(tip, "", NOW), "{tip:?}");
                t.count(tip, "", NOW + i);
            }
            assert!(t.due(tip, "", NOW + n), "{tip:?}");
            t.clear(tip);
            assert!(!t.due(tip, "", NOW + n), "all over again for the second time");
        }
    }
    #[test]
    fn three_texts_within_two_minutes_and_ten_to_say_so() {
        let mut t = Tally::default();
        for at in [0, 70, 121] {
            t.count(Tip::Several, "", NOW + at);
        }
        assert!(!t.due(Tip::Several, "", NOW + 122));
        t.count(Tip::Several, "", NOW + 190);
        assert!(t.due(Tip::Several, "", NOW + 190 + 600) && !t.due(Tip::Several, "", NOW + 190 + 601));
    }
    #[test]
    fn the_same_app_and_the_same_day() {
        let mut t = Tally::default();
        for (who, at) in [("chat", 0), ("mail", 1), ("chat", 2), ("mail", 3), ("chat", DAY + 1)] {
            t.count(Tip::Mute, who, NOW + at);
        }
        assert!(!t.due(Tip::Mute, "chat", NOW + DAY + 2) && !t.due(Tip::Mute, "mail", NOW + 4));
        t.count(Tip::Mute, "mail", NOW + 5);
        assert!(t.due(Tip::Mute, "mail", NOW + 6) && !t.due(Tip::Mute, "chat", NOW + 6));
    }
    #[test]
    fn one_long_drag_is_one_time() {
        let mut t = Tally::default();
        (0..20).for_each(|i| t.count_apart(Tip::Mixer, "chat", NOW + i));
        assert!(!t.due(Tip::Mixer, "chat", NOW + 20));
        t.count_apart(Tip::Mixer, "chat", NOW + 40);
        assert!(t.due(Tip::Mixer, "chat", NOW + 40));
        (0..50).for_each(|i| t.count(Tip::Mixer, "mail", NOW + 10 * i));
        assert!(t.0.len() <= KEPT);
    }
}
