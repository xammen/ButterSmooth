// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The quiet question. Others have measured that Google tells those who only listen in `IDLE` of a mail 20 to 30 s late, so its mailboxes are also asked now
//! and then, on a connection of their own. When, how often, and when to leave it is decided here and nowhere else. Whether it
//! is worth anything only the log can tell (`shell/codes.rs`): if `IDLE` is as early, all of this goes, together with
//! `Watch::pace` in `platform/mail.rs` and `App::quiet_questions`.
use std::time::{Duration, Instant};

/// Between two questions.
const EVERY: Duration = Duration::from_secs(5);
/// The same on battery.
const SPARING: Duration = Duration::from_secs(15);
/// Nobody has touched anything for so long, in seconds: nobody waits for a code.
const AWAY: u32 = 120;

/// What goes on at this PC.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    /// Codes are shown at all.
    pub codes: bool,
    /// Seconds since the last key or movement of the mouse.
    pub idle: u32,
    pub locked: bool,
    pub game: bool,
    pub battery: bool,
    pub saver: bool,
}
/// How often to ask now, if at all.
pub fn pace(n: Now) -> Option<Duration> {
    let of_use = n.codes && n.idle < AWAY && !n.locked && !n.game && !n.saver;
    of_use.then_some(if n.battery { SPARING } else { EVERY })
}
/// All mailboxes are asked at the same moments, so the computer wakes up once for all of them. `since`: from the same beginning for
/// all. How long until the next one.
pub fn next(since: Duration, every: Duration) -> Duration {
    let (since, every) = (since.as_millis() as u64, (every.as_millis() as u64).max(1));
    Duration::from_millis(every - since % every)
}

/// Longer than this for an answer means that the server has had enough of it.
pub const SLOW: Duration = Duration::from_secs(2);
/// The slowest pace for each step. After the last one nobody asks, and `IDLE` is all there is.
const STEPS: [Duration; 3] = [Duration::ZERO, Duration::from_secs(15), Duration::from_secs(60)];
/// So long without trouble takes one step back.
const CALM: Duration = Duration::from_secs(600);
/// And so long nobody asks at all.
const LEFT: Duration = Duration::from_secs(3600);
/// Google slows down those who sign in again and again. At most so often.
const SIGNS_IN: Duration = Duration::from_secs(300);

/// How well one mailbox takes it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Care {
    step: usize,
    /// When the last trouble was, or the last step back.
    since: Option<Instant>,
    /// When it last signed in.
    signed: Option<Instant>,
}
impl Care {
    /// The server was slow, said no, or has hung up.
    pub fn trouble(&mut self, now: Instant) {
        self.settle(now);
        (self.step, self.since) = ((self.step + 1).min(STEPS.len()), Some(now));
    }
    fn settle(&mut self, now: Instant) {
        while let Some(t) = self.since.filter(|_| self.step > 0) {
            let long = if self.step == STEPS.len() { LEFT } else { CALM };
            if now.saturating_duration_since(t) < long {
                break;
            }
            (self.step, self.since) = (self.step - 1, Some(t + long));
        }
    }
    /// How often this one may be asked, if `pace` is what everybody wants.
    pub fn every(&mut self, pace: Option<Duration>, now: Instant) -> Option<Duration> {
        self.settle(now);
        Some(pace?.max(*STEPS.get(self.step)?))
    }
    pub fn signs_in(&mut self, now: Instant) {
        self.signed = Some(now);
    }
    /// How long until it may sign in for a quiet question. Somebody who waits for a code does not wait for this.
    pub fn rests(&mut self, now: Instant) -> Duration {
        self.settle(now);
        let left = if self.step == STEPS.len() { self.since.map(|t| t + LEFT) } else { None };
        self.signed.map(|t| t + SIGNS_IN).max(left).map_or(Duration::ZERO, |t| t.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn only_while_somebody_could_wait_for_a_code() {
        let here = Now { codes: true, idle: 3, ..Default::default() };
        assert_eq!(pace(here), Some(secs(5)));
        assert_eq!(pace(Now { battery: true, ..here }), Some(secs(15)));
        for no in [Now { codes: false, ..here }, Now { idle: 120, ..here }, Now { locked: true, ..here }, Now { game: true, ..here }, Now { battery: true, saver: true, ..here }] {
            assert_eq!(pace(no), None, "{no:?}");
        }
    }
    #[test]
    fn all_are_asked_at_once() {
        // Two that began to wait at different moments.
        assert_eq!(secs(12) + next(secs(12), secs(5)), secs(15));
        assert_eq!(Duration::from_millis(14_300) + next(Duration::from_millis(14_300), secs(5)), secs(15));
        // The slower ones among them too, and never at once.
        assert_eq!((next(secs(14), secs(15)), next(secs(15), secs(5))), (secs(1), secs(5)));
    }
    #[test]
    fn whoever_has_enough_is_left_alone() {
        let (now, five) = (Instant::now(), Some(secs(5)));
        let mut c = Care::default();
        assert_eq!((c.every(five, now), c.every(None, now), c.rests(now)), (five, None, Duration::ZERO));
        for every in [Some(secs(15)), Some(secs(60)), None, None] {
            c.trouble(now);
            assert_eq!(c.every(five, now), every);
        }
        assert_eq!(c.rests(now), secs(3600));
        // It comes back one step after the other.
        for (after, every) in [(3599, None), (3600, Some(60)), (4199, Some(60)), (4200, Some(15)), (4800, Some(5))] {
            assert_eq!(c.every(five, now + secs(after)), every.map(secs), "after {after} s");
        }
        // On battery it is not asked more often because of that.
        let mut c = Care::default();
        c.trouble(now);
        assert_eq!(c.every(Some(secs(15)), now), Some(secs(15)));
    }
    #[test]
    fn it_does_not_sign_in_again_and_again() {
        let now = Instant::now();
        let mut c = Care::default();
        c.signs_in(now);
        assert_eq!((c.rests(now + secs(10)), c.rests(now + secs(300))), (secs(290), Duration::ZERO));
    }
}
