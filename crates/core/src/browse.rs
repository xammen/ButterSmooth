// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Looking around in Spotify: what was found, which page is open, how one gets back, and what is asked for when.
//! `music.rs` has the rest of the panel, `spotify.rs` what travels.
use crate::music::Load;
use crate::spotify::{Answer, Ask, Card, Content, Fault, Found, Hit, Kind, Only, Track, LIKED};
use crate::tube;

/// How long a page counts as new, in seconds. Until then it opens without a request.
const FRESH: i64 = 15 * 60;
/// How many pages are remembered, and how far the way back goes.
const PAGES: usize = 24;
/// How much of a page is fetched at most. The rest is a click away in Spotify.
pub const SONGS: u32 = 300;
pub const RECORDS: u32 = 60;
/// Nobody else has the liked songs in a place where all of them can be seen, so of those there may be more.
pub const LIKES: u32 = 1000;
/// How many of each sort stand under the best match.
const FEW: [(Only, usize); 4] = [(Only::Songs, 4), (Only::Albums, 4), (Only::Artists, 3), (Only::Playlists, 3)];
/// No list of things that were found has more.
const MOST: usize = 20;
const RECENT: usize = 6;

/// Results of one sort, in the order they are shown. The best match stands alone, under `Only::All`.
#[derive(Clone, Debug, PartialEq)]
pub struct Section<'a> {
    pub only: Only,
    pub hits: Vec<Hit<'a>>,
    /// There is more of it than stands here.
    pub cut: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub card: Card,
    pub content: Load<Content>,
    /// The next part. `Here` is never used: what came is in `content`.
    pub more: Load<()>,
    /// Whether it is in somebody's library, once that is known.
    pub saved: Option<bool>,
    /// Spotify did not say, so nothing is waited for.
    pub unsure: bool,
    at: i64,
}
impl Page {
    fn most(&self) -> u32 {
        match self.card.kind {
            Kind::Artist => RECORDS,
            Kind::Liked => LIKES,
            _ => SONGS,
        }
    }
    /// All that is fetched is here, but not all there is.
    pub fn cut(&self) -> bool {
        self.content.here().is_some_and(|c| c.next.is_some_and(|n| n >= self.most()))
    }
    /// Where the next part begins, if there is one to fetch.
    pub fn next(&self) -> Option<u32> {
        self.content.here()?.next.filter(|n| *n < self.most())
    }
    fn hits(&self) -> Vec<Hit<'_>> {
        let Some(c) = self.content.here() else { return vec![] };
        c.songs.iter().map(Hit::Song).chain(c.albums.iter().map(Hit::Card)).collect()
    }
    /// From this song on.
    pub fn play(&self, t: &Track) -> Ask {
        if self.card.uri == LIKED {
            return Ask::Mine { from: t.number.saturating_sub(1), song: Some(t.uri.clone()), luck: None };
        }
        // The songs on the page of an artist are in no list of their own there.
        if tube::ours(&self.card.uri) && self.card.kind == Kind::Artist {
            return Ask::play(t);
        }
        Ask::Play { context: self.card.uri.clone(), from: Some(t.uri.clone()) }
    }
}

/// A page on the way.
#[derive(Clone, Debug, PartialEq)]
struct Visit {
    uri: String,
    /// The one that is chosen there.
    at: Option<usize>,
    /// How far the list before it was scrolled.
    from: f32,
}

/// Where the choice goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    By(isize),
    First,
    Last,
}

#[derive(Clone, Debug, Default)]
pub struct Browse {
    pub found: Load<Found>,
    pub only: Only,
    /// Where the list on show begins when it comes.
    pub top: f32,
    /// Counts results: others begin at their top.
    pub turn: u32,
    /// Words that led somewhere, the last ones first. They are in memory only.
    pub recent: Vec<String>,
    /// Songs come in any order because somebody chose that here.
    pub mixed: bool,
    at: usize,
    searched: String,
    path: Vec<Visit>,
    pages: Vec<Page>,
}

impl Browse {
    /// The panel opens: the search is empty, but pages that came are still good.
    pub fn anew(&mut self) {
        (self.found, self.only, self.at, self.top) = (Load::No, Only::All, 0, 0.0);
        self.searched.clear();
        self.path.clear();
        // Whoever closes a panel does not wait any more, so what was on its way may never come.
        self.pages.retain(|p| p.content.here().is_some());
        for p in &mut self.pages {
            p.more = Load::No;
        }
    }

    // Searching.

    /// Something was typed; nothing is asked for a single letter.
    pub fn typed(&mut self, q: &str) -> Option<Ask> {
        let q = q.trim();
        if q.chars().count() < 2 {
            self.searched.clear();
            (self.found, self.at, self.top) = (Load::No, 0, 0.0);
            return None;
        }
        if q == self.searched && !matches!(self.found, Load::Failed(_) | Load::No) {
            return None;
        }
        self.searched = q.into();
        self.found.asked();
        Some(Ask::Search(q.into()))
    }
    pub fn again(&mut self) -> Option<Ask> {
        let q = std::mem::take(&mut self.searched);
        self.found = Load::No;
        self.typed(&q)
    }
    /// What was found belongs to what stands in the field.
    pub fn found_for(&self, q: &str) -> bool {
        self.searched == q.trim() && self.found.here().is_some()
    }
    pub fn show(&mut self, o: Only) {
        (self.only, self.at, self.top) = (o, 0, 0.0);
    }
    pub fn sections(&self) -> Vec<Section<'_>> {
        let Some(f) = self.found.here() else { return vec![] };
        let all = |o: Only| -> Vec<Hit<'_>> {
            match o {
                Only::Songs => f.songs.iter().map(Hit::Song).collect(),
                o => f.cards(o).iter().map(Hit::Card).collect(),
            }
        };
        if self.only != Only::All {
            let hits = all(self.only);
            return if hits.is_empty() { vec![] } else { vec![Section { only: self.only, hits, cut: false }] };
        }
        let best = f.best.as_ref().map(|b| b.hit());
        let mut out: Vec<Section> = best.into_iter().map(|b| Section { only: Only::All, hits: vec![b], cut: false }).collect();
        for (only, few) in FEW {
            let mut hits = all(only);
            hits.retain(|h| best.is_none_or(|b| b.uri() != h.uri()));
            let cut = hits.len() > few || f.more.contains(&only);
            hits.truncate(few);
            if !hits.is_empty() {
                out.push(Section { only, hits, cut });
            }
        }
        out
    }
    /// They used what they had searched for.
    pub fn used(&mut self) {
        let q = &self.searched;
        if q.is_empty() || !self.path.is_empty() || self.found.here().is_none() {
            return;
        }
        let (q, low) = (q.clone(), q.to_lowercase());
        self.recent.retain(|r| r.to_lowercase() != low);
        self.recent.insert(0, q);
        self.recent.truncate(RECENT);
    }

    // Pages.

    pub fn page(&self) -> Option<&Page> {
        let v = self.path.last()?;
        self.pages.iter().find(|p| p.card.uri == v.uri)
    }
    /// How many steps lead back.
    pub fn depth(&self) -> usize {
        self.path.len()
    }
    fn of(&mut self, uri: &str) -> Option<&mut Page> {
        self.pages.iter_mut().find(|p| p.card.uri == uri)
    }
    /// `from`: how far the list was scrolled that they come from.
    pub fn open(&mut self, card: Card, from: f32, now: i64) -> Vec<Ask> {
        if self.path.last().is_some_and(|v| v.uri == card.uri) {
            return vec![];
        }
        self.used();
        self.path.push(Visit { uri: card.uri.clone(), at: None, from });
        if self.path.len() > PAGES {
            self.path.remove(0);
        }
        self.top = 0.0;
        let known = self.of(&card.uri).is_some_and(|p| match p.content {
            Load::Here(_) => (0..FRESH).contains(&(now - p.at)),
            Load::Coming => true,
            _ => false,
        });
        if known {
            return vec![];
        }
        self.pages.retain(|p| p.card.uri != card.uri);
        if self.pages.len() >= PAGES {
            let path = &self.path;
            if let Some(i) = self.pages.iter().position(|p| path.iter().all(|v| v.uri != p.card.uri)) {
                self.pages.remove(i);
            }
        }
        let unsure = tube::ours(&card.uri);
        self.pages.push(Page { card, content: Load::Coming, at: now, unsure, ..Default::default() });
        self.fetch()
    }
    /// Everything the page on show needs.
    fn fetch(&self) -> Vec<Ask> {
        let Some(p) = self.page() else { return vec![] };
        let uri = p.card.uri.clone();
        match p.card.kind {
            _ if tube::ours(&uri) => vec![Ask::Page(uri)],
            // The name is known from the link. Only the picture may be missing.
            Kind::Artist => p.card.cover.is_none().then(|| Ask::Page(uri.clone())).into_iter().chain([Ask::More(uri, 0)]).collect(),
            Kind::Playlist | Kind::Liked => vec![Ask::Page(uri)],
            _ => vec![Ask::Page(uri.clone()), Ask::Liked(uri)],
        }
    }
    /// Back to where they came from; `false` if there is nothing before this.
    pub fn back(&mut self) -> bool {
        let Some(v) = self.path.pop() else { return false };
        self.top = v.from;
        true
    }
    /// Another tab: whatever was open on top of the old one is closed.
    pub fn leave(&mut self) {
        self.path.clear();
        self.top = 0.0;
    }
    /// Try the page once more, or the part that did not come.
    pub fn retry(&mut self) -> Vec<Ask> {
        let Some(uri) = self.path.last().map(|v| v.uri.clone()) else { return vec![] };
        let Some(p) = self.of(&uri) else { return vec![] };
        if p.content.here().is_some() {
            p.more = Load::No;
            return self.more().into_iter().collect();
        }
        p.content = Load::Coming;
        self.fetch()
    }
    /// The end of the list can be seen.
    pub fn more(&mut self) -> Option<Ask> {
        if let Some(uri) = self.path.last().map(|v| v.uri.clone()) {
            let p = self.of(&uri)?;
            let from = p.next().filter(|_| p.more == Load::No)?;
            p.more = Load::Coming;
            return Some(Ask::More(uri, from));
        }
        let Load::Here(f) = &mut self.found else { return None };
        let i = f.more.iter().position(|o| *o == self.only)?;
        f.more.remove(i);
        Some(Ask::Further(self.searched.clone(), self.only))
    }
    /// Whether there is more to ask for.
    pub fn goes_on(&self) -> bool {
        match (self.path.last(), self.found.here()) {
            (Some(_), _) => self.page().is_some_and(|p| p.more == Load::No && p.next().is_some()),
            (None, f) => f.is_some_and(|f| f.more.contains(&self.only)),
        }
    }

    // Choosing with the keyboard.

    /// All that can be chosen, from top to bottom.
    pub fn hits(&self) -> Vec<Hit<'_>> {
        match self.path.last() {
            Some(_) => self.page().map(Page::hits).unwrap_or_default(),
            None => self.sections().into_iter().flat_map(|s| s.hits).collect(),
        }
    }
    /// The place of the one that is chosen. On a page there is none to begin with.
    pub fn at(&self) -> Option<usize> {
        let n = self.hits().len();
        match self.path.last() {
            Some(v) => v.at.filter(|i| *i < n),
            None => (n > 0).then(|| self.at.min(n - 1)),
        }
    }
    pub fn chosen(&self) -> Option<Hit<'_>> {
        self.hits().get(self.at()?).copied()
    }
    pub fn go(&mut self, g: Go) {
        let Some(last) = self.hits().len().checked_sub(1) else { return };
        let to = match (g, self.at()) {
            (Go::First, _) | (Go::By(1..), None) => 0,
            (Go::Last, _) | (Go::By(_), None) => last,
            (Go::By(n), Some(i)) => i.saturating_add_signed(n).min(last),
        };
        match self.path.last_mut() {
            Some(v) => v.at = Some(to),
            None => self.at = to,
        }
    }
    /// What plays it. Nothing if it cannot be started from here.
    pub fn play(&self, h: Hit) -> Option<Ask> {
        match h {
            Hit::Song(t) if t.off.is_some() => None,
            Hit::Song(t) => Some(self.page().map_or_else(|| Ask::play(t), |p| p.play(t))),
            Hit::Card(c) => Some(Ask::Play { context: c.uri.clone(), from: None }),
        }
    }
    /// Play a page in any order. Spotify would begin with the first song all the same, so one is drawn.
    pub fn mix(&self, uri: &str, luck: u64) -> [Ask; 2] {
        if uri == LIKED {
            return [Ask::Shuffle(true), Ask::Mine { from: 0, song: None, luck: Some(luck) }];
        }
        let songs = self.pages.iter().find(|p| p.card.uri == uri).and_then(|p| p.content.here()).map_or(&[][..], |c| &c.songs);
        let good: Vec<&Track> = songs.iter().filter(|t| t.off.is_none()).collect();
        let from = (!good.is_empty()).then(|| good[(luck % good.len() as u64) as usize].uri.clone());
        [Ask::Shuffle(true), Ask::Play { context: uri.into(), from }]
    }

    // Answers.

    pub fn came(&mut self, a: &Ask, r: Answer) {
        match (a, r) {
            (Ask::Search(q), Answer::Found(f)) if *q == self.searched => {
                self.found = Load::Here(f);
                self.turn = self.turn.wrapping_add(1);
                self.at = 0;
                // Somebody may have opened a page meanwhile. Its way back leads to the top of the new ones.
                match self.path.first_mut() {
                    Some(v) => v.from = 0.0,
                    None => self.top = 0.0,
                }
            }
            (Ask::Further(q, o), Answer::Found(new)) if *q == self.searched => {
                let Load::Here(f) = &mut self.found else { return };
                match o {
                    Only::Songs => join(&mut f.songs, new.songs, |t| &t.uri),
                    Only::Albums => join(&mut f.albums, new.albums, |c| &c.uri),
                    Only::Artists => join(&mut f.artists, new.artists, |c| &c.uri),
                    Only::Playlists => join(&mut f.playlists, new.playlists, |c| &c.uri),
                    Only::All => {}
                }
            }
            (Ask::Page(u), Answer::Page(card, content)) => {
                let Some(p) = self.of(u) else { return };
                let cover = p.card.cover.take();
                let name = std::mem::take(&mut p.card.name);
                p.card = card;
                // The liked songs have no name but the one we give them.
                if p.card.name.is_empty() {
                    p.card.name = name;
                }
                // The same picture as in the list, which is here already.
                p.card.cover = cover.or(p.card.cover.take());
                if let Some(c) = content {
                    (p.content, p.more) = (Load::Here(c), Load::No);
                }
            }
            (Ask::More(u, from), Answer::More(new)) => {
                let Some(p) = self.of(u) else { return };
                match &mut p.content {
                    Load::Here(c) if c.next == Some(*from) => {
                        c.songs.extend(new.songs);
                        c.albums.extend(new.albums);
                        c.albums.sort_by_key(|c| c.kind == Kind::Single);
                        c.next = new.next;
                        p.more = Load::No;
                    }
                    // It has come already, or belongs to a page that was fetched anew since.
                    Load::Here(_) => {}
                    c if *from == 0 => *c = Load::Here(new),
                    _ => {}
                }
            }
            (Ask::Liked(u), Answer::Liked(on)) => self.saved(u, on),
            _ => {}
        }
    }
    /// A page is not what it was. It is asked for the next time, unless somebody is looking at it.
    pub fn stale(&mut self, uri: &str) {
        self.pages.retain(|p| p.card.uri != uri || self.path.iter().any(|v| v.uri == uri));
    }
    pub fn saved(&mut self, uri: &str, on: bool) {
        if let Some(p) = self.of(uri) {
            (p.saved, p.unsure) = (Some(on), false);
        }
    }
    pub fn failed(&mut self, a: &Ask, f: Fault) {
        match a {
            Ask::Search(q) if *q == self.searched => self.found = Load::Failed(f),
            Ask::Page(u) => {
                let Some(p) = self.of(u).filter(|p| p.content == Load::Coming && (p.card.kind != Kind::Artist || tube::ours(u))) else { return };
                p.content = match f {
                    // Some of Spotify's own it does not even want to know about here. They play all the same.
                    Fault::Refused | Fault::Gone if p.card.kind == Kind::Playlist && !tube::ours(u) => Load::Here(Content { closed: true, ..Default::default() }),
                    f => Load::Failed(f),
                };
            }
            Ask::More(u, from) => {
                let Some(p) = self.of(u) else { return };
                match &p.content {
                    Load::Here(c) if c.next == Some(*from) => p.more = Load::Failed(f),
                    Load::Coming if *from == 0 => p.content = Load::Failed(f),
                    _ => {}
                }
            }
            Ask::Liked(u) => {
                if let Some(p) = self.of(u) {
                    p.unsure = p.saved.is_none();
                }
            }
            _ => {}
        }
    }
}

/// Spotify counts anew for every request, so something may come twice.
fn join<T>(all: &mut Vec<T>, new: Vec<T>, uri: impl Fn(&T) -> &String) {
    for t in new {
        if all.len() < MOST && all.iter().all(|x| uri(x) != uri(&t)) {
            all.push(t);
        }
    }
}

/// Whether a song in a list can be put into the queue. Whole albums cannot: Spotify takes one song at a time.
pub fn queues(h: Hit) -> Option<Ask> {
    match h {
        Hit::Song(t) if t.off.is_none() => Some(Ask::Enqueue(t.uri.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spotify::{Off, Thing};

    fn song(n: u32) -> Track {
        Track { uri: format!("spotify:track:t{n}"), title: format!("Song {n}"), album: Some("spotify:album:a1".into()), ..Default::default() }
    }
    fn card(kind: &str, n: u32) -> Card {
        Card::of(&format!("spotify:{kind}:{kind}{n}"), &format!("{kind} {n}"), None).unwrap()
    }
    fn many(kind: &str, r: std::ops::Range<u32>) -> Vec<Card> {
        r.map(|n| card(kind, n)).collect()
    }
    fn found() -> Found {
        Found {
            best: Some(Thing::Card(card("album", 2))),
            songs: (0..10).map(song).collect(),
            albums: many("album", 0..10),
            artists: many("artist", 0..2),
            playlists: vec![],
            more: vec![Only::Albums],
        }
    }
    fn searched() -> Browse {
        let mut b = Browse::default();
        let a = b.typed("night").unwrap();
        b.came(&a, Answer::Found(found()));
        b
    }
    fn part(r: std::ops::Range<u32>, total: u32) -> Content {
        Content { next: (r.end < total).then_some(r.end), songs: r.map(song).collect(), total, ..Default::default() }
    }
    fn uris(b: &Browse) -> Vec<String> {
        b.hits().iter().map(|h| h.uri().rsplit(':').next().unwrap().to_string()).collect()
    }

    #[test]
    fn the_best_match_comes_first_and_only_once() {
        let b = searched();
        let s = b.sections();
        assert_eq!(s.iter().map(|s| (s.only, s.hits.len(), s.cut)).collect::<Vec<_>>(), [(Only::All, 1, false), (Only::Songs, 4, true), (Only::Albums, 4, true), (Only::Artists, 2, false)]);
        assert_eq!(uris(&b), ["album2", "t0", "t1", "t2", "t3", "album0", "album1", "album3", "album4", "artist0", "artist1"]);
        assert!(matches!(b.chosen(), Some(Hit::Card(c)) if c.name == "album 2"));
        // Without one, the first song is.
        let mut b = Browse::default();
        let a = b.typed("night").unwrap();
        b.came(&a, Answer::Found(Found { best: None, ..found() }));
        assert_eq!(b.chosen().unwrap().uri(), "spotify:track:t0");
    }
    #[test]
    fn one_sort_shows_all_of_it_and_goes_on_once() {
        let mut b = searched();
        assert!(!b.goes_on() && b.more().is_none(), "not under everything");
        b.show(Only::Albums);
        assert_eq!(b.hits().len(), 10);
        assert!(b.goes_on());
        let a = b.more().unwrap();
        assert_eq!(a, Ask::Further("night".into(), Only::Albums));
        assert!(b.more().is_none() && !b.goes_on());
        b.came(&a, Answer::Found(Found { albums: many("album", 8..40), ..Default::default() }));
        assert_eq!(b.hits().len(), MOST, "nothing twice, and no more than allowed");
        b.show(Only::Playlists);
        assert!(b.sections().is_empty() && b.chosen().is_none());
        b.go(Go::By(1));
        assert_eq!(b.at(), None);
    }
    #[test]
    fn only_the_last_words_are_searched_for() {
        let mut b = Browse::default();
        assert!(b.typed("a").is_none());
        let one = b.typed("ab ").unwrap();
        assert_eq!(one, Ask::Search("ab".into()));
        assert!(b.typed("ab").is_none(), "it is on its way");
        let two = b.typed("abc").unwrap();
        b.came(&one, Answer::Found(found()));
        assert!(!b.found_for("abc"));
        b.came(&two, Answer::Found(found()));
        assert!(b.found_for("abc ") && !b.found_for("abcd"));
        // Late news about the words before changes nothing either.
        b.failed(&one, Fault::Offline);
        b.came(&Ask::Further("ab".into(), Only::Songs), Answer::Found(Found { songs: vec![song(99)], ..Default::default() }));
        assert_eq!(b.found, Load::Here(found()));
        b.typed("");
        assert_eq!(b.found, Load::No);
        let three = b.typed("abd").unwrap();
        b.failed(&three, Fault::Server);
        assert_eq!(b.found, Load::Failed(Fault::Server));
        assert_eq!(b.again(), Some(three));
    }
    #[test]
    fn the_way_back_leads_to_the_same_place() {
        let mut b = searched();
        b.go(Go::By(6));
        assert_eq!(b.chosen().unwrap().uri(), "spotify:album:album1");
        let asks = b.open(card("album", 1), 140.0, 0);
        assert_eq!(asks, [Ask::Page("spotify:album:album1".into()), Ask::Liked("spotify:album:album1".into())]);
        assert_eq!((b.depth(), b.top, b.at(), b.hits().len()), (1, 0.0, None, 0));
        assert!(b.open(card("album", 1), 0.0, 0).is_empty(), "it is open");
        b.came(&asks[0], Answer::Page(card("album", 1), Some(part(0..3, 3))));
        b.go(Go::By(1));
        b.go(Go::By(1));
        // On to the artist, and to an album there.
        assert_eq!(b.open(card("artist", 0), 20.0, 0), [Ask::Page("spotify:artist:artist0".into()), Ask::More("spotify:artist:artist0".into(), 0)]);
        assert!(b.back());
        assert_eq!((b.top, b.at(), b.page().unwrap().card.name.as_str()), (20.0, Some(1), "album 1"));
        assert!(b.back() && b.found_for("night"));
        assert_eq!((b.top, b.chosen().unwrap().uri()), (140.0, "spotify:album:album1"));
        assert!(!b.back());
        // Known by now, for a while.
        assert!(b.open(card("album", 1), 0.0, 10).is_empty() && b.hits().len() == 3);
        b.leave();
        assert!(b.page().is_none());
        assert_eq!(b.open(card("album", 1), 0.0, FRESH).len(), 2);
    }
    #[test]
    fn a_known_picture_saves_a_request() {
        let mut b = Browse::default();
        let c = Card { cover: Some("https://i.scdn.co/a".into()), ..card("artist", 1) };
        assert_eq!(b.open(c, 0.0, 0), [Ask::More("spotify:artist:artist1".into(), 0)]);
        b.came(&Ask::More("spotify:artist:artist1".into(), 0), Answer::More(Content { albums: many("album", 0..10), total: 90, next: Some(10), ..Default::default() }));
        assert!(matches!(b.play(b.hits()[0]), Some(Ask::Play { from: None, .. })));
        // Its albums end where it has been enough.
        let mut n = 1;
        while let Some(Ask::More(u, from)) = b.more() {
            b.came(&Ask::More(u, from), Answer::More(Content { albums: many("album", from..from + 10), total: 90, next: Some(from + 10), ..Default::default() }));
            n += 1;
        }
        assert_eq!((n, b.hits().len(), b.page().unwrap().cut()), (6, 60, true));
    }
    #[test]
    fn a_long_list_comes_in_parts() {
        let mut b = Browse::default();
        let u = "spotify:playlist:playlist1".to_string();
        assert_eq!(b.open(card("playlist", 1), 0.0, 0), [Ask::Page(u.clone())]);
        assert!(b.more().is_none(), "nothing is known yet");
        b.came(&Ask::Page(u.clone()), Answer::Page(card("playlist", 1), Some(part(0..100, 1000))));
        let a = b.more().unwrap();
        assert_eq!(a, Ask::More(u.clone(), 100));
        assert!(b.more().is_none(), "one at a time");
        b.failed(&a, Fault::Busy(3));
        assert!(b.more().is_none() && !b.goes_on(), "not again by itself");
        assert_eq!(b.retry(), std::slice::from_ref(&a));
        b.came(&a, Answer::More(part(100..150, 1000)));
        b.came(&a, Answer::More(part(100..150, 1000)));
        assert_eq!(b.hits().len(), 150, "the same answer twice");
        while let Some(Ask::More(u, from)) = b.more() {
            b.came(&Ask::More(u, from), Answer::More(part(from..from + 50, 1000)));
        }
        assert!(b.hits().len() == SONGS as usize && b.page().unwrap().cut());
        assert!(matches!(b.play(Hit::Song(&song(7))), Some(Ask::Play { context, from: Some(t) }) if context == u && t.ends_with("t7")));
    }
    #[test]
    fn what_cannot_be_read_can_still_be_played() {
        let mut b = Browse::default();
        for f in [Fault::Refused, Fault::Gone] {
            b.anew();
            b.pages.clear();
            let asks = b.open(card("playlist", 1), 0.0, 0);
            b.failed(&asks[0], f);
            assert!(b.page().unwrap().content.here().is_some_and(|c| c.closed));
        }
        // An album that is gone is gone.
        let asks = b.open(card("album", 1), 0.0, 0);
        b.failed(&asks[0], Fault::Gone);
        assert_eq!(b.page().unwrap().content, Load::Failed(Fault::Gone));
        assert_eq!(b.retry(), asks);
        assert_eq!(b.page().unwrap().content, Load::Coming);
        // Without its picture an artist is still there.
        b.open(card("artist", 1), 0.0, 0);
        b.failed(&Ask::Page("spotify:artist:artist1".into()), Fault::Server);
        assert_eq!(b.page().unwrap().content, Load::Coming);
        b.failed(&Ask::More("spotify:artist:artist1".into(), 0), Fault::Server);
        assert_eq!(b.page().unwrap().content, Load::Failed(Fault::Server));
    }
    #[test]
    fn songs_that_do_not_start_are_left_alone() {
        let b = Browse::default();
        let mut t = song(1);
        assert!(b.play(Hit::Song(&t)).is_some() && queues(Hit::Song(&t)).is_some());
        t.off = Some(Off::Local);
        assert!(b.play(Hit::Song(&t)).is_none() && queues(Hit::Song(&t)).is_none());
        assert_eq!(queues(Hit::Card(&card("album", 1))), None);
        // Nor does chance pick one.
        let mut b = Browse::default();
        let u = "spotify:album:album1";
        b.open(card("album", 1), 0.0, 0);
        assert_eq!(b.mix(u, 5)[1], Ask::Play { context: u.into(), from: None });
        let songs = vec![Track { off: Some(Off::Unavailable), ..song(0) }, song(1), song(2)];
        b.came(&Ask::Page(u.into()), Answer::Page(card("album", 1), Some(Content { songs, total: 3, ..Default::default() })));
        for luck in [0, 1, 2, u64::MAX] {
            assert!(matches!(&b.mix(u, luck), [Ask::Shuffle(true), Ask::Play { from: Some(t), .. }] if !t.ends_with("t0")));
        }
    }
    #[test]
    fn a_closed_panel_leaves_nothing_hanging() {
        let mut b = searched();
        b.open(card("album", 1), 0.0, 0);
        b.anew();
        assert_eq!((b.depth(), &b.found, b.pages.len()), (0, &Load::No, 0));
        assert_eq!(b.open(card("album", 1), 0.0, 0).len(), 2, "asked for again");
        b.came(&Ask::Page("spotify:album:gone".into()), Answer::Page(card("album", 9), None));
        b.came(&Ask::More("spotify:album:album1".into(), 50), Answer::More(part(50..60, 60)));
        assert_eq!(b.page().unwrap().content, Load::Coming, "a part without its beginning");
    }
    #[test]
    fn few_pages_and_few_words_are_remembered() {
        let mut b = searched();
        for n in 0..100 {
            b.open(card("album", n), 0.0, 0);
            assert!(b.page().is_some());
        }
        assert!(b.pages.len() <= PAGES + 1 && b.depth() == PAGES);
        let mut b = Browse::default();
        for q in ["one", "two", "One", "three", "four", "five", "six", "seven"] {
            let a = b.typed(q).unwrap();
            b.used();
            b.came(&a, Answer::Found(found()));
            b.used();
        }
        assert_eq!(b.recent, ["seven", "six", "five", "four", "three", "One"]);
        b.anew();
        b.used();
        assert_eq!(b.recent.len(), RECENT);
    }
    #[test]
    fn the_keys_stop_at_both_ends() {
        let mut b = searched();
        b.go(Go::By(-1));
        assert_eq!(b.at(), Some(0));
        b.go(Go::Last);
        b.go(Go::By(5));
        assert_eq!(b.at(), Some(10));
        b.go(Go::By(isize::MIN));
        assert_eq!(b.at(), Some(0));
        b.open(card("album", 1), 0.0, 0);
        b.came(&Ask::Page("spotify:album:album1".into()), Answer::Page(card("album", 1), Some(part(0..3, 3))));
        b.go(Go::By(-1));
        assert_eq!(b.at(), Some(2));
        b.go(Go::First);
        assert_eq!(b.at(), Some(0));
    }
}
