// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Downloads that are still coming down: which of the files in a folder are parts of one (`Parts`), and what can be said about how far
//! they are (`Far`). A part tells how much of it is there and never how much is missing. That only the browser knows, and it says one
//! number for all it fetches. Nothing here is guessed: where the whole is not known, it is said how much has come.
use crate::arrivals::{plain, Move};
use crate::progress::{Kind, Load};

/// What only browsers call a file they are still writing. `tmp` and its like belong to anybody.
const PARTS: [&str; 4] = ["crdownload", "part", "partial", "opdownload"];
/// Whatever is there sooner is not worth a word, in milliseconds.
pub const SOON: u64 = 2_000;
/// So often its size is asked for while it grows. What is between is ours.
const PACE: u64 = 500;
/// Once it has not grown for so long it is asked less often, and after the second time it is forgotten until its name changes.
const STILL: (u64, u64) = (10_000, 2_000);
const LEFT: (u64, u64) = (60_000, 30_000);
const FORGOTTEN: u64 = 30 * 60_000;
/// So long a file that has its name is given to turn out as a finished download.
const ENDS: u64 = 4_000;
/// No more are looked at. Whoever fetches more has other things to look at.
const MANY: usize = 32;

fn part(name: &str) -> Option<&str> {
    name.rsplit_once('.').filter(|(_, e)| PARTS.iter().any(|p| e.eq_ignore_ascii_case(p))).map(|n| n.0)
}
/// The name it will have, as far as its part tells. Chrome keeps it to itself until somebody has agreed to a file. `there`: whether
/// a file of that name is there, for Firefox keeps a place under the real one and puts signs of its own into that of the part.
fn called(name: &str, there: impl Fn(&str) -> bool) -> Option<String> {
    let n = part(name)?;
    let number = n.rsplit_once(' ').is_some_and(|(_, d)| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    if number && !n.contains('.') {
        return None;
    }
    let bits: Vec<&str> = n.split('.').collect();
    for i in 0..bits.len() {
        if bits.len() > 1 && bits[i].len() == 8 && bits[i].bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) {
            let without = [&bits[..i], &bits[i + 1..]].concat().join(".");
            if there(&without) {
                return Some(without);
            }
        }
    }
    Some(n.to_string())
}

/// One that comes down, as it is told.
#[derive(Clone, Debug, PartialEq)]
pub struct Coming {
    /// Its name, if that is known already.
    pub name: Option<String>,
    /// What is there. `None`: a place of the full size was kept for it, and nobody can see how much of that is filled.
    pub bytes: Option<u64>,
    /// It has not grown for a while.
    pub still: bool,
    /// It has its name, and is about to be a finished one.
    pub ends: bool,
}
/// What a look at the file says: how long it is, and how much of that has a place on the drive.
pub type Size = Option<(u64, u64)>;

#[derive(Debug)]
struct Part {
    file: String,
    name: Option<String>,
    since: u64,
    due: u64,
    /// When it last was longer than before.
    grew: u64,
    first: Option<u64>,
    now: Option<(u64, u64)>,
    /// It was not found the last time.
    lost: bool,
    ends: Option<u64>,
}
/// The parts in the folder. Without any nothing is ever due.
#[derive(Debug, Default)]
pub struct Parts(Vec<Part>);
impl Parts {
    pub fn moved(&mut self, m: &Move, now: u64, there: impl Fn(&str) -> bool) {
        let at = |s: &Self, n: &str| s.0.iter().position(|p| p.file == n);
        match m {
            Move::Came(n) if part(n).is_some() && at(self, n).is_none() && self.0.len() < MANY => {
                self.0.push(Part { file: n.clone(), name: called(n, there), since: now, due: now + SOON, grew: now, first: None, now: None, lost: false, ends: None });
            }
            Move::Came(_) => {}
            Move::Went(n) => self.0.retain(|p| p.file != *n),
            Move::Renamed(a, b) => match (at(self, a), part(b).is_some()) {
                // It got another name on the way, and often the real one.
                (Some(i), true) => {
                    let p = &mut self.0[i];
                    (p.name, p.file) = (called(b, there).or(p.name.take()), b.clone());
                }
                (Some(i), false) => {
                    let p = &mut self.0[i];
                    (p.name, p.file, p.ends, p.due) = (Some(b.clone()), b.clone(), Some(now), now + ENDS);
                }
                // Chrome begins under a name that could be anybody's.
                (None, true) => self.moved(&Move::Came(b.clone()), now, there),
                _ => {}
            },
        }
    }
    /// It has turned out as a finished one, or as none.
    pub fn done(&mut self, file: &str) {
        self.0.retain(|p| p.file != file);
    }
    pub fn due(&self) -> Option<u64> {
        self.0.iter().map(|p| p.due).min()
    }
    /// Look at those whose time it is. `look`: a name to a size.
    pub fn look(&mut self, now: u64, look: impl Fn(&str) -> Size) {
        self.0.retain_mut(|p| {
            if p.due > now {
                return true;
            }
            if p.ends.is_some() {
                return false;
            }
            let Some(size) = look(&p.file) else {
                // It may just have been given another name, and the folder has not said so yet.
                p.due = now + PACE;
                return !std::mem::replace(&mut p.lost, true);
            };
            p.lost = false;
            p.first.get_or_insert(size.0);
            if p.now.is_some_and(|w| w != size) || p.now.is_none() && size.0 > 0 {
                p.grew = now;
            }
            p.now = Some(size);
            let still = now - p.grew;
            p.due = now
                + match still {
                    s if s >= LEFT.0 => LEFT.1,
                    s if s >= STILL.0 => STILL.1,
                    _ => PACE,
                };
            still < FORGOTTEN
        });
    }
    /// Those worth a word, in the order they began.
    pub fn told(&self, now: u64) -> Vec<Coming> {
        let old = self.0.iter().filter(|p| p.now.is_some() && now >= p.since + SOON);
        old.map(|p| {
            let (long, placed) = p.now.unwrap_or_default();
            let grows = p.first != Some(long);
            // Longer than what lies on the drive: there are holes in it. As long as it will ever be from the beginning: nobody can tell.
            let bytes = if placed < long { Some(placed) } else { (grows || long == 0).then_some(long) };
            Coming { name: p.name.as_deref().map(plain), bytes, still: now - p.grew >= STILL.0, ends: p.ends.is_some() }
        })
        .collect()
    }
}

/// How far all of it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Far {
    /// One of them, or none for several.
    pub name: Option<String>,
    pub files: usize,
    pub kind: Kind,
    /// From 0 to 1, if the browser says so.
    pub part: Option<f32>,
    /// What has come of all of them, if that can be seen.
    pub bytes: Option<u64>,
}
/// Does the number of the browser belong to the one file that is seen here? It speaks for all it fetches, also into other folders. While
/// it says a number, the file is between two sizes that were seen, and that tells between what the whole must be. If there is no whole that
/// fits all of it, the number is about something else.
#[derive(Debug, Default)]
pub struct Whole {
    /// What was there at the last two looks.
    seen: Option<(u64, u64)>,
    /// The smallest and the largest number since the last one.
    said: Option<(u8, u8)>,
    least: f64,
    most: Option<f64>,
}
impl Whole {
    /// The first few say too little.
    const FROM: u8 = 10;
    pub fn again(&mut self) {
        *self = Self::default();
    }
    pub fn fits(&mut self, bytes: Option<u64>, percent: u8) -> bool {
        let Some(b) = bytes else { return true };
        let (was, is) = *self.seen.get_or_insert((0, b));
        if is != b {
            if let Some((low, high)) = self.said.take() {
                let all = |b: u64, p: u8| b as f64 * 100.0 / p as f64;
                self.least = self.least.max(all(was, low));
                self.most = Some(self.most.map_or(all(b, high), |m| m.min(all(b, high))));
            }
            self.seen = Some((is, b));
        }
        if (Self::FROM..98).contains(&percent) {
            self.said = Some(self.said.map_or((percent, percent), |s| (s.0.min(percent), s.1.max(percent))));
        }
        // Both are told a little late.
        self.most.is_none_or(|m| self.least < 1.5 * m)
    }
}
/// `load`: what the browser says, if it is clear which one it is. Those that nobody writes to any more are not told, unless it says that
/// it holds them.
pub fn far(all: &[Coming], load: Option<Load>, whole: &mut Whole) -> Option<Far> {
    let held = load.is_some_and(|l| matches!(l.kind, Kind::Paused | Kind::Failed));
    let all: Vec<&Coming> = all.iter().filter(|c| !c.still || held).collect();
    let one = match all[..] {
        [] => return None,
        [c] => Some(c),
        _ => None,
    };
    let bytes = all.iter().map(|c| c.bytes).sum::<Option<u64>>();
    let percent = load.filter(|l| l.kind != Kind::Busy).map(|l| l.percent);
    let part = percent.filter(|p| one.is_none() || whole.fits(bytes, *p)).map(|p| p as f32 / 100.0);
    let ends = all.iter().all(|c| c.ends);
    let kind = load.map_or(Kind::Running, |l| l.kind);
    Some(Far { name: one.and_then(|c| c.name.clone()), files: all.len(), kind: if ends || kind == Kind::Busy { Kind::Running } else { kind }, part: if ends { Some(1.0) } else { part }, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn came(n: &str) -> Move {
        Move::Came(n.into())
    }
    fn renamed(a: &str, b: &str) -> Move {
        Move::Renamed(a.into(), b.into())
    }
    const NO: fn(&str) -> bool = |_| false;

    #[test]
    fn a_part_says_what_it_will_be_called() {
        assert_eq!(called("lac.jpg.crdownload", NO).as_deref(), Some("lac.jpg"));
        assert_eq!(called("Unconfirmed 482113.crdownload", NO), None);
        assert_eq!(called("Non confirmé 482113.crdownload", NO), None);
        assert_eq!(called("photo 12.jpg.part", NO).as_deref(), Some("photo 12.jpg"));
        assert_eq!(called("archive.AbCd-F_8.zip.part", |n| n == "archive.zip").as_deref(), Some("archive.zip"));
        assert_eq!(called("archive.AbCdEf78.zip.part", NO).as_deref(), Some("archive.AbCdEf78.zip"), "nothing is taken off that could be its name");
        assert!(["a.tmp", "a.jpg", "part", "~$letter.docx", "x.iso.aria2"].iter().all(|n| part(n).is_none()));
    }
    #[test]
    fn it_is_told_once_it_takes_long() {
        let mut p = Parts::default();
        assert_eq!(p.due(), None, "nothing is asked while nothing comes");
        p.moved(&came("words.tmp"), 0, NO);
        assert_eq!(p.due(), None);
        p.moved(&renamed("words.tmp", "Unconfirmed 1.crdownload"), 100, NO);
        p.moved(&renamed("Unconfirmed 1.crdownload", "film.mp4.crdownload"), 900, NO);
        let mut size = 5_000;
        let mut looks = 0;
        for t in 900..12_100 {
            if p.due().is_some_and(|d| d <= t) {
                looks += 1;
                size += 1_000;
                p.look(t, |n| (n == "film.mp4.crdownload").then_some((size, size + 100)));
            }
            assert_eq!(p.told(t).is_empty(), t < 100 + SOON, "{t}");
        }
        assert!(looks <= 21, "twice a second, and not {looks} in ten");
        assert_eq!(p.told(12_100), [Coming { name: Some("film.mp4".into()), bytes: Some(size), still: false, ends: false }]);
        // It gets its name, and is still told until it is known to be one.
        p.moved(&renamed("film.mp4.crdownload", "film.mp4"), 12_200, NO);
        assert!(p.told(12_200)[0].ends);
        p.done("film.mp4");
        assert!(p.told(12_300).is_empty() && p.due().is_none());
        // One that is over before anybody noticed, one that is cancelled, and one that never turns out as a download.
        p.moved(&came("a.part"), 20_000, NO);
        p.moved(&renamed("a.part", "a"), 21_000, NO);
        assert!(p.told(21_500).is_empty());
        p.look(26_000, |_| None);
        p.moved(&came("b.part"), 30_000, NO);
        p.look(32_000, |_| Some((9, 9)));
        assert_eq!(p.told(32_000).len(), 1);
        p.moved(&Move::Went("b.part".into()), 32_100, NO);
        assert!(p.told(32_200).is_empty() && p.due().is_none(), "{p:?}");
        // It is not there for once: perhaps that is only its name.
        p.moved(&came("c.part"), 40_000, NO);
        p.look(42_000, |_| Some((9, 9)));
        p.look(42_500, |_| None);
        assert_eq!(p.told(42_500).len(), 1);
        p.look(43_000, |_| None);
        assert!(p.told(43_000).is_empty());
    }
    #[test]
    fn one_that_does_not_grow_is_let_be() {
        let mut p = Parts::default();
        p.moved(&came("big.iso.crdownload"), 0, NO);
        let (mut looks, mut t) = (vec![], 0);
        while let Some(d) = p.due() {
            t = d;
            looks.push(t);
            p.look(t, |_| Some((4_000_000, 4_000_000)));
        }
        assert!(looks.len() < 110 && t < FORGOTTEN + 60_000, "{} looks until {t}", looks.len());
        // As long as it will ever be from the beginning: there is no telling how much has come.
        p.moved(&came("big.iso.crdownload"), 0, NO);
        p.look(2_000, |_| Some((4_000_000, 4_000_000)));
        p.look(2_500, |_| Some((4_000_000, 4_000_000)));
        assert_eq!(p.told(2_500)[0].bytes, None);
        assert!(!p.told(2_500)[0].still && p.told(13_000)[0].still);
        p.look(3_000, |_| Some((4_000_000, 1_000_000)));
        assert_eq!(p.told(3_000)[0].bytes, Some(1_000_000), "with holes in it the drive tells");
    }
    fn coming(bytes: u64) -> Coming {
        Coming { name: Some("a.zip".into()), bytes: Some(bytes), still: false, ends: false }
    }
    fn load(kind: Kind, percent: u8) -> Option<Load> {
        Some(Load { kind, percent })
    }
    #[test]
    fn a_number_is_never_made_up() {
        let mut w = Whole::default();
        let f = far(&[coming(48)], None, &mut w).unwrap();
        assert_eq!((f.part, f.bytes, f.name.as_deref()), (None, Some(48), Some("a.zip")));
        assert_eq!(far(&[coming(48)], load(Kind::Busy, 0), &mut w).unwrap().part, None);
        assert_eq!(far(&[coming(4_000)], load(Kind::Running, 40), &mut w).unwrap().part, Some(0.4));
        assert_eq!(far(&[coming(6_100)], load(Kind::Running, 60), &mut w).unwrap().part, Some(0.6));
        // It jumps, and the two do not say so at the same time.
        w.again();
        for (b, p) in [(48, 40), (48, 80), (96, 80), (96, 97), (117, 97)] {
            assert!(w.fits(Some(b), p), "{b} {p}");
        }
        // Another one, of which nothing is seen here, holds the number down.
        w.again();
        let all: Vec<bool> = [(1_000, 20), (2_000, 21), (3_000, 21), (4_000, 22), (5_000, 22), (6_000, 60)].map(|(b, p)| w.fits(Some(b), p)).into();
        assert!(all[1] && !all[5], "and it is not believed again: {all:?}");
        w.again();
        // Several have one number, and no name.
        let f = far(&[coming(5), coming(7)], load(Kind::Running, 30), &mut w).unwrap();
        assert_eq!((f.files, f.name, f.part, f.bytes), (2, None, Some(0.3), Some(12)));
        assert_eq!(far(&[], load(Kind::Running, 30), &mut w), None);
    }
    #[test]
    fn what_stands_still_goes_unless_somebody_holds_it() {
        let mut w = Whole::default();
        let still = Coming { still: true, ..coming(5) };
        assert_eq!(far(std::slice::from_ref(&still), None, &mut w), None);
        assert_eq!(far(std::slice::from_ref(&still), load(Kind::Paused, 30), &mut w).map(|f| f.kind), Some(Kind::Paused));
        let ends = Coming { ends: true, ..coming(5) };
        assert_eq!(far(&[ends], load(Kind::Failed, 30), &mut w).map(|f| (f.kind, f.part)), Some((Kind::Running, Some(1.0))));
    }
}
