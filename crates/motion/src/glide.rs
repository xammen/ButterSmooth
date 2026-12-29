//! How something goes that is told how far it is, now and then or many times a second: in clear surges that glide to rest. Whoever shows it
//! runs the same springs, and what is said about it (`percent`, `there`) is read from here, so that nothing is ahead of what is seen.
use crate::{Animated, Spring};
use std::time::{Duration, Instant};

/// A surge, and the last one once all of it is there: nobody waits for something that is over.
pub const SURGE: Spring = Spring::new(5.2, 1.0);
pub const LAST: Spring = Spring::new(8.0, 1.0);
/// Small steps are gathered for so long since the last surge. Any sooner and it would creep; the spring has all but come to rest by then.
pub const GATHER: Duration = Duration::from_millis(800);
/// A step as large as this is a surge of its own, at once.
pub const LARGE: f32 = 0.08;
/// Less far than before by no more than this is only another way to count.
const BACK: f32 = 0.03;
/// Here it has arrived: what is missing is less than a pixel.
const THERE: f32 = 0.9975;

#[derive(Clone, Copy, Debug)]
pub struct Glide {
    way: Animated,
    /// What was told last.
    told: f32,
    /// When it last set out, and how often it has.
    since: Option<Instant>,
    pub surges: u32,
    /// All of it is there.
    whole: bool,
    /// Nothing moves: it is at once where it is told to be.
    still: bool,
}
impl Glide {
    pub fn new(still: bool) -> Self {
        Self { way: Animated::new(0.0), told: 0.0, since: None, surges: 0, whole: false, still }
    }
    /// It is so far, from 0 to 1.
    pub fn tell(&mut self, now: Instant, part: f32) {
        if self.whole {
            return;
        }
        let step = part.clamp(0.0, 1.0) - self.told;
        if step < 0.0 && step > -BACK {
            return;
        }
        self.told += step;
        if step.abs() >= LARGE || self.told >= 1.0 {
            self.go(now);
        }
        self.run(now);
    }
    /// It is over: whatever is missing comes now.
    pub fn finish(&mut self, now: Instant) {
        if !std::mem::replace(&mut self.whole, true) {
            self.told = 1.0;
            self.go(now);
        }
    }
    fn go(&mut self, now: Instant) {
        if self.way.target() == self.told && !(self.whole && !self.there(now)) {
            return;
        }
        let spring = if self.whole { LAST } else { SURGE };
        self.way.go(now, self.told, (!self.still).then_some(spring));
        (self.since, self.surges) = (Some(now), self.surges + 1);
    }
    fn due(&self) -> Option<Instant> {
        (self.way.target() != self.told).then(|| self.since.map_or_else(Instant::now, |s| s + GATHER))
    }
    /// Set out if it is time for that.
    pub fn run(&mut self, now: Instant) {
        if self.due().is_some_and(|d| now >= d) || self.since.is_none() && self.told > 0.0 {
            self.go(now);
        }
    }
    /// The way it is on.
    pub fn way(&self) -> &Animated {
        &self.way
    }
    pub fn at(&self, now: Instant) -> f32 {
        self.way.value(now)
    }
    pub fn there(&self, now: Instant) -> bool {
        self.at(now) >= THERE
    }
    /// The whole number for where it is. All of it is said only once it is there.
    pub fn percent(&self, now: Instant) -> u8 {
        ((self.at(now) * 100.0).round() as u8).min(if self.there(now) { 100 } else { 99 })
    }
    /// When somebody has to look again: another surge, or with `count` another whole number. Nothing as long as it rests.
    pub fn next(&self, now: Instant, count: bool) -> Option<Instant> {
        let is = (self.percent(now), self.there(now));
        let changes = || {
            const STEP: Duration = Duration::from_millis(4);
            let differs = |t: Instant| if count { (self.percent(t), self.there(t)) != is } else { self.there(t) != is.1 };
            // It settles within two seconds.
            (1..500).map(|i| now + STEP * i).take_while(|t| *t <= now + Duration::from_secs(2)).find(|t| differs(*t))
        };
        let changes = if self.way.settled(now) { None } else { changes() };
        changes.into_iter().chain(self.due().map(|d| d.max(now))).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Told `told` (at a millisecond, so far), looked at whenever it says so: position and number every four milliseconds.
    fn film(told: &[(u64, f32)], over: Option<u64>, ms: u64) -> (Glide, Vec<(f32, f32, u8)>) {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let (mut g, mut all) = (Glide::new(false), vec![]);
        for t in (0..ms).step_by(4) {
            for (_, p) in told.iter().filter(|x| x.0 / 4 * 4 == t) {
                g.tell(at(t), *p);
            }
            if over.is_some_and(|o| o / 4 * 4 == t) {
                g.finish(at(t));
            }
            g.run(at(t));
            let (x, v) = g.way.at(at(t));
            all.push((x, v, g.percent(at(t))));
        }
        (g, all)
    }
    #[test]
    fn small_steps_become_surges() {
        let told: Vec<_> = (0..40).map(|i| (i * 100, i as f32 * 0.02)).collect();
        let (g, all) = film(&told, None, 6000);
        assert!((5..=7).contains(&g.surges), "{} surges", g.surges);
        assert!(all.windows(2).all(|w| w[1].0 >= w[0].0 - 1e-5), "never back");
        // It nearly rests between them, and never quite stands still while more is to come.
        let v: Vec<f32> = all[300..900].iter().map(|a| a.1).collect();
        let (low, high) = (v.iter().copied().fold(9.0, f32::min), v.iter().copied().fold(0.0, f32::max));
        assert!(high > 0.2 && low < high * 0.35, "{low} {high}");
        // A surge that begins in another one keeps its speed.
        assert!(all.windows(2).all(|w| (w[1].1 - w[0].1).abs() < 0.05), "no jerk");
        assert!((all.last().unwrap().0 - 0.78).abs() < 1e-3 && g.next(g.since.unwrap() + Duration::from_secs(3), true).is_none(), "it rests");
    }
    #[test]
    fn a_large_step_is_not_kept_waiting() {
        let (g, all) = film(&[(0, 0.05), (100, 0.4)], None, 2000);
        assert_eq!(g.surges, 2);
        assert!(all[25 + 75].0 > 0.15);
        let (g, all) = film(&[(0, 0.5), (1000, 0.49), (1500, 0.2)], None, 4000);
        assert!(g.surges == 2 && all[370].0 > 0.49 && all.last().unwrap().0 < 0.21, "only a real step leads back");
    }
    #[test]
    fn all_of_it_is_said_when_it_is_there() {
        let (g, all) = film(&[(0, 0.1), (100, 1.0)], Some(300), 3000);
        let first = all.iter().position(|a| a.2 == 100).unwrap();
        assert!(all[first].0 >= THERE && all[first - 1].2 == 99 && first * 4 < 1500, "{} ms", first * 4);
        assert!(all.iter().all(|a| a.0 <= 1.0 + 1e-5), "it never goes too far");
        assert!(g.there(Instant::now() + Duration::from_secs(5)));
        // Told nothing at all before it was over.
        let (_, all) = film(&[], Some(0), 3000);
        assert!((800..1300).contains(&(all.iter().position(|a| a.2 == 100).unwrap() * 4)));
    }
    #[test]
    fn it_is_looked_at_only_when_something_changes() {
        let t0 = Instant::now();
        let mut g = Glide::new(false);
        assert!(g.next(t0, true).is_none());
        g.tell(t0, 0.2);
        let (mut t, mut looks, mut said) = (t0, 0, vec![]);
        while let Some(n) = g.next(t, true) {
            assert!(n > t && looks < 100);
            (t, looks) = (n, looks + 1);
            said.push(g.percent(t));
        }
        assert_eq!(said, (1..=20).collect::<Vec<u8>>());
        let mut g = Glide::new(true);
        g.tell(t0, 0.3);
        assert!(g.percent(t0) == 30 && g.next(t0, true).is_none(), "without movement it is there");
        g.finish(t0);
        assert!(g.there(t0));
    }
}
