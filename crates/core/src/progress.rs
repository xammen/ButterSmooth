// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How far programs say they are, for the line under their icons: `ITaskbarList3::SetProgressValue` and `SetProgressState`.
use std::collections::BTreeMap;
use std::time::Duration;

/// The value of a window, as Windows 11 (26300) passes it on, tried with `examples/progress.rs`: the window, and 0 to [`FULL`].
pub const VALUE: u32 = 0x400 + 64;
/// The state of a window: one of `TBPFLAG`.
pub const STATE: u32 = 0x400 + 65;
/// What `SetProgressValue(n, n)` arrives as.
pub const FULL: u32 = 0xfffe;
/// The interface hears of progress at most this often. In between the compositor glides.
pub const PACE: Duration = Duration::from_millis(250);
/// More programs do not show any at the same time. Whoever names more windows than that is ignored.
const MANY: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Something goes on, and nobody knows how far it is.
    Busy,
    Running,
    /// It has just ended well.
    Done,
    Paused,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Load {
    pub kind: Kind,
    pub percent: u8,
}
impl Load {
    pub const DONE: Load = Load { kind: Kind::Done, percent: 100 };
    /// Whether the end of this is a good end. The last steps are often not reported.
    fn full(&self) -> bool {
        self.kind == Kind::Running && self.percent >= 99
    }
}

/// What all windows have said.
#[derive(Default)]
pub struct Loads {
    all: BTreeMap<isize, Load>,
    /// Those that have ended well since somebody asked.
    done: Vec<isize>,
}
impl Loads {
    /// A message to the list of tasks. Whether it is news. What does not look as it should is no message at all.
    pub fn hear(&mut self, message: u32, window: isize, says: isize) -> bool {
        let was = self.all.get(&window).copied();
        let now = match (message, says) {
            // A value alone sets something going, as Windows describes it, and leaves an error an error.
            (VALUE, 0..=0xffff) => {
                // Windows has cut off what was left over, and 50 of 100 arrives as a little less.
                let percent = ((says as u32 * 100 + 200) / FULL).min(100) as u8;
                let kind = was.map(|w| w.kind).filter(|k| *k != Kind::Busy).unwrap_or(Kind::Running);
                Some(Load { kind, percent })
            }
            (STATE, 0) => None,
            (STATE, 1 | 2 | 4 | 8) => {
                let kind = [(1, Kind::Busy), (2, Kind::Running), (4, Kind::Failed), (8, Kind::Paused)].into_iter().find(|k| k.0 == says).unwrap().1;
                Some(Load { kind, percent: was.map_or(0, |w| w.percent) })
            }
            _ => return false,
        };
        if now == was || window == 0 || was.is_none() && self.all.len() >= MANY {
            return false;
        }
        self.done.retain(|w| *w != window);
        match now {
            Some(l) => _ = self.all.insert(window, l),
            None => {
                self.all.remove(&window);
                if was.is_some_and(|w| w.full()) {
                    self.done.push(window);
                }
            }
        }
        true
    }
    /// Without the windows that are gone. Whether there were any.
    pub fn keep(&mut self, there: impl Fn(isize) -> bool) -> bool {
        let n = self.all.len();
        self.all.retain(|w, _| there(*w));
        self.done.retain(|w| there(*w));
        n != self.all.len()
    }
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
    /// What there is to tell: all that goes on, and what has ended well since the last time.
    pub fn tell(&mut self) -> (BTreeMap<isize, Load>, Vec<isize>) {
        (self.all.clone(), std::mem::take(&mut self.done))
    }
}

/// What an app shows whose windows say this: the worst of it, for that needs somebody, and of the numbers the smallest, so that the
/// line is full when all of them are done, and does not fall back when one is.
pub fn of(windows: impl Iterator<Item = Load>) -> Option<Load> {
    let all: Vec<Load> = windows.collect();
    let kind = all.iter().map(|l| l.kind).max()?;
    // Where one runs and another does not know, there is a number.
    let percent = all.iter().filter(|l| l.kind == kind).map(|l| l.percent).min()?;
    Some(Load { kind, percent })
}
/// Whether an app that showed `was` and shows nothing now has reached its end. A window that closes at 100 % did.
pub fn ended(was: Option<Load>, now: Option<Load>) -> bool {
    now.is_none() && was.is_some_and(|w| w.full())
}

/// The line, cut in two where the state asks for it, so that it can be told without its colour: from where to where, in parts of
/// its length. Whole while it runs, two halves when it is paused, and a stroke and a point, an exclamation mark that lies down, for an error.
pub fn cuts(kind: Kind) -> [(f32, f32); 2] {
    match kind {
        Kind::Paused => [(0.0, 0.42), (0.58, 1.0)],
        Kind::Failed => [(0.0, 0.7), (0.85, 1.0)],
        _ => [(0.0, 1.0), (1.0, 1.0)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: isize = 0x1ad1816;
    fn heard(all: &[(u32, isize)]) -> Loads {
        let mut l = Loads::default();
        all.iter().for_each(|(m, v)| _ = l.hear(*m, W, *v));
        l
    }
    fn load(kind: Kind, percent: u8) -> Option<Load> {
        Some(Load { kind, percent })
    }
    #[test]
    fn a_copy_from_its_beginning_to_its_end() {
        let mut l = Loads::default();
        assert!(l.hear(STATE, W, 1));
        assert_eq!(l.all.get(&W).copied(), load(Kind::Busy, 0));
        // As it was sent for 1 and 50 of 100.
        assert!(l.hear(VALUE, W, 0x290) && l.hear(VALUE, W, 0x7fff));
        assert_eq!(l.all.get(&W).copied(), load(Kind::Running, 50));
        assert!(!l.hear(VALUE, W, 0x8010), "the same percent is no news");
        assert!(l.hear(STATE, W, 8));
        assert!(l.hear(VALUE, W, 0x9000));
        assert_eq!(l.all.get(&W).copied(), load(Kind::Paused, 56), "a value leaves the state alone");
        assert!(l.hear(STATE, W, 2) && l.hear(VALUE, W, FULL as isize));
        assert_eq!(l.tell(), ([(W, Load { kind: Kind::Running, percent: 100 })].into(), vec![]));
        assert!(l.hear(STATE, W, 0) && !l.hear(STATE, W, 0));
        assert_eq!(l.tell(), (BTreeMap::new(), vec![W]));
        assert!(l.tell().1.is_empty(), "said once");
    }
    #[test]
    fn only_a_full_line_ends_well() {
        for (all, well) in [
            (vec![(VALUE, 0xfd80), (STATE, 0)], true),
            (vec![(VALUE, 0xe000), (STATE, 0)], false),
            (vec![(VALUE, FULL as isize), (STATE, 4), (STATE, 0)], false),
            (vec![(VALUE, FULL as isize), (STATE, 1), (STATE, 0)], false),
            // It begins again before anybody was told.
            (vec![(VALUE, FULL as isize), (STATE, 0), (VALUE, 5)], false),
        ] {
            assert_eq!(!heard(&all).tell().1.is_empty(), well, "{all:?}");
        }
        assert!(ended(load(Kind::Running, 100), None) && !ended(load(Kind::Running, 60), None) && !ended(load(Kind::Running, 100), load(Kind::Running, 100)) && !ended(None, None));
    }
    #[test]
    fn what_looks_wrong_is_not_heard() {
        let mut l = heard(&[(VALUE, 100), (STATE, 2)]);
        let was = l.all.clone();
        for (m, v) in [(STATE, 0x77), (STATE, 3), (STATE, -1), (VALUE, -1), (VALUE, 0x10000), (VALUE, isize::MIN), (0x44f, 5), (0, 0)] {
            assert!(!l.hear(m, W, v), "{m} {v}");
        }
        assert!(!l.hear(VALUE, 0, 5), "no window");
        assert_eq!(l.all, was);
        (1..=2000).for_each(|w| _ = l.hear(VALUE, w, 5));
        assert_eq!(l.all.len(), MANY);
        assert!(l.hear(VALUE, W, 0x9000), "those that are known go on");
    }
    #[test]
    fn a_window_that_is_gone_leaves_nothing() {
        let mut l = heard(&[(VALUE, 0x9000)]);
        l.hear(VALUE, 7, FULL as isize);
        l.hear(STATE, 7, 0);
        assert!(!l.keep(|_| true));
        assert!(l.keep(|w| w == 1) && l.is_empty());
        assert_eq!(l.tell(), Default::default());
    }
    #[test]
    fn several_windows_are_one_app() {
        let l = |k, p| Load { kind: k, percent: p };
        let is = |v: &[Load]| of(v.iter().copied());
        assert_eq!(is(&[]), None);
        assert_eq!(is(&[l(Kind::Running, 80), l(Kind::Running, 20)]), load(Kind::Running, 20));
        assert_eq!(is(&[l(Kind::Busy, 0), l(Kind::Running, 20)]), load(Kind::Running, 20), "one of them knows");
        assert_eq!(is(&[l(Kind::Paused, 70), l(Kind::Running, 20)]), load(Kind::Paused, 70));
        assert_eq!(is(&[l(Kind::Paused, 70), l(Kind::Failed, 90), l(Kind::Running, 1)]), load(Kind::Failed, 90));
    }
    #[test]
    fn every_state_has_a_shape_of_its_own() {
        assert_eq!(cuts(Kind::Running), cuts(Kind::Done));
        let gap = |k| cuts(k)[1].0 - cuts(k)[0].1;
        assert!(gap(Kind::Running) == 0.0 && gap(Kind::Paused) > 0.1 && gap(Kind::Failed) > 0.1 && cuts(Kind::Paused) != cuts(Kind::Failed));
    }
}
