//! How far a song really is. Players say it now and then, some only when something happens, some in whole seconds, and
//! some go on telling about the last song for a while. The words have to be right to about a tenth of a second.
use std::collections::VecDeque;

/// What a player has said. All in seconds; `stamp` and `now` by the clock of the computer.
#[derive(Clone, Copy, Debug)]
pub struct Told {
    pub position: f64,
    /// When it was there, or 0 if the player does not say.
    pub stamp: f64,
    pub now: f64,
    pub playing: bool,
    pub rate: f64,
}
/// So many of the last things it said count, if they are rounded.
const LAST: usize = 5;
/// Further away than any rounding: somebody has gone to another place in the song.
const FAR: f64 = 1.25;
/// A song that has just begun is no further than this.
const YOUNG: f64 = 4.0;

#[derive(Default)]
pub struct Clock {
    /// Position less time. While a song plays that stays the same.
    seen: VecDeque<f64>,
    whole: u32,
    rate: f64,
    stamp: f64,
    /// The player still tells about the song before: when this one began, and the stamp of what it said.
    stale: Option<(f64, f64)>,
}
impl Clock {
    /// Where it is now. `new`: it is another song than the last time.
    pub fn hear(&mut self, t: &Told, new: bool) -> f64 {
        let known = t.stamp > 1e9;
        let stamp = if known { t.stamp } else { t.now };
        let age = if t.playing { (t.now - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
        let raw = (t.position + age * t.rate).max(0.0);
        if new {
            let same = known && self.stamp == t.stamp && raw > YOUNG;
            *self = Clock { stale: same.then_some((t.now, t.stamp)), ..Clock::default() };
        }
        self.stamp = t.stamp;
        if let Some((began, _)) = self.stale.filter(|s| s.1 == t.stamp) {
            return if t.playing { (t.now - began) * t.rate } else { 0.0 };
        }
        self.stale = None;
        self.whole = if t.position > 0.0 && (t.position - t.position.round()).abs() < 5e-4 { self.whole + 1 } else { 0 };
        if !t.playing || self.rate != t.rate {
            self.seen.clear();
        }
        self.rate = t.rate;
        if !t.playing {
            return raw;
        }
        // The same thing said again is no news.
        let off = raw - t.now * t.rate;
        if self.whole < 2 {
            self.seen.clear();
        }
        // A rounded time is always late and never early, so the one that is furthest on is the best.
        let best = |s: &VecDeque<f64>| s.iter().copied().fold(f64::MIN, f64::max);
        if !self.seen.is_empty() && (off - best(&self.seen)).abs() > FAR {
            self.seen.clear();
        }
        if self.seen.back() != Some(&off) {
            self.seen.push_back(off);
        }
        if self.seen.len() > LAST {
            self.seen.pop_front();
        }
        (best(&self.seen) + t.now * t.rate).max(0.0)
    }
}

/// So much sooner a line begins to come, so that it is there when it is sung.
pub const LEAD: f64 = 0.08;
/// What is said may be a little behind again. A line that has come does not go back for that.
pub const BACK: f64 = 0.3;
/// How far one can shift the words of a song, and by how much at a time, in milliseconds.
pub const SHIFT: i32 = 10_000;
pub const STEP: i32 = 250;

#[cfg(test)]
mod tests {
    use super::*;
    const T: f64 = 1.8e9;
    fn told(position: f64, stamp: f64, now: f64) -> Told {
        Told { position, stamp: T + stamp, now: T + now, playing: true, rate: 1.0 }
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-3, "{a} is not {b}");
    }

    #[test]
    fn goes_on_from_the_last_word() {
        let mut c = Clock::default();
        near(c.hear(&told(30.2, 0.0, 0.0), true), 30.2);
        near(c.hear(&told(30.2, 0.0, 12.0), false), 42.2);
        // Somebody goes back a little, or on.
        near(c.hear(&told(41.7, 12.5, 12.6), false), 41.8);
        near(c.hear(&told(90.0, 13.0, 13.0), false), 90.0);
        // Paused, and on again: the time in between does not count.
        near(c.hear(&Told { playing: false, ..told(95.5, 18.5, 30.0) }, false), 95.5);
        near(c.hear(&told(95.5, 40.0, 40.1), false), 95.6);
    }
    #[test]
    fn a_faster_song_goes_faster() {
        let mut c = Clock::default();
        near(c.hear(&Told { rate: 1.5, ..told(10.5, 0.0, 2.0) }, true), 13.5);
        near(c.hear(&Told { rate: 0.5, ..told(14.1, 3.0, 5.0) }, false), 15.1);
    }
    #[test]
    fn whole_seconds_are_late_and_never_early() {
        let mut c = Clock::default();
        c.hear(&told(10.0, 0.7, 0.7), true);
        // It is told about the seconds at odd moments. The truth is 10 at 0.0.
        for (t, i) in [(1.1, 11.0), (2.5, 12.0), (3.05, 13.0), (4.9, 14.0)] {
            c.hear(&told(i, t, t), false);
        }
        near(c.hear(&told(15.0, 5.8, 5.8), false), 15.75);
        // But another place in the song is another place.
        near(c.hear(&told(3.0, 7.0, 7.0), false), 3.0);
    }
    #[test]
    fn the_end_of_the_last_song_is_not_the_beginning_of_the_next() {
        let mut c = Clock::default();
        c.hear(&told(200.3, 0.0, 0.0), true);
        // The title is new, the time is not.
        near(c.hear(&told(200.3, 0.0, 3.0), true), 0.0);
        near(c.hear(&told(200.3, 0.0, 3.4), false), 0.4);
        near(c.hear(&told(0.1, 3.3, 3.5), false), 0.3);
        // Here the time was there first.
        near(c.hear(&told(0.1, 3.3, 3.9), true), 0.7);
    }
    #[test]
    fn without_a_stamp_it_is_what_is_said() {
        let mut c = Clock::default();
        let t = Told { position: 7.3, stamp: 0.0, now: T, playing: true, rate: 1.0 };
        near(c.hear(&t, true), 7.3);
        near(c.hear(&t, true), 7.3);
    }
}
