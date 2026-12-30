//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::Post;
use smooth_core::lyrics::clock::{Clock, Told};
use smooth_core::players::{length, tidy, Pick};
use smooth_core::sites::{song as cleaned, TUBE};
use smooth_core::songs::{Between, Patience, Picture, Seen, Turn};
use smooth_core::stage::{Says, Session as Heard, Stage};
use smooth_core::thumb::trim;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
use windows::Storage::Streams::*;

pub use smooth_core::stage::TAB;

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

#[derive(Clone, Debug)]
pub struct Track {
    /// Its number, the same as in the list of players.
    pub key: u64,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: Option<Arc<Pixels>>,
    /// The square in the middle of a wide one, for a song that only has the picture of its video.
    pub square: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    /// How fast it is played; 1 is as it was meant.
    pub rate: f64,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// `None` when the player does not let others change it.
    pub repeat: Option<Repeat>,
    /// The same.
    pub shuffle: Option<bool>,
    /// A stream, which has no end.
    pub live: bool,
    /// The user has chosen this player, so no other one takes its place.
    pub chosen: bool,
    /// What else there is to play, the most likely first.
    pub others: Vec<Other>,
}
/// A player that is not shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub key: u64,
    pub app: String,
    pub title: String,
    pub artist: String,
    /// It names an album.
    pub album: bool,
    pub playing: bool,
}
impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() * self.rate } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl Track {
    /// It is the same and looks the same, wherever in the song it is by now.
    pub fn same(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek, self.repeat, self.live, self.chosen)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek, o.repeat, o.live, o.chosen)
            && (self.key, self.shuffle) == (o.key, o.shuffle)
            && self.others == o.others
            && self.album == o.album
    }
    /// So far apart that a timeline shows it.
    pub fn elsewhere(&self, o: &Self) -> bool {
        (self.now() - o.now()).abs() >= 1.5
    }
}
impl PartialEq for Track {
    /// The words of a song need its time to be right to a twentieth of a second.
    fn eq(&self, o: &Self) -> bool {
        self.same(o) && self.rate == o.rate && (self.now() - o.now()).abs() < 0.05
    }
}

/// The tab with YouTube Music, as our extension tells about it. It is a player like the others, only that nobody can press its
/// buttons here: whoever shows it does that.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub says: Says,
    /// The number of its song.
    pub id: String,
    pub album: String,
    /// Its cover. `coming`: there is one, and it is on its way.
    pub cover: Option<Arc<Pixels>>,
    pub coming: bool,
    /// One that is not as fine, if there is one already.
    pub small: Option<Arc<Pixels>>,
    pub position: f64,
    pub at: Instant,
    pub duration: f64,
    pub rate: f64,
    pub live: bool,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
}
/// So long a song waits for its cover, or a picture would change twice for one song.
const COVER: Duration = Duration::from_millis(450);
/// Where one song ends and the next begins it stops for a blink. That is no pause.
const BLINK: Duration = Duration::from_millis(250);
/// What is shown of the tab, or until when it waits. `since`: when this song was first named.
fn tab_track(t: &Tab, last: Option<&Track>, since: Instant, now: Instant, pick: &Pick, others: Vec<Other>) -> std::result::Result<Track, Instant> {
    let same = last.filter(|l| cleaned(&l.title, &l.artist).0 == t.says.song.0);
    // What is there of the same song stays until the finer one can take its place.
    let there = || same.and_then(|l| l.square.clone().or(l.cover.clone())).filter(|_| t.coming);
    let cover = t.cover.clone().or_else(there);
    let known = same.is_some_and(|l| l.key == TAB);
    if cover.is_none() && t.coming && !known && now < since + COVER {
        return Err(since + COVER);
    }
    Ok(Track {
        key: TAB,
        app: TUBE.into(),
        title: t.says.song.0.clone(),
        artist: t.says.song.1.clone(),
        album: t.album.clone(),
        cover: cover.or_else(|| t.small.clone()),
        square: None,
        playing: t.says.playing,
        position: t.position,
        duration: t.duration,
        at: t.at,
        rate: t.rate,
        can_next: t.can_next,
        can_prev: t.can_prev,
        can_seek: t.can_seek,
        // The page says those along with its queue.
        repeat: None,
        shuffle: None,
        live: t.live,
        chosen: pick.chosen,
        others,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// Title or cover changed.
    Song,
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// So many seconds on, or back. The program makes a `Seek` of it.
    Skip(f64),
    /// Off, everything, this one, and off again.
    Repeat,
    Shuffle,
    /// Show the next app that has something to play.
    Other,
    /// Show this one, and stay with it.
    Choose(u64),
    /// Show whichever plays.
    Free,
    /// A song of Spotify was started in the bar or in the panel.
    Ours,
    /// It may be time for another player.
    Look,
    Players,
    Preview(u64, Button),
    /// The tab says something else. `None`: it does not say anything any more, because it was closed, or for another reason.
    Tab(Option<Box<Tab>>, bool),
    /// Only places for music, or everybody.
    Only(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous,
    Play,
    Pause,
    Next,
}

/// Window previews need only the transport state, even for players that are not current.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: bool,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
}

struct Transport {
    key: u64,
    app: String,
    session: Session,
    tokens: [i64; 2],
    said: Said,
}
/// Title, artist and album.
type Said = Arc<Mutex<(String, String, String)>>;
impl Transport {
    fn new(key: u64, session: Session, tx: &Sender<Cmd>) -> Result<Self> {
        let app = session.SourceAppUserModelId()?.to_string();
        let said = Arc::new(Mutex::default());
        let (a, b, to) = (tx.clone(), tx.clone(), said.clone());
        let tokens = [
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = a.send(Cmd::Players);
                Ok(())
            }))?,
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |s: Ref<Session>, _| {
                if let Some(s) = s.as_ref() {
                    Self::ask(s, &to, &b);
                }
                Ok(())
            }))?,
        ];
        Self::ask(&session, &said, tx);
        Ok(Self { key, app, session, tokens, said })
    }
    /// What it plays. Nobody waits for the answer: one that hangs must not hold up the others.
    fn ask(s: &Session, to: &Said, tx: &Sender<Cmd>) {
        let (to, tx) = (to.clone(), tx.clone());
        let _ = s.TryGetMediaPropertiesAsync().and_then(|a| {
            a.when(move |p| {
                let Ok(p) = p else { return };
                let text = |t: Result<HSTRING>| t.map(|t| t.to_string()).unwrap_or_default();
                let new = (text(p.Title()), text(p.Artist()), text(p.AlbumTitle()));
                let was = std::mem::replace(&mut *to.lock().unwrap(), new.clone());
                if was != new {
                    let _ = tx.send(Cmd::Players);
                }
            })
        });
    }

    fn state(&self) -> Result<Player> {
        let info = self.session.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        let (title, artist, album) = self.said.lock().unwrap().clone();
        let (title, artist) = tidy(&title, &artist);
        Ok(Player {
            key: self.key,
            app: self.app.clone(),
            title,
            artist,
            album: !album.trim().is_empty(),
            playing,
            can_play_pause: c.IsPlayPauseToggleEnabled()? || if playing { c.IsPauseEnabled()? } else { c.IsPlayEnabled()? },
            can_prev: c.IsPreviousEnabled()?,
            can_next: c.IsNextEnabled()?,
        })
    }

    fn press(&self, button: Button) -> Result<()> {
        let s = &self.session;
        let info = s.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        match button {
            Button::Previous if c.IsPreviousEnabled()? => {
                s.TrySkipPreviousAsync()?;
            }
            Button::Next if c.IsNextEnabled()? => {
                s.TrySkipNextAsync()?;
            }
            Button::Pause if playing && c.IsPauseEnabled()? => {
                s.TryPauseAsync()?;
            }
            Button::Play if !playing && c.IsPlayEnabled()? => {
                s.TryPlayAsync()?;
            }
            Button::Play | Button::Pause if playing == (button == Button::Pause) && c.IsPlayPauseToggleEnabled()? => {
                s.TryTogglePlayPauseAsync()?;
            }
            _ => {}
        }
        Ok(())
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[0]);
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[1]);
    }
}

/// What a player says about what it plays.
#[derive(Default)]
struct Song {
    title: String,
    artist: String,
    album: String,
    cover: Option<Arc<Pixels>>,
    square: Option<Arc<Pixels>>,
}
impl Song {
    /// Keeps the picture there is when it is the same, so nothing is drawn again.
    fn read(s: &Session, app: &str, now: &Song) -> Result<Song> {
        let ask = s.TryGetMediaPropertiesAsync()?;
        let p = within(ANSWER, |to| {
            ask.when(move |p| {
                to.give(p);
            })
        })?;
        let text = |t: Result<HSTRING>| t.map(|t| t.to_string()).unwrap_or_default();
        // Its covers are to be shown as they are, and its titles are compared with what it says elsewhere.
        let ours = smooth_core::music::is_spotify(app);
        let new = p.Thumbnail().ok().and_then(|t| bytes(&t)).and_then(|b| Some((cover(&b, !ours)?, b)));
        let (cover, square) = match new {
            Some((c, _)) if now.cover.as_deref() == Some(&c) => (now.cover.clone(), now.square.clone()),
            Some((c, b)) => {
                let square = (!ours && smooth_core::thumb::is_film(c.w, c.h)).then(|| square(&b, 720)).flatten();
                (Some(Arc::new(c)), square.map(Arc::new))
            }
            None => (None, None),
        };
        let (title, artist) = (text(p.Title()), text(p.Artist()));
        let (title, artist) = if ours { (title, artist) } else { tidy(&title, &artist) };
        Ok(Song { title, artist, album: text(p.AlbumTitle()), cover, square })
    }
    /// How it differs from `now`.
    fn seen(&self, now: &Song, other: bool, over: bool, pictures: bool) -> Seen {
        Seen {
            other,
            over,
            empty: self.title.is_empty(),
            same_song: (&self.title, &self.artist) == (&now.title, &now.artist),
            same_album: !self.album.is_empty() && self.album == now.album,
            pictures,
            picture: match (&self.cover, &now.cover) {
                (None, None) if !other => Picture::Same,
                (None, _) => Picture::None,
                (Some(a), Some(b)) if Arc::ptr_eq(a, b) => Picture::Same,
                _ => Picture::New,
            },
        }
    }
}

const TICKS: f64 = 1e7;
/// So long after a press on next or previous the song that comes may be the one.
const ASKED: std::time::Duration = std::time::Duration::from_secs(8);

fn plays(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
}

/// The player answers these itself, and one that hangs or was put to sleep never does. Without an end to the waiting it would hold
/// up all others: no song of theirs would be shown any more, and no button would do anything.
const ANSWER: std::time::Duration = std::time::Duration::from_secs(4);
/// Where an answer goes.
struct Answer<T>(Sender<Result<T>>);
/// Windows answers on a thread of its own, and that one and whoever waits are in the same apartment, where all of it may be used from any.
unsafe impl<T> Send for Answer<T> {}
impl<T> Answer<T> {
    /// `false`: nobody waits for it any more.
    fn give(self, r: Result<T>) -> bool {
        self.0.send(r).is_ok()
    }
}
/// Wait for an answer, but only so long.
fn within<T>(time: Duration, ask: impl FnOnce(Answer<T>) -> Result<()>) -> Result<T> {
    let (tx, rx) = channel();
    ask(Answer(tx))?;
    rx.recv_timeout(time).map_err(|_| Error::from(windows::Win32::Foundation::E_ABORT))?
}

fn bytes(r: &IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let ask = r.OpenReadAsync().ok()?;
    let s = within(ANSWER, |to| {
        ask.when(move |s| {
            to.give(s);
        })
    })
    .ok()?;
    let n = s.Size().ok()?;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    let ask = rd.LoadAsync(n as u32).ok()?;
    within(ANSWER, |to| {
        ask.when(move |n| {
            to.give(n);
        })
    })
    .ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    Some(b)
}
/// `bars`: without those around it.
fn cover(b: &[u8], bars: bool) -> Option<Pixels> {
    let p = image::decode(b, 400).ok()?;
    match trim(p.w, p.h, &p.bgra).filter(|_| bars) {
        Some(r) => Some(p.crop(r)),
        None => Some(p),
    }
}

/// The square in the middle, as fine as a cover is anywhere. A cover may lie in the picture of a video that lies between
/// bars itself.
pub(crate) fn square(b: &[u8], most: u32) -> Option<Pixels> {
    let mut p = image::decode(b, most).ok()?;
    for _ in 0..2 {
        match trim(p.w, p.h, &p.bgra) {
            Some(r) => p = p.crop(r),
            None => break,
        }
    }
    Some(p.crop(smooth_core::thumb::middle(p.w, p.h)))
}

struct Watch {
    session: Session,
    tokens: [i64; 3],
}
impl Watch {
    fn new(session: Session, tx: &Sender<Cmd>) -> Result<Watch> {
        let send = |c: Cmd| {
            let tx = tx.clone();
            move || {
                let _ = tx.send(c.clone());
                Ok(())
            }
        };
        let (a, b, c) = (send(Cmd::Song), send(Cmd::Changed), send(Cmd::Changed));
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?,
        ];
        Ok(Watch { session, tokens })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn repeat(s: &Session) -> Repeat {
    match s.GetPlaybackInfo().and_then(|i| i.AutoRepeatMode()).and_then(|m| m.Value()) {
        Ok(Mode::List) => Repeat::All,
        Ok(Mode::Track) => Repeat::One,
        _ => Repeat::Off,
    }
}

fn shuffled(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.IsShuffleActive()).and_then(|m| m.Value()).unwrap_or(false)
}

/// `new`: it is another song than the last time.
fn read(key: u64, s: &Session, song: &Song, chosen: bool, others: Vec<Other>, clock: &mut Clock, new: bool) -> Result<Track> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let t = s.GetTimelineProperties()?;
    let playing = i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let end = t.EndTime()?.Duration as f64 / TICKS - t.StartTime()?.Duration as f64 / TICKS;
    let (duration, live) = length(end);
    // The position is as old as its timestamp says.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    // Some say 0 while they play.
    let rate = i.PlaybackRate().and_then(|r| r.Value()).ok().filter(|r| (0.1..=8.0).contains(r)).unwrap_or(1.0);
    let position = clock.hear(&Told { position: t.Position()?.Duration as f64 / TICKS, stamp, now, playing, rate }, new);
    Ok(Track {
        key,
        app: s.SourceAppUserModelId()?.to_string(),
        title: song.title.clone(),
        artist: song.artist.clone(),
        album: song.album.clone(),
        cover: song.cover.clone(),
        square: song.square.clone(),
        playing,
        position,
        duration,
        at: Instant::now(),
        rate,
        can_next: c.IsNextEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_seek: c.IsPlaybackPositionEnabled()? && duration > 0.0,
        repeat: c.IsRepeatEnabled().is_ok_and(|on| on).then(|| repeat(s)),
        shuffle: c.IsShuffleEnabled().is_ok_and(|on| on).then(|| shuffled(s)),
        live,
        chosen,
        others,
    })
}

/// When to go on if nobody says anything, and with what. `look`: the next song should have all its pieces by then, `due`: it
/// may be time for another player. While the one that is shown is `away` there is nobody to ask for the song. That waits until
/// it is back: what is due and cannot be done would be due again at once, on and on, and keep a processor busy.
fn alarm(look: Option<Instant>, due: Option<Instant>, away: bool) -> Option<(Instant, Cmd)> {
    let look = look.filter(|_| !away).map(|t| (t, Cmd::Song));
    look.into_iter().chain(due.map(|t| (t, Cmd::Look))).min_by_key(|a| a.0)
}

/// How long to wait before the service is asked again, after so many times in vain.
fn pause(tries: u32) -> Duration {
    Duration::from_secs(if tries < 30 { 1 } else { 30 })
}

/// `only`: places for music and nothing else.
pub fn start(post: Post<Option<Track>>, post_players: Post<Vec<Player>>, only: bool) -> Sender<Cmd> {
    listen(post, post_players, only, true)
}
/// `windows`: ask it for its players. A test goes without, or it would show the music of whoever sits there.
pub fn listen(post: Post<Option<Track>>, post_players: Post<Vec<Player>>, only: bool, windows: bool) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::urgent_thread("media", move || {
        // At log-on we may be there before the service that knows. It can also be down for longer, and whoever gives up shows no
        // music until the next start.
        let mut tries = 0;
        let m = loop {
            if !windows {
                break None;
            }
            let asked = Manager::RequestAsync().and_then(|ask| {
                within(ANSWER, |to| {
                    ask.when(move |m| {
                        to.give(m);
                    })
                })
            });
            match asked {
                Ok(m) => break Some(m),
                Err(_) => std::thread::sleep(pause(tries)),
            }
            tries += 1;
        };
        if let Some(m) = &m {
            let send = own.clone();
            let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                let _ = send.send(Cmd::Sessions);
                Ok(())
            }));
            let send = own.clone();
            let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
                let _ = send.send(Cmd::Sessions);
                Ok(())
            }));
        }
        let mut watch: Option<Watch> = None;
        // Which of them is shown, and when to think about that again.
        let (mut choice, mut pick, mut due) = (Stage::default(), Pick::default(), None::<Instant>);
        choice.only(only);
        // The tab, since when it names this song, and until when that waits for its cover.
        let (mut tab, mut named) = (None::<Box<Tab>>, Instant::now());
        // Since when it is silent.
        let mut stopped = None::<Instant>;
        let mut song = Song::default();
        // A song is told in pieces. Until all of the next is there the last one stays, but only so long.
        let mut patience = Patience::default();
        let mut look: Option<Instant> = None;
        // A browser has other things to name between two songs. When somebody last wanted another one.
        let (mut between, mut asked) = (Between::default(), None::<Instant>);
        // The app that is shown, and whether it has ever had a picture.
        let mut shown = (String::new(), false);
        let mut last: Option<Track> = None;
        let mut clock = Clock::default();
        // That nothing plays is worth knowing too, once.
        let mut silent = true;
        let mut cmd = Cmd::Sessions;
        let mut transports: Vec<Transport> = Vec::new();
        let mut players: Vec<Player> = Vec::new();
        let mut sequence = 0;
        loop {
            if cmd == Cmd::Sessions {
                let mut all: Vec<Session> = m.as_ref().and_then(|m| m.GetSessions().ok()).map(|v| v.into_iter().collect()).unwrap_or_default();
                // The one Windows would take comes first: with nothing else to go by it is that.
                if let Some(Ok(first)) = m.as_ref().map(|m| m.GetCurrentSession()) {
                    all.sort_by_key(|s| *s != first);
                }
                // A stale click must never control a replacement session, so a number is never used again.
                let mut old = std::mem::take(&mut transports);
                transports = all
                    .into_iter()
                    .filter_map(|s| match old.iter().position(|t| t.session == s) {
                        Some(i) => Some(old.swap_remove(i)),
                        None => {
                            sequence += 1;
                            Transport::new(sequence, s, &own).ok()
                        }
                    })
                    .collect();
            }
            if let Cmd::Preview(key, button) = cmd {
                if let Some(p) = transports.iter().find(|p| p.key == key) {
                    let _ = p.press(button);
                }
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Players) {
                let next: Vec<_> = transports.iter().filter_map(|p| p.state().ok()).collect();
                if players != next {
                    players = next;
                    post_players(players.clone());
                }
            }
            let name = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            let now = Instant::now();
            let mut told = false;
            match &mut cmd {
                Cmd::Tab(t, closed) => {
                    let t = t.take();
                    if tab.as_ref().map(|t| &t.id) != t.as_ref().map(|t| &t.id) {
                        named = now;
                    }
                    stopped = t.as_ref().filter(|t| !t.says.playing).map(|_| stopped.unwrap_or(now));
                    choice.tab(now, t.as_ref().map(|t| t.says.clone()), *closed);
                    (tab, told) = (t, true);
                }
                Cmd::Only(on) => choice.only(*on),
                Cmd::Choose(key) => choice.choose(*key),
                Cmd::Other => choice.other(pick.shown),
                Cmd::Free => choice.free(),
                Cmd::Ours => choice.song(now),
                _ => {}
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Players | Cmd::Choose(_) | Cmd::Other | Cmd::Free | Cmd::Ours | Cmd::Look | Cmd::Tab(..) | Cmd::Only(_)) {
                // To the letter, as the tab tells what the browser hears.
                let names: Vec<_> = players.iter().map(|p| transports.iter().find(|t| t.key == p.key).map(|t| t.said.lock().unwrap().clone()).unwrap_or_default()).collect();
                let list: Vec<_> = players.iter().zip(&names).map(|(p, (title, artist, _))| Heard { key: p.key, app: &p.app, title, artist, playing: p.playing }).collect();
                pick = choice.look(now, &list);
                due = pick.due;
                match pick.shown.filter(|k| *k != TAB).map(|k| transports.iter().find(|t| t.key == k)) {
                    Some(Some(t)) if watch.as_ref().is_none_or(|w| w.session != t.session) => {
                        watch = Watch::new(t.session.clone(), &own).ok();
                        cmd = Cmd::Song;
                    }
                    // It has just gone, and may be back in a moment.
                    Some(_) => {}
                    None if watch.is_some() => {
                        watch = None;
                        cmd = Cmd::Song;
                    }
                    None => {}
                }
            }
            match cmd {
                Cmd::Next | Cmd::Prev => asked = Some(now),
                Cmd::Toggle | Cmd::Choose(_) | Cmd::Other | Cmd::Free => asked = None,
                _ => {}
            }
            if let Some(w) = &watch {
                let s = &w.session;
                let _ = match cmd {
                    Cmd::Toggle => s.TryTogglePlayPauseAsync().map(|_| ()),
                    Cmd::Next => s.TrySkipNextAsync().map(|_| ()),
                    Cmd::Prev => s.TrySkipPreviousAsync().map(|_| ()),
                    Cmd::Repeat => s
                        .TryChangeAutoRepeatModeAsync(match repeat(s) {
                            Repeat::Off => Mode::List,
                            Repeat::All => Mode::Track,
                            Repeat::One => Mode::None,
                        })
                        .map(|_| ()),
                    Cmd::Shuffle => s.TryChangeShuffleActiveAsync(!shuffled(s)).map(|_| ()),
                    Cmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                    _ => Ok(()),
                };
            }
            // The last thing it said stays until it is back or another one takes its place.
            let on_tab = pick.shown == Some(TAB);
            let away = pick.shown.is_some_and(|k| if on_tab { tab.is_none() } else { !transports.iter().any(|t| t.key == k) });
            let others = || {
                pick.others
                    .iter()
                    .filter_map(|k| match tab.as_ref().filter(|_| *k == TAB) {
                        Some(t) => Some(Other { key: TAB, app: TUBE.into(), title: t.says.song.0.clone(), artist: t.says.song.1.clone(), album: !t.album.is_empty(), playing: t.says.playing }),
                        None => {
                            players.iter().find(|p| p.key == *k).map(|p| Other { key: p.key, app: p.app.clone(), title: p.title.clone(), artist: p.artist.clone(), album: p.album, playing: p.playing })
                        }
                    })
                    .collect::<Vec<_>>()
            };
            let mut bare = None::<Instant>;
            if let Some(t) = tab.as_ref().filter(|_| on_tab) {
                (look, patience, song) = (None, Patience::default(), Song::default());
                between.over();
                match tab_track(t, last.as_ref(), named, now, &pick, others()) {
                    Err(until) => bare = Some(until),
                    Ok(mut new) => {
                        if let Some(until) = stopped.map(|s| s + BLINK).filter(|u| now < *u && last.as_ref().is_some_and(|l| l.key == TAB && l.playing)) {
                            (new.playing, bare) = (true, Some(until));
                        }
                        shown = (TUBE.into(), new.cover.is_some());
                        let new = Some(new);
                        // Whoever pressed a button did not wait for the page. If nothing came of it, that has to be said as well. But
                        // while it may only be a blink it is not known yet: "it plays" would undo the pause that was just asked for.
                        let unsure = bare.is_some() && new.as_ref().zip(last.as_ref()).is_some_and(|(n, l)| n.same(l));
                        if !unsure && (told || new != last) || silent {
                            (silent, last) = (false, new.clone());
                            post(new);
                        }
                    }
                }
            }
            let next = match &watch {
                Some(_) if away => None,
                Some(w) if cmd == Cmd::Song => {
                    let new = {
                        let app = name(&w.session);
                        Song::read(&w.session, &app, &song).ok().map(|s| (app, s))
                    };
                    if new.is_none() {
                        // It will say when there is something again; asking on and on would keep this thread busy.
                        (look, patience) = (None, Patience::default());
                    }
                    new
                }
                Some(_) => None,
                None => {
                    // It has been waited for already.
                    (look, patience, song) = (None, Patience::default(), Song::default());
                    None
                }
            };
            if let Some((app, next)) = next {
                let other = last.is_none() || app != shown.0;
                let turn = last.as_ref().filter(|l| !other && !smooth_core::music::is_spotify(&l.app) && (&next.title, &next.artist) != (&song.title, &song.artist)).map(|l| Turn {
                    other: true,
                    playing: !next.title.is_empty() && next.title != smooth_core::sites::TUBE && watch.as_ref().is_some_and(|w| plays(&w.session)),
                    was_playing: l.playing,
                    asked: asked.is_some_and(|a| a.elapsed() < ASKED),
                    ..Default::default()
                });
                if let Some(w) = turn.and_then(|t| between.wait(Instant::now(), &t)) {
                    // The next one is waited for from when it is there.
                    (look, patience) = (Some(Instant::now() + w), Patience::default());
                } else {
                    let wait = patience.wait(Instant::now(), &next.seen(&song, other, last.is_some(), shown.1));
                    look = wait.map(|w| Instant::now() + w);
                    if wait.is_none() {
                        shown = (app, next.cover.is_some() || shown.1 && !other);
                        song = next;
                    }
                }
            }
            if look.is_none() && !away && !on_tab {
                let new = last.as_ref().is_none_or(|l| (&l.app, &l.title, &l.artist) != (&shown.0, &song.title, &song.artist));
                let now = watch.as_ref().and_then(|w| read(pick.shown.unwrap_or(0), &w.session, &song, pick.chosen, others(), &mut clock, new).ok()).filter(|t| !t.title.is_empty());
                let turn = last.as_ref().filter(|l| watch.is_some() && !smooth_core::music::is_spotify(&l.app)).and_then(|l| match &now {
                    Some(n) => (!new).then(|| Turn { playing: n.playing, was_playing: l.playing, length: l.duration > 0.0 && (n.duration - l.duration).abs() > 1.5, ..Default::default() }),
                    // It does not answer: Windows will say in a moment that it has gone, or it is back.
                    None => Some(Turn { other: true, was_playing: l.playing, asked: asked.is_some_and(|a| a.elapsed() < ASKED), ..Default::default() }),
                });
                if let Some(w) = turn.and_then(|t| between.wait(Instant::now(), &t)) {
                    look = Some(Instant::now() + w);
                } else if now != last || std::mem::take(&mut silent) {
                    between.over();
                    silent = false;
                    last = now.clone();
                    post(now);
                }
            }
            cmd = match alarm(look, due.into_iter().chain(bare).min(), away) {
                Some((t, then)) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) => then,
                    Err(_) => break,
                },
                None => match rx.recv() {
                    Ok(c) => c,
                    Err(_) => break,
                },
            };
            // Players announce every change several times over.
            while cmd == Cmd::Changed {
                match rx.try_recv() {
                    Ok(c) => cmd = c,
                    Err(_) => break,
                }
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_service_is_asked_until_it_is_there() {
        assert_eq!((0..30).map(pause).sum::<Duration>(), Duration::from_secs(30));
        assert_eq!(pause(5000), Duration::from_secs(30), "seldom, but for ever");
    }
    #[test]
    fn a_player_that_never_answers_does_not_hold_up_the_others() {
        let (kept, short, begun) = (std::cell::RefCell::new(vec![]), Duration::from_millis(50), Instant::now());
        let never = within::<u32>(short, |to| {
            kept.borrow_mut().push(to);
            Ok(())
        });
        assert!(never.is_err() && begun.elapsed() >= short && begun.elapsed() < Duration::from_secs(3));
        // It says something after all, and nobody waits any more.
        assert!(!kept.take().remove(0).give(Ok(1)));
        let later = within(Duration::from_secs(20), |to| {
            std::thread::spawn(move || to.give(Ok(7)));
            Ok(())
        });
        assert_eq!(later, Ok(7));
        // Gone without a word is no reason to wait either.
        assert!(within::<u32>(Duration::from_secs(20), |_| Ok(())).is_err() && begun.elapsed() < Duration::from_secs(10));
    }
    fn tab(title: &str, id: &str, cover: Option<Arc<Pixels>>, coming: bool) -> Tab {
        let song = (title.to_string(), "Ada".to_string());
        let says = Says { heard: song.clone(), song, playing: true };
        let (position, at) = (3.0, Instant::now());
        Tab { says, id: id.into(), album: String::new(), cover, coming, small: None, position, at, duration: 200.0, rate: 1.0, live: false, can_next: true, can_prev: true, can_seek: true }
    }
    fn plain(side: u32) -> Arc<Pixels> {
        Arc::new(Pixels { w: side, h: side, bgra: vec![255; (side * side * 4) as usize] })
    }
    #[test]
    fn a_song_comes_with_its_cover_and_the_finer_one_takes_over() {
        let (now, pick) = (Instant::now(), Pick::default());
        let at = |ms| now + Duration::from_millis(ms);
        let show = |t: &Tab, last: Option<&Track>, ms| tab_track(t, last, now, at(ms), &pick, vec![]);
        let (small, large) = (plain(150), plain(544));
        // It was seen through the browser before, with a small picture: that stays until the other one is there.
        let mut before = show(&tab("One (Official Video)", "a", None, false), None, 0).unwrap();
        (before.key, before.app, before.cover) = (4, "Chrome".into(), Some(small.clone()));
        let one = show(&tab("One", "a", None, true), Some(&before), 0).unwrap();
        assert!(Arc::ptr_eq(one.cover.as_ref().unwrap(), &small) && one.key == TAB && one.app == TUBE);
        let fine = show(&tab("One", "a", Some(large.clone()), false), Some(&one), 90).unwrap();
        assert!(Arc::ptr_eq(fine.cover.as_ref().unwrap(), &large));
        // The next song waits for its own, but not for ever, and then takes a small one if there is one.
        let next = tab("Two", "b", None, true);
        assert_eq!(show(&next, Some(&fine), 0).unwrap_err(), at(450));
        assert!(show(&next, Some(&fine), 450).unwrap().cover.is_none());
        let next = Tab { small: Some(small.clone()), ..next };
        assert!(show(&next, Some(&fine), 0).is_err());
        assert!(Arc::ptr_eq(show(&next, Some(&fine), 450).unwrap().cover.as_ref().unwrap(), &small));
        // One without any does not wait, and none is kept that belongs to another song.
        assert!(show(&tab("Three", "c", None, false), Some(&fine), 0).unwrap().cover.is_none());
    }
    /// The thread itself, without the players of Windows.
    #[test]
    fn the_tab_is_a_player_of_its_own() {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let to = listen(Arc::new(move |t| _ = tx.lock().unwrap().send(t)), Arc::new(|_| ()), true, false);
        let soon = Duration::from_secs(5);
        assert!(rx.recv_timeout(soon).unwrap().is_none(), "nothing plays");
        let begun = Instant::now();
        to.send(Cmd::Tab(Some(Box::new(tab("One", "a", None, true))), false)).unwrap();
        to.send(Cmd::Tab(Some(Box::new(tab("One", "a", Some(plain(544)), false))), false)).unwrap();
        let t = rx.recv_timeout(soon).unwrap().unwrap();
        assert!(t.key == TAB && t.cover.is_some() && t.duration == 200.0, "once, and with its cover");
        assert!(begun.elapsed() < COVER);
        // It says the same again after a button that did nothing.
        to.send(Cmd::Tab(Some(Box::new(tab("One", "a", t.cover.clone(), false))), false)).unwrap();
        assert!(rx.recv_timeout(soon).unwrap().is_some_and(|n| n.same(&t)));
        // Silent for a moment, and then for good.
        let quiet = || {
            let mut q = tab("One", "a", t.cover.clone(), false);
            q.says.playing = false;
            Cmd::Tab(Some(Box::new(q)), false)
        };
        to.send(quiet()).unwrap();
        to.send(Cmd::Tab(Some(Box::new(tab("One", "a", t.cover.clone(), false))), false)).unwrap();
        assert!(rx.recv_timeout(soon).unwrap().unwrap().playing, "it goes on");
        assert!(rx.recv_timeout(2 * BLINK).is_err(), "and nobody hears of the blink");
        to.send(quiet()).unwrap();
        assert!(!rx.recv_timeout(soon).unwrap().unwrap().playing, "whoever pressed pause never hears that it plays");
        // No buttons here, and no news either.
        to.send(Cmd::Toggle).unwrap();
        to.send(Cmd::Look).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        to.send(Cmd::Tab(None, true)).unwrap();
        assert!(rx.recv_timeout(soon).unwrap().is_none());
    }
    #[test]
    fn nobody_is_asked_for_a_song_who_has_just_gone() {
        let now = Instant::now();
        let at = |ms: u64| Some(now + Duration::from_millis(ms));
        assert_eq!(alarm(at(5), at(9), false), at(5).map(|t| (t, Cmd::Song)));
        assert_eq!(alarm(at(5), at(9), true), at(9).map(|t| (t, Cmd::Look)), "it may be back by then");
        assert_eq!(alarm(at(9), at(5), false), at(5).map(|t| (t, Cmd::Look)));
        assert_eq!((alarm(at(5), None, true), alarm(None, None, false)), (None, None), "somebody will say something");
    }
}
