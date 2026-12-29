// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The covers in the wide music widget: the song that plays and those that come after it. When a song is over they all
//! move up by one, like a train. Each has a ticket that stays the same from the moment it appears until it is gone, so
//! whoever draws them knows which is which, even if a song is in there twice.

/// How many come after the one that plays.
pub const SLOTS: usize = 3;

/// What became of the train.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// The same song plays. Some of those after it may be others now.
    Stay,
    /// So many places on.
    On(usize),
    /// The song before.
    Back,
    /// Nothing of what was there plays now.
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct Train {
    count: u64,
    /// Its title. That is all the player on this computer and Spotify agree on.
    now: Option<(String, u64)>,
    /// Address, title and ticket.
    next: Vec<(String, String, u64)>,
}

impl Train {
    /// What plays, and what comes after it: addresses and titles.
    pub fn set(&mut self, now: Option<&str>, next: &[(&str, &str)]) -> Way {
        let (was, old) = (self.now.take(), std::mem::take(&mut self.next));
        let mut fresh = || {
            self.count += 1;
            self.count
        };
        let Some(now) = now else { return Way::Other };
        let on = old.iter().position(|o| o.1 == now);
        // It comes next again, right before what was next until now.
        let back = was.as_ref().is_some_and(|w| w.0 != now && next.first().is_some_and(|n| n.1 == w.0) && next.get(1).map(|n| n.0) == old.first().map(|o| o.0.as_str()));
        let way = match (&was, on) {
            (Some(w), _) if w.0 == now => Way::Stay,
            _ if back => Way::Back,
            (_, Some(i)) => Way::On(i + 1),
            _ => Way::Other,
        };
        let ticket = match way {
            Way::Stay => was.as_ref().map(|w| w.1),
            Way::On(n) => Some(old[n - 1].2),
            _ => None,
        };
        self.now = Some((now.into(), ticket.unwrap_or_else(&mut fresh)));
        for (i, (uri, title)) in next.iter().enumerate() {
            let kept = |j: usize| old.get(j).filter(|o| o.0 == *uri).map(|o| o.2);
            let ticket = match way {
                Way::Stay => kept(i),
                Way::On(n) => kept(i + n),
                Way::Back if i == 0 => was.as_ref().map(|w| w.1),
                Way::Back => kept(i - 1),
                // They are all that is known until Spotify has answered.
                Way::Other => kept(i),
            };
            self.next.push((uri.to_string(), title.to_string(), ticket.unwrap_or_else(&mut fresh)));
        }
        way
    }
    /// The ticket of the song that plays.
    pub fn now(&self) -> u64 {
        self.now.as_ref().map_or(0, |n| n.1)
    }
    /// Those of the ones after it.
    pub fn next(&self) -> impl Iterator<Item = u64> + '_ {
        self.next.iter().map(|n| n.2)
    }
}

/// How far the covers that stay have moved up between two pictures of the row: the tickets by their places, the song
/// that plays first. Negative if they have made room for the song before.
pub fn moved<T: PartialEq>(old: &[Option<T>], new: &[Option<T>]) -> isize {
    let at = |t: &Option<T>| new.iter().position(|n| n == t);
    old.iter().enumerate().filter(|(_, t)| t.is_some()).find_map(|(i, t)| Some(i as isize - at(t)? as isize)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [(&str, &str); 9] = [("u0", "0"), ("u1", "1"), ("u2", "2"), ("u3", "3"), ("u4", "4"), ("u5", "5"), ("u6", "6"), ("u7", "7"), ("u8", "8")];
    fn go(t: &mut Train, now: usize, next: &[usize]) -> (Way, Vec<u64>) {
        let way = t.set(Some(NAMES[now].1), &next.iter().map(|i| NAMES[*i]).collect::<Vec<_>>());
        (way, std::iter::once(t.now()).chain(t.next()).collect())
    }

    #[test]
    fn the_next_song_brings_its_cover_along() {
        let mut t = Train::default();
        assert_eq!(go(&mut t, 1, &[2, 3, 4, 5]), (Way::Other, vec![1, 2, 3, 4, 5]));
        assert_eq!(go(&mut t, 2, &[3, 4, 5]), (Way::On(1), vec![2, 3, 4, 5]));
        // The answer agrees and knows one more: nobody changes places.
        assert_eq!(go(&mut t, 2, &[3, 4, 5, 6]), (Way::Stay, vec![2, 3, 4, 5, 6]));
        // To the third of them.
        assert_eq!(go(&mut t, 5, &[6]), (Way::On(3), vec![5, 6]));
    }
    #[test]
    fn the_song_before_pushes_them_back() {
        let mut t = Train::default();
        go(&mut t, 2, &[3, 4, 5]);
        assert_eq!(go(&mut t, 1, &[2, 3, 4, 5]), (Way::Back, vec![5, 1, 2, 3, 4]));
        // And on again.
        assert_eq!(go(&mut t, 2, &[3, 4, 5]), (Way::On(1), vec![1, 2, 3, 4]));
        // The first of a playlist that repeats was in the queue as well.
        go(&mut t, 2, &[3, 1, 2]);
        assert_eq!(go(&mut t, 1, &[2, 3, 1]).0, Way::Back);
    }
    #[test]
    fn only_what_differs_gets_a_new_ticket() {
        let mut t = Train::default();
        go(&mut t, 1, &[2, 3, 4]);
        assert_eq!(go(&mut t, 1, &[2, 7, 4]), (Way::Stay, vec![1, 2, 5, 4]));
        // On, but what follows is not what we thought.
        assert_eq!(go(&mut t, 2, &[7, 8, 6]), (Way::On(1), vec![2, 5, 6, 7]));
        let (way, all) = go(&mut t, 5, &[3, 4]);
        assert!(way == Way::Other && all.iter().all(|n| *n > 7), "{all:?}");
        assert_eq!(t.set(None, &[]), Way::Other);
        assert_eq!((t.now(), t.next().count()), (0, 0));
    }
    #[test]
    fn the_same_song_twice_is_two_covers() {
        let mut t = Train::default();
        let (_, a) = go(&mut t, 1, &[2, 3, 2]);
        assert!(a[1] != a[3]);
        assert_eq!(go(&mut t, 2, &[3, 2]), (Way::On(1), a[1..].to_vec()));
    }
    #[test]
    fn the_way_is_seen_from_two_pictures() {
        let s = |v: &[u64]| v.iter().map(|n| (*n > 0).then_some(*n)).collect::<Vec<_>>();
        let was = s(&[1, 2, 3, 4]);
        for (now, by) in [([2, 3, 4, 5], 1), ([2, 3, 4, 0], 1), ([4, 5, 6, 7], 3), ([9, 1, 2, 3], -1), ([1, 2, 8, 4], 0), ([1, 2, 3, 4], 0), ([5, 6, 7, 8], 0), ([5, 0, 0, 0], 0)] {
            assert_eq!(moved(&was, &s(&now)), by, "{now:?}");
        }
        assert_eq!(moved(&s(&[0, 0, 5]), &s(&[0, 5, 0])), 1);
    }
}
