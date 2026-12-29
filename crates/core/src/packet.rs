// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The packet in the bar that stands for a new version: when it makes itself noticed, how much, and what it says then. It must not
//! annoy anybody after a day, so it is quiet for longer and longer, says little, and is silent for good once it was pointed at.
use crate::i18n::tr;
use crate::release::Memory;

/// How often it speaks to offer a version. One more time is kept for when the update is there.
pub const OFFERS: u8 = 2;
/// How long it is quiet after each sign, in milliseconds; the last one goes on for ever.
const QUIET: [u64; 4] = [20_000, 2 * 60_000, 10 * 60_000, 30 * 60_000];
/// How much of a sign it gives each time.
const LOUD: [f32; 4] = [1.0, 0.85, 0.7, 0.6];
/// A little after it has come: first one sees that something is there.
const ARRIVED: u64 = 1500;
/// Somebody was busy when a sign was due, and is not any more: not in the same moment.
pub const FREE: u64 = 900;
/// The bare block goes by itself after a day, in seconds.
pub const STANDS: i64 = 24 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sign {
    pub loud: f32,
    /// Whether it says something as well.
    pub speaks: bool,
}
/// Where it is in its row of signs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lure {
    given: usize,
    /// It has been there for a while, and nobody has to be told that it has come.
    stood: bool,
}
impl Lure {
    /// One that has just come. `known`: somebody has heard of this version before. Then it shows itself once and is quiet for long,
    /// and does not begin anew after every start of the computer.
    pub fn new(known: bool) -> Lure {
        Lure { given: if known { QUIET.len() } else { 0 }, stood: false }
    }
    /// Somebody has just had to do with it: it does not call again soon.
    pub fn later() -> Lure {
        Lure { given: QUIET.len(), stood: true }
    }
    /// How long it waits for the next sign, in milliseconds.
    pub fn wait(&self) -> u64 {
        match self.given {
            _ if !self.stood => ARRIVED,
            n => QUIET[n.clamp(1, QUIET.len()) - 1],
        }
    }
    /// It may not give the sign that is due: somebody is busy. It comes as soon as that is over (`FREE`), and if nobody notices the
    /// end of it, this much later.
    pub fn held_back(&self) -> u64 {
        self.wait().max(QUIET[1])
    }
    /// The one that is due now.
    pub fn sign(&mut self, m: &Memory) -> Sign {
        let n = self.given;
        (self.given, self.stood) = (n + 1, true);
        Sign { loud: LOUD[n.min(LOUD.len() - 1)], speaks: n < QUIET.len() && n % 2 == 0 && m.spoken < OFFERS && !m.pointed }
    }
}

/// What it says. All of it is true, short, and none of it presses anybody.
const ALL: usize = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Say {
    Offer(usize),
    Coming,
    Ready,
    Done,
}
impl Say {
    /// Another one than the last time.
    pub fn offer(last: Option<usize>, seed: u64) -> Say {
        let n = ALL;
        Say::Offer(match last {
            Some(l) => (l + 1 + (seed % (n as u64 - 1)) as usize) % n,
            None => (seed % n as u64) as usize,
        })
    }
    pub fn text(self) -> &'static str {
        match self {
            Say::Offer(0) => tr("Hey, something new!"),
            Say::Offer(1) => tr("Click on me!"),
            Say::Offer(2) => tr("Psst. An update."),
            Say::Offer(3) => tr("Fresh butter!"),
            Say::Offer(4) => tr("One click, all done."),
            Say::Offer(5) => tr("Freshly delivered."),
            Say::Offer(6) => tr("Unwrap me?"),
            Say::Offer(_) => tr("New things in here."),
            Say::Coming => tr("On my way…"),
            Say::Ready => tr("All ready!"),
            Say::Done => tr("There, all new."),
        }
    }
    /// For how long it writes before it says it, in milliseconds, and how many times the dots go round. News do not have to wait.
    pub fn writes(self) -> (u16, u16) {
        match self {
            Say::Coming | Say::Ready => (400, 1),
            _ if self.text().chars().count() > 17 => (1150, 2),
            _ => (900, 2),
        }
    }
    /// For how long it can be read, in milliseconds.
    pub fn stays(self) -> u16 {
        if self == Say::Coming {
            1600
        } else {
            2700
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quieter_and_quieter() {
        let (mut l, m) = (Lure::new(false), Memory::default());
        let mut at = 0;
        let mut all = vec![];
        for _ in 0..6 {
            at += l.wait();
            all.push((at / 1000, l.sign(&m).loud));
        }
        assert_eq!(all, [(1, 1.0), (21, 0.85), (141, 0.7), (741, 0.6), (2541, 0.6), (4341, 0.6)]);
        // In a whole day of work it is seen no more than some twenty times, for a second each.
        let (mut l, mut at, mut n) = (Lure::new(false), 0, 0);
        while at < 8 * 60 * 60_000 {
            at += l.wait();
            l.sign(&m);
            n += 1;
        }
        assert!(n <= 20, "{n}");
        // The next start of the computer is no news: it comes, shows itself once and quietly, and is silent for long.
        let mut l = Lure::new(true);
        assert_eq!((l.wait(), l.sign(&m), l.wait()), (ARRIVED, Sign { loud: 0.6, speaks: false }, 30 * 60_000));
        assert_eq!(Lure::later().wait(), 30 * 60_000);
        assert!(Lure::new(false).held_back() >= 60_000 && Lure::later().held_back() == 30 * 60_000);
    }
    #[test]
    fn it_says_little() {
        let mut m = Memory::default();
        let speaks = |m: &mut Memory, l: &mut Lure| {
            (0..8)
                .map(|_| {
                    let s = l.sign(m).speaks;
                    m.spoken += s as u8;
                    s
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(speaks(&mut m, &mut Lure::new(false)), [true, false, true, false, false, false, false, false]);
        assert_eq!(speaks(&mut m, &mut Lure::new(true)), [false; 8], "it was said, whatever starts anew");
        let mut m = Memory { pointed: true, ..Default::default() };
        assert_eq!(speaks(&mut m, &mut Lure::new(false)), [false; 8], "whoever has pointed at it knows");
    }
    #[test]
    fn never_the_same_twice_and_always_short() {
        for last in 0..ALL {
            for seed in 0..100 {
                assert_ne!(Say::offer(Some(last), seed), Say::Offer(last));
            }
        }
        assert!((0..8).all(|i| (0..8).any(|s| Say::offer(None, s) == Say::Offer(i))));
        let all: Vec<Say> = (0..ALL).map(Say::Offer).chain([Say::Coming, Say::Ready, Say::Done]).collect();
        for lang in ["en", "fr", "pl"] {
            crate::i18n::set_language(lang);
            for s in &all {
                let t = s.text();
                assert!(t.chars().count() <= 20, "{lang}: {t}");
                assert!((400..=1200).contains(&s.writes().0) && s.stays() <= 3000);
            }
        }
        crate::i18n::set_language("en");
    }
}
