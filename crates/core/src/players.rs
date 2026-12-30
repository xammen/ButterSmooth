// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Several apps play at once: which of them the bar shows. Windows only knows which one was touched last, so with a browser
//! open the bar would jump to every preview and back. Here somebody has to mean it: what plays wins, but not for a moment,
//! and what the user has chosen stays. Places for music come before everything else that plays.
use crate::music::is_spotify;
use std::time::{Duration, Instant};

/// One that begins while the other goes on playing: a preview or an advertisement is over by then.
pub const STEAL: Duration = Duration::from_secs(8);
/// One that begins while the other is paused.
pub const SURE: Duration = Duration::from_secs(3);
/// Whoever pauses may go on in a moment.
pub const KEEP: Duration = Duration::from_secs(5);
/// From one song to the next many players stop for a moment. They have not started again after that.
const BLIP: Duration = Duration::from_secs(2);
/// From one video to the next a browser may close the player and open another one.
const AWAY: Duration = Duration::from_millis(1200);
/// So long it is remembered that this one had been chosen.
const BACK: Duration = Duration::from_secs(10);
/// A second one is worth mentioning once it is there to stay.
const HERE: Duration = Duration::from_millis(1500);
/// After a click on a song in the bar it takes a moment until it plays.
const SOON: Duration = Duration::from_secs(10);

/// What is known about one of them now.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub key: u64,
    pub app: &'a str,
    pub playing: bool,
    /// It says what it has. Without a title there is nothing to show.
    pub named: bool,
    /// A place for music and nothing else. While it plays no video takes its place.
    pub music: bool,
}
#[derive(Clone, Debug)]
struct Known {
    key: u64,
    app: String,
    named: bool,
    music: bool,
    playing: bool,
    /// When it began to play, short breaks aside, and when it stopped.
    since: Option<Instant>,
    until: Option<Instant>,
    /// `None`: it was there before anybody looked.
    came: Option<Instant>,
    left: Option<Instant>,
}
impl Known {
    /// A break between two songs is none.
    fn plays(&self, now: Instant) -> bool {
        self.playing || self.left.is_none() && self.until.is_some_and(|u| now < u + BLIP)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pick {
    /// This one may have gone a moment ago. Then the bar stays as it is.
    pub shown: Option<u64>,
    /// The others, the most likely first.
    pub others: Vec<u64>,
    /// The user has chosen the one that is shown.
    pub chosen: bool,
    /// Look again then, even if nobody says anything.
    pub due: Option<Instant>,
}

#[derive(Default)]
pub struct Players {
    all: Vec<Known>,
    shown: Option<u64>,
    chosen: Option<u64>,
    /// A song was started from here, until when it is waited for.
    songs: Option<Instant>,
    /// Since when anybody looks.
    looked: Option<Instant>,
}
impl Players {
    /// This one, until it ends or another one is chosen.
    pub fn choose(&mut self, key: u64) {
        if self.all.iter().any(|k| k.key == key && k.left.is_none()) {
            (self.chosen, self.songs) = (Some(key), None);
        }
    }
    /// Whichever plays, as before.
    pub fn free(&mut self) {
        self.chosen = None;
    }
    /// Somebody started a song of Spotify in ButterSmooth. No need to wait whether they mean it.
    pub fn song(&mut self, now: Instant) {
        self.songs = Some(now + SOON);
    }

    /// The same player goes by another name from now on. If that one is there already, `from` was only its echo.
    pub fn becomes(&mut self, from: u64, to: u64) {
        let there = self.all.iter().any(|k| k.key == to && k.left.is_none());
        let Some(i) = self.all.iter().position(|k| k.key == from).filter(|_| from != to) else { return };
        if there {
            self.all.remove(i);
            // Whoever chose the other one chose something else than this.
            self.chosen = self.chosen.filter(|c| *c != from);
        } else {
            self.all[i].key = to;
            let mut n = 0;
            self.all.retain(|k| {
                n += 1;
                k.key != to || n == i + 1
            });
            self.chosen = self.chosen.map(|c| if c == from { to } else { c });
        }
        self.shown = self.shown.map(|s| if s == from { to } else { s });
    }
    /// Only places for music are wanted from now on. The others go at once.
    pub fn only_music(&mut self) {
        self.all.retain(|k| k.music);
        let there = |x: &u64| self.all.iter().any(|k| k.key == *x);
        (self.shown, self.chosen) = (self.shown.filter(there), self.chosen.filter(there));
    }

    pub fn look(&mut self, now: Instant, list: &[Seen]) -> Pick {
        self.hear(now, list);
        if self.songs.is_some_and(|t| now >= t) {
            self.songs = None;
        }
        if let Some(k) = self.all.iter().find(|k| self.songs.is_some() && k.left.is_none() && k.playing && k.named && is_spotify(&k.app)).map(|k| k.key) {
            (self.shown, self.chosen, self.songs) = (Some(k), None, None);
        }
        let mut due: Vec<Instant> = vec![];
        self.decide(now, &mut due);
        let mut others: Vec<&Known> = self.all.iter().filter(|k| Some(k.key) != self.shown && k.named && k.left.is_none_or(|l| now < l + AWAY)).collect();
        due.extend(others.iter().filter_map(|k| Some(k.came? + HERE)));
        due.extend(self.all.iter().filter_map(|k| Some(k.left? + AWAY)));
        others.retain(|k| k.came.is_none_or(|c| now >= c + HERE));
        others.sort_by_key(|k| std::cmp::Reverse((k.plays(now), k.since.max(k.until))));
        Pick { shown: self.shown, others: others.iter().map(|k| k.key).collect(), chosen: self.chosen.is_some() && self.chosen == self.shown, due: due.into_iter().filter(|t| *t > now).min() }
    }

    fn hear(&mut self, now: Instant, list: &[Seen]) {
        let came = self.looked.is_some().then_some(now);
        self.looked.get_or_insert(now);
        for k in &mut self.all {
            if k.left.is_none() && !list.iter().any(|s| s.key == k.key) {
                if std::mem::take(&mut k.playing) {
                    k.until = Some(now);
                }
                k.left = Some(now);
            }
        }
        for s in list {
            let at = self.all.iter().position(|k| k.key == s.key).or_else(|| self.all.iter().position(|k| k.left.is_some_and(|l| now < l + BACK) && k.app == s.app));
            let k = match at {
                Some(i) => &mut self.all[i],
                None => {
                    self.all.push(Known { key: s.key, app: s.app.into(), named: s.named, music: s.music, playing: false, since: None, until: None, came, left: None });
                    self.all.last_mut().unwrap()
                }
            };
            if k.key != s.key {
                // The same app with another player.
                [&mut self.shown, &mut self.chosen].into_iter().filter(|x| **x == Some(k.key)).for_each(|x| *x = Some(s.key));
                if k.left.is_some_and(|l| now >= l + AWAY) {
                    k.came = Some(now);
                }
            }
            (k.key, k.named, k.music, k.left) = (s.key, s.named, s.music, None);
            if s.playing && !k.playing && (k.since.is_none() || k.until.is_none_or(|u| now >= u + BLIP)) {
                k.since = Some(now);
            } else if !s.playing && k.playing {
                k.until = Some(now);
            }
            k.playing = s.playing;
        }
        self.all.retain(|k| k.left.is_none_or(|l| now < l + BACK));
        let there = |x: &u64| self.all.iter().any(|k| k.key == *x);
        self.chosen = self.chosen.filter(there);
        self.shown = self.shown.filter(there);
    }

    fn decide(&mut self, now: Instant, due: &mut Vec<Instant>) {
        let here = |k: &&Known| k.left.is_none();
        if let Some(k) = self.all.iter().filter(here).find(|k| Some(k.key) == self.chosen) {
            self.shown = Some(k.key);
            return;
        }
        let now_shown = self.all.iter().find(|k| Some(k.key) == self.shown).filter(|k| k.left.is_none_or(|l| now < l + AWAY));
        let Some(cur) = now_shown else {
            // Nothing, or it has ended: whatever plays, or else has played last.
            let best = self.all.iter().filter(here).filter(|k| k.named).rev().max_by_key(|k| (k.plays(now), k.music && k.plays(now), k.since.max(k.until)));
            self.shown = best.or_else(|| self.all.iter().find(here)).map(|k| k.key);
            return;
        };
        if cur.left.is_some() {
            return;
        }
        let on = cur.plays(now);
        if let (true, false, Some(u)) = (on, cur.playing, cur.until) {
            due.push(u + BLIP);
        }
        let ready = self.all.iter().filter(here).filter(|k| k.key != cur.key && k.named && k.playing).filter_map(|k| {
            let since = k.since?;
            // It played before anybody looked, and has only just said so.
            let late = cur.since.is_none() && k.came.is_none() && self.looked.is_some_and(|l| since < l + BLIP);
            let at = if late {
                since
            } else if on && k.music != cur.music {
                // Music comes before a video, and no video before music.
                k.music.then_some(since + SURE)?
            } else if on {
                // Both play: the one that was started last.
                (Some(since) > cur.since).then_some(since + STEAL)?
            } else {
                (since + SURE).max(cur.until.map_or(since, |u| u + KEEP))
            };
            Some((k, (k.music, since), at))
        });
        let (mut next, mut last) = (None, None);
        for (k, rank, at) in ready {
            if at > now {
                due.push(at);
            } else if last < Some(rank) {
                (next, last) = (Some(k.key), Some(rank));
            }
        }
        self.shown = next.or(self.shown);
    }
}

/// Sites that play something, as they sign the titles of their pages.
pub(crate) const SITES: [&str; 14] =
    ["YouTube Music", "YouTube", "Twitch", "Netflix", "SoundCloud", "Vimeo", "Dailymotion", "Deezer", "Prime Video", "Disney+", "Bandcamp", "Arte", "Crunchyroll", "Kick"];
pub(crate) const SEAMS: [&str; 5] = [" - ", " — ", " – ", " | ", " • "];

/// Title and artist without what only says where they come from.
pub fn tidy(title: &str, artist: &str) -> (String, String) {
    let title = crate::sites::spaced(title);
    let (mut title, mut artist) = (title.trim(), artist.trim());
    let signed = SITES.iter().find_map(|s| {
        let t = title.strip_suffix(s)?;
        SEAMS.iter().find_map(|seam| t.strip_suffix(seam))
    });
    if let Some(t) = signed.map(str::trim_end).filter(|t| !t.is_empty()) {
        title = t;
        // How many messages wait there.
        if let Some((n, rest)) = t.strip_prefix('(').and_then(|t| t.split_once(") ")) {
            if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '+') && !rest.trim().is_empty() {
                title = rest.trim();
            }
        }
    }
    // The channels YouTube makes for music by itself.
    if let Some(a) = artist.strip_suffix(" - Topic").filter(|a| !a.is_empty()) {
        artist = a;
    }
    (title.into(), artist.into())
}
/// Longer than that is no length: it is how a stream says that it has none.
const ENDLESS: f64 = 48.0 * 3600.0;
/// How long it is, or 0 if that is not known, and whether it is a live stream.
pub fn length(seconds: f64) -> (f64, bool) {
    match seconds {
        s if s > ENDLESS => (0.0, true),
        s if s > 0.0 => (s, false),
        _ => (0.0, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: (u64, &str) = (1, "Spotify.exe");
    const Y: (u64, &str) = (2, "Chrome");

    struct Test {
        start: Instant,
        p: Players,
        last: Pick,
    }
    impl Test {
        fn new() -> Test {
            Test { start: Instant::now(), p: Players::default(), last: Pick::default() }
        }
        /// At this second these are there, each with whether it plays. In between it looks whenever it wanted to.
        fn at(&mut self, s: f64, list: &[((u64, &str), bool)]) -> Option<u64> {
            let now = self.start + Duration::from_secs_f64(s);
            let list: Vec<_> = list.iter().map(|((key, app), playing)| Seen { key: *key, app, playing: *playing, named: true, music: false }).collect();
            self.last = self.p.look(now, &list);
            self.last.shown
        }
    }

    #[test]
    fn what_plays_wins() {
        let mut t = Test::new();
        assert_eq!(t.at(0.0, &[(Y, false), (S, true)]), Some(1));
        assert_eq!((&t.last.others[..], t.last.due), (&[2][..], None), "who was there before us is there to stay");
        let mut t = Test::new();
        assert_eq!(t.at(0.0, &[]), None);
        assert_eq!(t.at(1.0, &[(Y, false)]), Some(2), "better something paused than nothing");
        assert_eq!(t.at(20.0, &[(Y, false), (S, true)]), Some(2));
        assert_eq!(t.last.due, Some(t.start + Duration::from_millis(21500)), "first it is worth mentioning");
        assert_eq!(t.at(23.0, &[(Y, false), (S, true)]), Some(1));
        assert_eq!(t.last.others, [2]);
    }
    /// At the start a player takes a moment until it says what it does, and the one that is paused is no quicker.
    #[test]
    fn one_that_has_played_all_along_does_not_wait() {
        let mut t = Test::new();
        assert_eq!(t.at(0.0, &[(S, false), (Y, false)]), Some(1));
        assert_eq!(t.at(0.03, &[(S, false), (Y, true)]), Some(2));
        let mut t = Test::new();
        assert_eq!(t.at(0.0, &[(S, false)]), Some(1));
        assert_eq!(t.at(0.03, &[(S, false), (Y, true)]), Some(1), "that one has just come");
        let mut t = Test::new();
        assert_eq!(t.at(0.0, &[(S, false), (Y, false)]), Some(1));
        assert_eq!(t.at(5.0, &[(S, false), (Y, true)]), Some(1), "and that one was started now");
    }
    #[test]
    fn a_preview_does_not_steal_the_place() {
        let mut t = Test::new();
        t.at(0.0, &[(S, true)]);
        assert_eq!(t.at(60.0, &[(S, true), (Y, true)]), Some(1));
        assert_eq!(t.last.others, [0; 0], "it may be gone in a moment");
        assert_eq!(t.at(62.0, &[(S, true), (Y, true)]), Some(1));
        assert_eq!(t.last.others, [2]);
        assert_eq!(t.at(67.9, &[(S, true), (Y, true)]), Some(1));
        assert_eq!(t.at(68.0, &[(S, true), (Y, false)]), Some(1));
        assert_eq!(t.at(500.0, &[(S, true), (Y, false)]), Some(1));
        assert_eq!(t.last.due, None, "and then nothing is waited for");
    }
    #[test]
    fn of_two_that_play_the_one_started_last() {
        let mut t = Test::new();
        t.at(0.0, &[(S, true)]);
        t.at(60.0, &[(S, true), (Y, true)]);
        assert_eq!(t.at(68.0, &[(S, true), (Y, true)]), Some(2));
        // The next song: it stops for a moment, but nobody has started it.
        t.at(100.0, &[(S, false), (Y, true)]);
        assert_eq!(t.at(101.0, &[(S, true), (Y, true)]), Some(2));
        assert_eq!(t.at(200.0, &[(S, true), (Y, true)]), Some(2));
        // The video is over, and the music goes on.
        assert_eq!(t.at(300.0, &[(S, true), (Y, false)]), Some(2));
        assert_eq!(t.at(304.0, &[(S, true), (Y, false)]), Some(2));
        assert_eq!(t.at(305.0, &[(S, true), (Y, false)]), Some(1));
    }
    #[test]
    fn a_pause_keeps_the_place_for_a_while() {
        let mut t = Test::new();
        t.at(0.0, &[(S, true), (Y, false)]);
        t.at(10.0, &[(S, false), (Y, false)]);
        assert_eq!(t.at(500.0, &[(S, false), (Y, false)]), Some(1), "for good, if nobody else plays");
        let mut t = Test::new();
        t.at(0.0, &[(S, true), (Y, false)]);
        t.at(10.0, &[(S, false), (Y, false)]);
        assert_eq!(t.at(11.0, &[(S, false), (Y, true)]), Some(1));
        assert_eq!(t.at(14.9, &[(S, false), (Y, true)]), Some(1));
        assert_eq!(t.at(15.0, &[(S, false), (Y, true)]), Some(2));
        // Short, and back.
        let mut t = Test::new();
        t.at(0.0, &[(S, true)]);
        t.at(10.0, &[(S, false), (Y, true)]);
        t.at(13.0, &[(S, true), (Y, true)]);
        assert_eq!(t.at(17.0, &[(S, true), (Y, false)]), Some(1));
    }
    #[test]
    fn a_choice_stays_until_that_player_ends() {
        let mut t = Test::new();
        t.at(0.0, &[(S, true)]);
        t.at(9.0, &[(S, true), (Y, true)]);
        t.p.choose(2);
        assert_eq!(t.at(9.1, &[(S, true), (Y, true)]), Some(2), "at once");
        assert!(t.last.chosen && t.last.others == [1]);
        assert_eq!(t.at(900.0, &[(S, true), (Y, false)]), Some(2));
        t.at(950.0, &[(S, false), (Y, false)]);
        assert_eq!(t.at(990.0, &[(S, true), (Y, false)]), Some(2));
        // The next video: another player of the same app, a moment later.
        assert_eq!(t.at(1000.0, &[(S, true)]), Some(2), "as it was");
        assert_eq!(t.last.due, Some(t.start + Duration::from_millis(1001200)));
        assert_eq!(t.at(1000.8, &[(S, true), ((7, "Chrome"), true)]), Some(7));
        assert!(t.last.chosen);
        // It ends.
        t.at(1100.0, &[(S, true)]);
        assert_eq!(t.at(1101.2, &[(S, true)]), Some(1));
        assert!(!t.last.chosen);
        t.at(1200.0, &[(S, true)]);
        assert_eq!(t.at(1201.0, &[(S, true), ((8, "Chrome"), true)]), Some(1), "and is forgotten");
        // Or the user does not mind any more.
        t.p.choose(8);
        assert_eq!(t.at(1202.0, &[(S, true), ((8, "Chrome"), false)]), Some(8));
        t.p.free();
        t.at(1204.5, &[(S, true), ((8, "Chrome"), false)]);
        assert_eq!(t.at(1210.0, &[(S, true), ((8, "Chrome"), false)]), Some(1));
        t.p.choose(99);
        assert!(!t.last.chosen && t.at(1211.0, &[(S, true)]) == Some(1), "one that is not there cannot be chosen");
    }
    #[test]
    fn a_song_started_here_is_meant() {
        let mut t = Test::new();
        t.at(0.0, &[(Y, true), (S, false)]);
        t.p.choose(2);
        t.at(10.0, &[(Y, true), (S, false)]);
        t.p.song(t.start + Duration::from_secs(10));
        assert_eq!(t.at(10.5, &[(Y, true), (S, false)]), Some(2));
        assert_eq!(t.at(11.0, &[(Y, true), (S, true)]), Some(1));
        assert_eq!(t.at(300.0, &[(Y, true), (S, true)]), Some(1));
        // It never came.
        let mut t = Test::new();
        t.at(0.0, &[(Y, true), (S, false)]);
        t.p.song(t.start);
        t.at(10.0, &[(Y, true), (S, false)]);
        assert_eq!(t.at(11.0, &[(Y, true), (S, true)]), Some(2));
    }
    #[test]
    fn one_that_ends_makes_room_for_the_other() {
        let mut t = Test::new();
        t.at(0.0, &[(Y, true), (S, false)]);
        assert_eq!(t.at(50.0, &[(S, false)]), Some(2));
        assert_eq!(t.at(51.2, &[(S, false)]), Some(1));
        assert_eq!(t.last.others, [0; 0]);
        t.at(60.0, &[]);
        assert_eq!(t.at(61.2, &[]), None);
        assert_eq!(t.at(80.0, &[]), None);
        assert!(t.p.all.is_empty() && t.last.due.is_none());
    }
    #[test]
    fn a_web_app_its_browser_and_spotify_do_not_take_turns() {
        const APP: (u64, &str) = (5, "Chrome._crx_cinhimbnkkhhklpknlkffjgod");
        let mut t = Test::new();
        t.at(0.0, &[(APP, true), (S, false), (Y, false)]);
        // A video in a tab, looked at for a moment, and again; then the next song, and all that while Spotify is there.
        for (s, app, tab) in [(20.0, true, true), (25.0, true, false), (30.0, true, true), (36.0, true, false), (60.0, false, false), (60.9, true, false)] {
            assert_eq!(t.at(s, &[(APP, app), (S, false), (Y, tab)]), Some(5), "at {s}");
        }
        // Its page is loaded again: another player of the same app.
        assert_eq!(t.at(70.0, &[(S, false), (Y, false)]), Some(5));
        assert_eq!(t.at(70.9, &[((9, APP.1), true), (S, false), (Y, false)]), Some(9));
    }
    #[test]
    fn one_without_a_title_is_not_there_yet() {
        let (now, mut p) = (Instant::now(), Players::default());
        let see = |key, app, playing, named| Seen { key, app, playing, named, music: false };
        p.look(now, &[see(1, "a", false, true)]);
        let l = p.look(now + SURE * 9, &[see(1, "a", false, true), see(2, "b", true, false)]);
        assert_eq!(l, Pick { shown: Some(1), others: vec![], chosen: false, due: None });
    }

    #[test]
    fn titles_are_told_without_the_site() {
        let t = |a, b| tidy(a, b);
        assert_eq!(t("(3) A Film - YouTube", "Ada - Topic"), ("A Film".into(), "Ada".into()));
        assert_eq!(t("A Film — Twitch", "Ada"), ("A Film".into(), "Ada".into()));
        for same in ["(3) A Film", "YouTube", " - YouTube", "Why I left YouTube", "(What's the Story) Morning Glory?"] {
            assert_eq!(t(same, "").0, same.trim(), "{same}");
        }
    }
    #[test]
    fn a_stream_has_no_length() {
        assert_eq!((length(200.0), length(0.0), length(9e11), length(-3.0)), ((200.0, false), (0.0, false), (0.0, true), (0.0, false)));
    }
}
