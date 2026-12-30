// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Everybody who plays something: the players Windows knows of, and the tab with YouTube Music, which speaks for itself by way of
//! our extension. A browser tells Windows about one of its pages only, the one that has begun last. So a video in another tab takes
//! the place of the music there, and as long as the music has that place it would be shown twice. Here the tab is a player like the
//! others, and what the browser says about the same song is left out.
use crate::music::is_spotify;
use crate::players::{tidy, Pick, Players, Seen};
use crate::sites::{installed, names_tube, same_song};
use std::time::{Duration, Instant};

/// The number of the tab. Windows' players are counted from 1.
pub const TAB: u64 = u64::MAX;
/// The page and the browser do not name the next song at the same moment.
const AGREE: Duration = Duration::from_millis(1500);
/// So long a browser may go on about a tab that was closed.
const SHUT: Duration = Duration::from_secs(6);
/// The names of the songs of late. The browser may be behind.
const NAMES: usize = 6;

/// One that Windows knows of, as it says it.
#[derive(Clone, Copy, Debug)]
pub struct Session<'a> {
    pub key: u64,
    pub app: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub playing: bool,
}
/// What the tab says: its song as we show it, and as the browser hears it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Says {
    pub song: (String, String),
    pub heard: (String, String),
    pub playing: bool,
}
/// A player of Windows that only repeats the tab.
struct Echo {
    key: u64,
    /// Since when it says something else.
    strange: Option<Instant>,
}

#[derive(Default)]
pub struct Stage {
    players: Players,
    tab: Option<Says>,
    names: Vec<(String, String)>,
    /// When the tab was closed.
    shut: Option<Instant>,
    echoes: Vec<Echo>,
    only: bool,
    there: Vec<u64>,
}
impl Stage {
    /// Nothing but places for music: YouTube Music with our extension, or installed as an app, and Spotify.
    pub fn only(&mut self, on: bool) {
        self.only = on;
        if on {
            self.players.only_music();
        }
    }
    /// The tab says something. `None`: there is none any more. If it was not `closed`, only nobody tells about it now, and then the
    /// browser is asked again.
    pub fn tab(&mut self, now: Instant, says: Option<Says>, closed: bool) {
        if let Some(s) = &says {
            self.shut = None;
            for n in [&s.song, &s.heard] {
                if !n.0.is_empty() && !self.names.contains(n) {
                    self.names.push(n.clone());
                }
            }
            let old = self.names.len().saturating_sub(NAMES);
            self.names.drain(..old);
        } else if self.tab.is_some() {
            if closed {
                self.shut = Some(now);
            } else {
                if let Some(e) = self.echoes.first() {
                    self.players.becomes(TAB, e.key);
                }
                self.echoes.clear();
            }
        }
        self.tab = says;
    }
    pub fn choose(&mut self, key: u64) {
        self.players.choose(key);
    }
    /// The one after the one that is shown.
    pub fn other(&mut self, shown: Option<u64>) {
        let next = self.there.iter().find(|k| Some(**k) > shown).or(self.there.first());
        next.copied().into_iter().for_each(|k| self.players.choose(k));
    }
    pub fn free(&mut self) {
        self.players.free();
    }
    pub fn song(&mut self, now: Instant) {
        self.players.song(now);
    }

    pub fn look(&mut self, now: Instant, list: &[Session]) -> Pick {
        let mut due: Vec<Instant> = vec![];
        self.shut = self.shut.filter(|s| now < *s + SHUT);
        if self.tab.is_none() && self.shut.is_none() {
            self.names.clear();
            self.echoes.clear();
        }
        self.echoes.retain(|e| list.iter().any(|s| s.key == e.key));
        let mut own = vec![];
        for s in list {
            if self.echo(now, s, &mut due) {
                if self.tab.is_some() {
                    self.players.becomes(s.key, TAB);
                } else {
                    due.extend(self.shut.map(|s| s + SHUT));
                }
            } else {
                let music = is_spotify(s.app) || installed(s.app).is_some();
                own.push(Seen { key: s.key, app: s.app, playing: s.playing, named: !tidy(s.title, s.artist).0.is_empty(), music });
            }
        }
        own.retain(|s| s.music || !self.only);
        if let Some(t) = &self.tab {
            own.insert(0, Seen { key: TAB, app: crate::sites::TUBE, playing: t.playing, named: !t.song.0.is_empty(), music: true });
        }
        self.there = own.iter().map(|s| s.key).collect();
        self.there.sort_unstable();
        let mut pick = self.players.look(now, &own);
        pick.due = due.into_iter().chain(pick.due).filter(|t| *t > now).min();
        pick
    }
    /// Is it the tab that is heard there?
    fn echo(&mut self, now: Instant, s: &Session, due: &mut Vec<Instant>) -> bool {
        if self.names.is_empty() || is_spotify(s.app) {
            return false;
        }
        let at = self.echoes.iter().position(|e| e.key == s.key);
        if self.repeats(s) {
            match at {
                Some(i) => self.echoes[i].strange = None,
                None => self.echoes.push(Echo { key: s.key, strange: None }),
            }
            return true;
        }
        let Some(i) = at else { return false };
        if s.title.is_empty() {
            return true;
        }
        let until = *self.echoes[i].strange.get_or_insert(now) + AGREE;
        if now < until {
            due.push(until);
            return true;
        }
        self.echoes.remove(i);
        false
    }
    fn repeats(&self, s: &Session) -> bool {
        if names_tube(s.title) {
            return true;
        }
        let (title, by) = tidy(s.title, s.artist);
        let by = by.to_lowercase();
        let from = |a: &str| {
            let a = a.to_lowercase();
            a.is_empty() || by.is_empty() || a.contains(&by) || by.contains(&a)
        };
        !title.is_empty() && self.names.iter().any(|(t, a)| same_song(t, &title) && from(a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHROME: (u64, &str) = (2, "Chrome");
    const SPOTIFY: (u64, &str) = (1, "Spotify.exe");
    /// A video on X: whoever posted it, and what they wrote.
    const X: (&str, &str) = ("Look at this dog", "Someone on X");
    const SONG: (&str, &str) = ("Slow Light", "Ada");
    const NEXT: (&str, &str) = ("Harbour (feat. Bo)", "Ada, Bo");

    struct Test {
        start: Instant,
        s: Stage,
        last: Pick,
    }
    type One<'a> = ((u64, &'a str), (&'a str, &'a str), bool);
    impl Test {
        fn new() -> Test {
            Test { start: Instant::now(), s: Stage::default(), last: Pick::default() }
        }
        fn time(&self, s: f64) -> Instant {
            self.start + Duration::from_secs_f64(s)
        }
        fn tab(&mut self, at: f64, song: (&str, &str), playing: bool) {
            let song = (song.0.to_string(), song.1.to_string());
            let heard = (song.0.split(" (").next().unwrap().to_string(), song.1.split(',').next().unwrap().to_string());
            self.s.tab(self.time(at), Some(Says { song, heard, playing }), false);
        }
        fn at(&mut self, s: f64, list: &[One]) -> Option<u64> {
            let list: Vec<_> = list.iter().map(|((key, app), (title, artist), playing)| Session { key: *key, app, title, artist, playing: *playing }).collect();
            self.last = self.s.look(self.time(s), &list);
            self.last.shown
        }
        /// It looks again whenever it wanted to, until then.
        fn until(&mut self, to: f64, list: &[One]) -> Option<u64> {
            while let Some(d) = self.last.due.filter(|d| *d <= self.time(to)) {
                let s = d.duration_since(self.start).as_secs_f64();
                self.at(s, list);
            }
            self.last.shown
        }
    }

    #[test]
    fn a_video_on_x_never_takes_the_place_of_music_that_plays() {
        let mut t = Test::new();
        t.tab(0.0, SONG, true);
        assert_eq!(t.at(0.0, &[(CHROME, SONG, true)]), Some(TAB));
        assert!(t.last.others.is_empty() && t.last.due.is_none(), "the browser says the same once more");
        // The video begins: the browser tells Windows about it, and about nothing else.
        let list = [(CHROME, X, true)];
        assert_eq!(t.at(60.0, &list), Some(TAB));
        assert!(t.last.others.is_empty());
        assert_eq!(t.until(3000.0, &list), Some(TAB));
        assert_eq!((&t.last.others[..], t.last.due), (&[2][..], None), "it is another one that plays, and then nobody waits for anything");
        // The next song meanwhile, and a pause of a moment while it loads.
        t.tab(3000.0, NEXT, false);
        assert_eq!(t.at(3000.0, &list), Some(TAB));
        t.tab(3001.0, NEXT, true);
        assert_eq!(t.at(3001.0, &list), Some(TAB));
        assert_eq!(t.until(3100.0, &list), Some(TAB));
        // The video is over: the browser is back at the song, and has not heard of the next one yet.
        assert_eq!(t.at(3200.0, &[(CHROME, ("Slow Light", "Ada"), true)]), Some(TAB));
        assert!(t.last.others.is_empty(), "at once: it is no second player any more");
        assert_eq!(t.at(3200.2, &[(CHROME, ("Harbour", "Ada"), true)]), Some(TAB));
        assert!(t.last.others.is_empty() && t.last.due.is_none());
    }
    #[test]
    fn music_that_is_paused_makes_way_after_a_while_and_comes_back_when_it_goes_on() {
        let mut t = Test::new();
        t.tab(0.0, SONG, true);
        t.at(0.0, &[(CHROME, SONG, true)]);
        t.tab(100.0, SONG, false);
        assert_eq!(t.at(100.0, &[(CHROME, SONG, false)]), Some(TAB));
        assert_eq!(t.until(1000.0, &[(CHROME, SONG, false)]), Some(TAB));
        let list = [(CHROME, X, true)];
        assert_eq!(t.at(1000.0, &list), Some(TAB));
        assert_eq!(t.until(1004.0, &list), Some(TAB), "it has to be meant");
        assert_eq!(t.until(1010.0, &list), Some(2));
        assert_eq!(t.last.others, [TAB]);
        // The music goes on while the video plays.
        t.tab(1100.0, SONG, true);
        assert_eq!(t.at(1100.0, &list), Some(2));
        assert_eq!(t.until(1104.0, &list), Some(TAB));
        // And the video ends while the music is paused.
        t.tab(1200.0, SONG, false);
        t.at(1200.0, &list);
        assert_eq!(t.until(1220.0, &list), Some(2));
        assert_eq!(t.at(1300.0, &[(CHROME, SONG, false)]), Some(TAB), "at once, and not a copy of it first");
        assert!(t.last.others.is_empty());
    }
    #[test]
    fn whoever_wants_the_video_gets_it() {
        let mut t = Test::new();
        t.tab(0.0, SONG, true);
        t.at(0.0, &[(CHROME, SONG, true)]);
        let list = [(CHROME, X, true)];
        t.at(10.0, &list);
        t.until(20.0, &list);
        t.s.other(t.last.shown);
        assert_eq!(t.at(20.0, &list), Some(2));
        assert!(t.last.chosen);
        // The video is over, and with it that choice.
        assert_eq!(t.at(30.0, &[(CHROME, SONG, true)]), Some(TAB));
        assert!(!t.last.chosen);
        t.at(40.0, &list);
        assert_eq!(t.until(90.0, &list), Some(TAB));
    }
    #[test]
    fn the_extension_comes_later_and_goes_earlier() {
        let mut t = Test::new();
        // Without it everything is as it was.
        assert_eq!(t.at(0.0, &[(CHROME, SONG, true), (SPOTIFY, NEXT, false)]), Some(2));
        t.tab(2.0, SONG, true);
        assert_eq!(t.at(2.0, &[(CHROME, SONG, true), (SPOTIFY, NEXT, false)]), Some(TAB), "the same player, and nothing is waited for");
        assert_eq!(t.last.others, [1]);
        // The line breaks off, and the tab plays on.
        t.s.tab(t.time(50.0), None, false);
        assert_eq!(t.at(50.0, &[(CHROME, SONG, true), (SPOTIFY, NEXT, false)]), Some(2));
        assert_eq!(t.last.others, [1]);
        // Two songs: there the browser is asked, as with an extension that says nothing of all this.
        assert_eq!(t.at(60.0, &[(CHROME, X, true), (SPOTIFY, NEXT, false)]), Some(2));
    }
    #[test]
    fn a_tab_that_is_closed_is_gone() {
        let mut t = Test::new();
        t.tab(0.0, SONG, true);
        t.at(0.0, &[(CHROME, SONG, true)]);
        t.s.tab(t.time(10.0), None, true);
        assert_eq!(t.at(10.0, &[(CHROME, SONG, true)]), Some(TAB), "it may only load again");
        assert_eq!(t.until(11.5, &[(CHROME, SONG, false)]), None, "and what the browser still says of it is not shown");
        assert_eq!(t.at(13.0, &[]), None);
        assert_eq!(t.until(60.0, &[]), None);
        assert_eq!(t.last.due, None);
        // It loads again.
        let mut t = Test::new();
        t.tab(0.0, SONG, true);
        t.at(0.0, &[(CHROME, SONG, true), (SPOTIFY, NEXT, false)]);
        t.s.tab(t.time(10.0), None, true);
        assert_eq!(t.at(10.0, &[(SPOTIFY, NEXT, false)]), Some(TAB));
        t.tab(11.0, SONG, false);
        assert_eq!(t.at(11.0, &[(CHROME, ("Slow Light | YouTube Music", ""), false), (SPOTIFY, NEXT, false)]), Some(TAB));
        assert_eq!(t.last.others, [1], "the page has not named its song yet, and is no other one");
        // Closed while a video plays.
        t.s.tab(t.time(20.0), None, true);
        t.at(20.0, &[(CHROME, X, true), (SPOTIFY, NEXT, false)]);
        assert_eq!(t.until(30.0, &[(CHROME, X, true), (SPOTIFY, NEXT, false)]), Some(2));
    }
    #[test]
    fn of_two_places_for_music_the_one_started_last() {
        let mut t = Test::new();
        t.tab(0.0, SONG, true);
        t.at(0.0, &[(CHROME, SONG, true)]);
        let list = [(CHROME, X, true), (SPOTIFY, NEXT, true)];
        assert_eq!(t.at(60.0, &list), Some(TAB));
        assert_eq!(t.until(67.0, &list), Some(TAB));
        assert_eq!(t.until(80.0, &list), Some(1), "as ever between two that play music");
        // Spotify stops: the music in the tab, and not the video, although that one began later.
        let list = [(CHROME, X, true), (SPOTIFY, NEXT, false)];
        assert_eq!(t.at(100.0, &list), Some(1));
        assert_eq!(t.until(120.0, &list), Some(TAB));
        // And a song of Spotify with the same name is no copy.
        t.at(130.0, &[(SPOTIFY, SONG, true)]);
        assert_eq!(t.until(135.0, &[(SPOTIFY, SONG, true)]), Some(TAB));
        assert_eq!(t.last.others, [1]);
    }
    #[test]
    fn spotify_keeps_its_place_as_well() {
        let mut t = Test::new();
        assert_eq!(t.at(0.0, &[(SPOTIFY, SONG, true)]), Some(1));
        let list = [(SPOTIFY, SONG, true), (CHROME, X, true)];
        t.at(10.0, &list);
        assert_eq!(t.until(900.0, &list), Some(1));
        // A video is shown, and then somebody puts music on.
        let mut t = Test::new();
        t.at(0.0, &[(CHROME, X, true), (SPOTIFY, SONG, false)]);
        t.at(30.0, &[(CHROME, X, true), (SPOTIFY, SONG, true)]);
        assert_eq!(t.until(32.9, &[(CHROME, X, true), (SPOTIFY, SONG, true)]), Some(2));
        assert_eq!(t.until(33.1, &[(CHROME, X, true), (SPOTIFY, SONG, true)]), Some(1));
    }
    #[test]
    fn only_music_and_nothing_else_ever() {
        let mut t = Test::new();
        t.at(0.0, &[(CHROME, X, true)]);
        assert_eq!(t.last.shown, Some(2));
        t.s.only(true);
        assert_eq!(t.at(1.0, &[(CHROME, X, true)]), None, "at once");
        // YouTube Music without the extension looks like any other page, and installed as an app it does not.
        assert_eq!(t.at(2.0, &[(CHROME, ("Slow Light", "Ada"), true)]), None);
        assert_eq!(t.at(3.0, &[(CHROME, X, true), ((5, "Chrome._crx_cinhimbnkkhhklpknlkffjgod"), SONG, true)]), Some(5));
        t.at(4.0, &[(CHROME, X, true)]);
        assert_eq!(t.until(20.0, &[(CHROME, X, true)]), None);
        t.tab(20.0, SONG, false);
        assert_eq!(t.at(20.0, &[(CHROME, X, true)]), Some(TAB));
        assert_eq!(t.until(500.0, &[(CHROME, X, true)]), Some(TAB), "paused, and still no video");
        assert!(t.last.others.is_empty());
        t.s.other(t.last.shown);
        assert_eq!(t.at(501.0, &[(CHROME, X, true)]), Some(TAB));
        t.s.only(false);
        t.s.free();
        t.at(502.0, &[(CHROME, X, true)]);
        assert_eq!(t.until(520.0, &[(CHROME, X, true)]), Some(2));
    }
    #[test]
    fn the_same_name_by_somebody_else_is_no_copy() {
        let mut t = Test::new();
        t.tab(0.0, SONG, true);
        let list = [(CHROME, ("Slow Light", "Another Channel"), true)];
        t.at(0.0, &list);
        t.until(20.0, &list);
        assert_eq!((t.last.shown, &t.last.others[..]), (Some(TAB), &[2][..]));
    }
}
