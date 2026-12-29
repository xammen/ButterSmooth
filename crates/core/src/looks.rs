//! When to look at something that cannot say that it has changed, but leaves a mark somewhere when it does.
use std::time::{Duration, Instant};

/// So many looks follow a change: the mark may be there a moment before the thing itself.
const AFTER: u32 = 2;
/// And after so many turns without one there is a look anyway, in case the mark is wrong.
const ANYWAY: u32 = 40;

/// Asked once every turn, with the mark as it is now.
pub struct Looks<M> {
    mark: Option<M>,
    more: u32,
    skipped: u32,
}
impl<M> Default for Looks<M> {
    fn default() -> Self {
        Looks { mark: None, more: 0, skipped: 0 }
    }
}
impl<M: PartialEq> Looks<M> {
    /// Is it worth a look? Without a mark it always is.
    pub fn due(&mut self, mark: Option<M>) -> bool {
        if mark.is_none() || mark != self.mark {
            self.mark = mark;
            self.more = AFTER;
        } else if self.more > 0 {
            self.more -= 1;
        } else if self.skipped < ANYWAY {
            self.skipped += 1;
            return false;
        }
        self.skipped = 0;
        true
    }
    /// The last look was not the whole truth, or something is about to change.
    pub fn again(&mut self) {
        self.more = self.more.max(1);
    }
}

/// How long to leave it alone after it was asked, at first and at most, and when there is no mark to tell whether it is worth
/// asking.
const APART: Duration = Duration::from_secs(60);
const FAR: Duration = Duration::from_secs(3600);
const BLIND: Duration = Duration::from_secs(600);
/// What the question itself writes comes to an end once nothing was written for so long. However long that takes: on a slow
/// disk it can be minutes. Something new within that time waits for the next change.
const SETTLES: Duration = Duration::from_secs(5);

/// For something that costs a lot to ask, and changes its own mark when it is.
pub struct Asks<M> {
    /// When it was, and whether there was an answer.
    last: Option<(Instant, bool)>,
    mark: Option<M>,
    /// When the mark last changed because of the question, while that goes on.
    writes: Option<Instant>,
    /// Nobody has looked at the mark since then: whatever it is now, however late, it is the doing of the question.
    fresh: bool,
    apart: Duration,
}
impl<M> Default for Asks<M> {
    fn default() -> Self {
        Asks { last: None, mark: None, writes: None, fresh: false, apart: APART }
    }
}
impl<M: PartialEq> Asks<M> {
    pub fn due(&mut self, mark: Option<M>, now: Instant) -> bool {
        let Some((at, answered)) = self.last else { return true };
        if let Some(t) = self.writes {
            if now.saturating_duration_since(t) < SETTLES || self.fresh {
                if std::mem::take(&mut self.fresh) || mark != self.mark {
                    (self.mark, self.writes) = (mark, Some(now));
                }
                return false;
            }
            self.writes = None;
        }
        !(answered && self.knows(&mark)) && now.saturating_duration_since(at) >= if mark.is_some() { self.apart } else { self.apart.max(BLIND) }
    }
    /// Is this how it was left by the last question, so that there is nothing to wait for?
    pub fn knows(&self, mark: &Option<M>) -> bool {
        mark.is_some() && *mark == self.mark
    }
    /// `news`: whether the answer was another one than before. As long as it is not, whatever changes the mark is none of ours,
    /// and there is ever more time between two questions.
    pub fn asked(&mut self, now: Instant, answered: bool, news: bool) {
        self.apart = if self.last.is_none() || news { APART } else { (self.apart * 2).min(FAR) };
        (self.last, self.mark, self.writes, self.fresh) = (Some((now, answered)), None, Some(now), true);
    }
}

/// How long until the mark is looked at again, usually and when somebody waits, and until there is a look without a change.
const TURN: Duration = Duration::from_millis(1500);
const EAGER: Duration = Duration::from_millis(250);
const IDLE: Duration = Duration::from_secs(60);
/// So long it may be busy before it counts as something that cannot be read: at the start, and once it has been read.
const BUSY: [Duration; 2] = [Duration::from_millis(7500), Duration::from_secs(60)];
/// Reading takes no more than one part in so many of the time.
const SHARE: u32 = 10;

/// What to do when it cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instead {
    /// It may only be busy.
    Wait,
    Ask,
    /// Nothing can be found out now. What was known stays.
    Same,
}
/// For something that is read when its mark changes, and that can be asked for as well, which costs a lot and changes the mark.
pub struct Turns<M> {
    looks: Looks<M>,
    asks: Asks<M>,
    /// The last look, and until when there is to be no other one.
    before: Instant,
    rest: Instant,
    /// Since when it cannot be read.
    late: Option<Instant>,
    /// It has been read at least once, or at least asked for.
    worked: bool,
    known: bool,
}
impl<M: PartialEq> Turns<M> {
    pub fn new(now: Instant) -> Self {
        Turns { looks: Looks::default(), asks: Asks::default(), before: now, rest: now, late: None, worked: false, known: false }
    }
    /// So long until the mark is looked at again.
    pub fn pause(eager: bool) -> Duration {
        if eager {
            EAGER
        } else {
            TURN
        }
    }
    pub fn again(&mut self) {
        self.looks.again();
    }
    /// Is it worth reading now? The mark is that of before the reading: what is written during it counts for the next one.
    pub fn due(&mut self, mark: Option<M>, now: Instant) -> bool {
        if now < self.rest {
            self.looks.again();
            return false;
        }
        if now.saturating_duration_since(self.before) >= IDLE {
            // Some run out without anything being written.
            self.looks.again();
        }
        let due = self.looks.due(mark);
        if due {
            self.before = now;
        }
        due
    }
    /// It was read, and that took so long.
    pub fn read(&mut self, now: Instant, took: Duration) {
        (self.late, self.worked, self.known, self.rest) = (None, true, true, now + (took * SHARE).min(IDLE));
    }
    pub fn failed(&mut self, mark: Option<M>, now: Instant) -> Instead {
        let late = *self.late.get_or_insert(now);
        if now.saturating_duration_since(late) < BUSY[self.worked as usize] {
            self.looks.again();
            return Instead::Wait;
        }
        let same = self.asks.knows(&mark);
        if self.asks.due(mark, now) {
            return Instead::Ask;
        }
        if !same {
            self.looks.again();
        }
        if self.known {
            Instead::Same
        } else {
            self.looks.again();
            Instead::Wait
        }
    }
    pub fn asked(&mut self, now: Instant, answered: bool, news: bool) {
        self.known |= answered;
        self.asks.asked(now, answered, news);
        // To see how it was left.
        self.looks.again();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asking_is_no_reason_to_ask_again() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut a = Asks::default();
        assert!(a.due(Some(1), at(0)));
        a.asked(at(1), true, true);
        // The question itself changes the mark, twice.
        assert!(!a.due(Some(2), at(2)) && !a.due(Some(3), at(4)));
        assert!(a.knows(&Some(3)) && !a.knows(&Some(4)) && !a.knows(&None));
        assert!((6..4000).all(|s| !a.due(Some(3), at(s))), "nothing has happened since");
        assert!(a.due(Some(4), at(4000)));
        a.asked(at(4000), true, true);
        assert!(!a.due(Some(5), at(4002)));
        assert!(!a.due(Some(6), at(4030)) && a.due(Some(6), at(4060)), "something new, but not at once");
        a.asked(at(4060), false, true);
        assert!(!a.due(Some(6), at(4062)) && a.due(Some(6), at(4120)), "there was no answer");
        a.asked(at(4120), true, true);
        assert!(!a.due(None, at(4200)) && a.due(None, at(4720)), "no mark, so only now and then");
    }

    /// Windows and its list, for as long as somebody lets us run. Being asked for it, Windows writes for a while.
    struct World {
        start: Instant,
        /// Seconds the writing takes, and until when it goes on.
        writes: f64,
        until: f64,
        mark: u32,
        reads: u32,
        asked: u32,
    }
    impl World {
        fn new(writes: f64) -> World {
            World { start: Instant::now(), writes, until: 0.0, mark: 0, reads: 0, asked: 0 }
        }
        /// `hours` of it. `opens`: whether the list can be read. `others`: every so many seconds somebody else writes something.
        /// `eager`: somebody waits for a code all the time.
        fn run(&mut self, hours: f64, opens: bool, others: Option<f64>, eager: bool) {
            let at = |t: f64| self.start + Duration::from_secs_f64(t);
            let mut turns = Turns::new(at(0.0));
            turns.again();
            let (mut t, mut next) = (0.0, others.unwrap_or(f64::MAX));
            while t < hours * 3600.0 {
                let mut to = t + Turns::<u32>::pause(eager).as_secs_f64().max(0.001);
                // Windows tells of what is written, a quarter of a second after the last time at the earliest.
                if t < self.until {
                    to = to.min(t + 0.25);
                    self.mark += 1;
                }
                if next <= to {
                    to = next.max(t);
                    self.mark += 1;
                    next += others.unwrap();
                }
                t = to;
                if !turns.due(Some(self.mark), at(t)) {
                    continue;
                }
                self.reads += 1;
                if opens {
                    turns.read(at(t), Duration::from_millis(5));
                } else if turns.failed(Some(self.mark), at(t)) == Instead::Ask {
                    self.asked += 1;
                    (self.until, self.mark) = (t + self.writes, self.mark + 1);
                    turns.asked(at(t), true, false);
                }
            }
        }
    }
    #[test]
    fn reading_never_leads_to_the_next_reading() {
        for eager in [false, true] {
            let mut w = World::new(0.0);
            w.run(24.0, true, None, eager);
            assert_eq!(w.asked, 0, "what can be read is never asked for");
            // One a minute for those that run out, and with somebody waiting one every forty turns.
            assert!(w.reads <= if eager { 24 * 420 } else { 24 * 61 }, "{} reads", w.reads);
        }
        // Whoever writes is followed, and nobody is asked for that either.
        let mut w = World::new(0.0);
        w.run(1.0, true, Some(10.0), false);
        assert!(w.asked == 0 && w.reads >= 360 && w.reads <= 4 * 360, "{} reads", w.reads);
    }
    #[test]
    fn asking_never_leads_to_the_next_question() {
        // Also when the disk is slow, and Windows is still writing minutes later.
        for writes in [0.0, 3.0, 30.0, 300.0, 1200.0] {
            for eager in [false, true] {
                let mut w = World::new(writes);
                w.run(24.0, false, None, eager);
                assert_eq!(w.asked, 1, "{writes} s of writing");
            }
        }
        // Others write all the time, with nothing in it for us: ever less often, about once an hour.
        let mut w = World::new(20.0);
        w.run(24.0, false, Some(7.0), false);
        assert!(w.asked <= 30, "{} times a day", w.asked);
    }
    #[test]
    fn a_moment_without_an_answer_is_no_reason_to_ask() {
        let (start, s) = (Instant::now(), Duration::from_secs);
        let mut t = Turns::new(start);
        assert_eq!(t.failed(Some(1), start), Instead::Wait);
        t.read(start + s(5), Duration::ZERO);
        // It worked once, so it is given a minute.
        assert_eq!(t.failed(Some(2), start + s(10)), Instead::Wait);
        assert_eq!(t.failed(Some(2), start + s(69)), Instead::Wait);
        assert_eq!(t.failed(Some(2), start + s(70)), Instead::Ask);
        t.asked(start + s(70), true, true);
        assert_eq!(t.failed(Some(3), start + s(71)), Instead::Same);
    }
    #[test]
    fn a_long_list_is_not_read_all_the_time() {
        let (start, s) = (Instant::now(), Duration::from_secs);
        let mut t = Turns::new(start);
        assert!(t.due(Some(1), start));
        t.read(start, s(1));
        assert!(!t.due(Some(2), start + s(9)));
        assert!(t.due(Some(2), start + s(10)), "but nothing is lost");
    }
    #[test]
    fn a_computer_that_slept_meanwhile_does_not_ask_again() {
        let start = Instant::now();
        let mut a = Asks::default();
        assert!(a.due(Some(1), start));
        a.asked(start, true, true);
        let later = start + Duration::from_secs(8 * 3600);
        assert!(!a.due(Some(2), later), "this was the question");
        assert!(!a.due(Some(2), later + Duration::from_secs(60)) && a.due(Some(3), later + Duration::from_secs(120)));
    }
    fn turns(l: &mut Looks<u32>, mark: Option<u32>, n: usize) -> usize {
        (0..n).filter(|_| l.due(mark)).count()
    }
    #[test]
    fn nothing_new_is_not_looked_at() {
        let mut l = Looks::default();
        assert!(l.due(Some(1)), "the first time there is always something to see");
        assert_eq!(turns(&mut l, Some(1), 40), AFTER as usize);
        assert!(l.due(Some(2)), "a change is seen in the same turn");
    }
    #[test]
    fn a_wrong_mark_only_delays() {
        let mut l = Looks::default();
        turns(&mut l, Some(1), 1 + AFTER as usize);
        assert_eq!(turns(&mut l, Some(1), ANYWAY as usize), 0);
        assert!(l.due(Some(1)));
        assert_eq!(turns(&mut l, Some(1), ANYWAY as usize), 0, "one look, then it is quiet again");
        assert_eq!(turns(&mut l, None, 5), 5, "no mark, no shortcut");
    }
    #[test]
    fn an_unfinished_look_is_repeated() {
        let mut l = Looks::default();
        turns(&mut l, Some(1), 10);
        for _ in 0..5 {
            l.again();
            assert!(l.due(Some(1)));
        }
        assert!(!l.due(Some(1)));
    }
}
