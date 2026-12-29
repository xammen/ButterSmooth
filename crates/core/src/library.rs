// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Somebody's library: their liked songs, playlists and albums. All of it is fetched in parts, found by typing, and
//! what Spotify keeps back is counted. `music.rs` decides when, `spotify.rs` has what travels.
use crate::browse::Go;
use crate::config::Pin;
use crate::music::Load;
use crate::search::fold;
use crate::spotify::{Ask, Card, Fault, Part};
use std::borrow::Cow;

/// How much is fetched at most. The rest is in Spotify.
const LISTS: u32 = 1000;
const RECORDS: u32 = 600;
/// A library changes rarely, and the addresses of its pictures last a day.
const FRESH: i64 = 15 * 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shelf {
    #[default]
    Playlists,
    Albums,
}
impl Shelf {
    pub const ALL: [Shelf; 2] = [Shelf::Playlists, Shelf::Albums];
    fn most(self) -> u32 {
        match self {
            Shelf::Playlists => LISTS,
            Shelf::Albums => RECORDS,
        }
    }
    fn ask(self, from: u32) -> Ask {
        match self {
            Shelf::Playlists => Ask::Playlists(from),
            Shelf::Albums => Ask::Albums(from),
        }
    }
}

/// What has come of one shelf.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rack {
    pub cards: Load<Vec<Card>>,
    /// The next part: on its way, or it did not come. `Here` is never used.
    pub rest: Load<()>,
    /// Where that begins, unless this is all.
    to: u32,
    whole: bool,
    /// How many things there were to see, and how many Spotify says there are.
    seen: u32,
    total: u32,
    /// There is more than is fetched.
    pub cut: bool,
}
impl Rack {
    /// So many Spotify counts, but does not say what they are. Nothing before all has come.
    pub fn hidden(&self) -> u32 {
        if self.whole && !self.cut {
            self.total.saturating_sub(self.seen)
        } else {
            0
        }
    }
    pub fn whole(&self) -> bool {
        self.whole
    }
    /// `false`: it was not waited for, or has come already.
    fn came(&mut self, from: u32, p: Part, most: u32) -> bool {
        if self.whole || from != self.to {
            return false;
        }
        (self.seen, self.total, self.rest) = (self.seen.saturating_add(p.cards.len() as u32), p.total, Load::No);
        let mut all = match std::mem::take(&mut self.cards) {
            Load::Here(v) => v,
            _ => vec![],
        };
        // While something is added or removed, a part may begin with what the last one ended with.
        for c in p.cards {
            if all.iter().all(|a| a.uri != c.uri) {
                all.push(c);
            }
        }
        self.cards = Load::Here(all);
        self.cut = p.next.is_some_and(|n| n >= most);
        match p.next.filter(|n| *n > from && !self.cut) {
            Some(n) => self.to = n,
            None => self.whole = true,
        }
        true
    }
}

#[derive(Clone, Debug, Default)]
struct Place {
    rack: Rack,
    /// A newer one. It takes the place of the old one once it can.
    fresh: Option<Rack>,
    at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Library {
    pub shelf: Shelf,
    places: [Place; 2],
    /// Which one the keys have got to.
    at: Option<usize>,
}
impl Library {
    pub fn of(shelf: Shelf) -> Library {
        Library { shelf, ..Default::default() }
    }
    pub fn rack(&self) -> &Rack {
        &self.places[self.shelf as usize].rack
    }
    /// The panel opens. Whoever closed it did not wait any more, so what was on its way may never come.
    pub fn anew(&mut self) {
        self.at = None;
        for p in &mut self.places {
            p.fresh = None;
            p.rack.rest = Load::No;
            if p.rack.cards.here().is_none() {
                p.rack = Rack::default();
            }
        }
    }
    /// Something was typed, or another shelf is on show.
    pub fn begin(&mut self) {
        self.at = None;
    }
    /// It is another one by now.
    pub fn stale(&mut self, s: Shelf) {
        self.places[s as usize].at = i64::MIN / 2;
    }
    /// The shelf is on show. What is missing, or old, is asked for.
    pub fn due(&mut self, now: i64) -> Option<Ask> {
        let s = self.shelf;
        let p = &mut self.places[s as usize];
        if p.rack.cards.here().is_none() {
            if p.rack.cards == Load::Coming {
                return None;
            }
            (p.rack, p.at) = (Rack { cards: Load::Coming, ..Default::default() }, now);
            return Some(s.ask(0));
        }
        if !(0..FRESH).contains(&now.saturating_sub(p.at)) {
            (p.fresh, p.at) = (Some(Rack::default()), now);
            return Some(s.ask(0));
        }
        // It was closed in the middle of it.
        if s == Shelf::Playlists && p.fresh.is_none() {
            return self.more();
        }
        None
    }
    /// The next part.
    pub fn more(&mut self) -> Option<Ask> {
        let r = &mut self.places[self.shelf as usize].rack;
        if r.whole || r.rest != Load::No || r.cards.here().is_none() {
            return None;
        }
        r.rest = Load::Coming;
        Some(self.shelf.ask(r.to))
    }
    /// There is more to come when somebody gets to the end.
    pub fn goes_on(&self) -> bool {
        let r = self.rack();
        !r.whole && r.cards.here().is_some() && !matches!(r.rest, Load::Failed(_))
    }
    pub fn again(&mut self, now: i64) -> Option<Ask> {
        let r = &mut self.places[self.shelf as usize].rack;
        r.rest = Load::No;
        if r.cards.here().is_none() {
            r.cards = Load::No;
            return self.due(now);
        }
        self.more()
    }
    /// Playlists go on by themselves, so that all of them can be found. An album comes with all its songs, so those
    /// wait until somebody gets there.
    pub fn came(&mut self, a: &Ask, new: Part) -> Option<Ask> {
        let (s, from) = of(a)?;
        let p = &mut self.places[s as usize];
        let on = |r: &Rack| s == Shelf::Playlists && !r.whole;
        if let Some(f) = &mut p.fresh {
            if f.came(from, new.clone(), s.most()) {
                let next = on(f).then_some(f.to);
                if next.is_none() {
                    p.rack = p.fresh.take().unwrap_or_default();
                }
                return next.map(|n| s.ask(n));
            }
        }
        if !p.rack.came(from, new, s.most()) || !on(&p.rack) {
            return None;
        }
        p.rack.rest = Load::Coming;
        Some(s.ask(p.rack.to))
    }
    /// Whether somebody should hear of it: an old list says nothing about it itself.
    pub fn failed(&mut self, a: &Ask, f: Fault) -> bool {
        let Some((s, from)) = of(a) else { return false };
        let p = &mut self.places[s as usize];
        if p.fresh.as_ref().is_some_and(|r| r.to == from) {
            p.fresh = None;
            return true;
        }
        if from == p.rack.to && !p.rack.whole {
            match p.rack.cards.here() {
                Some(_) => p.rack.rest = Load::Failed(f),
                None => p.rack.cards = Load::Failed(f),
            }
        }
        false
    }

    // Finding.

    /// What is on show: the liked songs, `liked` by their address and what they are called, what somebody added by its link, and what Spotify gave, in its order.
    pub fn shown(&self, liked: (&str, &str), added: &[Pin], words: &str) -> Vec<Cow<'_, Card>> {
        let Some(all) = self.rack().cards.here() else { return vec![] };
        let mut v = vec![];
        if self.shelf == Shelf::Playlists {
            v.extend(Card::of(liked.0, liked.1, None).map(Cow::Owned));
            // Once Spotify gives it after all, it stands where Spotify puts it.
            let mine = added.iter().filter(|p| all.iter().all(|c| c.uri != p.uri));
            v.extend(mine.filter_map(|p| Card::of(&p.uri, &p.name, Some(p.cover.as_str()).filter(|c| !c.is_empty()))).map(Cow::Owned));
        }
        v.extend(all.iter().map(Cow::Borrowed));
        let low = |s: &str| s.chars().map(fold).collect::<String>();
        let words = low(words);
        let words: Vec<&str> = words.split_whitespace().collect();
        if !words.is_empty() {
            v.retain(|c| {
                let name = low(&c.name) + " " + &low(&c.makers());
                words.iter().all(|w| name.contains(w))
            });
        }
        v
    }
    /// Whether it is on the shelf without anybody's help.
    pub fn has(&self, uri: &str) -> bool {
        self.places[Shelf::Playlists as usize].rack.cards.here().is_some_and(|l| l.iter().any(|c| c.uri == uri))
    }
    /// The one that is chosen, of so many. Whoever types means the first one until they say otherwise.
    pub fn at(&self, n: usize, typed: bool) -> Option<usize> {
        self.at.or(typed.then_some(0)).filter(|_| n > 0).map(|i| i.min(n - 1))
    }
    pub fn go(&mut self, g: Go, n: usize, typed: bool) {
        let Some(last) = n.checked_sub(1) else { return };
        self.at = Some(match (g, self.at(n, typed)) {
            (Go::First, _) | (Go::By(1..), None) => 0,
            (Go::Last, _) | (Go::By(_), None) => last,
            // Under the last whole row there may be a shorter one; above the first there is nothing.
            (Go::By(d), Some(i)) => i.checked_add_signed(d).unwrap_or(i).min(last),
        });
    }
}
fn of(a: &Ask) -> Option<(Shelf, u32)> {
    match a {
        Ask::Playlists(from) => Some((Shelf::Playlists, *from)),
        Ask::Albums(from) => Some((Shelf::Albums, *from)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(kind: &str, n: u32) -> Card {
        Card::of(&format!("spotify:{kind}:x{n}"), &format!("List {n}"), None).unwrap()
    }
    fn part(r: std::ops::Range<u32>, total: u32, next: Option<u32>) -> Part {
        Part { cards: r.map(|n| card("playlist", n)).collect(), total, next }
    }
    fn names(l: &Library, added: &[Pin], words: &str) -> Vec<String> {
        l.shown((crate::spotify::LIKED, "Titres likés"), added, words).iter().map(|c| c.name.clone()).collect()
    }
    fn full(n: u32) -> Library {
        let mut l = Library::default();
        let mut a = l.due(0);
        while let Some(Ask::Playlists(from)) = a {
            let to = (from + 50).min(n);
            a = l.came(&Ask::Playlists(from), part(from..to, n, (to < n).then_some(from + 50)));
        }
        l
    }

    #[test]
    fn hundreds_of_playlists_come_by_themselves() {
        let l = full(430);
        assert_eq!((names(&l, &[], "").len(), l.rack().hidden(), l.rack().cut, l.goes_on()), (431, 0, false, false));
        // Whoever has thousands of them gets a thousand, and hears that there are more.
        let l = full(5000);
        assert_eq!((names(&l, &[], "").len(), l.rack().hidden(), l.rack().cut), (1001, 0, true));
    }
    #[test]
    fn they_show_while_they_come_and_nothing_counts_twice() {
        let mut l = Library::default();
        assert_eq!(l.due(0), Some(Ask::Playlists(0)));
        assert_eq!(l.due(1), None, "it is on its way");
        assert_eq!(l.came(&Ask::Playlists(0), part(0..50, 90, Some(50))), Some(Ask::Playlists(50)));
        assert!(names(&l, &[], "").len() == 51 && l.goes_on() && l.more().is_none());
        // The same answer once more, and one nobody waits for.
        assert_eq!(l.came(&Ask::Playlists(0), part(0..50, 90, Some(50))), None);
        assert_eq!(l.came(&Ask::Playlists(700), part(700..750, 900, None)), None);
        // One was added at the top meanwhile, so the last one comes again.
        assert_eq!(l.came(&Ask::Playlists(50), part(49..90, 91, None)), None);
        assert_eq!((names(&l, &[], "").len(), l.rack().hidden()), (91, 0));
    }
    #[test]
    fn what_spotify_keeps_back_is_counted_at_the_end() {
        let mut l = Library::default();
        l.due(0);
        l.came(&Ask::Playlists(0), part(0..46, 60, Some(50)));
        assert_eq!(l.rack().hidden(), 0, "nobody knows yet");
        l.came(&Ask::Playlists(50), part(50..59, 60, None));
        assert_eq!(l.rack().hidden(), 5);
    }
    #[test]
    fn a_new_list_takes_the_place_of_the_old_one_when_it_is_whole() {
        let mut l = full(120);
        assert_eq!(l.due(FRESH - 1), None);
        assert_eq!(l.due(FRESH), Some(Ask::Playlists(0)));
        l.came(&Ask::Playlists(0), part(200..250, 60, Some(50)));
        assert_eq!(names(&l, &[], "").len(), 121, "the old one is still there");
        l.came(&Ask::Playlists(50), part(250..260, 60, None));
        assert_eq!(names(&l, &[], "").len(), 61);
        // It does not come: the old one stays, and somebody hears why.
        assert_eq!(l.due(2 * FRESH), Some(Ask::Playlists(0)));
        assert!(l.failed(&Ask::Playlists(0), Fault::Offline) && names(&l, &[], "").len() == 61);
    }
    #[test]
    fn a_part_that_does_not_come_can_be_asked_for_again() {
        let mut l = Library::default();
        l.due(0);
        assert!(!l.failed(&Ask::Playlists(0), Fault::Offline));
        assert_eq!(l.rack().cards, Load::Failed(Fault::Offline));
        assert_eq!(l.again(1), Some(Ask::Playlists(0)));
        l.came(&Ask::Playlists(0), part(0..50, 90, Some(50)));
        assert!(!l.failed(&Ask::Playlists(50), Fault::Busy(3)) && !l.goes_on() && l.more().is_none());
        assert_eq!((names(&l, &[], "").len(), l.again(2)), (51, Some(Ask::Playlists(50))));
        // The panel closes in the middle of it, and opens again.
        l.anew();
        assert_eq!(l.due(3), Some(Ask::Playlists(50)));
        l.came(&Ask::Playlists(50), part(50..90, 90, None));
        assert_eq!((names(&l, &[], "").len(), l.due(4)), (91, None));
    }
    #[test]
    fn albums_come_when_somebody_gets_there() {
        let mut l = Library::of(Shelf::Albums);
        let albums = |r: std::ops::Range<u32>, next| Part { cards: r.map(|n| card("album", n)).collect(), total: 45, next };
        assert_eq!(l.due(0), Some(Ask::Albums(0)));
        assert_eq!(l.came(&Ask::Albums(0), albums(0..20, Some(20))), None);
        assert!(l.goes_on());
        assert_eq!((l.more(), l.more()), (Some(Ask::Albums(20)), None));
        l.came(&Ask::Albums(20), albums(20..40, Some(40)));
        assert_eq!(names(&l, &[], "").len(), 40, "no liked songs among them");
        // One was saved: the first part of the new list is enough to show it.
        l.stale(Shelf::Albums);
        assert_eq!(l.due(5), Some(Ask::Albums(0)));
        l.came(&Ask::Albums(0), albums(7..27, Some(20)));
        assert_eq!((names(&l, &[], "").len(), l.more()), (20, Some(Ask::Albums(20))));
    }
    #[test]
    fn a_name_is_found_however_it_is_written() {
        let mut l = Library::default();
        l.due(0);
        let of = |n, name: &str, by: &str| Card { name: name.into(), by: vec![crate::spotify::Name { uri: None, name: by.into() }], ..card("playlist", n) };
        l.came(&Ask::Playlists(0), Part { cards: vec![of(1, "Été à la plage", "Zoé"), of(2, "Rain", "Bo"), of(3, "", "")], total: 3, next: None });
        let mine =
            [Pin { uri: "spotify:playlist:dw".into(), name: "Discover Weekly".into(), cover: String::new() }, Pin { uri: "spotify:playlist:x2".into(), name: "Old name".into(), cover: String::new() }];
        assert_eq!(names(&l, &mine, ""), ["Titres likés", "Discover Weekly", "Été à la plage", "Rain", ""]);
        assert_eq!(names(&l, &mine, " PLAGE ete"), ["Été à la plage"]);
        assert_eq!((names(&l, &mine, "zoe"), names(&l, &mine, "likes")), (vec!["Été à la plage".to_string()], vec!["Titres likés".to_string()]));
        assert!(names(&l, &mine, "zzz").is_empty());
        assert!(l.has("spotify:playlist:x2") && !l.has("spotify:playlist:dw"));
    }
    #[test]
    fn the_keys_go_by_rows_and_stay_inside() {
        let mut l = full(10);
        assert_eq!((l.at(11, false), l.at(11, true), l.at(0, true)), (None, Some(0), None));
        let mut go = |g| {
            l.go(g, 11, false);
            l.at(11, false).unwrap()
        };
        assert_eq!([go(Go::By(3)), go(Go::By(3)), go(Go::By(1)), go(Go::By(-3)), go(Go::By(-3))], [0, 3, 4, 1, 1]);
        assert_eq!([go(Go::Last), go(Go::By(3)), go(Go::First)], [10, 10, 0]);
        l.go(Go::By(1), 0, true);
    }
}
