//! Win+D: Windows puts everything away, and brings it all back one window after the other. Whatever it lays right behind a
//! window that is always on top is on top from then on as well, and so is the next one behind that. So the bar does not come to
//! the front as long as that goes on, and who is on top afterwards without having been so before comes down again.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// So long after the last window came to the front they are all back.
pub const SETTLED: Duration = Duration::from_millis(300);
/// So long after the desktop was left, one may still turn out to have ended up on top. Busy programs take their time.
const OVER: Duration = Duration::from_millis(2500);

#[derive(Default)]
pub struct Shuffle {
    /// The windows there were when the desktop came, and which of them were on top.
    known: Option<HashMap<isize, bool>>,
    /// When the desktop was left again.
    left: Option<Instant>,
}
impl Shuffle {
    /// Another window is in front, or the desktop. Is it going on? Then the bar stays where it is.
    pub fn front(&mut self, desktop: bool, now: Instant, look: impl FnOnce() -> HashMap<isize, bool>) -> bool {
        if desktop {
            self.known.get_or_insert_with(look);
            self.left = None;
        } else if self.known.is_some() && now.duration_since(*self.left.get_or_insert(now)) >= OVER {
            *self = Self::default();
        }
        self.known.is_some()
    }
    /// Who has to come down, now that nothing moves any more, and when to look again.
    pub fn settled(&mut self, now: Instant, on_top: impl Fn(isize) -> bool) -> (Vec<isize>, Option<Duration>) {
        // The desktop is still in front, and everything is away.
        let (Some(known), Some(left)) = (&self.known, self.left) else { return Default::default() };
        let down = known.iter().filter(|(h, was)| !**was && on_top(**h)).map(|(h, _)| *h).collect();
        let again = OVER.checked_sub(now.duration_since(left)).filter(|d| !d.is_zero());
        if again.is_none() {
            *self = Self::default();
        }
        (down, again)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> HashMap<isize, bool> {
        [(1, false), (2, false), (3, true)].into()
    }
    #[test]
    fn who_ended_up_on_top_comes_down_and_nobody_else() {
        let (mut s, t) = (Shuffle::default(), Instant::now());
        let ms = |n| t + Duration::from_millis(n);
        assert!(!s.front(false, t, look), "windows change all day");
        assert!(s.front(true, t, look));
        assert_eq!(s.settled(ms(300), |_| true), (vec![], None), "all away, and nothing to put right");
        assert!(s.front(false, ms(1000), || unreachable!()));
        // 3 was on top before, and 4 has only just been opened.
        let (mut down, again) = s.settled(ms(1300), |h| h != 2);
        down.sort();
        assert_eq!((down, again), (vec![1], Some(Duration::from_millis(2200))));
        assert_eq!(s.settled(ms(3500), |h| h == 2), (vec![2], None), "one that was slow");
        assert!(!s.front(false, ms(3600), look), "and that was that");
    }
    #[test]
    fn once_more_in_a_hurry_goes_by_what_was_there_at_first() {
        let (mut s, t) = (Shuffle::default(), Instant::now());
        let ms = |n| t + Duration::from_millis(n);
        s.front(true, t, look);
        s.front(false, ms(100), look);
        // By now 1 is on top by mistake.
        assert!(s.front(true, ms(200), || [(1, true)].into()));
        s.front(false, ms(300), look);
        assert_eq!(s.settled(ms(600), |h| h == 1).0, [1]);
    }
    #[test]
    fn it_does_not_go_on_for_ever() {
        let (mut s, t) = (Shuffle::default(), Instant::now());
        s.front(true, t, look);
        assert!(s.front(false, t, look));
        assert!(!s.front(false, t + OVER, look), "whoever goes from window to window all the time");
    }
}
