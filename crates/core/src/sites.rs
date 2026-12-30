// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Which site a browser plays. Windows is only told the name of the browser, so the rest is put together from what can be
//! seen anyway: a window says it while its page is in front, and a site that was installed as an app has a name of its own.
//! What was seen once is remembered while the page is behind others. In doubt nobody is named, above all not YouTube Music
//! when it may be just as well a video on YouTube.
use crate::lyrics::ask;
use crate::players::{SEAMS, SITES};
use std::borrow::Cow;
use std::time::{Duration, Instant};

/// It is handled like a player of its own.
pub const TUBE: &str = "YouTube Music";
/// Where it is, if it has to be opened.
pub const HOME: &str = "https://music.youtube.com/";

/// A window, as far as it matters here.
#[derive(Clone, Copy, Debug)]
pub struct Page<'a> {
    pub title: &'a str,
    /// The id of its app.
    pub app: &'a str,
    pub exe: &'a str,
}

/// What Chromium calls YouTube Music when it is installed. In the id of the app the middle of that is left out if it gets
/// too long, and where depends on the profile.
const CRX: (&str, &str) = ("_crx_cinhi", "knlkffjgod");
/// The site behind the id of an app: Edge names the address, the others a number that follows from it.
pub fn installed(app: &str) -> Option<&'static str> {
    // A tab that speaks for itself, by way of our extension.
    if app == TUBE {
        return Some(TUBE);
    }
    let app = app.to_ascii_lowercase();
    let own = app.starts_with("music.youtube.com-") || app.split('.').any(|p| p.starts_with(CRX.0) && p.ends_with(CRX.1));
    own.then_some(TUBE)
}

/// With ordinary spaces only. YouTube Music writes its own name with one that does not break.
pub(crate) fn spaced(s: &str) -> Cow<'_, str> {
    let odd = |c: char| c != ' ' && c.is_whitespace();
    if s.contains(odd) {
        s.replace(odd, " ").into()
    } else {
        s.into()
    }
}

/// The site that signs a title, or what follows a title: the last one named there, since behind it only the browser says
/// something about itself.
fn signed(rest: &str) -> Option<&'static str> {
    let rest = &*spaced(rest);
    let named = SITES.into_iter().flat_map(|s| SEAMS.iter().map(move |seam| (s, seam))).filter_map(|(s, seam)| {
        let ends = |i: &usize| rest[i + seam.len() + s.len()..].chars().next().is_none_or(|c| c == ' ');
        let i = rest.match_indices(&format!("{seam}{s}")).map(|m| m.0).filter(ends).last()?;
        Some((i + seam.len(), s.len(), s))
    });
    named.max().map(|n| n.2)
}
/// Which site plays `title`, by the window it is in front of?
pub fn site(title: &str, window: &str) -> Option<&'static str> {
    if title.chars().count() < 3 {
        return None;
    }
    let (title, window) = (spaced(title), spaced(window));
    signed(&window[window.find(&*title)? + title.len()..])
}
/// The site a window shows, whatever it plays.
pub fn shown(p: &Page) -> Option<&'static str> {
    installed(p.app).or_else(|| signed(p.title)).or_else(|| (spaced(p.title).starts_with(TUBE) && ask::browser(p.exe)).then_some(TUBE))
}

/// Whether a title is that of the page of YouTube Music: what a browser says as long as the page has not named its song.
pub fn names_tube(title: &str) -> bool {
    let title = spaced(title);
    let title = title.trim();
    title == TUBE || title.strip_suffix(TUBE).is_some_and(|t| SEAMS.iter().any(|s| t.ends_with(s)))
}
/// In its queue the page adds who else sings, and tells the browser only the name.
pub fn same_song(a: &str, b: &str) -> bool {
    let name = |s: &str| s.split(['(', '[']).map(str::trim).find(|p| !p.is_empty()).unwrap_or_default().to_lowercase();
    name(a) == name(b)
}

/// How well the name of a tab fits: 2 if it plays `title`, 1 if it is that site.
pub fn tab(title: &str, name: &str) -> u8 {
    match (site(title, name) == Some(TUBE), signed(name) == Some(TUBE) || spaced(name).starts_with(TUBE)) {
        (true, _) => 2,
        (_, on) => on as u8,
    }
}
pub fn is_browser(p: &Page) -> bool {
    family(p.exe).or_else(|| family(p.app)).is_some()
}

const BROWSERS: [&[&str]; 9] = [&["chrome", "chromium"], &["edge"], &["firefox", "308046b0af4a39cb"], &["brave"], &["opera"], &["vivaldi"], &["zen"], &["librewolf"], &["waterfox"]];
fn family(name: &str) -> Option<usize> {
    let file = name.rsplit('\\').next().unwrap_or(name).to_ascii_lowercase();
    BROWSERS.iter().position(|b| b.iter().any(|b| file.contains(b)))
}
/// Whether that window may belong to that player.
pub fn may_be(app: &str, p: &Page) -> bool {
    let of = family(p.exe).or_else(|| family(p.app));
    app.eq_ignore_ascii_case(p.app) || family(app).zip(of).is_none_or(|(a, b)| a == b)
}

/// What a player says now.
#[derive(Clone, Copy, Debug)]
pub struct Heard<'a> {
    pub key: u64,
    pub app: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    /// It names an album. A video on YouTube has none.
    pub album: bool,
    pub playing: bool,
    /// Seconds, if somebody knows them: where it is, and how long.
    pub at: Option<(f64, f64)>,
}

/// As long as somebody may still say more about a song that has just begun.
const SOON: Duration = Duration::from_secs(5);
/// A click on "next" is about the next song and not about any later one.
const ASKED: Duration = Duration::from_secs(8);
/// So close to its end a song has ended by itself, and so early the next one has just begun.
const END: f64 = 4.0;
const BEGIN: f64 = 20.0;
const BACK: Duration = Duration::from_secs(10);
/// From one song to the next its place, the window and the rest do not all change at once. So long that proves nothing.
const DOUBT: Duration = Duration::from_secs(2);
/// How many of the last titles are remembered.
const MANY: usize = 48;

/// What one player played and plays.
#[derive(Clone, Debug)]
struct Run {
    key: u64,
    app: String,
    title: String,
    artist: String,
    site: Option<&'static str>,
    /// A window has said so. Otherwise it follows from what was there before.
    sure: bool,
    began: Instant,
    /// The site before, whether that song came to its end or somebody wanted the next, and where it was then.
    from: Option<(&'static str, bool, f64)>,
    /// The song before, and whether this one has been seen near its beginning.
    before: String,
    settled: bool,
    last: Option<(f64, f64, bool, Instant)>,
    /// It is not there any more. Another one of the same app takes its place, if it comes soon.
    gone: Option<Instant>,
}
impl Run {
    fn reached(&self, now: Instant) -> Option<(f64, f64)> {
        let (at, long, playing, when) = self.last?;
        let at = at + if playing { now.saturating_duration_since(when).as_secs_f64() } else { 0.0 };
        Some((if long > 0.0 { at.min(long) } else { at }, long))
    }
    /// Is this the next song of the same page? A video in another tab begins just so, but not when the song is over, and
    /// it names no album.
    fn goes_on(&self, h: &Heard) -> Option<&'static str> {
        let (site, over, was) = self.from?;
        let fresh = h.at.is_none_or(|(at, _)| at < BEGIN || (at - was).abs() < 3.0);
        (h.playing && fresh && (over || h.album && site == TUBE)).then_some(site)
    }
    /// YouTube Music goes on until something speaks against it: a page of the same browser that plays this and is another
    /// one, its own page that has stayed with the old song, or a place in the middle, where no next song begins.
    fn stays(&mut self, now: Instant, h: &Heard, windows: &[Page]) -> bool {
        let Some((TUBE, over, was)) = self.from else { return false };
        let on = now.saturating_duration_since(self.began);
        if let Some((at, _)) = h.at {
            let start = at - if h.playing { on.as_secs_f64() } else { 0.0 };
            self.settled |= at < BEGIN || start < BEGIN && on > DOUBT;
            // Until it is there the place is still that of the old song.
            if !self.settled && on > DOUBT && (start - was).abs() > 3.0 {
                self.from = None;
                return false;
            }
        }
        let other = |p: &Page| {
            let title = spaced(p.title);
            let plays = title.strip_prefix(&*spaced(h.title)).is_some_and(|rest| SEAMS.iter().any(|s| rest.starts_with(s)));
            plays && on > DOUBT || on > SOON && site(&self.before, p.title) == Some(TUBE)
        };
        if !over && !h.album && h.title.chars().count() > 2 && windows.iter().filter(|p| may_be(h.app, p)).any(other) {
            self.from = None;
            return false;
        }
        true
    }
}

#[derive(Default)]
pub struct Sites {
    runs: Vec<Run>,
    /// App, title, artist, and what a window has said about them. The last ones stand last.
    seen: Vec<(String, String, String, &'static str)>,
    asked: Option<Instant>,
}
impl Sites {
    /// Somebody wants another song, here in the bar.
    pub fn asked(&mut self, now: Instant) {
        self.asked = Some(now);
    }
    /// Those that are not there any more go, after a while.
    pub fn keep(&mut self, now: Instant, there: impl Fn(u64) -> bool) {
        for r in &mut self.runs {
            r.gone = if there(r.key) { None } else { r.gone.or(Some(now)) };
        }
        self.runs.retain(|r| r.gone.is_none_or(|g| now.saturating_duration_since(g) < BACK));
    }
    /// The site of what this one plays, if anybody can tell.
    pub fn look<'p>(&mut self, now: Instant, h: &Heard, windows: impl Iterator<Item = Page<'p>>) -> Option<&'static str> {
        if let Some(s) = installed(h.app) {
            return Some(s);
        }
        let known = self.runs.iter().position(|r| r.key == h.key).or_else(|| self.runs.iter().position(|r| r.gone.is_some() && r.app == h.app));
        let i = match known {
            Some(i) => i,
            None => {
                let new = Run {
                    key: h.key,
                    app: h.app.into(),
                    title: String::new(),
                    artist: String::new(),
                    site: None,
                    sure: false,
                    began: now,
                    from: None,
                    before: String::new(),
                    settled: false,
                    last: None,
                    gone: None,
                };
                self.runs.push(new);
                self.runs.len() - 1
            }
        };
        let r = &mut self.runs[i];
        (r.key, r.gone) = (h.key, None);
        let other = (r.title.as_str(), r.artist.as_str()) != (h.title, h.artist);
        if other {
            let (at, long) = r.reached(now).unwrap_or_default();
            let asked = self.asked.take_if(|a| now.saturating_duration_since(*a) < ASKED).is_some();
            let over = asked || long > 0.0 && at >= long - END;
            // A song may come in pieces, first its title and then who sings it. What was before the first is before them all.
            let piece = r.from.filter(|f| !r.sure && r.site == Some(f.0) && now.saturating_duration_since(r.began) < DOUBT);
            r.from = match piece {
                Some((s, was_over, was)) => Some((s, over || was_over, was)),
                None => r.site.map(|s| (s, over, at)),
            };
            if piece.is_none() {
                r.before = std::mem::take(&mut r.title);
            }
            r.settled = false;
            (r.title, r.artist, r.site, r.sure, r.began) = (h.title.into(), h.artist.into(), None, false, now);
        }
        r.last = h.at.map(|(at, long)| (at, long, h.playing, now));
        if r.sure {
            return r.site;
        }
        let windows: Vec<Page> = windows.collect();
        let said = windows.iter().filter(|p| site(h.title, p.title).is_some() && may_be(h.app, p)).find_map(|p| installed(p.app).or(site(h.title, p.title)));
        if let Some(s) = said {
            (r.site, r.sure) = (Some(s), true);
            self.seen.retain(|x| (x.0.as_str(), x.1.as_str(), x.2.as_str()) != (h.app, h.title, h.artist));
            if self.seen.len() == MANY {
                self.seen.remove(0);
            }
            self.seen.push((h.app.into(), h.title.into(), h.artist.into(), s));
        } else if r.from.is_some_and(|f| f.0 == TUBE) && r.site.is_none_or(|s| s == TUBE) {
            let known = self.seen.iter().find(|x| (x.0.as_str(), x.1.as_str(), x.2.as_str()) == (h.app, h.title, h.artist)).map(|x| x.3);
            // What was a video the last time is one again, unless the music has just made room for the next song.
            let over = r.from.is_some_and(|f| f.1);
            r.site = known.filter(|k| *k == TUBE || !over).or_else(|| r.stays(now, h, &windows).then_some(TUBE));
        } else if r.site.is_none() {
            let known = self.seen.iter().find(|x| (x.0.as_str(), x.1.as_str(), x.2.as_str()) == (h.app, h.title, h.artist)).map(|x| x.3);
            r.site = known.or_else(|| r.goes_on(h).filter(|_| now.saturating_duration_since(r.began) < SOON));
        }
        r.site
    }
}

/// What a video says about itself and is no part of the name of a song. "Live", "Remix" or who else sings are.
const VIDEO: [&str; 24] = [
    "video",
    "vidéo",
    "vídeo",
    "videoclip",
    "clip",
    "clipe",
    "audio",
    "áudio",
    "lyric",
    "lyrics",
    "paroles",
    "letra",
    "visualizer",
    "visualiser",
    "official",
    "officiel",
    "officielle",
    "oficial",
    "4k",
    "8k",
    "hd",
    "hq",
    "mv",
    "m/v",
];
const BESIDE: [&str; 14] = ["the", "with", "avec", "les", "music", "musique", "musical", "full", "new", "version", "original", "remaster", "remastered", "&"];
fn remark(s: &str) -> bool {
    let words = || s.split_whitespace().map(|w| w.to_lowercase()).map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '&').to_string()).filter(|w| !w.is_empty());
    words().any(|w| VIDEO.contains(&w.as_str())) && words().all(|w| VIDEO.contains(&w.as_str()) || BESIDE.contains(&w.as_str()))
}
/// Title and artist of a song as they would stand on a record.
pub fn song(title: &str, artist: &str) -> (String, String) {
    let mut by = artist.split(" • ").next().unwrap_or(artist).trim();
    for end in [" - Topic", "VEVO", "Vevo"] {
        by = by.strip_suffix(end).map(str::trim_end).filter(|b| !b.is_empty()).unwrap_or(by);
    }
    let mut t = title.trim().to_string();
    let mut from = 0;
    while let Some((open, c)) = t[from..].char_indices().find(|c| matches!(c.1, '(' | '[' | '【')).map(|(i, c)| (i + from, c)) {
        let after = open + c.len_utf8();
        let Some((n, end)) = t[after..].char_indices().find(|c| matches!(c.1, ')' | ']' | '】')) else { break };
        if remark(&t[after..after + n]) {
            t.replace_range(open..after + n + end.len_utf8(), " ");
        } else {
            from = after + n;
        }
    }
    while let Some((song, more)) = SEAMS.iter().filter_map(|s| t.rsplit_once(s)).min_by_key(|p| p.1.len()) {
        if song.trim().is_empty() || !remark(more) {
            break;
        }
        t = song.into();
    }
    let mut by = by.to_string();
    // "Artist - Title", from that artist. A channel is often called without spaces.
    let parts = SEAMS.iter().filter_map(|seam| Some((t.find(seam)?, t.split_once(seam)?))).min_by_key(|p| p.0).map(|p| p.1);
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    if let Some((a, rest)) = parts.filter(|(a, rest)| !by.is_empty() && plain(a) == plain(&by) && !rest.trim().is_empty()) {
        (by, t) = (a.trim().to_string(), rest.to_string());
    }
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    (if t.is_empty() { title.trim().into() } else { t }, by)
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    fn page(title: &str) -> Page<'_> {
        Page { title, app: "Chrome", exe: CHROME }
    }
    struct Test {
        s: Sites,
        t0: Instant,
    }
    impl Test {
        fn new() -> Test {
            Test { s: Sites::default(), t0: Instant::now() }
        }
        /// At that second this plays from there, `at` so many seconds into 200, and these windows are there.
        fn at(&mut self, s: f64, title: &str, at: f64, album: bool, windows: &[&str]) -> Option<&'static str> {
            let h = Heard { key: 1, app: "Chrome", title, artist: "Ada", album, playing: true, at: Some((at, 200.0)) };
            self.s.look(self.t0 + Duration::from_secs_f64(s), &h, windows.iter().map(|w| page(w)))
        }
    }

    #[test]
    fn the_window_says_which_site_it_is() {
        let w = "(2) A Film - YouTube - Google Chrome";
        assert_eq!((site("A Film", w), site("Another", w), site("", w)), (Some("YouTube"), None, None));
        for w in [
            "A Song - YouTube Music",
            "A Song | YouTube Music — Mozilla Firefox",
            "YouTube Music - A Song | YouTube Music",
            "A Song | YouTube Music et 3 autres pages - Personnel – Microsoft\u{200b} Edge",
            "A Song - Ada | YouTube Music - Brave",
            // As the real site has it.
            "A Song | YouTube\u{a0}Music – Helium",
        ] {
            assert_eq!(site("A Song", w), Some(TUBE), "{w}");
        }
        assert_eq!(site("A Film", "A Film - YouTubers of the world"), None);
        assert_eq!(site("A\u{a0}Song", "A Song | YouTube\u{a0}Music"), Some(TUBE));
        assert_eq!((tab("A Song", "A Song | YouTube\u{a0}Music"), tab("A Song", "YouTube\u{a0}Music"), tab("A Song", "A Song - YouTube")), (2, 1, 0));
        // A video about it is still a video.
        for t in ["Tips | YouTube Music", "Best of YouTube Music", "A Song"] {
            assert_eq!(site(t, &format!("{t} - YouTube - Google Chrome")), Some("YouTube"), "{t}");
        }
        assert_eq!(site("Tips", "Tips | YouTube Music - YouTube - Google Chrome"), Some("YouTube"));
    }
    #[test]
    fn an_installed_one_has_a_name_of_its_own() {
        for a in
            ["Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod", "Chrome._crx_cinhimbnkkhhklpknlkffjgod", "Brave._crx_cinhiknlkffjgod.UserData.Profile1", "music.youtube.com-BB4ACD9A_pd8mbgmqs65xy!App"]
        {
            assert_eq!(installed(a), Some(TUBE), "{a}");
        }
        for a in ["Chrome", "Chrome._crx_agimnkijcaahngcdmfeangaknmldooml", "www.youtube.com-54E21B02_pd8mbgmqs65xy!App", "Spotify.exe", ""] {
            assert_eq!(installed(a), None, "{a}");
        }
    }
    #[test]
    fn it_stays_known_behind_other_pages() {
        let mut t = Test::new();
        assert_eq!(t.at(0.0, "One", 5.0, false, &["One | YouTube Music - Google Chrome"]), Some(TUBE));
        assert_eq!(t.at(20.0, "One", 25.0, false, &["Mail - Google Chrome"]), Some(TUBE));
        // The song is over, and the next one begins.
        assert_eq!(t.at(194.5, "Two", 0.0, false, &["Mail - Google Chrome"]), Some(TUBE));
        // Somebody skips it in the bar.
        t.s.asked(t.t0 + Duration::from_secs(210));
        assert_eq!(t.at(210.4, "Three", 0.2, false, &[]), Some(TUBE));
        // Or with a key: the album says that it is no video.
        assert_eq!(t.at(230.0, "Four", 0.2, true, &[]), Some(TUBE));
        assert_eq!(t.at(300.0, "Four", 70.0, true, &["Four - Lyrics - YouTube - Google Chrome"]), Some("YouTube"), "it only followed from the song before");
    }
    #[test]
    fn its_page_can_be_loaded_again() {
        let mut t = Test::new();
        t.at(0.0, "One", 199.0, false, &["One | YouTube Music"]);
        t.s.keep(t.t0 + Duration::from_secs(2), |_| false);
        let h = Heard { key: 7, app: "Chrome", title: "Two", artist: "Ada", album: false, playing: true, at: Some((0.0, 90.0)) };
        assert_eq!(t.s.look(t.t0 + Duration::from_secs(3), &h, std::iter::empty()), Some(TUBE));
        t.s.keep(t.t0 + Duration::from_secs(4), |k| k == 7);
        assert_eq!(t.s.runs.len(), 1);
        t.s.keep(t.t0 + Duration::from_secs(5), |_| false);
        t.s.keep(t.t0 + Duration::from_secs(16), |_| false);
        assert!(t.s.runs.is_empty());
    }
    #[test]
    fn its_tab_is_found_by_its_name() {
        let all = ["One | YouTube Music - Audio playing", "YouTube Music", "Tips | YouTube Music - YouTube", "One - YouTube", "Mail"];
        assert_eq!(all.map(|n| tab("One", n)), [2, 1, 0, 0, 0]);
    }
    #[test]
    fn a_video_is_never_taken_for_music() {
        let music = &["One | YouTube Music - Google Chrome"];
        let mut t = Test::new();
        t.at(0.0, "One", 5.0, true, music);
        // It comes from another tab in the middle of the song, at its beginning or somewhere else.
        assert_eq!(t.at(30.0, "A Film", 0.0, false, &["Mail - Google Chrome"]), Some(TUBE), "nobody can tell yet");
        assert_eq!(t.at(31.0, "A Film", 1.0, false, &["A Film - YouTube - Google Chrome"]), Some("YouTube"));
        assert_eq!(t.at(60.0, "One", 35.0, true, &[]), Some(TUBE), "and back");
        assert_eq!(t.at(70.0, "A Film", 40.0, false, &[]), Some("YouTube"));
        // The next video of its own accord.
        assert_eq!(t.at(230.0, "Another Film", 0.0, false, &[]), Some("YouTube"));
        // The music ends while a film stands somewhere in the middle.
        let mut t = Test::new();
        t.at(0.0, "One", 195.0, true, music);
        assert_eq!(t.at(5.0, "A Film", 90.0, false, &[]), Some(TUBE), "it may be the place of the old song");
        assert_eq!(t.at(8.0, "A Film", 93.0, false, &[]), None);
        assert_eq!(t.at(20.0, "A Film", 3.0, false, &[]), None, "nor later");
        // It is on a page that nobody knows.
        let mut t = Test::new();
        t.at(0.0, "One", 50.0, false, music);
        let page = &["A Film | The Harbour Gazette - Google Chrome"];
        t.at(20.0, "A Film", 0.0, false, page);
        assert_eq!(t.at(23.0, "A Film", 3.0, false, page), None);
        // The page of the music is in front, and has stayed with its song.
        let mut t = Test::new();
        t.at(0.0, "One", 50.0, false, music);
        assert_eq!(t.at(20.0, "A Film", 0.0, false, music), Some(TUBE));
        assert_eq!(t.at(26.0, "A Film", 6.0, false, music), None);
    }
    /// What a browser says from one song to the next, wherever somebody has pressed the key.
    #[test]
    fn between_two_songs_it_is_still_the_same_player() {
        let (one, two) = (&["One | YouTube\u{a0}Music – Helium"][..], &["Two | YouTube\u{a0}Music – Helium"][..]);
        for asked in [false, true] {
            let mut t = Test::new();
            t.at(0.0, "One", 50.0, false, one);
            if asked {
                t.s.asked(t.t0 + Duration::from_secs(10));
            }
            let mut say = |s: f64, title: &str, artist: &str, playing: bool, at: f64, windows: &[&str]| {
                let h = Heard { key: 1, app: "Helium.ABCDEF", title, artist, album: false, playing, at: Some((at, 200.0)) };
                t.s.look(t.t0 + Duration::from_secs_f64(s), &h, windows.iter().map(|w| page(w)))
            };
            assert_eq!(say(9.0, "One", "Ada", true, 59.0, one), Some(TUBE));
            // It stops, with the place and the window of the old song, and the title comes before who sings it.
            assert_eq!(say(10.0, "One", "Ada", false, 60.0, one), Some(TUBE));
            assert_eq!(say(10.1, "Two", "Ada", false, 60.0, one), Some(TUBE), "{asked}");
            assert_eq!(say(10.2, "Two", "Bo", false, 60.0, one), Some(TUBE), "{asked}");
            assert_eq!(say(10.3, "Two", "Bo", false, 0.0, one), Some(TUBE));
            // It takes its time to load.
            assert_eq!(say(14.0, "Two", "Bo", false, 0.0, one), Some(TUBE));
            assert_eq!(say(14.5, "Two", "Bo", true, 0.1, two), Some(TUBE));
            // Twice more, faster than any window follows. It lies behind another page.
            for (n, name) in ["Three", "Four", "Five"].into_iter().enumerate() {
                let s = 20.0 + n as f64 * 0.3;
                assert_eq!(say(s, name, "Bo", false, 6.0, two), Some(TUBE));
                assert_eq!(say(s + 0.1, name, "Bo", true, 0.0, &["Mail – Helium"]), Some(TUBE));
            }
            assert_eq!(say(60.0, "Five", "Bo", true, 39.0, &["Mail – Helium"]), Some(TUBE), "and it stays so");
            assert_eq!(say(61.0, "Five", "Bo", true, 40.0, &["Five - YouTube – Helium"]), Some("YouTube"), "until a window says something else");
        }
    }
    #[test]
    fn the_window_of_another_browser_says_nothing() {
        let mut s = Sites::default();
        let h = |app| Heard { key: 1, app, title: "A Song", artist: "", album: false, playing: true, at: None };
        let fox = Page { title: "A Song - YouTube — Mozilla Firefox", app: "308046B0AF4A39CB", exe: r"C:\Program Files\Mozilla Firefox\firefox.exe" };
        assert_eq!(s.look(Instant::now(), &h("Chrome"), [fox].into_iter()), None);
        assert_eq!(s.look(Instant::now(), &h("308046B0AF4A39CB"), [fox].into_iter()), Some("YouTube"));
        // An installed one that plays under the name of its browser.
        let own = Page { title: "YouTube Music - A Song | YouTube Music", app: "Chrome._crx_cinhimbnkkhhklpknlkffjgod", exe: CHROME };
        assert_eq!(Sites::default().look(Instant::now(), &h("Chrome"), [own].into_iter()), Some(TUBE));
        assert_eq!((shown(&own), shown(&page("YouTube Music - Google Chrome")), shown(&page("Mail"))), (Some(TUBE), Some(TUBE), None));
    }
    #[test]
    fn songs_are_told_without_what_videos_add() {
        let s = |a, b| song(a, b);
        assert_eq!(s("Ada Lovelace - Engines (Official Video) [4K]", "AdaLovelaceVEVO"), ("Engines".into(), "Ada Lovelace".into()));
        assert_eq!(s("Engines | Clip officiel", "Ada • Harbour • 2019"), ("Engines".into(), "Ada".into()));
        assert_eq!(s("Engines (Official Music Video) (feat. Bo)", "Ada - Topic"), ("Engines (feat. Bo)".into(), "Ada".into()));
        for same in ["Engines (Live at Home)", "Video Killed (the Radio Star)", "Bo - Engines", "(Official Video)", "Engines (Remastered 2011)", "Love (Audio", "Audio"] {
            assert_eq!(s(same, "Ada").0, same, "{same}");
        }
        assert_eq!(s("Bo - Engines", ""), ("Bo - Engines".into(), "".into()));
        assert_eq!(s("港の灯り【MV】", "ミナト").0, "港の灯り");
    }
}
