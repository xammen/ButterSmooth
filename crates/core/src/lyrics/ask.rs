//! Finding the words of what plays: what to ask LRCLIB for, and which of its answers is this song and not one like it.
//!
//! LRCLIB (https://lrclib.net/docs) is free, needs no key and wants no hurry: one request after the other, a short pause
//! between them, and to be left alone for as long as it says.
use super::{lrc, plain, whole, Words};
use crate::search::{encode, fold};
use serde_json::Value;
use std::time::{Duration, Instant};

/// Whose words they are is written there.
pub const SOURCE: &str = "LRCLIB";
/// An answer longer than this is none. Twenty songs with all their words are a tenth of it.
pub const LARGEST: usize = 2 << 20;
/// Between two requests.
pub const PAUSE: Duration = Duration::from_millis(300);
/// Shorter than this it is an advertisement, and longer than that no song.
const LENGTH: std::ops::Range<f64> = 31.0..1500.0;
/// How far two recordings of the same length are apart, in seconds.
const SAME: f64 = 2.5;
/// One of the same name that is so much longer or shorter is mostly the same song with another end: the silence there is cut
/// off, or a second of applause. Its times are better than none, and somebody can still move them. Beyond that it is another
/// cut, where the words come at the wrong time.
const NEAR: f64 = 8.0;

/// What plays, as the player says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// 0 if nobody knows.
    pub duration: f64,
    /// From a site for videos: "Artist - Title (Official Video)", from a channel.
    pub video: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Names {
    pub title: String,
    pub artist: String,
}

/// What is said about a song and does not belong to its name.
const EXTRA: [&str; 45] = [
    "feat",
    "ft",
    "featuring",
    "official",
    "officiel",
    "officielle",
    "oficial",
    "offizielles",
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
    "lyrical",
    "paroles",
    "letra",
    "remaster",
    "remastered",
    "remastering",
    "remasterisé",
    "visualizer",
    "visualiser",
    "visualizador",
    "explicit",
    "4k",
    "8k",
    "hd",
    "hq",
    "uhd",
    "mv",
    "m/v",
    "teledysk",
    "tekst",
    "mono",
    "stereo",
    "bonus",
    "deluxe",
    "premiere",
    "subtitles",
    "sub",
];
/// These say nothing alone, but may stand beside those.
const FILL: [&str; 24] = [
    "the",
    "a",
    "in",
    "of",
    "by",
    "and",
    "&",
    "version",
    "edition",
    "album",
    "single",
    "original",
    "edit",
    "radio",
    "digital",
    "music",
    "full",
    "new",
    "track",
    "song",
    "with",
    "anniversary",
    "th",
    "on",
];

fn says(s: &str, all: &[&str]) -> bool {
    let s = s.to_lowercase();
    all.contains(&s.trim_matches(|c: char| !c.is_alphanumeric()))
}
/// Whether a remark in brackets can go.
fn extra(s: &str) -> bool {
    s.split_whitespace().any(|w| says(w, &EXTRA))
        || matches!(s.trim().to_lowercase().as_str(), "album version" | "single version" | "radio edit" | "original version" | "original mix" | "version album")
}
/// After a dash there may be the name of the song, so all of it has to be a remark.
fn remark(s: &str) -> bool {
    let year = |w: &str| w.chars().all(|c| c.is_ascii_digit()) || w.strip_suffix("th").is_some_and(|w| w.chars().all(|c| c.is_ascii_digit()));
    extra(s) && s.split(|c: char| c.is_whitespace() || c == '/').filter(|w| !w.is_empty()).all(|w| says(w, &EXTRA) || says(w, &FILL) || year(w))
}
fn squeezed(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// The name of a song without what shops and video sites add to it.
pub fn bare(title: &str) -> String {
    let mut t = title.to_string();
    let mut from = 0;
    while let Some((open, c)) = t[from..].char_indices().find(|c| matches!(c.1, '(' | '[' | '【' | '{')).map(|(i, c)| (i + from, c)) {
        let after = open + c.len_utf8();
        let end = t[after..].find([')', ']', '】', '}']).map_or(t.len(), |e| after + e);
        if extra(&t[after..end]) {
            let end = (end + t[end..].chars().next().map_or(0, char::len_utf8)).min(t.len());
            t.replace_range(open..end, " ");
        } else {
            from = after;
        }
    }
    while let Some((song, more)) = SEAMS.iter().filter_map(|s| t.rsplit_once(s)).min_by_key(|p| p.1.len()) {
        if song.trim().is_empty() || !remark(more) {
            break;
        }
        t = song.into();
    }
    // Who else sings, without brackets around it.
    let low = t.to_lowercase();
    if let Some(i) = [" feat. ", " feat ", " ft. ", " ft ", " featuring "].iter().filter_map(|f| low.find(f)).min().filter(|i| low.len() == t.len() && *i > 0) {
        t.truncate(i);
    }
    let t = squeezed(&t);
    let t = t.trim_matches(|c: char| c == '"' || c == '“' || c == '”' || c == '-' || c == ' ');
    if t.is_empty() {
        squeezed(title)
    } else {
        t.into()
    }
}
/// Who it is by, without what a channel is called on top of that.
pub fn maker(artist: &str) -> String {
    let mut a = squeezed(artist);
    for end in [" - Topic", "VEVO", "Vevo", " Official Channel", " Official", " Officiel", " Oficial", " Music", " TV"] {
        if let Some(b) = a.strip_suffix(end).filter(|b| !b.trim().is_empty()) {
            a = b.trim().into();
        }
    }
    a
}
/// The first of several.
fn first(artist: &str) -> &str {
    let low = artist.to_lowercase();
    let end = [",", ";", " feat", " ft.", " x ", "、"].iter().filter_map(|s| low.find(s)).min().filter(|i| *i > 0 && low.len() == artist.len());
    artist[..end.unwrap_or(artist.len())].trim()
}
const SEAMS: [&str; 5] = [" - ", " – ", " — ", " | ", " ~ "];

/// What the song may be called and who it may be by, the most likely first, and no more than two of them.
pub fn names(s: &Song) -> Vec<Names> {
    let (title, by) = (bare(&s.title), maker(&s.artist));
    let mut out: Vec<Names> = vec![];
    let mut add = |title: &str, artist: &str| {
        let n = Names { title: bare(title), artist: squeezed(artist) };
        if !n.title.is_empty() && !n.artist.is_empty() && !out.contains(&n) {
            out.push(n);
        }
    };
    let parts = SEAMS.iter().filter_map(|seam| Some((title.find(seam)?, title.split_once(seam)?))).min_by_key(|p| p.0).map(|p| p.1);
    match parts {
        // The channel says which side the artist is on. A channel is often called without spaces.
        Some((a, t)) if same_person(a, &by) => add(t, a),
        Some((t, a)) if same_person(a, &by) => add(t, a),
        Some((a, t)) if s.video || by.is_empty() => {
            add(t, a);
            add(&title, &by);
        }
        _ => add(&title, &by),
    }
    out.truncate(2);
    out
}
/// Whether the player is a program for pages, which may play anything. Firefox goes by a number.
pub fn browser(app: &str) -> bool {
    let app = app.to_lowercase();
    ["chrome", "chromium", "edge", "firefox", "308046b0af4a39cb", "brave", "opera", "vivaldi", "browser", "zen.exe", "librewolf"].iter().any(|b| app.contains(b))
}
/// Whether to ask at all. Whatever is hardly a song is nobody's business.
pub fn asks(s: &Song) -> bool {
    if s.title.trim().is_empty() || !LENGTH.contains(&s.duration) || names(s).is_empty() {
        return false;
    }
    // On a site for videos most things are no songs: one names who sings, or says that it is one.
    !s.video
        || SEAMS.iter().any(|seam| s.title.contains(seam))
        || s.artist.ends_with("VEVO")
        || s.title.split_whitespace().any(|w| says(w, &["lyrics", "lyric", "paroles", "mv", "audio"]))
        || s.title.contains("Official Video")
        || s.title.contains("Official Music")
}

const HOST: &str = "https://lrclib.net/api";
fn short(s: &str) -> String {
    encode(&s.chars().take(200).collect::<String>())
}
/// The recording with these names and this length, if there is one.
pub fn exact(n: &Names, s: &Song) -> String {
    let album = if s.video || s.album.trim().is_empty() { String::new() } else { format!("&album_name={}", short(s.album.trim())) };
    format!("{HOST}/get?track_name={}&artist_name={}{album}&duration={}", short(&n.title), short(&n.artist), s.duration.round() as i64)
}
/// Everything that is called like it.
pub fn alike(n: &Names) -> String {
    format!("{HOST}/search?track_name={}&artist_name={}", short(&n.title), short(first(&n.artist)))
}

/// A recording LRCLIB knows.
#[derive(Clone, Debug)]
pub struct Record {
    title: String,
    artist: String,
    duration: f64,
    words: Words,
}
fn record(v: &Value) -> Option<Record> {
    let text = |k: &str| v[k].as_str().unwrap_or_default();
    let words = match lrc(text("syncedLyrics")) {
        Words::Timed(l) => Words::Timed(l),
        _ if v["instrumental"] == true => Words::Instrumental,
        _ => plain(text("plainLyrics")),
    };
    let title = [text("trackName"), text("name")].into_iter().find(|t| !t.is_empty())?;
    Some(Record { title: title.into(), artist: text("artistName").into(), duration: v["duration"].as_f64().filter(|d| d.is_finite()).unwrap_or(0.0), words })
}
/// The recordings in an answer, whichever of the two questions it is to. `None` if it is no answer at all.
pub fn records(body: &[u8]) -> Option<Vec<Record>> {
    let v: Value = serde_json::from_slice(body).ok()?;
    match &v {
        Value::Array(all) => Some(all.iter().take(50).filter_map(record).collect()),
        Value::Object(_) => Some(record(&v).into_iter().collect()),
        _ => None,
    }
}

/// The words of a name, in small letters and without accents. Where there are no spaces each sign is one.
fn tokens(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut open = false;
    for c in s.chars() {
        if whole(c) && c.is_alphanumeric() {
            out.push(c.to_string());
            open = false;
        } else if c.is_alphanumeric() {
            let c = fold(c);
            match out.last_mut().filter(|_| open) {
                Some(w) => w.push(c),
                None => out.push(c.into()),
            }
            open = true;
        } else if !matches!(c, '\'' | '’' | '.') {
            open = false;
        }
    }
    out.retain(|w| w != "the" && w != "and");
    out
}
/// How much two names have in common: 1 if they are the same.
fn alike_names(a: &str, b: &str) -> f64 {
    let (a, b) = (tokens(a), tokens(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a.concat() == b.concat() {
        return 1.0;
    }
    let both = a.iter().filter(|w| b.contains(w)).count() as f64;
    both / (a.len() + b.len()) as f64 * 2.0
}
/// Whether two names may be of the same people: one of several is enough.
fn same_person(a: &str, b: &str) -> bool {
    let (x, y) = (tokens(a), tokens(b));
    if x.is_empty() || y.is_empty() {
        return false;
    }
    x.concat() == y.concat() || x.iter().filter(|w| y.contains(w)).count() * 2 > x.len().min(y.len())
}
/// The best of them for a song of this length. Those that say when they are sung come first, but only if they are as long as it is.
pub fn choose(all: &[Record], n: &Names, duration: f64) -> Words {
    let mut best: Option<(u8, f64, &Record)> = None;
    for r in all.iter().filter(|r| r.words != Words::None) {
        let off = (r.duration - duration).abs();
        let (title, by) = (alike_names(&bare(&r.title), &n.title), same_person(&r.artist, &n.artist));
        // Written in other letters nobody can tell who it is by. The length and the title are enough then.
        let foreign = title == 1.0 && off <= 1.0 && tokens(&r.artist).concat().is_ascii() != tokens(&n.artist).concat().is_ascii();
        if title < 0.75 || !by && !foreign {
            continue;
        }
        let kind = match &r.words {
            Words::Timed(_) if off <= SAME => 0,
            Words::Instrumental if off <= SAME => 1,
            Words::Instrumental => continue,
            Words::Timed(l) if off <= NEAR && title == 1.0 && l.last().is_some_and(|l| l.at < duration) => 2,
            _ => 3,
        };
        let far = off + (1.0 - title) * 4.0;
        if best.is_none_or(|b| (kind, far) < (b.0, b.1)) {
            best = Some((kind, far, r));
        }
    }
    match best {
        Some((3, _, r)) => r.words.clone().untimed(),
        Some((_, _, r)) => r.words.clone(),
        None => Words::None,
    }
}

/// When LRCLIB is left alone, and for how long.
#[derive(Default)]
pub struct Rest {
    until: Option<Instant>,
    failed: u32,
}
impl Rest {
    /// How long it still wants to be left alone.
    pub fn left(&self, now: Instant) -> Option<Duration> {
        self.until?.checked_duration_since(now).filter(|d| !d.is_zero())
    }
    /// It has answered.
    pub fn well(&mut self) {
        *self = Rest::default();
    }
    /// It has not. `wait` is what it asked for, in seconds, and `chance` anything between 0 and 1: not everybody comes back at the same moment.
    pub fn failed(&mut self, now: Instant, wait: Option<u64>, chance: f64) {
        let own = [4, 15, 60, 300][self.failed.min(3) as usize];
        self.failed += 1;
        let secs = wait.map_or(own, |w| w.clamp(1, 6 * 3600)) as f64;
        self.until = Some(now + Duration::from_secs_f64(secs * (1.0 + 0.3 * chance.clamp(0.0, 1.0))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(title: &str, artist: &str, video: bool) -> Song {
        Song { title: title.into(), artist: artist.into(), album: String::new(), duration: 200.0, video }
    }
    fn first_of(title: &str, artist: &str, video: bool) -> (String, String) {
        let n = names(&song(title, artist, video)).remove(0);
        (n.title, n.artist)
    }

    #[test]
    fn the_song_itself() {
        for (title, want) in [
            ("Paper Boats (feat. Other) [Official Video]", "Paper Boats"),
            ("Paper Boats - Remastered 2011", "Paper Boats"),
            ("Paper Boats - 2011 Remaster", "Paper Boats"),
            ("Paper Boats - 2015 Digital Remaster / Mono", "Paper Boats"),
            ("Paper Boats (Part 2)", "Paper Boats (Part 2)"),
            ("Paper Boats - Live", "Paper Boats - Live"),
            ("Paper Boats (Live) (Official Audio)", "Paper Boats (Live)"),
            ("Barcos (Clipe Oficial", "Barcos"),
            ("(Official Video)", "(Official Video)"),
            ("Video Lamps", "Video Lamps"),
            ("Paper - Video Lamps", "Paper - Video Lamps"),
            ("Paper Boats ft. Somebody & Co", "Paper Boats"),
            ("紙の船【Official Video】", "紙の船"),
            ("Paper Boats (Radio Edit)", "Paper Boats"),
            ("   ", ""),
        ] {
            assert_eq!(bare(title), want, "{title:?}");
        }
    }
    #[test]
    fn who_sings_what() {
        let is = |t: &str, a: &str| (t.to_string(), a.to_string());
        assert_eq!(first_of("Paper Boats", "The Quiet Hours", false), is("Paper Boats", "The Quiet Hours"));
        assert_eq!(first_of("The Quiet Hours - Paper Boats (Official Video)", "TheQuietHoursVEVO", true), is("Paper Boats", "The Quiet Hours"));
        assert_eq!(first_of("Paper Boats | The Quiet Hours", "The Quiet Hours Official", true), is("Paper Boats", "The Quiet Hours"));
        // From somebody else's channel.
        let n = names(&song("The Quiet Hours – Paper Boats [4K]", "Some Records", true));
        assert_eq!((n[0].title.as_str(), n[0].artist.as_str(), n.len()), ("Paper Boats", "The Quiet Hours", 2));
        // Players for music know the difference, and a dash is part of the name.
        assert_eq!(first_of("Paper Boats - Live", "The Quiet Hours", false).0, "Paper Boats - Live");
        assert!(names(&song("Paper Boats", "", false)).is_empty());
        assert_eq!(first("The Quiet Hours, Somebody"), "The Quiet Hours");
        assert_eq!(first(",x"), ",x");
    }
    #[test]
    fn only_songs_are_asked_for() {
        assert!(asks(&song("Paper Boats", "The Quiet Hours", false)));
        assert!(!asks(&song("How to fold a boat in ten minutes", "Folding Channel", true)));
        assert!(asks(&song("The Quiet Hours - Paper Boats", "Some Records", true)));
        assert!(!asks(&Song { duration: 20.0, ..song("Paper Boats", "The Quiet Hours", false) }));
        assert!(!asks(&Song { duration: 0.0, ..song("Paper Boats", "The Quiet Hours", false) }));
        assert!(!asks(&Song { duration: 5000.0, ..song("Paper Boats", "The Quiet Hours", false) }));
        assert!(!asks(&song(" ", "The Quiet Hours", false)));
    }
    #[test]
    fn addresses_carry_nothing_but_the_song() {
        let s = Song { album: "Low & Tide".into(), duration: 199.6, ..song("Paper Boats", "The Quiet Hours", false) };
        let n = &names(&s)[0];
        assert_eq!(exact(n, &s), "https://lrclib.net/api/get?track_name=Paper%20Boats&artist_name=The%20Quiet%20Hours&album_name=Low%20%26%20Tide&duration=200");
        assert_eq!(alike(n), "https://lrclib.net/api/search?track_name=Paper%20Boats&artist_name=The%20Quiet%20Hours");
        let odd = Names { title: "a&b=c#d\r\nHost: x".repeat(100), artist: "é".into() };
        assert!(alike(&odd).len() < 900 && alike(&odd).bytes().all(|b| b.is_ascii_graphic()) && alike(&odd).matches('&').count() == 1);
    }
    #[test]
    fn takes_the_recording_that_plays() {
        let n = Names { title: "Paper Boats".into(), artist: "The Quiet Hours".into() };
        let one = |title: &str, by: &str, d: f64, timed: &str, plain: &str| {
            format!(r#"{{"trackName":"{title}","artistName":"{by}","duration":{d},"instrumental":false,"syncedLyrics":"{timed}","plainLyrics":"{plain}"}}"#)
        };
        let (a, b) = (r"[00:01.00]a\n[00:02.00]b", r"[00:03.00]c\n[00:04.00]d");
        let all = records(
            format!(
                "[{},{},{},{}]",
                one("Paper Boats", "The Quiet Hours", 190.0, a, ""),
                one("Paper Boats - Remastered", "Quiet Hours", 201.0, b, ""),
                one("Paper Boats", "Somebody Else", 200.0, a, ""),
                one("Paper Moons", "The Quiet Hours", 200.0, a, "")
            )
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(all.len(), 4);
        let text = |w: Words| match w {
            Words::Timed(l) => l[0].text.clone(),
            Words::Plain(l) => format!("plain {}", l[0]),
            w => format!("{w:?}"),
        };
        assert_eq!(text(choose(&all, &n, 200.0)), "c");
        assert_eq!(text(choose(&all, &n, 189.0)), "a");
        // The player has cut off the silence at the end. But nobody sings after the end.
        assert_eq!(text(choose(&all, &n, 184.0)), "a");
        let short = records(format!("[{}]", one("Paper Boats", "The Quiet Hours", 6.0, a, "")).as_bytes()).unwrap();
        assert_eq!(text(choose(&short, &n, 1.5)), "plain a");
        // Another cut of the song has the same words, but not at the same time.
        assert_eq!(text(choose(&all, &n, 240.0)), "plain c");
        assert_eq!(choose(&all, &Names { artist: "Nobody".into(), ..n.clone() }, 200.0), Words::None);
        let quiet = records(br#"{"trackName":"Paper Boats","artistName":"The Quiet Hours","duration":200,"instrumental":true,"syncedLyrics":null,"plainLyrics":null}"#).unwrap();
        assert_eq!((choose(&quiet, &n, 201.0), choose(&quiet, &n, 260.0)), (Words::Instrumental, Words::None));
        // Its name is written in other letters there.
        let far = records(format!("[{}]", one("Paper Boats", "静かな時間", 200.4, a, "")).as_bytes()).unwrap();
        assert_eq!(text(choose(&far, &n, 200.0)), "a");
    }
    #[test]
    fn a_strange_answer_is_none() {
        for s in ["", "<html>", "null", "7", "\"x\"", "{", "[[[[[["] {
            assert!(records(s.as_bytes()).is_none(), "{s}");
        }
        for s in ["[]", "{}", "[null,1,[],{}]", r#"{"message":"Failed to find specified track","name":"","statusCode":404}"#] {
            assert!(records(s.as_bytes()).unwrap().is_empty(), "{s}");
        }
        let odd = records(br#"[{"trackName":"Paper Boats","artistName":7,"duration":"x","syncedLyrics":[1],"plainLyrics":{"a":1}},{"name":"x","duration":1e999}]"#);
        assert!(odd.is_none_or(|o| o.iter().all(|r| r.words == Words::None)));
        assert!(records(&[0xff, 0xfe, 0, 1]).is_none());
        assert!(records("[".repeat(100_000).as_bytes()).is_none());
    }
    #[test]
    fn leaves_the_server_alone() {
        let now = Instant::now();
        let mut r = Rest::default();
        assert!(r.left(now).is_none());
        r.failed(now, Some(30), 1.0);
        assert_eq!(r.left(now).map(|d| d.as_secs()), Some(39));
        assert!(r.left(now + Duration::from_secs(40)).is_none());
        for want in [15, 60, 300, 300] {
            r.failed(now, None, 0.0);
            assert_eq!(r.left(now).map(|d| d.as_secs()), Some(want));
        }
        r.failed(now, Some(u64::MAX), 0.0);
        assert!(r.left(now).unwrap() <= Duration::from_secs(6 * 3600));
        r.well();
        assert!(r.left(now).is_none());
    }
}
