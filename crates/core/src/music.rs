// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The music panel: how somebody connects Spotify step by step, and what is asked of it, when and how often.
//! `Ahead` is the same for the covers of the next songs in the bar. What travels is in `spotify.rs`, the words are in the shell.
use crate::browse::Browse;
use crate::library::{Library, Shelf};
use crate::spotify::{Answer, Ask, Card, Fault, Queue, Track, LIKED};
use crate::tube;

/// The steps, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// What it does, and what ButterSmooth gets to see.
    About,
    Dashboard,
    Create,
    ClientId,
    Allow,
}
impl Step {
    pub const ALL: [Step; 5] = [Step::About, Step::Dashboard, Step::Create, Step::ClientId, Step::Allow];
}
pub const DASHBOARD: &str = "https://developer.spotify.com/dashboard";
/// Where somebody takes back what they allowed.
pub const APPS: &str = "https://www.spotify.com/account/apps/";
/// What Spotify says about creating an app.
pub const HELP: &str = "https://developer.spotify.com/documentation/web-api/concepts/apps";

/// Whether a player is Spotify: installed from its website, or from the Store.
pub fn is_spotify(app: &str) -> bool {
    let app = app.to_ascii_lowercase();
    matches!(app.rsplit('\\').next(), Some("spotify" | "spotify.exe")) || app.starts_with("spotifyab.spotifymusic_")
}

/// What stands in the way of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// What was pasted is no Client ID.
    NotAnId,
    /// Spotify does not know it.
    Client,
    Denied,
    /// Nothing came back. With a wrong address in the app Spotify says so in the browser, and only there.
    TimedOut,
    /// Not everything was allowed.
    NotEnough,
    /// It was good for six months, or somebody took it back.
    Expired,
    Offline,
    Spotify,
    /// Another program holds every door on this computer.
    Listen,
    NotSaved,
}
impl Trouble {
    pub const ALL: [Trouble; 10] = [Self::NotAnId, Self::Client, Self::Denied, Self::TimedOut, Self::NotEnough, Self::Expired, Self::Offline, Self::Spotify, Self::Listen, Self::NotSaved];
    /// The step where it is put right.
    pub fn step(self) -> Step {
        match self {
            Self::NotAnId | Self::Client => Step::ClientId,
            Self::TimedOut => Step::Create,
            _ => Step::Allow,
        }
    }
    /// It may work the next time without changing anything.
    pub fn again(self) -> bool {
        !matches!(self, Self::NotAnId | Self::Client)
    }
}

/// Where somebody has got to. It outlasts the panel, which closes when a page opens in the browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guide {
    pub step: Step,
    pub opened: bool,
    /// Something wrong in the field of this step.
    pub trouble: Option<Trouble>,
    /// The value copied last, so that it can say so.
    pub copied: Option<&'static str>,
}
impl Guide {
    pub fn at(step: Step) -> Guide {
        Guide { step, opened: false, trouble: None, copied: None }
    }
    /// Counted from one.
    pub fn place(&self) -> usize {
        Step::ALL.iter().position(|s| *s == self.step).map_or(1, |i| i + 1)
    }
    pub fn back(&self) -> Option<Step> {
        self.place().checked_sub(2).map(|i| Step::ALL[i])
    }
    pub fn next(&self) -> Option<Step> {
        Step::ALL.get(self.place()).copied()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Out,
    /// The browser is open.
    Waiting,
    On,
    Stopped(Trouble),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Next,
    Playlists,
    Search,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Load<T> {
    #[default]
    No,
    Coming,
    Here(T),
    Failed(Fault),
}
impl<T> Load<T> {
    pub fn here(&self) -> Option<&T> {
        match self {
            Self::Here(t) => Some(t),
            _ => None,
        }
    }
    /// It was asked for. What is there stays until something newer is.
    pub(crate) fn asked(&mut self) {
        if self.here().is_none() {
            *self = Self::Coming;
        }
    }
}

/// What there is to say about the last thing somebody did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Liked,
    Unliked,
    Queued,
    /// An album, in the library or out of it.
    Saved,
    Unsaved,
    /// They wanted to queue a whole album.
    OneByOne,
    /// What they clicked was not in the queue any more.
    Moved,
    /// A playlist, by its link.
    Added,
    /// What they copied is no link to a playlist.
    NoLink,
    /// Nobody has liked anything yet.
    NoSongs,
    /// The extension in the browser is a new one.
    Renewed,
    Fault(Fault),
}

/// What to do next: ask this, and look at the queue again in so many milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Next {
    pub asks: Vec<Ask>,
    pub later: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Music {
    /// This is about YouTube Music, which our extension in the browser asks. Everything else is the same.
    pub tube: bool,
    pub link: Link,
    pub guide: Option<Guide>,
    pub tab: Tab,
    pub queue: Load<Queue>,
    /// The liked songs, playlists and albums.
    pub lists: Library,
    /// The search, and the pages of albums, artists and playlists.
    pub browse: Browse,
    /// Whether a song is liked, by its address.
    pub liked: Option<(String, bool)>,
    /// What was clicked and is on its way.
    pub going: Option<String>,
    pub word: Option<Word>,
    /// The queue belongs to the song that plays.
    pub settled: bool,
    /// Nothing more is asked about the song, so whether it is liked will not be known.
    heartless: bool,
    /// When somebody asked last what plays, for the playlists.
    looked: i64,
    /// The same for the names of the playlists that were added.
    renewed: Option<i64>,
    /// The link that is being added.
    pub adding: Option<String>,
    /// What a playlist outside of the library is called, and whether it is to be added. Whoever takes it keeps it.
    pub named: Option<(Card, bool)>,
    /// Whether playlists made with others were allowed, once Spotify has said so.
    pub shared: Option<bool>,
    /// How often the queue was asked for since the last song or click.
    tries: u32,
    /// What the bar shows of the queue.
    pub ahead: Ahead,
    /// The playlist or album that plays, as far as anybody knows.
    pub place: Option<String>,
    /// A playlist that could not be played, because Spotify does not have it any more.
    pub gone: Vec<String>,
}

/// The next songs, as the bar shows them. It asks once for each song, and only while somebody can see them.
#[derive(Clone, Debug, Default)]
pub struct Ahead {
    /// What plays on this computer, if Spotify plays it: title and artist.
    song: Option<(String, String)>,
    /// The same song as Spotify knows it, and those that played before it, the last one at the end.
    now: Option<Track>,
    past: Vec<Track>,
    /// What comes after it. Empty when that is not known for sure.
    pub next: Vec<Track>,
    /// Something else plays, and what came after the last song has nothing to do with it. The bar goes on showing this
    /// until it knows better, but nothing in it can be clicked.
    old: Vec<Track>,
    /// There was something to show the last time anybody knew.
    open: bool,
    /// Somebody asked for the song before.
    back: bool,
    /// Nobody has asked about this song yet.
    due: bool,
    /// The same for the playlist it is from.
    lost: bool,
    /// The bar waits for an answer.
    asked: bool,
    /// Another song than at the last look at the clock.
    moved: bool,
    /// Address and title of the song Spotify was sent to. The player on this computer hears of it a little later.
    landing: Option<(String, String)>,
    /// This account may not, so there is no use in asking with every song.
    refused: bool,
}
impl Ahead {
    fn anew(&mut self) {
        (self.due, self.lost, self.asked, self.moved) = (true, true, false, true);
    }
    /// An answer about the queue, whoever asked for it.
    fn came(&mut self, q: &Queue) {
        (self.asked, self.refused) = (false, false);
        self.next.clear();
        self.old.clear();
        self.open = false;
        let Some(title) = self.landing.as_ref().map(|l| &l.1).or(self.song.as_ref().map(|s| &s.0)) else { return };
        if q.now.as_ref().is_some_and(|t| t.title == *title) {
            (self.next, self.now) = (q.next.clone(), q.now.clone());
            self.due = false;
        } else if let Some(i) = q.next.iter().position(|t| t.title == *title) {
            // Spotify is a song behind. An answer from before this song leaves the question open.
            (self.next, self.now) = (q.next[i + 1..].to_vec(), Some(q.next[i].clone()));
        } else {
            self.landing = None;
        }
        self.open = !self.next.is_empty();
    }
    fn failed(&mut self, f: Fault) {
        (self.asked, self.landing, self.open) = (false, None, false);
        self.refused |= matches!(f, Fault::Premium | Fault::Refused);
        self.next.clear();
        self.old.clear();
    }
    /// Spotify has gone to a song that was waiting. All stays as it is until it is heard.
    fn landed(&mut self, uri: &str) {
        self.landing = self.next.iter().find(|t| t.uri == uri).map(|t| (t.uri.clone(), t.title.clone()));
        self.anew();
    }
    /// The song that waits there plays now, and those before it have been.
    fn on(&mut self, i: usize) {
        self.past.extend(self.now.take());
        self.past.extend(self.next.drain(..i));
        self.now = Some(self.next.remove(0));
        // Nobody goes back further than that.
        let far = self.past.len().saturating_sub(PAST);
        self.past.drain(..far);
    }
    fn hear(&mut self, title: &str) {
        let back = std::mem::take(&mut self.back);
        if self.now.as_ref().is_some_and(|n| n.title == title) {
            return;
        }
        let on = self.next.iter().position(|t| t.title == title);
        let before = self.past.last().is_some_and(|t| t.title == title);
        match on {
            Some(i) if !(before && (back || i > 0)) => self.on(i),
            _ if before && self.now.is_some() => {
                self.next.splice(..0, self.now.take());
                self.now = self.past.pop();
            }
            _ => {
                self.past.clear();
                self.now = None;
                let next = std::mem::take(&mut self.next);
                if !next.is_empty() {
                    self.old = next;
                }
            }
        }
    }
    /// The cover of the song that plays, as far as Spotify has told.
    pub fn cover(&self) -> Option<&str> {
        self.now.as_ref()?.cover.as_deref()
    }
    /// Those that will soon be needed: of the song that plays, of the next ones, and of those after them.
    pub fn covers(&self) -> impl Iterator<Item = &str> {
        self.now.iter().chain(self.next.iter().take(2 * crate::train::SLOTS)).filter_map(|t| t.cover.as_deref())
    }
    /// Is this picture, whatever stands before its address, one of them?
    pub fn shows(&self, key: &str) -> bool {
        self.covers().any(|c| key.ends_with(c))
    }
    /// What the bar shows, and whether it can be clicked. `None`: there is nothing to show, and no place for it either.
    pub fn shown(&self) -> Option<(&[Track], bool)> {
        self.open.then(|| if self.next.is_empty() { (&self.old[..], false) } else { (&self.next[..], self.landing.is_none()) })
    }
}
/// How many songs back are remembered.
const PAST: usize = 20;

/// What to do with the clock that runs before the bar asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    Stop,
    /// Let it run, or start it.
    Run,
    /// Start it from the beginning: whoever skips through songs causes one request, not ten.
    Again,
}

/// How long it is remembered which playlist plays, and what the added ones are called. Their pictures change with the
/// week, or the day.
const LOOK: i64 = 60;
const RENEW: i64 = 12 * 3600;
/// So many of them are asked for at once.
const NAMES: usize = 30;
/// Spotify needs a moment until its answers know about a new song.
pub const SETTLE: u64 = 900;
/// How often a look is repeated by itself, and for how long it may wait. After that somebody has to ask.
const TRIES: u32 = 3;
const PATIENCE: u64 = 30;

impl Music {
    pub fn new(link: Link) -> Music {
        Music { link, ..Default::default() }
    }
    /// The same for YouTube Music, before anybody has said anything.
    pub fn web() -> Music {
        Music { tube: true, ..Default::default() }
    }
    fn ask(&mut self, a: Ask) -> Vec<Ask> {
        if self.link != Link::On {
            return vec![];
        }
        if a == Ask::Queue {
            self.queue.asked();
        }
        vec![a]
    }
    /// What Spotify plays on this computer now: title and artist. `None` if nothing, or if another player does.
    pub fn plays(&mut self, song: Option<(&str, &str)>) {
        let song = song.filter(|_| self.link == Link::On);
        let a = &mut self.ahead;
        if a.song.as_ref().map(|s| (s.0.as_str(), s.1.as_str())) == song {
            return;
        }
        let Some((title, artist)) = song else {
            *a = Ahead { refused: a.refused, ..Default::default() };
            return;
        };
        a.song = Some((title.into(), artist.into()));
        // On the way to a song the ones in between can be heard for a moment.
        if a.landing.as_ref().is_none_or(|l| l.1 == title) {
            a.landing = None;
            a.hear(title);
        }
        a.anew();
    }
    /// The song with this title is only heard on the way to the one that was clicked.
    pub fn passing(&self, title: &str) -> bool {
        let a = &self.ahead;
        let to = self.going.as_ref().or(a.landing.as_ref().map(|l| &l.0));
        let Some(i) = to.and_then(|u| a.next.iter().position(|t| t.uri == *u)) else { return false };
        a.next[i].title != title && a.next[..i].iter().any(|t| t.title == title)
    }
    /// The button for the song before was pressed. It may also be the next one, in a playlist that repeats.
    pub fn back(&mut self) {
        self.ahead.back = true;
    }
    /// What the ring goes around: it was clicked, and it is not heard yet.
    pub fn on_its_way(&self) -> Option<&str> {
        self.going.as_deref().or(self.ahead.landing.as_ref().map(|l| l.0.as_str()))
    }
    /// `wanted`: the covers in the bar can be seen, the music is not paused, and nobody else is asking already.
    /// `pins`: they are playlists. Then nobody needs to know the next songs, only which of them plays.
    pub fn clock(&mut self, wanted: bool, pins: bool) -> Clock {
        let moved = std::mem::take(&mut self.ahead.moved);
        let due = if pins { self.ahead.lost } else { self.ahead.due };
        match self.link == Link::On && wanted && due && !self.ahead.refused {
            false => Clock::Stop,
            true if moved => Clock::Again,
            true => Clock::Run,
        }
    }
    /// The clock has run out.
    pub fn look_ahead(&mut self, pins: bool) -> Vec<Ask> {
        if !std::mem::take(if pins { &mut self.ahead.lost } else { &mut self.ahead.due }) || self.link != Link::On {
            return vec![];
        }
        self.ahead.asked = true;
        self.ask(if pins { Ask::Place } else { Ask::Queue })
    }
    /// The bar still waits for the queue, so a panel that closes must not call that off.
    pub fn awaited(&self) -> bool {
        self.ahead.asked
    }
    /// The panel opens. One look at the queue; whether the song is liked follows from it.
    pub fn open(&mut self, now: i64) -> Vec<Ask> {
        (self.word, self.settled, self.tries, self.adding) = (None, false, 0, None);
        self.heartless = false;
        self.browse.anew();
        self.lists.anew();
        let mut asks = self.ask(Ask::Queue);
        asks.extend(self.lists_due(now));
        asks
    }
    fn lists_due(&mut self, now: i64) -> Vec<Ask> {
        if self.tab != Tab::Playlists || self.link != Link::On {
            return vec![];
        }
        let mut asks: Vec<Ask> = self.lists.due(now).into_iter().collect();
        if self.lists.shelf == Shelf::Playlists && !(0..LOOK).contains(&(now - self.looked)) {
            self.looked = now;
            asks.push(Ask::Place);
        }
        asks
    }
    /// The playlists can be seen: what those are called now that are not in the library. Now and then is enough.
    pub fn renew<'a>(&mut self, now: i64, added: impl Iterator<Item = &'a str>) -> Vec<Ask> {
        if self.tab != Tab::Playlists || self.link != Link::On || self.renewed.is_some_and(|t| (0..RENEW).contains(&(now - t))) {
            return vec![];
        }
        self.renewed = Some(now);
        added.take(NAMES).map(|u| Ask::Named(u.into())).collect()
    }
    /// Playlists or albums.
    pub fn shelf(&mut self, s: Shelf, now: i64) -> Vec<Ask> {
        (self.lists.shelf, self.word) = (s, None);
        self.lists.begin();
        self.lists_due(now)
    }
    /// Somebody wants to have this playlist among theirs. Its name is asked for first.
    pub fn add(&mut self, uri: &str) -> Vec<Ask> {
        self.word = None;
        if self.adding.is_some() || self.link != Link::On {
            return vec![];
        }
        self.adding = Some(uri.into());
        self.ask(Ask::Named(uri.into()))
    }
    /// The playlist that plays, if it is not among theirs and all of those are known.
    pub fn stranger(&self, added: impl Fn(&str) -> bool) -> Option<&str> {
        let u = self.place.as_deref().filter(|u| u.starts_with("spotify:playlist:"))?;
        (self.lists.shelf == Shelf::Playlists && self.lists.rack().whole() && !self.lists.has(u) && !added(u)).then_some(u)
    }
    pub fn turn(&mut self, to: Tab, now: i64) -> Vec<Ask> {
        self.tab = to;
        self.browse.leave();
        self.lists_due(now)
    }
    /// Another song plays. What we know about the queue is about the one before.
    pub fn song(&mut self) {
        (self.settled, self.tries, self.heartless) = (false, 0, false);
    }
    pub fn look(&mut self) -> Vec<Ask> {
        self.ask(Ask::Queue)
    }
    pub fn typed(&mut self, q: &str) -> Vec<Ask> {
        self.if_on(|b| b.typed(q).into_iter().collect())
    }
    fn if_on(&mut self, f: impl FnOnce(&mut Browse) -> Vec<Ask>) -> Vec<Ask> {
        if self.link == Link::On {
            f(&mut self.browse)
        } else {
            vec![]
        }
    }
    /// Open an album, an artist or a playlist on top of what is there.
    pub fn show(&mut self, c: Card, from: f32, now: i64) -> Vec<Ask> {
        self.word = None;
        self.if_on(|b| b.open(c, from, now))
    }
    /// The end of a list can be seen.
    pub fn more(&mut self) -> Vec<Ask> {
        if self.tab == Tab::Playlists && self.browse.depth() == 0 && self.link == Link::On {
            return self.lists.more().into_iter().collect();
        }
        self.if_on(|b| b.more().into_iter().collect())
    }
    /// Play a page in any order.
    pub fn mix(&mut self, uri: &str, luck: u64) -> Vec<Ask> {
        if tube::ours(uri) {
            return self.click(Ask::Mix(uri.into()));
        }
        let [mix, play] = self.browse.mix(uri, luck);
        // The order is about to be another one anyway.
        let was = std::mem::take(&mut self.browse.mixed);
        let play = self.click(play);
        if play.is_empty() {
            self.browse.mixed = was;
            return play;
        }
        std::iter::once(mix).chain(play).collect()
    }
    /// Somebody wants to try the list on show once more.
    pub fn retry(&mut self, now: i64) -> Vec<Ask> {
        (self.word, self.tries) = (None, 0);
        if self.browse.depth() > 0 {
            return self.if_on(Browse::retry);
        }
        match self.tab {
            Tab::Next => self.look(),
            Tab::Playlists if self.link == Link::On => self.lists.again(now).into_iter().collect(),
            Tab::Playlists => vec![],
            Tab::Search => self.if_on(|b| b.again().into_iter().collect()),
        }
    }
    /// Something was clicked. While music is on its way a second click would only start more of it.
    pub fn click(&mut self, a: Ask) -> Vec<Ask> {
        self.word = None;
        // The liked songs are the one list Spotify does not start by its address.
        let a = match a {
            Ask::Play { context, from: song } if context == LIKED => Ask::Mine { from: 0, song, luck: None },
            a => a,
        };
        let mine = LIKED.to_string();
        match &a {
            Ask::Jump(..) | Ask::One(_) | Ask::Play { .. } | Ask::Mine { .. } | Ask::Mix(_) => {
                let u = match &a {
                    Ask::Jump(u, _) | Ask::One(u) | Ask::Mix(u) | Ask::Play { context: u, from: None } | Ask::Play { from: Some(u), .. } | Ask::Mine { song: Some(u), .. } => u,
                    _ => &mine,
                };
                if self.going.is_some() || self.link != Link::On {
                    return vec![];
                }
                self.going = Some(u.clone());
                if self.tab == Tab::Search && !matches!(a, Ask::Jump(..)) {
                    self.browse.used();
                }
                // What ButterSmooth has mixed up it puts in order again. Whoever did that in Spotify wants it so.
                if self.browse.mixed && !matches!(a, Ask::Jump(..)) {
                    return vec![Ask::Shuffle(false), a];
                }
            }
            Ask::Enqueue(_) if self.tab == Tab::Search => self.browse.used(),
            // It shows at once, and goes back if Spotify says no.
            Ask::Like(u, on) => self.likes(u, *on),
            _ => {}
        }
        self.ask(a)
    }
    fn likes(&mut self, uri: &str, on: bool) {
        self.browse.saved(uri, on);
        // Another song in a list says nothing about the one that plays.
        if self.now().is_some_and(|t| t.uri == uri) {
            self.liked = Some((uri.into(), on));
        }
    }
    /// The song that plays, as Spotify knows it.
    pub fn now(&self) -> Option<&Track> {
        self.queue.here()?.now.as_ref()
    }
    /// Whether the song that plays is liked, once that is known for sure.
    pub fn heart(&self) -> Option<(&Track, bool)> {
        let t = self.now().filter(|t| self.settled && t.song())?;
        self.liked.as_ref().filter(|(u, _)| *u == t.uri).map(|(_, on)| (t, *on))
    }

    /// Is an answer on its way that says whether the song is liked? Only so long is a place kept for it.
    pub fn heart_coming(&self) -> bool {
        let known = |t: &Track| self.liked.as_ref().is_some_and(|(u, _)| *u == t.uri);
        !self.heartless && !matches!(self.queue, Load::Failed(_)) && (!self.settled || self.now().is_some_and(|t| t.song() && !known(t)))
    }

    /// An answer. `title` is what plays on this computer, which knows it first.
    pub fn came(&mut self, a: &Ask, r: Result<Answer, Fault>, title: Option<&str>) -> Next {
        if self.link != Link::On {
            return Next::default();
        }
        let plays = matches!(a, Ask::Jump(..) | Ask::One(_) | Ask::Play { .. } | Ask::Mine { .. } | Ask::Mix(_));
        if plays {
            self.going = None;
        }
        match r {
            Ok(Answer::Queue(q)) => {
                self.word = self.word.filter(|w| !matches!(w, Word::Fault(Fault::Offline | Fault::Busy(_) | Fault::Server)));
                return self.queue_came(q, title);
            }
            Ok(Answer::Moved(q)) => {
                self.word = Some(Word::Moved);
                return self.queue_came(q, title);
            }
            Ok(Answer::Part(p)) => return Next { asks: self.lists.came(a, p).into_iter().collect(), later: None },
            Ok(Answer::Named(c)) => self.named(c),
            Ok(Answer::Nothing) => self.word = Some(Word::NoSongs),
            // Only the volume is in it, and that has its own place.
            Ok(Answer::Device(_)) => {}
            Ok(Answer::Place(p)) => {
                self.ahead.asked = false;
                // Of the liked songs Spotify only knows that some songs play, and from nowhere. So it stays what it was
                // until something else is known to play.
                if p.is_some() || self.place.as_deref() != Some(LIKED) {
                    self.place = p;
                }
            }
            Ok(r @ (Answer::Found(_) | Answer::Page(..) | Answer::More(_))) => self.browse.came(a, r),
            Ok(Answer::Liked(on)) => {
                if let Ask::Liked(u) = a {
                    if u.starts_with("spotify:track:") {
                        self.liked = Some((u.clone(), on));
                    } else {
                        self.browse.saved(u, on);
                    }
                }
            }
            Ok(Answer::Done) => {
                match a {
                    Ask::Like(u, on) => {
                        // It is in the library now, or not any more.
                        self.browse.stale(if self.tube { tube::LIKED } else { LIKED });
                        if u.starts_with("spotify:album:") {
                            self.lists.stale(Shelf::Albums);
                        }
                        self.word = Some(match (u.starts_with("spotify:album:"), *on) {
                            (true, true) => Word::Saved,
                            (true, false) => Word::Unsaved,
                            (false, true) => Word::Liked,
                            (false, false) => Word::Unliked,
                        })
                    }
                    Ask::Shuffle(on) => self.browse.mixed = *on,
                    Ask::Enqueue(_) => self.word = Some(Word::Queued),
                    _ => {}
                }
                match a {
                    Ask::Jump(u, _) => self.ahead.landed(u),
                    Ask::Play { context, .. } => {
                        self.gone.retain(|g| g != context);
                        self.place = Some(context.clone());
                    }
                    Ask::Mix(u) => self.place = Some(u.clone()),
                    Ask::One(_) => self.place = None,
                    Ask::Mine { .. } => self.place = Some(LIKED.into()),
                    _ => {}
                }
                if plays || matches!(a, Ask::Enqueue(_)) {
                    self.song();
                    return Next { asks: vec![], later: Some(SETTLE) };
                }
            }
            Err(f) => return self.failed(a, f),
        }
        Next::default()
    }
    fn named(&mut self, c: Card) {
        let add = self.adding.as_ref() == Some(&c.uri);
        if add {
            // That is where it is seen.
            (self.adding, self.word, self.lists.shelf) = (None, Some(Word::Added), Shelf::Playlists);
        }
        self.named = Some((c, add));
    }
    fn queue_came(&mut self, q: Queue, title: Option<&str>) -> Next {
        self.ahead.came(&q);
        (self.tries, self.heartless) = (self.tries + 1, false);
        let same = title.is_none() || q.now.as_ref().map(|t| t.title.as_str()) == title;
        let song = q.now.as_ref().filter(|t| t.song()).map(|t| t.uri.clone());
        self.queue = Load::Here(q);
        // It may play somewhere else, or go by another name. Then Spotify is right in the end.
        self.settled = same || self.tries >= TRIES;
        if !self.settled {
            return Next { asks: vec![], later: Some(2 * SETTLE) };
        }
        let unknown = song.filter(|u| self.liked.as_ref().is_none_or(|(k, _)| k != u));
        Next { asks: unknown.map(Ask::Liked).into_iter().collect(), later: None }
    }
    fn failed(&mut self, a: &Ask, f: Fault) -> Next {
        let lost = match f {
            // In the browser that is only about their own playlists, and nothing is lost.
            _ if self.tube => None,
            Fault::SignIn => Some(Trouble::Expired),
            Fault::Client => Some(Trouble::Client),
            _ => None,
        };
        if let Some(t) = lost {
            *self = Music { link: Link::Stopped(t), guide: self.guide.take(), tab: self.tab, ..Default::default() };
            return Next::default();
        }
        if let Ask::Named(u) = a {
            if self.adding.as_ref() == Some(u) {
                match Card::of(u, "", None).filter(|_| matches!(f, Fault::Gone | Fault::Refused) && self.place.as_ref() == Some(u)) {
                    // It plays, so it is there, whatever it is called.
                    Some(c) => self.named(c),
                    None => (self.adding, self.word) = (None, Some(Word::Fault(f))),
                }
            }
            return Next::default();
        }
        if matches!(a, Ask::Queue | Ask::Jump(..)) {
            self.ahead.failed(f);
        }
        match a {
            Ask::Place => self.ahead.asked = false,
            Ask::Play { context, .. } if f == Fault::Gone && !self.tube && !self.gone.contains(context) => self.gone.push(context.clone()),
            _ => {}
        }
        // A list that is there is better than a reason why there is no newer one.
        let mut word = !a.looks();
        match a {
            Ask::Queue if self.queue.here().is_some() => word = true,
            Ask::Queue => self.queue = Load::Failed(f),
            Ask::Playlists(_) | Ask::Albums(_) => word = self.lists.failed(a, f),
            Ask::Like(u, on) => self.likes(u, !on),
            a => self.browse.failed(a, f),
        }
        if word {
            self.word = Some(Word::Fault(f));
        }
        self.tries += 1;
        // Nobody asks a second time whether a song is liked, and for the queue only if Spotify says to wait a moment.
        let again = matches!(f, Fault::Busy(s) if s <= PATIENCE && self.tries < TRIES);
        self.heartless |= matches!(a, Ask::Liked(u) if u.starts_with("spotify:track:")) || *a == Ask::Queue && !again;
        match f {
            Fault::Busy(s) if *a == Ask::Queue && s <= PATIENCE && self.tries < TRIES => Next { asks: vec![], later: Some(s * 1000 + 200) },
            _ => Next::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spotify::Part;

    fn song(n: u32) -> Track {
        Track { uri: format!("spotify:track:{n}"), title: format!("Song {n}"), ..Default::default() }
    }
    fn queue(now: u32, next: &[u32]) -> Result<Answer, Fault> {
        Ok(Answer::Queue(Queue { now: Some(song(now)), next: next.iter().map(|n| song(*n)).collect() }))
    }
    fn on() -> Music {
        Music { link: Link::On, ..Default::default() }
    }

    #[test]
    fn spotify_is_told_from_others() {
        for yes in ["Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", r"C:\Users\a\AppData\Roaming\Spotify\Spotify.exe", "Spotify"] {
            assert!(is_spotify(yes), "{yes}");
        }
        for no in ["", "MSEdge", "spotify-remote.exe", r"C:\Spotify\other.exe", "open.spotify.com-1234_x!App"] {
            assert!(!is_spotify(no), "{no}");
        }
    }
    #[test]
    fn every_step_leads_on_and_back() {
        let mut g = Guide::at(Step::About);
        assert_eq!(g.back(), None);
        let mut seen = vec![g.step];
        while let Some(s) = g.next() {
            let was = g.step;
            g = Guide::at(s);
            assert_eq!((g.back(), g.place()), (Some(was), seen.len() + 1));
            seen.push(s);
        }
        assert_eq!(seen, Step::ALL);
    }
    #[test]
    fn trouble_leads_back_to_where_it_is_put_right() {
        for t in Trouble::ALL {
            assert_ne!(t.step(), Step::About);
        }
        assert_eq!((Trouble::Client.step(), Trouble::TimedOut.step(), Trouble::Denied.step()), (Step::ClientId, Step::Create, Step::Allow));
        assert!(!Trouble::Client.again() && Trouble::Offline.again());
        for u in [DASHBOARD, HELP] {
            assert!(u.starts_with("https://developer.spotify.com/"));
        }
        assert!(APPS.starts_with("https://www.spotify.com/"));
    }
    #[test]
    fn nothing_is_asked_without_a_connection() {
        let mut m = Music::default();
        assert!(m.open(0).is_empty() && m.turn(Tab::Playlists, 0).is_empty() && m.typed("abc").is_empty() && m.click(Ask::One("spotify:track:1".into())).is_empty());
        assert_eq!(m.going, None);
        assert_eq!(m.came(&Ask::Queue, queue(1, &[]), None), Next::default());
        assert_eq!(m.queue, Load::No);
    }
    #[test]
    fn opening_costs_two_requests() {
        let mut m = on();
        assert_eq!(m.open(0), [Ask::Queue]);
        assert_eq!(m.queue, Load::Coming);
        let n = m.came(&Ask::Queue, queue(1, &[2]), Some("Song 1"));
        assert_eq!(n, Next { asks: vec![Ask::Liked("spotify:track:1".into())], later: None });
        assert_eq!(m.heart(), None);
        m.came(&n.asks[0], Ok(Answer::Liked(true)), None);
        assert!(m.heart().is_some_and(|(t, on)| t.title == "Song 1" && on));
        // The same song again: whether it is liked is known.
        m.open(5);
        assert_eq!(m.heart(), None, "not before the queue is known to be about this song");
        assert_eq!(m.came(&Ask::Queue, queue(1, &[2]), Some("Song 1")), Next::default());
        assert!(m.heart().is_some());
    }
    /// The place for the + is kept only while something can still come: else it is a grey dot for good.
    #[test]
    fn the_place_for_the_plus_does_not_wait_for_nothing() {
        let mut m = on();
        m.open(0);
        assert!(m.heart_coming());
        let n = m.came(&Ask::Queue, queue(1, &[]), Some("Song 1"));
        assert!(m.heart_coming() && m.heart().is_none());
        m.came(&n.asks[0], Err(Fault::Refused), None);
        assert!(!m.heart_coming(), "it is not asked again");
        m.open(5);
        assert!(m.heart_coming(), "another opening asks again");
        m.came(&Ask::Queue, Err(Fault::Offline), None);
        assert!(!m.heart_coming());
        // Nothing with a number plays: an advert, an episode, a file, or nothing.
        m.open(9);
        m.came(&Ask::Queue, Ok(Answer::Queue(Queue { now: None, next: vec![] })), None);
        assert!(!m.heart_coming());
    }
    #[test]
    fn an_answer_about_the_song_before_does_not_count() {
        let mut m = on();
        m.open(0);
        m.came(&Ask::Queue, queue(1, &[2]), Some("Song 1"));
        m.song();
        let late = m.came(&Ask::Queue, queue(1, &[2]), Some("Song 2"));
        assert_eq!((late.asks.len(), late.later, m.settled), (0, Some(2 * SETTLE), false));
        let n = m.came(&Ask::Queue, queue(2, &[]), Some("Song 2"));
        assert_eq!((n.asks, m.settled), (vec![Ask::Liked("spotify:track:2".into())], true));
        // It plays on the phone while something else is paused here: no asking for ever.
        m.song();
        let mut looks = 1;
        while m.came(&Ask::Queue, queue(3, &[]), Some("Song 2")).later.is_some() {
            looks += 1;
        }
        assert_eq!((looks, m.settled), (TRIES, true));
    }
    #[test]
    fn playlists_are_kept_for_a_while() {
        let mut m = on();
        let first = Ask::Playlists(0);
        assert_eq!(m.turn(Tab::Playlists, 100), [first.clone(), Ask::Place]);
        let part = |next| Ok(Answer::Part(Part { cards: vec![list("a")], total: 60, next }));
        assert_eq!(m.came(&first, part(Some(50)), None).asks, [Ask::Playlists(50)], "the rest follows");
        m.came(&Ask::Playlists(50), part(None), None);
        m.turn(Tab::Next, 101);
        assert!(m.turn(Tab::Playlists, 102).is_empty());
        assert_eq!(m.open(5000), [Ask::Queue, first.clone(), Ask::Place]);
        m.came(&first, Err(Fault::Offline), None);
        assert!(m.lists.has("spotify:playlist:a") && m.word == Some(Word::Fault(Fault::Offline)), "the old ones stay until the new ones come");
        assert_eq!(m.shelf(Shelf::Albums, 5001), [Ask::Albums(0)]);
        // Names of the others are asked for now and then.
        assert_eq!(m.renew(5000, ["x", "y"].into_iter()).len(), 2);
        assert!(m.renew(5000 + RENEW - 1, ["x"].into_iter()).is_empty() && m.renew(5000 + RENEW, ["x"].into_iter()).len() == 1);
    }
    fn list(id: &str) -> Card {
        Card::of(&format!("spotify:playlist:{id}"), id, None).unwrap()
    }
    #[test]
    fn a_playlist_is_added_once_its_name_is_known() {
        let mut m = on();
        let u = "spotify:playlist:dw".to_string();
        let ask = Ask::Named(u.clone());
        assert_eq!(m.add(&u), std::slice::from_ref(&ask));
        assert!(m.add("spotify:playlist:other").is_empty(), "one after the other");
        m.came(&ask, Ok(Answer::Named(list("dw"))), None);
        assert_eq!((m.word, m.named.take()), (Some(Word::Added), Some((list("dw"), true))));
        // Only its name is new.
        m.came(&ask, Ok(Answer::Named(list("dw"))), None);
        assert_eq!(m.named.take(), Some((list("dw"), false)));
        // Nobody knows it: it is not added, and somebody hears why. Unless it plays at this moment.
        m.add(&u);
        m.came(&ask, Err(Fault::Gone), None);
        assert_eq!((m.word, m.named.take(), m.adding.clone()), (Some(Word::Fault(Fault::Gone)), None, None));
        m.place = Some(u.clone());
        m.add(&u);
        m.came(&ask, Err(Fault::Gone), None);
        assert!(m.named.take().is_some_and(|(c, add)| add && c.name.is_empty()));
        // A look at a name that comes to nothing is nobody's trouble.
        m.word = None;
        m.came(&ask, Err(Fault::Offline), None);
        assert_eq!(m.word, None);
    }
    #[test]
    fn a_playlist_that_plays_and_is_not_there_is_noticed() {
        let mut m = on();
        m.turn(Tab::Playlists, 100);
        m.came(&Ask::Place, Ok(Answer::Place(Some("spotify:playlist:dw".into()))), None);
        assert_eq!(m.stranger(|_| false), None, "not all are known yet");
        m.came(&Ask::Playlists(0), Ok(Answer::Part(Part { cards: vec![list("a")], total: 1, next: None })), None);
        assert_eq!((m.stranger(|_| false), m.stranger(|_| true)), (Some("spotify:playlist:dw"), None));
        for other in ["spotify:playlist:a", "spotify:album:b", LIKED] {
            m.place = Some(other.into());
            assert_eq!(m.stranger(|_| false), None);
        }
    }
    #[test]
    fn liked_songs_are_started_like_a_playlist() {
        let mut m = on();
        let all = Ask::Mine { from: 0, song: None, luck: None };
        assert_eq!(m.click(Ask::Play { context: LIKED.into(), from: None }), std::slice::from_ref(&all));
        assert_eq!(m.going.as_deref(), Some(LIKED));
        m.came(&all, Ok(Answer::Done), None);
        assert_eq!((m.going.as_deref(), m.place.as_deref()), (None, Some(LIKED)));
        // Spotify only sees songs that come from nowhere.
        m.came(&Ask::Place, Ok(Answer::Place(None)), None);
        assert_eq!(m.place.as_deref(), Some(LIKED));
        m.came(&Ask::Place, Ok(Answer::Place(Some("spotify:album:a".into()))), None);
        assert_eq!(m.place.as_deref(), Some("spotify:album:a"));
        m.came(&all, Ok(Answer::Nothing), None);
        assert_eq!((m.word, m.place.as_deref()), (Some(Word::NoSongs), Some("spotify:album:a")));
        // From a song on its page, and in any order.
        m.show(Card::of(LIKED, "Liked", None).unwrap(), 0.0, 0);
        let songs = vec![Track { number: 71, ..song(1) }];
        m.came(&Ask::Page(LIKED.into()), Ok(Answer::Page(Card::of(LIKED, "", None).unwrap(), Some(crate::spotify::Content { songs, total: 90, ..Default::default() }))), None);
        let p = m.browse.page().unwrap();
        assert_eq!((p.card.name.as_str(), p.play(&p.content.here().unwrap().songs[0])), ("Liked", Ask::Mine { from: 70, song: Some("spotify:track:1".into()), luck: None }));
        assert_eq!(m.mix(LIKED, 7), [Ask::Shuffle(true), Ask::Mine { from: 0, song: None, luck: Some(7) }]);
        // Another song is liked: the page is asked for again, but not while somebody looks at it.
        let like = Ask::Like("spotify:track:9".into(), true);
        m.came(&like, Ok(Answer::Done), None);
        assert!(m.browse.page().is_some());
        m.browse.back();
        m.came(&like, Ok(Answer::Done), None);
        assert_eq!(m.show(Card::of(LIKED, "Liked", None).unwrap(), 0.0, 1), [Ask::Page(LIKED.into())]);
    }
    fn album() -> Card {
        Card::of("spotify:album:a", "A", None).unwrap()
    }
    #[test]
    fn a_page_lies_on_top_of_a_tab() {
        let mut m = on();
        m.tab = Tab::Playlists;
        assert_eq!(m.show(album(), 30.0, 0).len(), 2);
        assert_eq!(m.browse.depth(), 1);
        // Without an answer nothing keeps turning, and a later one still counts.
        m.came(&Ask::Liked("spotify:album:a".into()), Err(Fault::Server), None);
        assert_eq!((m.browse.page().unwrap().saved, m.browse.page().unwrap().unsure), (None, true));
        // An album that is saved is not the song that plays.
        m.came(&Ask::Queue, queue(1, &[]), None);
        m.came(&Ask::Liked("spotify:track:1".into()), Ok(Answer::Liked(false)), None);
        m.came(&Ask::Liked("spotify:album:a".into()), Ok(Answer::Liked(true)), None);
        assert_eq!((m.browse.page().unwrap().saved, m.heart().map(|h| h.1)), (Some(true), Some(false)));
        let out = Ask::Like("spotify:album:a".into(), false);
        assert_eq!(m.click(out.clone()), std::slice::from_ref(&out));
        assert_eq!(m.browse.page().unwrap().saved, Some(false));
        m.came(&out, Err(Fault::Offline), None);
        assert_eq!(m.browse.page().unwrap().saved, Some(true));
        m.came(&out, Ok(Answer::Done), None);
        assert_eq!(m.word, Some(Word::Unsaved));
        // Another song from a list.
        let like = Ask::Like("spotify:track:9".into(), true);
        m.click(like.clone());
        m.came(&like, Ok(Answer::Done), None);
        assert_eq!((m.word, m.heart().map(|h| h.1)), (Some(Word::Liked), Some(false)));
        m.came(&Ask::Page("spotify:album:a".into()), Err(Fault::Server), None);
        assert_eq!(m.retry(0).len(), 2);
        m.turn(Tab::Next, 0);
        assert_eq!(m.browse.depth(), 0);
        // Whatever Spotify says, nothing is left of it without a connection.
        m.came(&Ask::Page("spotify:album:a".into()), Err(Fault::SignIn), None);
        assert!(m.show(album(), 0.0, 0).is_empty() && m.more().is_empty() && m.mix("spotify:album:a", 1).is_empty());
    }
    #[test]
    fn what_was_mixed_is_put_in_order_again() {
        let mut m = on();
        let play = Ask::Play { context: "spotify:album:a".into(), from: None };
        assert_eq!(m.click(play.clone()), std::slice::from_ref(&play), "somebody's own choice stays");
        assert!(m.mix("spotify:album:a", 1).is_empty(), "one at a time");
        m.came(&play, Ok(Answer::Done), None);
        let all = m.mix("spotify:album:a", 1);
        assert_eq!(all, [Ask::Shuffle(true), play.clone()]);
        for a in &all {
            m.came(a, Ok(Answer::Done), None);
        }
        let all = m.click(play.clone());
        assert_eq!(all, [Ask::Shuffle(false), play.clone()]);
        m.came(&all[0], Err(Fault::Server), None);
        m.came(&play, Ok(Answer::Done), None);
        assert_eq!(m.click(play.clone()).len(), 2, "it did not work, so once more");
        m.came(&Ask::Shuffle(false), Ok(Answer::Done), None);
        m.came(&play, Ok(Answer::Done), None);
        assert_eq!(m.click(play).len(), 1);
    }
    #[test]
    fn words_are_remembered_when_they_led_somewhere() {
        let mut m = on();
        m.tab = Tab::Search;
        let a = m.typed("night");
        assert_eq!(a.len(), 1);
        m.came(&a[0], Ok(Answer::Found(Default::default())), None);
        assert!(m.browse.recent.is_empty());
        m.click(Ask::Enqueue("spotify:track:1".into()));
        assert_eq!(m.browse.recent, ["night"]);
        m.came(&Ask::Queue, Err(Fault::SignIn), None);
        assert!(m.browse.recent.is_empty());
    }
    #[test]
    fn one_click_at_a_time() {
        let mut m = on();
        let jump = Ask::Jump("spotify:track:4".into(), 2);
        assert_eq!(m.click(jump.clone()).len(), 1);
        assert_eq!(m.going.as_deref(), Some("spotify:track:4"));
        assert!(m.click(jump.clone()).is_empty() && m.click(Ask::One("spotify:track:5".into())).is_empty());
        assert_eq!(m.came(&jump, Ok(Answer::Done), None).later, Some(SETTLE));
        assert_eq!(m.going, None);
        m.click(jump.clone());
        let q = Queue { now: Some(song(8)), next: vec![] };
        m.came(&jump, Ok(Answer::Moved(q)), Some("Song 8"));
        assert_eq!((m.word, m.now().map(|t| t.title.as_str()), &m.going), (Some(Word::Moved), Some("Song 8"), &None));
    }
    fn titles(m: &Music) -> Vec<u32> {
        m.ahead.next.iter().map(|t| t.title[5..].parse().unwrap()).collect()
    }
    /// The bar has asked about song 1 and knows what follows.
    fn ahead(next: &[u32]) -> Music {
        let mut m = on();
        m.plays(Some(("Song 1", "Ada")));
        assert_eq!((m.clock(true, false), m.look_ahead(false)), (Clock::Again, vec![Ask::Queue]));
        m.came(&Ask::Queue, queue(1, next), Some("Song 1"));
        m
    }
    #[test]
    fn the_bar_asks_once_for_each_song() {
        let mut m = ahead(&[2, 3, 4, 5]);
        assert_eq!(titles(&m), [2, 3, 4, 5]);
        // Paused and played, out of sight and back: it is known.
        for wanted in [true, false, true] {
            m.plays(Some(("Song 1", "Ada")));
            assert_eq!((m.clock(wanted, false), m.look_ahead(false)), (Clock::Stop, vec![]));
        }
        m.plays(Some(("Song 2", "Ada")));
        assert_eq!(titles(&m), [3, 4, 5], "what plays is not next");
        assert_eq!((m.clock(true, false), m.clock(true, false)), (Clock::Again, Clock::Run));
        assert_eq!((m.look_ahead(false).len(), m.look_ahead(false).len(), m.clock(true, false)), (1, 0, Clock::Stop));
        // Nothing follows: that is an answer too.
        m.came(&Ask::Queue, queue(2, &[]), Some("Song 2"));
        assert_eq!((titles(&m).len(), m.clock(true, false)), (0, Clock::Stop));
    }
    #[test]
    fn the_bar_asks_only_when_it_is_worth_it() {
        let mut m = on();
        assert_eq!(m.clock(true, false), Clock::Stop, "nothing plays");
        m.plays(Some(("Song 1", "")));
        assert_eq!((m.clock(false, false), m.clock(true, false)), (Clock::Stop, Clock::Run), "once it can be seen");
        assert_eq!(m.clock(false, false), Clock::Stop, "gone again before the clock ran out");
        for link in [Link::Out, Link::Waiting, Link::Stopped(Trouble::Expired)] {
            let mut m = Music::new(link);
            m.plays(Some(("Song 1", "")));
            assert_eq!((m.clock(true, false), m.look_ahead(false)), (Clock::Stop, vec![]));
        }
    }
    #[test]
    fn skipping_fast_costs_one_request() {
        let mut m = ahead(&[2, 3, 4, 5, 6]);
        for n in 2..=5 {
            m.plays(Some((&format!("Song {n}"), "Ada")));
            assert_eq!(m.clock(true, false), Clock::Again);
        }
        assert_eq!((titles(&m), m.look_ahead(false).len(), m.clock(true, false), m.look_ahead(false).len()), (vec![6], 1, Clock::Stop, 0));
    }
    #[test]
    fn the_bar_takes_what_the_panel_was_told() {
        let mut m = on();
        m.plays(Some(("Song 1", "")));
        m.open(0);
        m.came(&Ask::Queue, queue(1, &[2]), Some("Song 1"));
        assert_eq!((titles(&m), m.clock(true, false)), (vec![2], Clock::Stop));
        // The panel closes: only what the bar has asked for itself still counts.
        assert!(!m.awaited());
        m.plays(Some(("Song 2", "")));
        m.look_ahead(false);
        assert!(m.awaited());
        m.came(&Ask::Queue, queue(2, &[]), Some("Song 2"));
        assert!(!m.awaited());
    }
    #[test]
    fn a_stale_answer_does_not_reach_the_bar() {
        // Asked about song 1, answered during song 2: good for now, but the question stays.
        let mut m = ahead(&[]);
        m.plays(Some(("Song 2", "")));
        m.came(&Ask::Queue, queue(1, &[2, 3]), Some("Song 2"));
        assert_eq!((titles(&m), m.clock(true, false)), (vec![3], Clock::Again));
        // Spotify itself is a song behind: that will do.
        m.look_ahead(false);
        m.came(&Ask::Queue, queue(1, &[2, 3, 4]), Some("Song 2"));
        assert_eq!((titles(&m), m.clock(true, false)), (vec![3, 4], Clock::Stop));
        // Another playlist: nothing of the old one stays, and an answer about it does not count.
        m.plays(Some(("Song 9", "")));
        assert!(titles(&m).is_empty());
        m.look_ahead(false);
        m.came(&Ask::Queue, queue(2, &[3]), Some("Song 9"));
        assert_eq!((titles(&m).len(), m.clock(true, false)), (0, Clock::Stop), "no asking until it fits");
        // Another player took over, or the connection went.
        for gone in [true, false] {
            let mut m = ahead(&[2]);
            m.plays(Some(("Song 2", "")));
            m.look_ahead(false);
            if gone {
                m.plays(None);
                m.came(&Ask::Queue, queue(2, &[3]), None);
            } else {
                m = Music::default();
                m.came(&Ask::Queue, queue(2, &[3]), Some("Song 2"));
            }
            assert_eq!((titles(&m).len(), m.clock(true, false), m.awaited()), (0, Clock::Stop, false));
        }
    }
    #[test]
    fn the_bar_is_quiet_about_faults() {
        for f in [Fault::Offline, Fault::Busy(3), Fault::Quota(None), Fault::NoDevice, Fault::Server, Fault::Odd] {
            let mut m = ahead(&[2, 3]);
            m.plays(Some(("Song 2", "")));
            m.look_ahead(false);
            m.came(&Ask::Queue, Err(f), Some("Song 2"));
            assert_eq!((titles(&m).len(), m.clock(true, false)), (0, Clock::Stop), "{f:?}");
            m.plays(Some(("Song 3", "")));
            assert_eq!(m.clock(true, false), Clock::Again, "the next song is another chance");
        }
        // Without Premium it is not.
        let mut m = ahead(&[2]);
        m.came(&Ask::Queue, Err(Fault::Premium), None);
        m.plays(Some(("Song 2", "")));
        assert_eq!(m.clock(true, false), Clock::Stop);
        m.came(&Ask::Queue, queue(2, &[3]), None);
        m.plays(Some(("Song 3", "")));
        assert_eq!(m.clock(true, false), Clock::Again);
        m.look_ahead(false);
        m.came(&Ask::Queue, Err(Fault::SignIn), None);
        assert_eq!((m.link, m.clock(true, false)), (Link::Stopped(Trouble::Expired), Clock::Stop));
    }
    #[test]
    fn a_jump_from_the_bar_leaves_what_comes_after() {
        let jump = Ask::Jump("spotify:track:4".into(), 2);
        // Spotify answers first, and the songs in between are heard for a moment.
        let mut m = ahead(&[2, 3, 4, 5]);
        assert!(m.click(jump.clone()).len() == 1 && m.click(jump.clone()).is_empty());
        m.came(&jump, Ok(Answer::Done), Some("Song 1"));
        assert_eq!((titles(&m), m.clock(true, false)), (vec![2, 3, 4, 5], Clock::Again), "nothing moves before it is heard");
        assert_eq!((m.ahead.shown().unwrap().1, m.on_its_way()), (false, Some("spotify:track:4")), "it cannot be clicked twice");
        assert!(m.passing("Song 2") && m.passing("Song 3") && !m.passing("Song 4") && !m.passing("Song 9"));
        m.plays(Some(("Song 2", "")));
        assert_eq!(titles(&m), [2, 3, 4, 5]);
        m.plays(Some(("Song 4", "")));
        assert_eq!((titles(&m), m.clock(true, false), m.look_ahead(false).len()), (vec![5], Clock::Again, 1));
        // This computer is slow to notice: the answer is about the new song all the same.
        let mut m = ahead(&[2, 3, 4, 5]);
        m.click(jump.clone());
        m.came(&jump, Ok(Answer::Done), Some("Song 1"));
        m.look_ahead(false);
        m.came(&Ask::Queue, queue(4, &[5, 6]), Some("Song 1"));
        assert_eq!(titles(&m), [5, 6]);
        m.plays(Some(("Song 4", "")));
        assert_eq!(titles(&m), [5, 6]);
        // Or this computer notices first.
        let mut m = ahead(&[2, 3, 4, 5]);
        m.click(jump.clone());
        m.plays(Some(("Song 4", "")));
        m.came(&jump, Ok(Answer::Done), Some("Song 4"));
        assert_eq!((titles(&m), m.look_ahead(false).len()), (vec![5], 1));
        m.plays(Some(("Song 5", "")));
        assert!(titles(&m).is_empty());
        // The queue is another one by now: show that one. If it fails, nothing.
        let mut m = ahead(&[2, 4]);
        m.click(jump.clone());
        m.came(&jump, Ok(Answer::Moved(Queue { now: Some(song(1)), next: vec![song(7)] })), Some("Song 1"));
        assert_eq!((titles(&m), &m.going), (vec![7], &None));
        m.click(jump.clone());
        m.came(&jump, Err(Fault::NoDevice), Some("Song 1"));
        assert_eq!((titles(&m).len(), &m.going), (0, &None));
    }
    fn shown(m: &Music) -> Option<(Vec<u32>, bool)> {
        m.ahead.shown().map(|(l, on)| (l.iter().map(|t| t.title[5..].parse().unwrap()).collect(), on))
    }
    #[test]
    fn the_song_before_is_known_without_asking() {
        let mut m = ahead(&[2, 3, 4, 5]);
        m.plays(Some(("Song 2", "")));
        m.plays(Some(("Song 3", "")));
        m.back();
        m.plays(Some(("Song 2", "")));
        assert_eq!(titles(&m), [3, 4, 5]);
        m.plays(Some(("Song 1", "")));
        assert_eq!(shown(&m), Some((vec![2, 3, 4, 5], true)));
        // Further back nobody has been.
        m.plays(Some(("Song 8", "")));
        assert_eq!((titles(&m), shown(&m)), (vec![], Some((vec![2, 3, 4, 5], false))), "until the queue is known, but not to be clicked");
        // Two songs that repeat: the button tells which way.
        for (back, next) in [(false, vec![1, 2]), (true, vec![2, 1, 2])] {
            let mut m = ahead(&[2, 1, 2]);
            m.plays(Some(("Song 2", "")));
            m.plays(Some(("Song 1", "")));
            assert_eq!(titles(&m), [2]);
            let mut m = ahead(&[2, 1, 2]);
            m.plays(Some(("Song 2", "")));
            if back {
                m.back();
                m.plays(Some(("Song 1", "")));
                assert_eq!(titles(&m), next);
            }
        }
    }
    #[test]
    fn the_place_for_the_covers_stays_until_it_is_known_that_there_are_none() {
        let mut m = on();
        m.plays(Some(("Song 1", "")));
        assert_eq!(shown(&m), None, "nobody knows yet");
        let mut m = ahead(&[2]);
        m.plays(Some(("Song 2", "")));
        assert_eq!(shown(&m), Some((vec![], false)));
        m.look_ahead(false);
        assert_eq!(shown(&m), Some((vec![], false)));
        m.came(&Ask::Queue, queue(2, &[]), Some("Song 2"));
        assert_eq!(shown(&m), None);
        // Another playlist: the old covers until the new ones are there, or until it goes wrong.
        for (answer, after) in [(queue(9, &[8, 7]), Some((vec![8, 7], true))), (Err(Fault::Offline), None)] {
            let mut m = ahead(&[2, 3]);
            m.plays(Some(("Song 9", "")));
            assert_eq!(shown(&m), Some((vec![2, 3], false)));
            m.look_ahead(false);
            m.came(&Ask::Queue, answer, Some("Song 9"));
            assert_eq!(shown(&m), after);
        }
        let mut m = ahead(&[2, 3]);
        m.plays(None);
        assert_eq!(shown(&m), None);
    }
    #[test]
    fn pinned_playlists_need_no_queue() {
        let mut m = on();
        m.plays(Some(("Song 1", "")));
        assert_eq!((m.clock(true, true), m.look_ahead(true), m.clock(true, true)), (Clock::Again, vec![Ask::Place], Clock::Stop));
        assert!(m.awaited());
        m.came(&Ask::Place, Ok(Answer::Place(Some("spotify:playlist:a".into()))), None);
        assert_eq!((m.place.as_deref(), m.awaited()), (Some("spotify:playlist:a"), false));
        // Back to the songs: they have not been asked for yet.
        assert_eq!((m.clock(true, false), m.look_ahead(false)), (Clock::Run, vec![Ask::Queue]));
        let play = |u: &str| Ask::Play { context: u.into(), from: None };
        let b = play("spotify:playlist:b");
        m.click(b.clone());
        assert_eq!(m.on_its_way(), Some("spotify:playlist:b"));
        m.came(&b, Ok(Answer::Done), None);
        assert_eq!((m.place.as_deref(), m.on_its_way()), (Some("spotify:playlist:b"), None));
        // One that is gone is remembered, and no longer once it plays again.
        let c = play("spotify:playlist:c");
        m.click(c.clone());
        m.came(&c, Err(Fault::Gone), None);
        assert_eq!((m.gone.len(), m.place.as_deref()), (1, Some("spotify:playlist:b")));
        m.click(c.clone());
        m.came(&c, Ok(Answer::Done), None);
        assert!(m.gone.is_empty());
    }
    #[test]
    fn a_like_that_fails_is_taken_back() {
        let mut m = on();
        m.open(0);
        m.came(&Ask::Queue, queue(1, &[]), None);
        m.came(&Ask::Liked("spotify:track:1".into()), Ok(Answer::Liked(false)), None);
        let like = Ask::Like("spotify:track:1".into(), true);
        m.click(like.clone());
        assert!(m.heart().unwrap().1);
        m.came(&like, Err(Fault::Offline), None);
        assert_eq!((m.heart().unwrap().1, m.word), (false, Some(Word::Fault(Fault::Offline))));
        m.click(like.clone());
        m.came(&like, Ok(Answer::Done), None);
        assert_eq!((m.heart().unwrap().1, m.word), (true, Some(Word::Liked)));
    }
    #[test]
    fn it_waits_when_told_to_and_gives_up_in_the_end() {
        let mut m = on();
        m.open(0);
        assert_eq!(m.came(&Ask::Queue, Err(Fault::Busy(4)), None).later, Some(4200));
        assert_eq!(m.queue, Load::Failed(Fault::Busy(4)));
        m.look();
        assert!(m.came(&Ask::Queue, Err(Fault::Busy(4)), None).later.is_some());
        assert_eq!(m.came(&Ask::Queue, Err(Fault::Busy(4)), None).later, None);
        // Not for minutes, and never when the share is used up.
        m.open(0);
        assert_eq!(m.came(&Ask::Queue, Err(Fault::Busy(600)), None).later, None);
        m.open(0);
        assert_eq!(m.came(&Ask::Queue, Err(Fault::Quota(Some(2))), None).later, None);
        assert_eq!(m.retry(0), [Ask::Queue]);
    }
    #[test]
    fn a_list_outlives_a_failure_and_a_connection_does_not_outlive_its_key() {
        let mut m = on();
        m.open(0);
        m.came(&Ask::Queue, queue(1, &[2]), None);
        m.came(&Ask::Queue, Err(Fault::Offline), None);
        assert!(m.queue.here().is_some() && m.word == Some(Word::Fault(Fault::Offline)));
        m.came(&Ask::Queue, queue(1, &[2]), None);
        assert_eq!(m.word, None);
        m.came(&Ask::Playlists(0), Err(Fault::SignIn), None);
        assert_eq!((m.link, m.queue.here()), (Link::Stopped(Trouble::Expired), None));
    }
    #[test]
    fn youtube_music_is_asked_for_what_it_has() {
        let uri = |k: &str| format!("tube:{k}:a");
        let mut m = Music { tube: true, ..on() };
        assert_eq!(m.mix(&uri("album"), 3), [Ask::Mix(uri("album"))]);
        assert!(m.click(Ask::One(uri("track"))).is_empty(), "one at a time");
        m.came(&Ask::Mix(uri("album")), Ok(Answer::Done), None);
        assert_eq!((m.going.as_ref(), m.place.clone()), (None, Some(uri("album"))));
        // One question for each page, and an artist has songs.
        let artist = Card::of(&uri("artist"), "Ada", None).unwrap();
        assert_eq!(m.show(artist.clone(), 0.0, 0), [Ask::Page(uri("artist"))]);
        let t = Track { uri: uri("track"), title: "One".into(), number: 1, ..Default::default() };
        let all = crate::spotify::Content { songs: vec![t.clone()], total: 1, ..Default::default() };
        m.came(&Ask::Page(uri("artist")), Ok(Answer::Page(artist, Some(all.clone()))), None);
        assert_eq!(m.browse.page().unwrap().play(&t), Ask::One(uri("track")));
        let liked = Card::of(tube::LIKED, "Liked", None).unwrap();
        assert_eq!(m.show(liked.clone(), 0.0, 0), [Ask::Page(tube::LIKED.into())]);
        m.came(&Ask::Page(tube::LIKED.into()), Ok(Answer::Page(liked, Some(all))), None);
        assert_eq!(m.browse.page().unwrap().play(&t), Ask::Play { context: tube::LIKED.into(), from: Some(uri("track")) });
        assert_eq!(m.lists.shown((tube::LIKED, "Liked"), &[], "").len(), 0, "nothing has come yet");
        // Nobody is signed in: that is said where it matters, and the rest goes on.
        m.turn(Tab::Playlists, 0);
        m.came(&Ask::Playlists(0), Err(Fault::SignIn), None);
        assert_eq!((m.link, &m.lists.rack().cards), (Link::On, &Load::Failed(Fault::SignIn)));
        // A page that is gone says so, and is no list that keeps its songs to itself.
        m.show(Card::of(&uri("playlist"), "Old", None).unwrap(), 0.0, 0);
        m.came(&Ask::Page(uri("playlist")), Err(Fault::Gone), None);
        assert_eq!(m.browse.page().unwrap().content, Load::Failed(Fault::Gone));
    }
}
