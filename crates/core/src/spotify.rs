// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Talking to the Web API of Spotify: what is asked, what comes back, and what a refusal means. Nothing here
//! goes online; `platform/spotify.rs` does.
//!
//! Everybody uses an app of their own, so there is no secret: signing in proves itself with PKCE.
//! See https://developer.spotify.com/personal/documentation/web-api/concepts/authorization-code-pkce-flow
use crate::search::encode;
use serde_json::Value;

pub const ACCOUNTS: &str = "https://accounts.spotify.com";
pub const API: &str = "https://api.spotify.com/v1";
/// Where Spotify sends the browser after signing in: this computer, by its number as Spotify wants it.
/// The port is the one people register. If it is taken another one does: Spotify compares the rest only.
pub const PORT: u16 = 43879;
const PATH: &str = "/callback";
/// What people register, to be copied.
pub const REDIRECT: &str = "http://127.0.0.1:43879/callback";
/// What ButterSmooth asks to be allowed, and nothing more.
pub const SCOPES: [&str; 5] = ["user-read-playback-state", "user-modify-playback-state", "user-library-read", "user-library-modify", "playlist-read-private"];
/// Asked for as well, but nothing depends on it: without it playlists made together with others are missing. Whoever
/// connected before ButterSmooth asked for this stays connected.
pub const SHARED: &str = "playlist-read-collaborative";
/// Where a playlist has a name and a picture that everybody may show, without signing in.
/// See https://developer.spotify.com/documentation/embeds/reference/oembed
pub const OPEN: &str = "https://open.spotify.com";
/// The songs somebody likes. Spotify calls the place so when they play, but does not let other programs start it.
pub const LIKED: &str = "spotify:collection:tracks";
/// So many of them are started at once. Spotify names no limit, and more has been refused.
pub const RUN: usize = 100;
/// The design guidelines allow no more than 20 things in a set.
pub const MOST: usize = 20;
/// Spotify gives up on longer words, and answers at most ten of each sort.
const WORDS: usize = 200;
const FOUND: usize = 10;
/// How much of an album or a playlist one request brings, and of what an artist has made: more is refused.
const SONGS: usize = 50;
const RECORDS: usize = 10;
/// How much of somebody's library one request brings. Albums come with all their songs.
const LISTS: u32 = 50;
const SAVED: u32 = 20;

pub fn redirect(port: u16) -> String {
    format!("http://127.0.0.1:{port}{PATH}")
}

/// 32 hexadecimal digits. Whatever stands around them when it was copied is taken off.
pub fn client_id(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
    (s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())).then_some(s)
}

/// Base64 for addresses, without padding.
pub fn base64url(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..=c.len() {
            out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// The page where somebody allows it. `challenge` is the SHA-256 of the verifier.
pub fn authorize(accounts: &str, client: &str, port: u16, state: &str, challenge: &[u8]) -> String {
    format!(
        "{accounts}/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge_method=S256&code_challenge={}",
        encode(client),
        encode(&redirect(port)),
        encode(&format!("{} {SHARED}", SCOPES.join(" "))),
        encode(state),
        base64url(challenge)
    )
}

/// What a program has said at our door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Callback {
    Code(String),
    /// They said no.
    Denied,
    /// Spotify could not do it.
    Failed,
    /// Not the answer we wait for, whoever it comes from. It changes nothing.
    Foreign,
}

/// Read a request of the browser. `state` is what we gave Spotify to take along: nobody else knows it.
pub fn callback(request: &str, port: u16, state: &str) -> Callback {
    let mut lines = request.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some("GET"), Some(target), Some("HTTP/1.1" | "HTTP/1.0"), None) = (first.next(), first.next(), first.next(), first.next()) else { return Callback::Foreign };
    // A page elsewhere may have its own name point here.
    let host = lines.take_while(|l| !l.is_empty()).filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("host"));
    if host.is_none_or(|(_, v)| v.trim() != format!("127.0.0.1:{port}")) {
        return Callback::Foreign;
    }
    let Some((PATH, query)) = target.split_once('?') else { return Callback::Foreign };
    // Said twice, it is not from Spotify.
    let value = |name: &str| {
        let mut all = query.split('&').filter_map(|p| p.split_once('=')).filter(|(k, _)| *k == name);
        all.next().filter(|_| all.next().is_none()).and_then(|(_, v)| decode(v))
    };
    if state.is_empty() || value("state").as_deref() != Some(state) {
        return Callback::Foreign;
    }
    match (value("code"), value("error")) {
        (Some(code), None) if !code.is_empty() => Callback::Code(code),
        (None, Some(e)) if e == "access_denied" => Callback::Denied,
        (None, Some(_)) => Callback::Failed,
        _ => Callback::Foreign,
    }
}
pub(crate) fn decode(s: &str) -> Option<String> {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match b[i] {
            b'%' => {
                let hex = b.get(i + 1..i + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit))?;
                out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
                i += 2;
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// The form that turns a code into keys.
pub fn exchange(client: &str, port: u16, code: &str, verifier: &str) -> String {
    format!("grant_type=authorization_code&client_id={}&redirect_uri={}&code={}&code_verifier={}", encode(client), encode(&redirect(port)), encode(code), encode(verifier))
}
pub fn refresh(client: &str, token: &str) -> String {
    format!("grant_type=refresh_token&client_id={}&refresh_token={}", encode(client), encode(token))
}

/// Keys to somebody's Spotify. They cannot be printed, so they cannot end up in a log either.
pub struct Tokens {
    pub access: String,
    /// How many seconds it is good for.
    pub lasts: u64,
    /// A new one takes the place of the old one, which is void from then on.
    pub refresh: Option<String>,
    /// Everything we need was allowed.
    pub enough: bool,
    /// Playlists made together with others were allowed too. `None` if nobody said.
    pub shared: Option<bool>,
}
pub fn tokens(body: &[u8]) -> Option<Tokens> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let key = |name: &str| v[name].as_str().filter(|s| (1..=2048).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())).map(String::from);
    if !v["token_type"].as_str()?.eq_ignore_ascii_case("bearer") {
        return None;
    }
    // Nothing said about them means: as asked.
    let has = |x: &str| v["scope"].as_str().map(|s| s.split(' ').any(|y| y == x));
    let enough = SCOPES.iter().all(|x| has(x) != Some(false));
    Some(Tokens { access: key("access_token")?, lasts: v["expires_in"].as_u64().unwrap_or(3600).clamp(60, 86_400), refresh: key("refresh_token"), enough, shared: has(SHARED) })
}

/// What stands in the way of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Offline,
    /// Not allowed any more: after six months, or because somebody took it back.
    SignIn,
    /// The Client ID is unknown to Spotify.
    Client,
    /// Only with Premium.
    Premium,
    /// Not for this account, or not at the moment.
    Refused,
    /// Spotify plays nowhere.
    NoDevice,
    Gone,
    /// Too much at once; again after that many seconds.
    Busy(u64),
    /// The share of the day or month is used up, for as many seconds as Spotify said.
    Quota(Option<u64>),
    Server,
    /// An answer that makes no sense.
    Odd,
}

/// What the token service means with anything but yes.
pub fn token_fault(status: u32, body: &[u8], wait: Option<u64>) -> Fault {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    match (status, v["error"].as_str()) {
        (429, _) => Fault::Busy(pause(wait)),
        (500.., _) => Fault::Server,
        (_, Some("invalid_client" | "unauthorized_client")) => Fault::Client,
        (_, Some("invalid_grant")) => Fault::SignIn,
        _ => Fault::Odd,
    }
}
/// What the API means with anything but yes. Its messages are for people and may change; status and reason do not.
pub fn fault(status: u32, body: &[u8], wait: Option<u64>) -> Fault {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    match (status, v["error"]["reason"].as_str().unwrap_or_default()) {
        (429, "QUOTA_EXCEEDED") => Fault::Quota(wait),
        (429, _) => Fault::Busy(pause(wait)),
        (401, _) => Fault::SignIn,
        (_, "PREMIUM_REQUIRED") => Fault::Premium,
        (_, "NO_ACTIVE_DEVICE") => Fault::NoDevice,
        (403, _) => Fault::Refused,
        (404, _) => Fault::Gone,
        (500.., _) => Fault::Server,
        _ => Fault::Odd,
    }
}
fn pause(wait: Option<u64>) -> u64 {
    wait.unwrap_or(1).clamp(1, 86_400)
}
impl Fault {
    /// How long nothing should be asked.
    pub fn wait(self) -> Option<u64> {
        match self {
            Self::Busy(s) => Some(s),
            Self::Quota(s) => Some(s.unwrap_or(3600)),
            _ => None,
        }
    }
}

/// An artist or whoever made a playlist, with an address if there is something to open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Name {
    pub uri: Option<String>,
    pub name: String,
}
impl Name {
    pub fn card(&self) -> Option<Card> {
        Card::of(self.uri.as_ref()?, &self.name, None)
    }
}
/// Why a song in a list cannot be started from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// Somebody's own file. Only Spotify itself finds it.
    Local,
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    /// Empty for a file of somebody's own.
    pub uri: String,
    pub title: String,
    pub artist: String,
    /// The address of a small picture.
    pub cover: Option<String>,
    /// The album it is on, to go on with after it.
    pub album: Option<String>,
    /// What that is called.
    pub on: String,
    pub by: Vec<Name>,
    /// How long it is, in seconds. 0 if nobody said.
    pub lasts: i64,
    pub explicit: bool,
    pub off: Option<Off>,
    /// Its place in the album or playlist, counted from one, and the disc.
    pub number: u32,
    pub disc: u32,
}
impl Track {
    /// Only songs can be liked; there are podcasts and files of one's own too.
    pub fn song(&self) -> bool {
        self.uri.starts_with("spotify:track:") || self.uri.starts_with("tube:track:")
    }
    /// The page of its album.
    pub fn record(&self) -> Option<Card> {
        let c = Card::of(self.album.as_ref()?, &self.on, self.cover.as_deref())?;
        Some(Card { by: self.by.clone(), ..c }).filter(|c| !c.name.is_empty())
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    pub now: Option<Track>,
    pub next: Vec<Track>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playlist {
    pub uri: String,
    pub name: String,
    pub cover: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Album,
    Single,
    Compilation,
    Artist,
    Playlist,
    /// The songs somebody likes. There is one of these.
    Liked,
}
/// An album, an artist or a playlist: something with a page of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub uri: String,
    pub name: String,
    pub kind: Kind,
    pub by: Vec<Name>,
    /// Empty if nobody said.
    pub year: String,
    pub cover: Option<String>,
}
impl Card {
    /// What is known from a mere link.
    pub fn of(uri: &str, name: &str, cover: Option<&str>) -> Option<Card> {
        let kind = match uri.split(':').nth(1).filter(|_| self::uri(uri) || crate::tube::uri(uri))? {
            "album" => Kind::Album,
            "artist" => Kind::Artist,
            "playlist" => Kind::Playlist,
            "collection" => Kind::Liked,
            _ => return None,
        };
        Some(Card { uri: uri.into(), name: name.into(), kind, cover: cover.map(String::from), ..Default::default() })
    }
    /// What can be pinned to the bar.
    pub fn list(&self) -> Option<Playlist> {
        matches!(self.kind, Kind::Playlist | Kind::Liked).then(|| Playlist { uri: self.uri.clone(), name: self.name.clone(), cover: self.cover.clone() })
    }
    pub fn makers(&self) -> String {
        names(&self.by)
    }
    /// An album can be saved with what we were allowed. Playlists and artists would take more.
    pub fn saves(&self) -> bool {
        matches!(self.kind, Kind::Album | Kind::Single | Kind::Compilation)
    }
}
pub(crate) fn names(by: &[Name]) -> String {
    by.iter().map(|n| n.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// Something that was found, whatever it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thing {
    Song(Track),
    Card(Card),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit<'a> {
    Song(&'a Track),
    Card(&'a Card),
}
impl Thing {
    pub fn hit(&self) -> Hit<'_> {
        match self {
            Self::Song(t) => Hit::Song(t),
            Self::Card(c) => Hit::Card(c),
        }
    }
}
impl Hit<'_> {
    pub fn uri(&self) -> &str {
        match self {
            Self::Song(t) => &t.uri,
            Self::Card(c) => &c.uri,
        }
    }
    pub fn owned(&self) -> Thing {
        match *self {
            Self::Song(t) => Thing::Song(t.clone()),
            Self::Card(c) => Thing::Card(c.clone()),
        }
    }
}

/// Which sort of result somebody wants to see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Only {
    #[default]
    All,
    Songs,
    Albums,
    Artists,
    Playlists,
}
impl Only {
    pub const ALL: [Only; 5] = [Self::All, Self::Songs, Self::Albums, Self::Artists, Self::Playlists];
    /// What Spotify calls it.
    fn sort(self) -> &'static str {
        match self {
            Self::All => "track%2Calbum%2Cartist%2Cplaylist",
            Self::Songs => "track",
            Self::Albums => "album",
            Self::Artists => "artist",
            Self::Playlists => "playlist",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// What Spotify thinks was meant.
    pub best: Option<Thing>,
    pub songs: Vec<Track>,
    pub albums: Vec<Card>,
    pub artists: Vec<Card>,
    pub playlists: Vec<Card>,
    /// Of these there is more.
    pub more: Vec<Only>,
}
impl Found {
    pub fn cards(&self, o: Only) -> &[Card] {
        match o {
            Only::Albums => &self.albums,
            Only::Artists => &self.artists,
            Only::Playlists => &self.playlists,
            _ => &[],
        }
    }
    pub fn count(&self) -> usize {
        self.songs.len() + self.albums.len() + self.artists.len() + self.playlists.len()
    }
}

/// What is on a page: the songs of an album or a playlist, or what an artist has made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    pub songs: Vec<Track>,
    pub albums: Vec<Card>,
    /// How many there are, also those that are not here.
    pub total: u32,
    /// Where the rest begins.
    pub next: Option<u32>,
    /// Spotify keeps to itself what is in it.
    pub closed: bool,
}

/// `spotify:track:…`. What arrives is handed to Windows to open, so it has to be just that.
pub fn uri(s: &str) -> bool {
    if s == LIKED {
        return true;
    }
    let mut p = s.split(':');
    let (Some("spotify"), Some(kind), Some(id), None) = (p.next(), p.next(), p.next(), p.next()) else { return false };
    matches!(kind, "track" | "episode" | "album" | "artist" | "playlist") && (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}
/// What somebody has pasted, if it is from Spotify at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pasted {
    Playlist(String),
    /// A song, an album, or a short link that says nothing.
    Other,
}
pub fn pasted(s: &str) -> Option<Pasted> {
    let s = s.trim().trim_matches(['<', '>', '"', '\'']);
    if s.len() > 2048 {
        return None;
    }
    let parts: Vec<&str> = if s.get(..8).is_some_and(|b| b.eq_ignore_ascii_case("spotify:")) {
        s[8..].split(':').collect()
    } else {
        let web = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
        let (host, path) = web.split_once('/')?;
        match host.to_ascii_lowercase().as_str() {
            "open.spotify.com" | "play.spotify.com" => {}
            "spotify.link" | "spotify.app.link" => return Some(Pasted::Other),
            _ => return None,
        }
        path.split(['?', '#']).next()?.split('/').filter(|p| !p.is_empty() && !p.starts_with("intl-") && *p != "embed").collect()
    };
    // The old way of saying it had whoever made it in front.
    let id = match parts[..] {
        ["playlist", id] | ["user", _, "playlist", id] => format!("spotify:playlist:{id}"),
        _ => return Some(Pasted::Other),
    };
    Some(if uri(&id) { Pasted::Playlist(id) } else { Pasted::Other })
}
/// Pictures come from where Spotify keeps them, and nowhere else.
pub fn picture(url: &str) -> bool {
    let Some((host, path)) = url.strip_prefix("https://").and_then(|r| r.split_once('/')) else { return false };
    let known = ["scdn.co", "spotifycdn.com"].iter().any(|d| host.strip_suffix(d).is_some_and(|h| h.ends_with('.') && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))));
    known && url.len() <= 512 && path.bytes().all(|b| b.is_ascii_graphic())
}
/// The smallest picture that is still sharp, or the biggest there is.
fn cover(images: &Value, least: u64) -> Option<String> {
    let all = || images.as_array().into_iter().flatten().take(20).filter(|i| i["url"].as_str().is_some_and(picture));
    let size = |i: &&Value| i["width"].as_u64().unwrap_or(least);
    let best = all().filter(|i| size(i) >= least).min_by_key(size).or_else(|| all().max_by_key(size))?;
    best["url"].as_str().map(String::from)
}
/// One line, not endless.
pub(crate) fn words(v: &Value) -> Option<String> {
    let s: String = v.as_str()?.chars().filter(|c| !c.is_control()).take(300).collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.into())
}
fn known(v: &Value) -> Option<String> {
    v.as_str().filter(|s| uri(s)).map(String::from)
}
fn makers(v: &Value) -> Vec<Name> {
    v.as_array().into_iter().flatten().take(10).filter_map(|a| Some(Name { uri: known(&a["uri"]), name: words(&a["name"])? })).collect()
}
fn track(v: &Value) -> Option<Track> {
    Some(Track { uri: known(&v["uri"])?, ..described(v)? })
}
fn described(v: &Value) -> Option<Track> {
    let by = makers(&v["artists"]);
    let (from, show) = (&v["album"], &v["show"]);
    let barred = v["is_playable"].as_bool() == Some(false) || v["restrictions"]["reason"].is_string();
    Some(Track {
        uri: String::new(),
        title: words(&v["name"])?,
        artist: if by.is_empty() { words(&show["name"]).unwrap_or_default() } else { names(&by) },
        cover: cover(&from["images"], 120).or_else(|| cover(&v["images"], 120)).or_else(|| cover(&show["images"], 120)),
        album: known(&from["uri"]),
        on: words(&from["name"]).unwrap_or_default(),
        by,
        lasts: v["duration_ms"].as_i64().unwrap_or(0).clamp(0, 360_000_000) / 1000,
        explicit: v["explicit"].as_bool().unwrap_or(false),
        off: barred.then_some(Off::Unavailable),
        number: small(&v["track_number"]),
        disc: small(&v["disc_number"]),
    })
}
pub(crate) fn small(v: &Value) -> u32 {
    v.as_u64().map_or(0, |n| n.min(1_000_000) as u32)
}
fn card(v: &Value) -> Option<Card> {
    let c = Card::of(v["uri"].as_str()?, &words(&v["name"])?, None)?;
    let year = v["release_date"].as_str().and_then(|d| d.get(..4)).filter(|y| y.bytes().all(|b| b.is_ascii_digit()) && *y != "0000");
    let kind = match (c.kind, v["album_type"].as_str()) {
        (Kind::Album, Some("single")) => Kind::Single,
        (Kind::Album, Some("compilation")) => Kind::Compilation,
        (k, _) => k,
    };
    let owner = words(&v["owner"]["display_name"]).map(|name| Name { uri: None, name });
    let by = if kind == Kind::Playlist { owner.into_iter().collect() } else { makers(&v["artists"]) };
    Some(Card { kind, by, year: year.unwrap_or_default().into(), cover: cover(&v["images"], 150), ..c })
}
fn tracks(v: &Value, most: usize) -> Option<Vec<Track>> {
    Some(v.as_array()?.iter().filter_map(track).take(most).collect())
}

pub fn queue(body: &[u8]) -> Option<Queue> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let now = track(&v["currently_playing"]);
    let mut next = tracks(&v["queue"], MOST)?;
    // With nothing after a song Spotify names the song itself, again and again.
    if now.is_some() && next.iter().all(|t| Some(&t.uri) == now.as_ref().map(|n| &n.uri)) {
        next.clear();
    }
    Some(Queue { now, next })
}
/// Part of somebody's library, from a place on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub cards: Vec<Card>,
    /// How many there are in all, as Spotify counts them.
    pub total: u32,
    /// Where the next part begins.
    pub next: Option<u32>,
}
/// Of its own playlists Spotify may say nothing but `null`, or leave them out. What has an address can be played, even
/// if its name is not known.
pub fn playlists(from: u32, body: &[u8]) -> Option<Part> {
    let one = |p: &Value| {
        let c = Card::of(p["uri"].as_str()?, "", None).filter(|c| c.kind == Kind::Playlist)?;
        Some(card(p).unwrap_or(c))
    };
    part(from, LISTS, body, one)
}
pub fn albums(from: u32, body: &[u8]) -> Option<Part> {
    part(from, SAVED, body, |a| card(&a["album"]).filter(Card::saves))
}
fn part(from: u32, step: u32, body: &[u8], one: impl Fn(&Value) -> Option<Card>) -> Option<Part> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let raw = v["items"].as_array()?;
    let to = from.saturating_add(step);
    // A part may be shorter than what was asked for, so where it ends says nothing about where the next one begins.
    let more = v["next"].is_string() || v["next"].is_null() && v["total"].as_u64().is_some_and(|n| n > to.into()) && raw.len() == step as usize;
    let cards: Vec<Card> = raw.iter().take(step as usize).filter_map(one).collect();
    let total = v["total"].as_u64().map_or(from.saturating_add(raw.len() as u32), |n| n.min(1_000_000) as u32);
    Some(Part { cards, total, next: more.then_some(to) })
}
/// The name and the picture of a playlist, as its owner lets everybody show them.
pub fn shown(asked: &str, body: &[u8]) -> Option<Card> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let c = Card::of(asked, &words(&v["title"])?, None)?;
    Some(Card { cover: v["thumbnail_url"].as_str().filter(|u| picture(u)).map(String::from), ..c })
}
/// The address where that is asked.
pub fn embed(host: &str, uri: &str) -> String {
    format!("{host}/oembed?url={}", encode(&format!("{OPEN}/playlist/{}", id(uri))))
}
/// Only what it is, and not what is in it.
pub fn named(asked: &str, body: &[u8]) -> Option<Card> {
    let v: Value = serde_json::from_slice(body).ok()?;
    card(&v).filter(|c| c.kind == Kind::Playlist).map(|c| Card { uri: asked.into(), ..c })
}
pub fn found(body: &[u8]) -> Option<Found> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let sorts = [("tracks", Only::Songs), ("albums", Only::Albums), ("artists", Only::Artists), ("playlists", Only::Playlists)];
    if !sorts.iter().any(|s| v[s.0]["items"].is_array()) {
        return None;
    }
    // Some places in these lists are empty.
    let cards = |sort: &str, fits: fn(Kind) -> bool| -> Vec<Card> { v[sort]["items"].as_array().into_iter().flatten().filter_map(card).filter(|c| fits(c.kind)).take(FOUND).collect() };
    let best = &v["best_match"]["items"][0];
    Some(Found {
        best: track(best).filter(Track::song).map(Thing::Song).or_else(|| card(best).map(Thing::Card)),
        songs: tracks(&v["tracks"]["items"], FOUND).unwrap_or_default(),
        albums: cards("albums", |k| matches!(k, Kind::Album | Kind::Single | Kind::Compilation)),
        artists: cards("artists", |k| k == Kind::Artist),
        playlists: cards("playlists", |k| k == Kind::Playlist),
        more: sorts.iter().filter(|s| v[s.0]["next"].is_string()).map(|s| s.1).collect(),
    })
}

/// A page and, unless it is one of an artist, the beginning of what is on it.
pub fn page(asked: &str, body: &[u8]) -> Option<(Card, Option<Content>)> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let known = Card::of(asked, "", None)?;
    if known.kind == Kind::Liked {
        return Some((known, Some(rest_of(asked, 0, &v)?)));
    }
    // Spotify may lead to the same album under another address. Ours works as well, and is the one we go by.
    let mut c = card(&v).filter(|c| c.saves() == known.saves() && (c.saves() || c.kind == known.kind))?;
    c.uri = known.uri;
    let list = match c.kind {
        Kind::Artist => return Some((c, None)),
        Kind::Playlist => &v["items"],
        _ => &v["tracks"],
    };
    // It leaves out what is in its own playlists.
    let content = if list["items"].is_array() { rest_of(&c.uri, 0, list)? } else { Content { closed: true, ..Default::default() } };
    Some((c, Some(content)))
}
/// Part of what is on a page, from a place on.
pub fn rest(asked: &str, from: u32, body: &[u8]) -> Option<Content> {
    rest_of(asked, from, &serde_json::from_slice(body).ok()?)
}
fn rest_of(asked: &str, from: u32, v: &Value) -> Option<Content> {
    let raw = v["items"].as_array()?;
    let raw = &raw[..raw.len().min(100)];
    let mut c = Content::default();
    match Card::of(asked, "", None)?.kind {
        Kind::Liked => {
            let one = |(i, e): (usize, &Value)| Some(Track { number: from.saturating_add(i as u32 + 1), disc: 0, ..track(&e["track"]).filter(Track::song)? });
            c.songs = raw.iter().enumerate().filter_map(one).collect();
        }
        Kind::Artist => c.albums = raw.iter().filter_map(card).filter(Card::saves).collect(),
        Kind::Playlist => {
            let one = |(i, e): (usize, &Value)| {
                let t = &e["item"];
                let own = e["is_local"].as_bool() == Some(true) || t["uri"].as_str().is_some_and(|u| u.starts_with("spotify:local:"));
                let t = if own { Track { off: Some(Off::Local), album: None, ..described(t)? } } else { track(t)? };
                Some(Track { number: from.saturating_add(i as u32 + 1), disc: 0, ..t })
            };
            c.songs = raw.iter().enumerate().filter_map(one).collect();
        }
        _ => {
            c.songs = raw.iter().filter_map(track).collect();
            for (i, t) in c.songs.iter_mut().enumerate().filter(|(_, t)| t.number == 0) {
                t.number = from.saturating_add(i as u32 + 1);
            }
        }
    }
    let to = from.saturating_add(raw.len() as u32);
    c.total = v["total"].as_u64().map_or(to, |n| n.min(1_000_000) as u32);
    // An empty part would lead to itself for ever.
    c.next = (!raw.is_empty() && if v["total"].is_u64() { to < c.total } else { v["next"].is_string() }).then_some(to);
    Some(c)
}
/// Where the music comes from. Nothing at all is said while nothing plays.
pub fn place(body: &[u8]) -> Option<Option<String>> {
    if body.is_empty() {
        return Some(None);
    }
    let v: Value = serde_json::from_slice(body).ok()?;
    // It is said with or without whose it is.
    let liked = |s: &str| s.starts_with("spotify:") && (s.ends_with(":collection") || s == LIKED);
    Some(v["context"]["uri"].as_str().and_then(|s| if liked(s) { Some(LIKED) } else { Some(s).filter(|s| uri(s)) }).map(String::from))
}

/// What it plays on. Nothing at all comes back if it plays nowhere.
pub fn device(body: &[u8]) -> Option<Option<Device>> {
    if body.is_empty() {
        return Some(None);
    }
    let v: Value = serde_json::from_slice(body).ok()?;
    let d = &v["device"];
    let volume = d["volume_percent"].as_u64().filter(|_| d["supports_volume"] != false && d["is_restricted"] != true);
    Some(d.is_object().then(|| Device { name: words(&d["name"]).unwrap_or_default(), volume: volume.map(|v| v.min(100) as u8) }))
}

/// Which parts of the liked songs are played, by where they begin. `luck`: in any order, so from anywhere.
pub fn parts(total: u32, from: u32, luck: Option<u64>) -> Vec<u32> {
    let step = SONGS as u32;
    let Some(luck) = luck.filter(|_| total > 2 * step) else {
        let from = if luck.is_some() { 0 } else { from };
        return [from, from.saturating_add(step)].into_iter().filter(|p| *p == from || *p < total).collect();
    };
    // One of each half, so that nothing comes twice.
    let half = total / 2;
    let of = |luck: u64, room: u32| (luck % (u64::from(room) + 1)) as u32;
    vec![of(luck, half - step), half + of(luck >> 32, total - half - step)]
}
/// The songs to begin with, in the order they are to be heard. `song` is the one that was clicked.
pub fn run(all: &[Track], song: Option<&str>, luck: Option<u64>) -> Vec<String> {
    let mut v: Vec<String> = all.iter().filter(|t| t.off.is_none()).map(|t| t.uri.clone()).collect();
    if let Some(mut luck) = luck {
        for i in (1..v.len()).rev() {
            // Splitmix: chance enough for songs.
            luck = luck.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (luck ^ luck >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            v.swap(i, ((z ^ z >> 27) % (i as u64 + 1)) as usize);
        }
    } else if let Some(s) = song {
        // The list may have changed since it was shown. The one that was clicked comes first all the same.
        match v.iter().position(|u| u == s) {
            Some(i) => _ = v.drain(..i),
            None => v.insert(0, s.into()),
        }
    }
    v.truncate(RUN);
    v
}
/// How several songs are started.
pub fn start(uris: &[String]) -> (&'static str, String, String) {
    ("PUT", PLAY.into(), serde_json::json!({ "uris": uris }).to_string())
}
pub fn liked(body: &[u8]) -> Option<bool> {
    serde_json::from_slice::<Vec<bool>>(body).ok()?.first().copied()
}

/// Something to ask of Spotify.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Queue,
    /// Somebody's playlists, from a place on, and the albums they saved.
    Playlists(u32),
    Albums(u32),
    /// What a playlist is called that is not among them.
    Named(String),
    /// Which playlist or album plays.
    Place,
    Search(String),
    /// More of one sort.
    Further(String, Only),
    /// An album, an artist or a playlist.
    Page(String),
    /// What is on it, from a place on.
    More(String, u32),
    /// Whether a song or an album is saved.
    Liked(String),
    /// Like it, or not any more.
    Like(String, bool),
    /// Play a playlist, or an album from one of its songs on.
    Play {
        context: String,
        from: Option<String>,
    },
    /// Play the liked songs: from a place on, where this song was seen, or in any order with a number drawn for it.
    Mine {
        from: u32,
        song: Option<String>,
        luck: Option<u64>,
    },
    /// Just this one, when nothing is known around it.
    One(String),
    /// Play all of it in any order. Only YouTube Music knows this.
    Mix(String),
    /// In any order, or in the right one again.
    Shuffle(bool),
    Enqueue(String),
    /// Go to something that is waiting, and where it stood.
    Jump(String, usize),
    /// On what it plays, and how loud that is, and that it be so loud, in hundredths.
    Device,
    Loud(u8),
}
/// What Spotify plays on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// In hundredths. `None`: nobody can turn it from afar.
    pub volume: Option<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Queue(Queue),
    Part(Part),
    Named(Card),
    /// Its address, if there is one.
    Place(Option<String>),
    /// `None`: it plays nowhere.
    Device(Option<Device>),
    Found(Found),
    Page(Card, Option<Content>),
    More(Content),
    Liked(bool),
    Done,
    /// There was nothing to play.
    Nothing,
    /// The queue is another one by now, and nothing was skipped.
    Moved(Queue),
}
impl Ask {
    /// Whether it is about something of YouTube Music. `None` if that cannot be told from the question.
    pub fn of_tube(&self) -> Option<bool> {
        let u = match self {
            Self::Named(u)
            | Self::Page(u)
            | Self::More(u, _)
            | Self::Liked(u)
            | Self::Like(u, _)
            | Self::Play { context: u, .. }
            | Self::One(u)
            | Self::Mix(u)
            | Self::Enqueue(u)
            | Self::Jump(u, _) => u,
            _ => return None,
        };
        Some(crate::tube::ours(u))
    }
    /// Looking at something changes nothing. It can be asked again, and dropped when nobody waits for it.
    pub fn looks(&self) -> bool {
        matches!(
            self,
            Self::Queue | Self::Playlists(_) | Self::Albums(_) | Self::Named(_) | Self::Place | Self::Device | Self::Search(_) | Self::Further(..) | Self::Page(_) | Self::More(..) | Self::Liked(_)
        )
    }
    /// How it is said: the verb, the rest of the address, and what goes along. `Jump` and `Mine` take several.
    pub fn request(&self) -> (&'static str, String, String) {
        let get = |p: &str| ("GET", p.to_string(), String::new());
        let play = |v: Value| ("PUT", PLAY.to_string(), v.to_string());
        match self {
            Self::Queue | Self::Jump(..) => get("/me/player/queue"),
            Self::Playlists(from) => get(&format!("/me/playlists?limit={LISTS}&offset={from}")),
            Self::Albums(from) => get(&format!("/me/albums?limit={SAVED}&offset={from}")),
            Self::Named(u) => get(&format!("/playlists/{}?fields={}", id(u), encode("uri,name,images,owner(display_name)"))),
            Self::Mine { from, .. } => get(&format!("/me/tracks?limit={SONGS}&offset={from}")),
            Self::Place | Self::Device => get("/me/player"),
            Self::Loud(v) => ("PUT", format!("/me/player/volume?volume_percent={}", v.min(&100)), String::new()),
            Self::Search(q) => get(&format!("/search?type={}&limit={FOUND}&best_match=true&q={}", Only::All.sort(), sought(q))),
            Self::Further(q, o) => get(&format!("/search?type={}&limit={FOUND}&offset={FOUND}&q={}", o.sort(), sought(q))),
            Self::Page(u) => match u.split(':').nth(1) {
                Some("collection") => Self::More(u.clone(), 0).request(),
                Some("artist") => get(&format!("/artists/{}", id(u))),
                Some("playlist") => get(&format!("/playlists/{}?additional_types=track%2Cepisode&fields={}", id(u), encode(&format!("uri,name,images,owner(display_name),items({PARTS})")))),
                _ => get(&format!("/albums/{}", id(u))),
            },
            Self::More(u, from) => match u.split(':').nth(1) {
                Some("collection") => get(&format!("/me/tracks?limit={SONGS}&offset={from}")),
                Some("artist") => get(&format!("/artists/{}/albums?include_groups=album%2Csingle&limit={RECORDS}&offset={from}", id(u))),
                Some("playlist") => get(&format!("/playlists/{}/items?additional_types=track%2Cepisode&limit={SONGS}&offset={from}&fields={}", id(u), encode(PARTS))),
                _ => get(&format!("/albums/{}/tracks?limit={SONGS}&offset={from}", id(u))),
            },
            Self::Liked(u) => get(&format!("/me/library/contains?uris={}", encode(u))),
            Self::Like(u, on) => (if *on { "PUT" } else { "DELETE" }, format!("/me/library?uris={}", encode(u)), String::new()),
            Self::Play { context, from: Some(t) } => play(serde_json::json!({ "context_uri": context, "offset": { "uri": t } })),
            Self::Play { context, from: None } => play(serde_json::json!({ "context_uri": context })),
            // Never asked of Spotify, which gets `Shuffle` and `Play`.
            Self::Mix(u) => play(serde_json::json!({ "context_uri": u })),
            Self::One(u) => play(serde_json::json!({ "uris": [u] })),
            Self::Shuffle(on) => ("PUT", format!("/me/player/shuffle?state={on}"), String::new()),
            Self::Enqueue(u) => ("POST", format!("/me/player/queue?uri={}", encode(u)), String::new()),
        }
    }
    pub fn answer(&self, body: &[u8]) -> Option<Answer> {
        Some(match self {
            Self::Queue | Self::Jump(..) => Answer::Queue(queue(body)?),
            Self::Playlists(from) => Answer::Part(playlists(*from, body)?),
            Self::Albums(from) => Answer::Part(albums(*from, body)?),
            Self::Named(u) => Answer::Named(named(u, body)?),
            Self::Mine { from, .. } => Answer::More(rest(LIKED, *from, body)?),
            Self::Place => Answer::Place(place(body)?),
            Self::Device => Answer::Device(device(body)?),
            Self::Search(_) | Self::Further(..) => Answer::Found(found(body)?),
            Self::Page(u) => page(u, body).map(|(c, all)| Answer::Page(c, all))?,
            Self::More(u, from) => Answer::More(rest(u, *from, body)?),
            Self::Liked(_) => Answer::Liked(liked(body)?),
            _ => Answer::Done,
        })
    }
    /// Play a song that was found: its album goes on after it, as it would in Spotify.
    pub fn play(t: &Track) -> Ask {
        match &t.album {
            // There a song brings a mix of its own.
            Some(a) if !crate::tube::ours(&t.uri) => Self::Play { context: a.clone(), from: Some(t.uri.clone()) },
            _ => Self::One(t.uri.clone()),
        }
    }
}
const PLAY: &str = "/me/player/play";
/// Of a playlist only what is shown: a whole one with a hundred songs would be half a megabyte.
const PARTS: &str = "total,next,items(is_local,item(uri,name,duration_ms,explicit,is_playable,restrictions,artists(uri,name),album(uri,name,images),show(name,images),images))";
fn sought(q: &str) -> String {
    encode(&q.chars().take(WORDS).collect::<String>())
}
fn id(uri: &str) -> &str {
    uri.rsplit(':').next().unwrap_or_default()
}

/// The next song.
pub const SKIP: (&str, &str) = ("POST", "/me/player/next");

/// Spotify has no way to go to a place in the queue, so whatever comes before it is skipped. How many times,
/// in the queue as it is now: the nearest to where it was seen. Nothing if it is not there any more.
pub fn skips(now: &Queue, uri: &str, seen: usize) -> Option<usize> {
    let all = now.next.iter().enumerate().filter(|(_, t)| t.uri == uri).map(|(i, _)| i);
    all.min_by_key(|i| i.abs_diff(seen)).map(|i| i + 1)
}

/// Of what waits to be asked, only the last look at each thing is worth the way.
pub fn tidy(waiting: &mut Vec<Ask>) {
    let all = std::mem::take(waiting);
    for (i, a) in all.iter().enumerate() {
        let again = |b: &Ask| match (a, b) {
            // Another page does not take the place of this one, nor an album that of the song that plays.
            (Ask::Page(_) | Ask::More(..) | Ask::Named(_) | Ask::Playlists(_) | Ask::Albums(_), _) => a == b,
            (Ask::Liked(x), Ask::Liked(y)) => x.split(':').nth(1) == y.split(':').nth(1),
            _ => std::mem::discriminant(a) == std::mem::discriminant(b),
        };
        if !(a.looks() && all[i + 1..].iter().any(again)) {
            waiting.push(a.clone());
        }
    }
}

/// The panel is closed, so nobody waits for what was only to be looked at, except perhaps the bar.
pub fn hush(waiting: &mut Vec<Ask>, bar: bool) {
    waiting.retain(|a| !a.looks() || bar && matches!(a, Ask::Queue | Ask::Place));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_closed_panel_does_not_call_off_what_the_bar_asked() {
        let all = [Ask::Playlists(0), Ask::Queue, Ask::Liked("a".into()), Ask::Like("a".into(), true)];
        let left = |queue| {
            let mut v = all.to_vec();
            hush(&mut v, queue);
            v
        };
        assert_eq!((left(false), left(true)), (all[3..].to_vec(), vec![all[1].clone(), all[3].clone()]));
    }

    fn bytes(v: Value) -> Vec<u8> {
        v.to_string().into_bytes()
    }
    fn song(n: u32) -> Value {
        json!({
            "uri": format!("spotify:track:made{n}"), "name": format!("Song {n}"), "artists": [{ "name": "Ada" }, { "name": "Bo" }],
            "album": { "uri": "spotify:album:made", "images": [
                { "url": "https://i.scdn.co/image/big", "width": 640 }, { "url": "https://i.scdn.co/image/mid", "width": 300 }, { "url": "https://i.scdn.co/image/small", "width": 64 }
            ] }
        })
    }

    #[test]
    fn a_client_id_is_recognised() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(client_id(id).as_deref(), Some(id));
        assert_eq!(client_id(" \"0123456789ABCDEF0123456789abcdef\"\r\n").as_deref(), Some(id));
        for bad in ["", "0123", "0123456789abcdef0123456789abcdeg", "0123456789abcdef0123456789abcdef0", "https://developer.spotify.com"] {
            assert_eq!(client_id(bad), None);
        }
    }
    #[test]
    fn the_challenge_is_that_of_the_standard() {
        // RFC 7636, appendix B: the verifier of these bytes, and the SHA-256 of that.
        let random = [116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212, 37, 77, 105, 214, 191, 240, 91, 88, 5, 88, 83, 132, 141, 121];
        assert_eq!(base64url(&random), "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        let hash = [19, 211, 30, 150, 26, 26, 216, 236, 47, 22, 177, 12, 76, 152, 46, 8, 118, 168, 120, 173, 109, 241, 68, 86, 110, 225, 137, 74, 203, 112, 249, 195];
        assert_eq!(base64url(&hash), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!((base64url(b""), base64url(b"a"), base64url(b"ab")), (String::new(), "YQ".into(), "YWI".into()));
        // Any 48 bytes make a verifier of the length that is allowed.
        assert_eq!(base64url(&[255; 48]).len(), 64);
    }
    #[test]
    fn the_page_asks_for_little_and_keeps_nothing_secret_in_it() {
        let u = authorize(ACCOUNTS, "abc", 43879, "s t", &[0; 32]);
        assert!(u.starts_with("https://accounts.spotify.com/authorize?response_type=code&client_id=abc&"), "{u}");
        assert!(u.contains("playlist-read-private%20playlist-read-collaborative&"), "{u}");
        assert!(u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A43879%2Fcallback") && u.contains("code_challenge_method=S256") && u.contains("state=s%20t"), "{u}");
        assert!(!u.contains("secret") && !u.contains("streaming") && !u.contains("email"), "{u}");
        assert!(!redirect(1).contains("localhost"));
        assert_eq!(redirect(PORT), REDIRECT);
    }
    #[test]
    fn only_the_answer_we_wait_for_counts() {
        let ask = |line: &str| callback(&format!("{line}\r\nHost: 127.0.0.1:5000\r\nAccept: */*\r\n\r\n"), 5000, "xyz");
        assert_eq!(ask("GET /callback?code=a%2Bb&state=xyz HTTP/1.1"), Callback::Code("a+b".into()));
        assert_eq!(ask("GET /callback?error=access_denied&state=xyz HTTP/1.1"), Callback::Denied);
        assert_eq!(ask("GET /callback?error=server_error&state=xyz HTTP/1.1"), Callback::Failed);
        for bad in [
            "",
            "GET /",
            "GET /favicon.ico HTTP/1.1",
            "GET /callback HTTP/1.1",
            "GET /callback?code=a HTTP/1.1",
            "GET /callback?code=a&state=other HTTP/1.1",
            "GET /callback?code=a&state=xyz&state=xyz HTTP/1.1",
            "GET /callback?code=a&code=b&state=xyz HTTP/1.1",
            "GET /callback?code=&state=xyz HTTP/1.1",
            "GET /callback?state=xyz HTTP/1.1",
            "GET /callback?code=%zz&state=xyz HTTP/1.1",
            "GET /callback?code=%é&state=xyz HTTP/1.1",
            "GET /callback?code=%ff&state=xyz HTTP/1.1",
            "GET /callbacks?code=a&state=xyz HTTP/1.1",
            "POST /callback?code=a&state=xyz HTTP/1.1",
            "GET /callback?code=a&state=xyz x HTTP/1.1",
        ] {
            assert_eq!(ask(bad), Callback::Foreign, "{bad}");
        }
        // From a page that has its own name point at this computer, or without saying where to.
        for host in ["Host: evil.example:5000", "Host: 127.0.0.1:5001", "Accept: */*"] {
            assert_eq!(callback(&format!("GET /callback?code=a&state=xyz HTTP/1.1\r\n{host}\r\n\r\n"), 5000, "xyz"), Callback::Foreign);
        }
        assert_eq!(callback("GET /callback?code=a&state= HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n", 1, ""), Callback::Foreign);
    }
    #[test]
    fn keys_are_taken_only_from_a_whole_answer() {
        let t = tokens(&bytes(json!({ "access_token": "A", "token_type": "Bearer", "expires_in": 3600, "refresh_token": "R", "scope": SCOPES.join(" ") }))).unwrap();
        assert_eq!((t.access.as_str(), t.lasts, t.refresh.as_deref(), t.enough), ("A", 3600, Some("R"), true));
        let t = tokens(&bytes(json!({ "access_token": "A", "token_type": "bearer", "scope": "user-library-read" }))).unwrap();
        assert!(!t.enough && t.refresh.is_none());
        // Whoever connected before ButterSmooth asked for more has enough all the same.
        let of = |scope: String| tokens(&bytes(json!({ "access_token": "A", "token_type": "Bearer", "scope": scope }))).map(|t| (t.enough, t.shared)).unwrap();
        assert_eq!((of(SCOPES.join(" ")), of(format!("{SHARED} {}", SCOPES.join(" ")))), ((true, Some(false)), (true, Some(true))));
        assert_eq!(tokens(&bytes(json!({ "access_token": "A", "token_type": "Bearer" }))).map(|t| (t.enough, t.shared)), Some((true, None)));
        for bad in [json!({}), json!([]), json!({ "access_token": 5, "token_type": "Bearer" }), json!({ "access_token": "a\r\nX: y", "token_type": "Bearer" }), json!({ "access_token": "A" })] {
            assert!(tokens(&bytes(bad)).is_none());
        }
        assert!(tokens(b"<html>").is_none());
        assert_eq!(refresh("c", "a&b"), "grant_type=refresh_token&client_id=c&refresh_token=a%26b");
        assert!(exchange("c", 7, "k", "v").contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A7%2Fcallback&code=k&code_verifier=v"));
    }
    #[test]
    fn a_refusal_is_understood() {
        let e = |status, reason: &str, wait| fault(status, &bytes(json!({ "error": { "status": status, "message": "x", "reason": reason } })), wait);
        assert_eq!(e(429, "QUOTA_EXCEEDED", Some(7200)), Fault::Quota(Some(7200)));
        assert_eq!(fault(429, b"", Some(5)), Fault::Busy(5));
        assert_eq!(fault(429, b"Too many requests", None), Fault::Busy(1));
        assert_eq!(e(403, "PREMIUM_REQUIRED", None), Fault::Premium);
        assert_eq!(e(404, "NO_ACTIVE_DEVICE", None), Fault::NoDevice);
        assert_eq!((e(403, "", None), e(404, "", None), e(401, "", None), e(502, "", None), e(400, "", None)), (Fault::Refused, Fault::Gone, Fault::SignIn, Fault::Server, Fault::Odd));
        // A message is not a reason.
        assert_eq!(fault(429, br#"{"error":{"message":"QUOTA_EXCEEDED"}}"#, Some(2)), Fault::Busy(2));
        assert_eq!((Fault::Busy(3).wait(), Fault::Quota(None).wait(), Fault::Offline.wait()), (Some(3), Some(3600), None));
        let t = |status, error: &str| token_fault(status, &bytes(json!({ "error": error })), None);
        assert_eq!((t(400, "invalid_grant"), t(400, "invalid_client"), t(400, "x"), t(503, "invalid_grant")), (Fault::SignIn, Fault::Client, Fault::Odd, Fault::Server));
    }
    #[test]
    fn it_is_known_which_playlist_plays() {
        assert_eq!(place(b""), Some(None));
        assert_eq!(place(&bytes(json!({ "context": { "uri": "spotify:playlist:abc" }, "is_playing": true }))), Some(Some("spotify:playlist:abc".into())));
        for liked in ["spotify:user:a:collection", "spotify:collection", LIKED] {
            assert_eq!(place(&bytes(json!({ "context": { "uri": liked } }))), Some(Some(LIKED.into())));
        }
        for none in [json!({ "context": null }), json!({ "context": { "uri": "spotify:user:a" } }), json!({})] {
            assert_eq!(place(&bytes(none)), Some(None));
        }
        assert_eq!(place(b"<html>"), None);
    }
    #[test]
    fn a_queue_is_read_and_strange_things_in_it_left_out() {
        let podcast = json!({ "uri": "spotify:episode:e1", "name": "Talk", "images": [{ "url": "https://i.scdn.co/image/e" }], "show": { "name": "The Show" } });
        let own = json!({ "uri": "spotify:local:a:b:c:1", "name": "Mine" });
        let q = queue(&bytes(json!({ "currently_playing": song(1), "queue": [song(2), null, own, podcast, 5, { "uri": "spotify:track:x" }] }))).unwrap();
        let now = q.now.clone().unwrap();
        assert_eq!((now.title.as_str(), now.artist.as_str(), now.cover.as_deref(), now.song()), ("Song 1", "Ada, Bo", Some("https://i.scdn.co/image/mid"), true));
        assert_eq!(q.next.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Song 2", "Talk"]);
        assert_eq!((q.next[1].artist.as_str(), q.next[1].song()), ("The Show", false));
        assert_eq!(queue(&bytes(json!({ "currently_playing": null, "queue": [] }))), Some(Queue::default()));
        let alone = queue(&bytes(json!({ "currently_playing": song(1), "queue": vec![song(1); 10] }))).unwrap();
        assert!(alone.next.is_empty());
        let long = queue(&bytes(json!({ "currently_playing": null, "queue": (0..500).map(song).collect::<Vec<_>>() }))).unwrap();
        assert_eq!(long.next.len(), MOST);
        for bad in [&b""[..], b"[]", b"null", b"{}", b"{\"queue\":7}", &[0xff, 0xfe]] {
            assert_eq!(queue(bad), None);
        }
    }
    #[test]
    fn playlists_and_songs_are_read() {
        let v = json!({ "total": 7, "items": [
            { "uri": "spotify:playlist:p1", "name": "Morning\nrun", "images": null, "owner": { "display_name": "Bo" } },
            { "uri": "spotify:playlist:p2", "name": "Rain", "images": [{ "url": "https://mosaic.scdn.co/640/ab", "width": null }] },
            null, { "uri": "file:///c:/x.exe", "name": "Bad" }, { "uri": "spotify:playlist:p3", "name": " " }
        ] });
        let p = playlists(0, &bytes(v)).unwrap();
        // One without a name is one all the same.
        assert_eq!(p.cards.iter().map(|p| (p.name.as_str(), p.cover.is_some())).collect::<Vec<_>>(), [("Morningrun", false), ("Rain", true), ("", false)]);
        assert_eq!((p.cards[0].makers().as_str(), p.total, p.next), ("Bo", 7, None));
        assert_eq!(found(&bytes(json!({ "tracks": { "items": [song(4)] } }))).unwrap().songs[0].album.as_deref(), Some("spotify:album:made"));
        assert_eq!(found(b"{}"), None);
        assert_eq!((liked(b"[true]"), liked(b"[]"), liked(b"{}")), (Some(true), None, None));
    }
    #[test]
    fn a_library_comes_in_parts_whatever_is_left_out_of_them() {
        let list = |n: u32| json!({ "uri": format!("spotify:playlist:p{n}"), "name": format!("List {n}") });
        // Three are missing without a word, but the next part begins where it always would.
        let v = json!({ "total": 120, "next": "https://api.spotify.com/v1/x", "items": (0..47).map(list).collect::<Vec<_>>() });
        assert_eq!(playlists(0, &bytes(v)).map(|p| (p.cards.len(), p.total, p.next)), Some((47, 120, Some(50))));
        let v = json!({ "total": 120, "next": null, "items": [null, null, list(1)] });
        assert_eq!(playlists(100, &bytes(v)).map(|p| (p.cards.len(), p.total, p.next)), Some((1, 120, None)));
        let v = json!({ "total": 3, "items": [{ "album": album(1, "album") }, { "album": null }, album(2, "album"), { "album": list(1) }] });
        let a = albums(0, &bytes(v)).unwrap();
        assert_eq!((a.cards.len(), a.cards[0].name.as_str()), (1, "Album 1"));
        assert_eq!((playlists(0, b"{}"), albums(0, b"[]"), playlists(0, b"<")), (None, None, None));
    }
    #[test]
    fn the_liked_songs_are_a_page_like_others() {
        assert!(uri(LIKED) && !uri("spotify:collection:x") && !uri("spotify:collection"));
        let c = Card::of(LIKED, "Liked", None).unwrap();
        assert!(c.list().is_some() && !c.saves());
        let v = json!({ "total": 90, "next": "x", "items": [{ "track": song(1) }, { "track": null }, { "track": song(3) }] });
        let (c, all) = page(LIKED, &bytes(v)).unwrap();
        let all = all.unwrap();
        assert_eq!((c.kind, all.total, all.next, all.songs.iter().map(|t| t.number).collect::<Vec<_>>()), (Kind::Liked, 90, Some(3), vec![1, 3]));
    }
    #[test]
    fn liked_songs_are_started_from_the_one_that_was_clicked_or_from_anywhere() {
        assert_eq!((parts(400, 120, None), parts(130, 120, None), parts(0, 0, None), parts(80, 0, Some(9))), (vec![120, 170], vec![120], vec![0], vec![0, 50]));
        for luck in [0, 1, 77, u64::MAX, 0x1234_5678_9abc_def0] {
            for total in [101, 102, 250, 9999] {
                let p = parts(total, 7, Some(luck));
                assert!(p[0] + 50 <= p[1] && p[1] + 50 <= total, "{p:?} of {total}");
            }
        }
        let all: Vec<Track> = (0..120).map(|n| track(&song(n)).unwrap()).collect();
        let r = run(&all, Some("spotify:track:made4"), None);
        assert_eq!((r.len(), r[0].as_str(), r[1].as_str()), (100, "spotify:track:made4", "spotify:track:made5"));
        assert_eq!(run(&all, Some("spotify:track:new"), None)[..2], ["spotify:track:new", "spotify:track:made0"]);
        let mut mixed = run(&all[..60], None, Some(5));
        assert_ne!(mixed[..5], run(&all, None, None)[..5]);
        mixed.sort();
        mixed.dedup();
        assert_eq!(mixed.len(), 60, "each of them once");
        assert!(run(&[], None, Some(1)).is_empty());
        assert_eq!(start(&["spotify:track:a".into()]), ("PUT", "/me/player/play".into(), r#"{"uris":["spotify:track:a"]}"#.into()));
    }
    #[test]
    fn a_link_to_a_playlist_is_recognised() {
        let id = "37i9dQZEVXcQ9COmYvdajy";
        for good in [
            format!("https://open.spotify.com/playlist/{id}?si=0123abc&pi=x"),
            format!(" https://open.spotify.com/intl-fr/playlist/{id}\r\n"),
            format!("open.spotify.com/playlist/{id}/"),
            format!("http://open.spotify.com/user/spotify/playlist/{id}#a"),
            format!("https://open.spotify.com/embed/playlist/{id}"),
            format!("spotify:playlist:{id}"),
            format!("<spotify:user:bo:playlist:{id}>"),
        ] {
            assert_eq!(pasted(&good), Some(Pasted::Playlist(format!("spotify:playlist:{id}"))), "{good}");
        }
        for other in [
            "https://open.spotify.com/album/abc",
            "spotify:track:a",
            "https://spotify.link/abc",
            "https://open.spotify.com/",
            "https://open.spotify.com/playlist/a%2Fb",
            "spotify:playlist:é",
            "spotify:",
        ] {
            assert_eq!(pasted(other), Some(Pasted::Other), "{other}");
        }
        for no in ["", "spotify", "rain", "a/b", "https://evil.example/playlist/abc", "https://open.spotify.com.evil.example/playlist/a", "é:é:é:é:é", &"spotify:".repeat(900)] {
            assert_eq!(pasted(no), None, "{no}");
        }
    }
    #[test]
    fn a_playlist_that_is_not_in_the_library_has_a_name_too() {
        let u = "spotify:playlist:abc";
        assert_eq!(embed("https://x", u), "https://x/oembed?url=https%3A%2F%2Fopen.spotify.com%2Fplaylist%2Fabc");
        let c = shown(u, &bytes(json!({ "title": "Discover Weekly", "thumbnail_url": "https://pickasso.spotifycdn.com/image/ab", "html": "<iframe>" }))).unwrap();
        assert_eq!((c.uri.as_str(), c.name.as_str(), c.cover.is_some(), c.kind), (u, "Discover Weekly", true, Kind::Playlist));
        assert_eq!(shown(u, &bytes(json!({ "title": "A", "thumbnail_url": "https://evil.example/a" }))).unwrap().cover, None);
        assert!(shown(u, b"").is_none() && shown(u, b"{}").is_none() && shown("x", br#"{"title":"A"}"#).is_none());
        assert_eq!(named(u, &bytes(json!({ "uri": "spotify:playlist:other", "name": "Mix" }))).map(|c| c.uri).as_deref(), Some(u));
        assert!(named(u, &bytes(album(1, "album"))).is_none());
    }
    #[test]
    fn addresses_from_elsewhere_are_not_followed() {
        for good in ["https://i.scdn.co/image/ab", "https://image-cdn-ak.spotifycdn.com/image/ab"] {
            assert!(picture(good), "{good}");
        }
        for bad in [
            "http://i.scdn.co/a",
            "https://scdn.co.evil.example/a",
            "https://evilscdn.co/a",
            "https://i.scdn.co@evil.example/a",
            "https://evil.example/.scdn.co/a",
            "https://a:1.scdn.co/x",
            "https://i.scdn.co/a b",
            "https://i.scdn.co",
            "file:///c:/a",
        ] {
            assert!(!picture(bad), "{bad}");
        }
        assert!(uri("spotify:track:4uLU6hMCjMI75M1A2tKUQC"));
        for bad in ["spotify:track:", "spotify:track:a/b", "spotify:track:a:b", "spotify:user:a", "https://x", "spotify:track:é"] {
            assert!(!uri(bad), "{bad}");
        }
    }
    #[test]
    fn a_place_in_the_queue_is_found_again() {
        let q = queue(&bytes(json!({ "currently_playing": song(9), "queue": [song(1), song(2), song(1), song(3)] }))).unwrap();
        assert_eq!(skips(&q, "spotify:track:made1", 0), Some(1));
        assert_eq!(skips(&q, "spotify:track:made1", 3), Some(3));
        assert_eq!(skips(&q, "spotify:track:made3", 9), Some(4));
        assert_eq!(skips(&q, "spotify:track:made7", 0), None);
    }
    #[test]
    fn what_is_asked_is_what_the_reference_says() {
        let of = |a: Ask| {
            let (verb, path, body) = a.request();
            format!("{verb} {path} {body}").trim().to_string()
        };
        assert_eq!(of(Ask::Queue), "GET /me/player/queue");
        assert_eq!((of(Ask::Playlists(0)), of(Ask::Playlists(50))), ("GET /me/playlists?limit=50&offset=0".into(), "GET /me/playlists?limit=50&offset=50".into()));
        assert_eq!((of(Ask::Albums(20)), of(Ask::Page(LIKED.into()))), ("GET /me/albums?limit=20&offset=20".into(), "GET /me/tracks?limit=50&offset=0".into()));
        assert_eq!(of(Ask::More(LIKED.into(), 50)), of(Ask::Mine { from: 50, song: None, luck: None }));
        assert_eq!(of(Ask::Named("spotify:playlist:c3".into())), "GET /playlists/c3?fields=uri%2Cname%2Cimages%2Cowner%28display_name%29");
        assert_eq!(of(Ask::Search("été & co".into())), "GET /search?type=track%2Calbum%2Cartist%2Cplaylist&limit=10&best_match=true&q=%C3%A9t%C3%A9%20%26%20co");
        assert_eq!(of(Ask::Further("a".into(), Only::Albums)), "GET /search?type=album&limit=10&offset=10&q=a");
        assert_eq!((of(Ask::Page("spotify:album:a1".into())), of(Ask::Page("spotify:artist:b2".into()))), ("GET /albums/a1".into(), "GET /artists/b2".into()));
        assert_eq!(of(Ask::More("spotify:album:a1".into(), 50)), "GET /albums/a1/tracks?limit=50&offset=50");
        assert_eq!(of(Ask::More("spotify:artist:b2".into(), 0)), "GET /artists/b2/albums?include_groups=album%2Csingle&limit=10&offset=0");
        let p = of(Ask::Page("spotify:playlist:c3".into()));
        assert!(p.starts_with("GET /playlists/c3?additional_types=track%2Cepisode&fields=uri%2Cname") && !p[4..].contains(' '), "{p}");
        assert!(of(Ask::More("spotify:playlist:c3".into(), 100)).starts_with("GET /playlists/c3/items?additional_types=track%2Cepisode&limit=50&offset=100&fields=total"));
        assert_eq!(of(Ask::Shuffle(true)), "PUT /me/player/shuffle?state=true");
        assert_eq!(of(Ask::Liked("spotify:track:a".into())), "GET /me/library/contains?uris=spotify%3Atrack%3Aa");
        assert_eq!(of(Ask::Like("spotify:track:a".into(), false)), "DELETE /me/library?uris=spotify%3Atrack%3Aa");
        assert_eq!(of(Ask::Enqueue("spotify:track:a".into())), "POST /me/player/queue?uri=spotify%3Atrack%3Aa");
        let t = Track { uri: "spotify:track:a".into(), album: Some("spotify:album:b".into()), ..Default::default() };
        assert_eq!(of(Ask::play(&t)), r#"PUT /me/player/play {"context_uri":"spotify:album:b","offset":{"uri":"spotify:track:a"}}"#);
        assert_eq!(of(Ask::play(&Track { album: None, ..t })), r#"PUT /me/player/play {"uris":["spotify:track:a"]}"#);
        assert!(of(Ask::Search("a".repeat(900))).len() < 300);
    }
    #[test]
    fn only_the_last_look_is_worth_the_way() {
        let s = |q: &str| Ask::Search(q.into());
        let mut w = vec![s("a"), Ask::Queue, Ask::Enqueue("x".into()), s("ab"), Ask::Enqueue("x".into()), Ask::Queue, s("abc")];
        tidy(&mut w);
        assert_eq!(w, [Ask::Enqueue("x".into()), Ask::Enqueue("x".into()), Ask::Queue, s("abc")]);
        let (a, b) = ("spotify:album:a".to_string(), "spotify:album:b".to_string());
        let mut w =
            vec![Ask::Page(a.clone()), Ask::Liked(a.clone()), Ask::Page(b.clone()), Ask::Liked("spotify:track:t".into()), Ask::Page(a.clone()), Ask::More(a.clone(), 50), Ask::More(a.clone(), 100)];
        tidy(&mut w);
        assert_eq!(w, [Ask::Liked(a.clone()), Ask::Page(b), Ask::Liked("spotify:track:t".into()), Ask::Page(a.clone()), Ask::More(a.clone(), 50), Ask::More(a, 100)]);
    }
    fn album(n: u32, sort: &str) -> Value {
        json!({ "uri": format!("spotify:album:a{n}"), "name": format!("Album {n}"), "album_type": sort, "release_date": "2019-03-01", "artists": [{ "name": "Ada", "uri": "spotify:artist:ada" }] })
    }
    #[test]
    fn everything_that_is_found_is_read() {
        let v = json!({
            "best_match": { "items": [album(1, "album")] },
            "tracks": { "items": [song(1), null], "next": "https://api.spotify.com/v1/search?x" },
            "albums": { "items": [album(1, "album"), album(2, "single"), { "uri": "spotify:artist:no", "name": "No album" }], "next": null },
            "artists": { "items": [{ "uri": "spotify:artist:ada", "name": "Ada", "images": [] }] },
            "playlists": { "items": [null, { "uri": "spotify:playlist:p", "name": "Mix", "owner": { "display_name": "Bo" } }, { "uri": "javascript:1", "name": "Bad" }] }
        });
        let f = found(&bytes(v)).unwrap();
        assert!(matches!(&f.best, Some(Thing::Card(c)) if c.uri == "spotify:album:a1" && c.year == "2019" && c.by[0].uri.as_deref() == Some("spotify:artist:ada")));
        assert_eq!((f.songs.len(), f.albums.len(), f.artists.len(), f.playlists.len(), f.count()), (1, 2, 1, 1, 5));
        assert_eq!((f.albums[1].kind, f.playlists[0].makers().as_str(), f.more), (Kind::Single, "Bo", vec![Only::Songs]));
        // A song can be the best match, and none at all is fine.
        let best = |b: Value| found(&bytes(json!({ "best_match": b, "tracks": { "items": [] } }))).unwrap().best;
        assert!(matches!(best(json!({ "items": [song(3)] })), Some(Thing::Song(t)) if t.title == "Song 3"));
        for odd in
            [json!(null), json!({}), json!({ "items": [] }), json!({ "items": [null] }), json!({ "items": [{ "uri": "spotify:show:s", "name": "S" }] }), json!(5), json!({ "items": { "0": 1 } })]
        {
            assert_eq!(best(odd), None);
        }
        for bad in [&b"[]"[..], b"null", b"{\"tracks\":5}", b"\"x\"", b"{\"albums\":{\"items\":{}}}"] {
            assert_eq!(found(bad), None);
        }
    }
    #[test]
    fn an_album_is_read_page_by_page() {
        let one =
            |n: u32| json!({ "uri": format!("spotify:track:t{n}"), "name": format!("T{n}"), "duration_ms": 61_500, "track_number": n, "disc_number": 1, "explicit": n == 2, "is_playable": n != 3 });
        let mut v = album(7, "compilation");
        v["tracks"] = json!({ "items": [one(1), one(2), one(3)], "total": 5, "next": "x" });
        let (c, all) = page("spotify:album:mine", &bytes(v)).unwrap();
        let all = all.unwrap();
        assert_eq!((c.uri.as_str(), c.kind, all.total, all.next, all.closed), ("spotify:album:mine", Kind::Compilation, 5, Some(3), false));
        assert_eq!((all.songs[0].lasts, all.songs[1].explicit, all.songs[2].off, all.songs[1].off), (61, true, Some(Off::Unavailable), None));
        let end = rest("spotify:album:mine", 3, &bytes(json!({ "items": [one(4), one(5)], "total": 5 }))).unwrap();
        assert_eq!((end.songs.len(), end.next), (2, None));
        // It says there is more and gives nothing.
        assert_eq!(rest("spotify:album:mine", 3, &bytes(json!({ "items": [], "total": 5, "next": "x" }))).unwrap().next, None);
        assert_eq!(rest("spotify:album:mine", u32::MAX, &bytes(json!({ "items": [one(1)], "total": u64::MAX }))).unwrap().next, None);
        // An answer about something else.
        assert_eq!(page("spotify:album:mine", &bytes(json!({ "uri": "spotify:artist:a", "name": "A" }))), None);
        for bad in [&b""[..], b"[]", b"{}", b"7", b"{\"items\":7}"] {
            assert!(page("spotify:album:a", bad).is_none() && rest("spotify:album:a", 0, bad).is_none());
        }
        assert!(rest("nonsense", 0, b"{\"items\":[]}").is_none());
    }
    #[test]
    fn a_playlist_may_hold_anything_or_say_nothing() {
        let v = json!({ "uri": "spotify:playlist:p", "name": "Mix", "owner": { "display_name": "Bo" }, "items": { "total": 6, "items": [
            { "item": song(1) }, { "item": null },
            { "is_local": true, "item": { "uri": "spotify:local:Me:Demo:Tape:90", "name": "Tape", "artists": [{ "name": "Me" }], "duration_ms": 90_000 } },
            { "item": { "uri": "spotify:episode:e", "name": "Talk", "show": { "name": "The Show" } } }, 9, {}
        ] } });
        let (c, all) = page("spotify:playlist:p", &bytes(v)).unwrap();
        let all = all.unwrap();
        assert_eq!((c.makers().as_str(), all.next), ("Bo", None));
        assert_eq!(
            all.songs.iter().map(|t| (t.number, t.title.as_str(), t.off, t.song())).collect::<Vec<_>>(),
            [(1, "Song 1", None, true), (3, "Tape", Some(Off::Local), false), (4, "Talk", None, false)]
        );
        assert_eq!((all.songs[1].uri.as_str(), all.songs[2].artist.as_str()), ("", "The Show"));
        // One of Spotify's own.
        let (_, all) = page("spotify:playlist:p", &bytes(json!({ "uri": "spotify:playlist:p", "name": "Hits" }))).unwrap();
        assert!(all.unwrap().closed);
    }
    #[test]
    fn what_an_artist_has_made_is_read() {
        let (c, all) = page("spotify:artist:ada", &bytes(json!({ "uri": "spotify:artist:ada", "name": "Ada" }))).unwrap();
        assert!(c.kind == Kind::Artist && all.is_none() && !c.saves());
        let made = rest("spotify:artist:ada", 10, &bytes(json!({ "items": [album(1, "album"), null, album(2, "single")], "total": 30 }))).unwrap();
        assert_eq!((made.albums.len(), made.songs.len(), made.next), (2, 0, Some(13)));
    }
}
