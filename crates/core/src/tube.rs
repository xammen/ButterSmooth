// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! YouTube Music, as our own extension in the browser tells about it: what may come from there, what it means, and what is
//! asked of it. It is handed over in the shapes of `spotify.rs`, so that the panel is the same for both. The way it travels
//! is in `platform/tube.rs`, the extension in `extension/`.
//!
//! Whatever comes in was written by a page. Nothing of it is believed: what is too long, of the wrong kind or from
//! somewhere else is left out, and what is left is only ever shown.
use crate::sites;
use crate::spotify::{names, small, words, Answer, Ask, Card, Content, Fault, Found, Kind, Name, Only, Part, Queue, Thing, Track};
use serde_json::{json, Value};

/// The extension. The number follows from the public key in its manifest, so it is the same on every computer.
pub const EXTENSION: &str = include_str!("../../../extension/ID").trim_ascii_end();
/// What the browser calls us. It still has the name the program had before: the browser looks for it in the registry, and the
/// extension somebody has added asks for it until it is loaded again. Nobody ever sees it.
pub const HOST: &str = "app.bettersmooth.music";
/// More than anything we ask for needs, and what a browser takes at most.
pub const LIMIT: usize = 1 << 20;
/// The songs somebody likes.
pub const LIKED: &str = "tube:collection:tracks";
/// So many next songs are shown, and so many are enough for the bar.
pub const NEXT: usize = 200;

/// `tube:track:…`, made here from the number of a song and nothing else.
pub fn uri(s: &str) -> bool {
    if s == LIKED {
        return true;
    }
    let mut p = s.split(':');
    let (Some("tube"), Some(kind), Some(i), None) = (p.next(), p.next(), p.next(), p.next()) else { return false };
    matches!(kind, "track" | "album" | "artist" | "playlist") && plain(i)
}
/// Whether this is from here and not from Spotify.
pub fn ours(uri: &str) -> bool {
    uri.starts_with("tube:")
}
fn plain(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
fn id(uri: &str) -> &str {
    if uri == LIKED {
        return "VLLM";
    }
    uri.rsplit(':').next().unwrap_or_default()
}
/// The caller has to be our extension: the browser says so in the first argument.
pub fn origin(arg: &str) -> bool {
    arg.strip_prefix("chrome-extension://").map(|r| r.strip_suffix('/').unwrap_or(r)) == Some(EXTENSION)
}
/// The file that tells the browser where we are and who may ask for us.
pub fn manifest(exe: &str) -> String {
    let v = json!({ "name": HOST, "description": "ButterSmooth", "path": exe, "type": "stdio", "allowed_origins": [format!("chrome-extension://{EXTENSION}/")] });
    format!("{v:#}\n")
}
/// Pictures come from where Google keeps them, and nowhere else.
pub fn picture(url: &str) -> bool {
    let Some((host, path)) = url.strip_prefix("https://").and_then(|r| r.split_once('/')) else { return false };
    let known = matches!(host, "i.ytimg.com" | "www.gstatic.com") || ["googleusercontent.com", "ggpht.com"].iter().any(|d| host.strip_suffix(d).and_then(|h| h.strip_suffix('.')).is_some_and(plain));
    known && url.len() <= 1024 && path.bytes().all(|b| b.is_ascii_graphic())
}

/// What plays in the tab, and what comes next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub queue: Queue,
    /// What the page tells Windows, to the letter: title and artist.
    pub heard: (String, String),
    pub playing: bool,
    /// Whether it is liked. `None` if nobody is signed in, or nobody can say.
    pub liked: Option<bool>,
    pub signed: bool,
    pub shuffle: Option<bool>,
    /// Off, all or one.
    pub again: Option<u8>,
}
/// What the extension says.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// Its version. If it has just been added or loaded again, also in how many tabs YouTube Music is open there.
    Hello(String, Option<u64>),
    Now(Box<Now>),
    /// The number of a question, and what came of it.
    Reply(u64, Result<Value, Fault>),
    /// The last tab with YouTube Music is closed or loads again.
    Bye,
}
pub fn read(body: &[u8]) -> Option<Said> {
    if body.len() > LIMIT {
        return None;
    }
    let mut v: Value = serde_json::from_slice(body).ok()?;
    Some(match v["t"].as_str()? {
        "hello" => {
            let version = v["v"].as_str().filter(|s| s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit() || b == b'.'))?;
            Said::Hello(version.into(), (v["fresh"] == true).then(|| v["tabs"].as_u64().unwrap_or(0)))
        }
        "bye" => Said::Bye,
        "now" => Said::Now(Box::new(Now {
            queue: Queue { now: track(&v["song"]), next: v["next"].as_array().into_iter().flatten().take(NEXT).filter_map(track).collect() },
            heard: (words(&v["title"]).unwrap_or_default(), words(&v["by"]).unwrap_or_default()),
            playing: v["playing"] == true,
            liked: v["liked"].as_bool().filter(|_| v["signed"] == true),
            signed: v["signed"] == true,
            shuffle: v["shuffle"].as_bool(),
            again: v["repeat"].as_u64().filter(|n| *n < 3).map(|n| n as u8),
        })),
        "reply" => {
            let n = v["n"].as_u64()?;
            Said::Reply(
                n,
                match v["no"].as_str() {
                    Some("offline") => Err(Fault::Offline),
                    Some("signin") => Err(Fault::SignIn),
                    Some("gone") => Err(Fault::Gone),
                    Some("tab") => Err(Fault::NoDevice),
                    Some(_) => Err(Fault::Odd),
                    None => Ok(v["is"].take()),
                },
            )
        }
        _ => return None,
    })
}

fn made(kind: &str, v: &Value) -> Option<String> {
    v.as_str().filter(|s| plain(s)).map(|s| format!("tube:{kind}:{s}"))
}
fn makers(v: &Value) -> Vec<Name> {
    v.as_array().into_iter().flatten().take(10).filter_map(|a| Some(Name { uri: made("artist", &a["id"]), name: words(&a["name"])? })).collect()
}
fn cover(v: &Value) -> Option<String> {
    v.as_str().filter(|u| picture(u)).map(String::from)
}
/// A song with the title it would have on a record, as the bar has it.
fn track(v: &Value) -> Option<Track> {
    let mut by = makers(&v["by"]);
    let (title, artist) = sites::song(&words(&v["name"])?, &names(&by));
    if let [one] = &mut by[..] {
        one.name.clone_from(&artist);
    }
    Some(Track {
        uri: made("track", &v["id"])?,
        title,
        artist,
        cover: cover(&v["cover"]),
        album: made("album", &v["album"]["id"]),
        on: words(&v["album"]["name"]).unwrap_or_default(),
        by,
        lasts: v["lasts"].as_i64().unwrap_or(0).clamp(0, 360_000),
        explicit: v["explicit"] == true,
        off: None,
        number: 0,
        disc: 0,
    })
}
fn card(v: &Value) -> Option<Card> {
    let (sort, kind) = match v["kind"].as_str()? {
        "album" => ("album", Kind::Album),
        "single" => ("album", Kind::Single),
        "artist" => ("artist", Kind::Artist),
        "playlist" => ("playlist", Kind::Playlist),
        _ => return None,
    };
    let year = v["year"].as_str().filter(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit())).unwrap_or_default();
    Some(Card { uri: made(sort, &v["id"])?, name: words(&v["name"])?, kind, by: makers(&v["by"]), year: year.into(), cover: cover(&v["cover"]) })
}
fn thing(v: &Value) -> Option<Thing> {
    card(v).map(Thing::Card).or_else(|| track(v).map(Thing::Song))
}
fn list<T>(v: &Value, most: usize, one: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    v.as_array().into_iter().flatten().take(most).filter_map(one).collect()
}

/// How something is asked of the extension. `None`: it does not know such a thing.
pub fn question(a: &Ask) -> Option<Value> {
    let only = |o: &Only| match o {
        Only::All => "all",
        Only::Songs => "songs",
        Only::Albums => "albums",
        Only::Artists => "artists",
        Only::Playlists => "playlists",
    };
    let query = |q: &str| q.chars().take(200).collect::<String>();
    Some(match a {
        Ask::Search(q) => json!({ "do": "search", "q": query(q), "only": "all" }),
        Ask::Further(q, o) => json!({ "do": "search", "q": query(q), "only": only(o) }),
        Ask::Page(u) => json!({ "do": "page", "id": id(u) }),
        Ask::More(u, from) => json!({ "do": if *from == 0 { "page" } else { "more" }, "id": id(u), "from": from }),
        Ask::Playlists(from) => json!({ "do": "library", "what": "playlists", "from": from }),
        Ask::Albums(from) => json!({ "do": "library", "what": "albums", "from": from }),
        Ask::Play { context, from } => json!({ "do": "play", "id": id(context), "song": from.as_deref().map(id) }),
        Ask::Mix(u) => json!({ "do": "play", "id": id(u), "mix": true }),
        Ask::One(u) => json!({ "do": "play", "song": id(u) }),
        Ask::Enqueue(u) => json!({ "do": "add", "song": id(u) }),
        Ask::Jump(u, i) => json!({ "do": "jump", "song": id(u), "at": i }),
        Ask::Like(u, on) if u.starts_with("tube:track:") => json!({ "do": "like", "song": id(u), "on": on }),
        _ => return None,
    })
}
/// The same for what only the player itself can do.
pub fn shuffle() -> Value {
    json!({ "do": "shuffle" })
}
pub fn repeat() -> Value {
    json!({ "do": "repeat" })
}
/// Show the page of something in the tab.
pub fn show(uri: &str) -> Value {
    json!({ "do": "show", "id": id(uri) })
}
/// Whether all next songs are wanted, or only those that fit into the bar.
pub fn watch(all: bool) -> Value {
    json!({ "do": "watch", "most": if all { NEXT } else { 2 * crate::train::SLOTS } })
}

/// Load yourself again: your files are new.
pub fn reload() -> Value {
    json!({ "do": "reload" })
}
/// Leave the browser.
pub fn remove() -> Value {
    json!({ "do": "remove" })
}
/// Load the tabs with YouTube Music again. Only ever after a click.
pub fn refresh() -> Value {
    json!({ "do": "refresh" })
}
/// The first version that understands these three.
pub fn obeys(version: &str) -> bool {
    let mut n = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (n.next().unwrap_or(0), n.next().unwrap_or(0)) >= (1, 1)
}

/// What the answer to that means.
pub fn answer(a: &Ask, v: &Value) -> Option<Answer> {
    Some(match a {
        Ask::Search(_) | Ask::Further(..) => {
            v.as_object()?;
            Answer::Found(Found {
                best: thing(&v["best"]),
                songs: list(&v["songs"], 50, track),
                albums: list(&v["albums"], 50, card),
                artists: list(&v["artists"], 50, card),
                playlists: list(&v["playlists"], 50, card),
                more: list(&v["more"], 8, |m| {
                    Some(match m.as_str()? {
                        "songs" => Only::Songs,
                        "albums" => Only::Albums,
                        "artists" => Only::Artists,
                        "playlists" => Only::Playlists,
                        _ => return None,
                    })
                }),
            })
        }
        Ask::Page(u) => {
            let c = Card::of(u, "", None)?;
            let c = match card(&v["card"]) {
                Some(new) if c.kind != Kind::Liked => Card { uri: c.uri, ..new },
                _ if c.kind == Kind::Liked => c,
                _ => return None,
            };
            Answer::Page(c, Some(content(v, 0)))
        }
        Ask::More(_, from) => Answer::More(content(v, *from)),
        Ask::Playlists(from) | Ask::Albums(from) => {
            let raw = v["cards"].as_array()?.len().min(200) as u32;
            let cards = list(&v["cards"], 200, card);
            // Those we do not know how to show are not missing, they are something else.
            let to = from.saturating_add(raw.max(1));
            Answer::Part(Part { total: from.saturating_add(cards.len() as u32), next: (v["more"] == true).then_some(to), cards })
        }
        _ => Answer::Done,
    })
}
fn content(v: &Value, from: u32) -> Content {
    let mut songs = list(&v["songs"], 200, track);
    for (i, t) in songs.iter_mut().enumerate() {
        t.number = from.saturating_add(i as u32 + 1);
    }
    let to = from.saturating_add(songs.len() as u32);
    // Without songs a next part would lead to itself for ever.
    let next = (v["more"] == true && to > from).then_some(to);
    Content { total: small(&v["total"]).max(if next.is_some() { 0 } else { to }), next, albums: list(&v["albums"], 100, card), songs, closed: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn said(v: Value) -> Option<Said> {
        read(v.to_string().as_bytes())
    }

    #[test]
    fn the_number_follows_from_the_public_key() {
        let m: Value = serde_json::from_str(include_str!("../../../extension/manifest.json")).unwrap();
        // The first half of the SHA-256 of the key is checked by `extension/test/id.mjs`; here only that it can be one.
        assert!(EXTENSION.len() == 32 && EXTENSION.bytes().all(|b| (b'a'..=b'p').contains(&b)));
        assert_eq!(m["permissions"], json!(["nativeMessaging", "scripting"]));
        assert_eq!(m["host_permissions"], json!(["https://music.youtube.com/*"]));
        assert_eq!(m["manifest_version"], 3);
    }
    #[test]
    fn only_our_extension_may_call() {
        assert!(origin(&format!("chrome-extension://{EXTENSION}/")));
        for bad in ["chrome-extension://abc/", "https://music.youtube.com/", "", &format!("chrome-extension://{EXTENSION}x/"), &format!("chrome-extension://{EXTENSION}/../"), EXTENSION] {
            assert!(!origin(bad), "{bad}");
        }
        let v: Value = serde_json::from_str(&manifest(r"C:\A folder\ButterSmooth.exe")).unwrap();
        assert_eq!((v["path"].as_str(), v["allowed_origins"].as_array().map(Vec::len)), (Some(r"C:\A folder\ButterSmooth.exe"), Some(1)));
    }
    #[test]
    fn pictures_come_from_google_only() {
        for good in ["https://yt3.googleusercontent.com/abc=w226-h226-l90-rj", "https://lh3.googleusercontent.com/a", "https://yt3.ggpht.com/a", "https://i.ytimg.com/vi/a/hq720.jpg?sqp=1"] {
            assert!(picture(good), "{good}");
        }
        for bad in [
            "http://i.ytimg.com/a",
            "https://evil.example/i.ytimg.com/a",
            "https://googleusercontent.com.evil.example/a",
            "https://evilgoogleusercontent.com/a",
            "https://a.b.googleusercontent.com/a",
            "https://x@yt3.googleusercontent.com/a",
            "https://i.ytimg.com:81/a",
            "file:///c:/a",
            "https://i.ytimg.com/a b",
        ] {
            assert!(!picture(bad), "{bad}");
        }
    }
    #[test]
    fn what_plays_and_what_comes_next() {
        let song =
            |n: u32| json!({ "id": format!("id{n}"), "name": format!("Song {n} (Official Video)"), "by": [{ "name": "Ada", "id": "UCa" }], "cover": "https://i.ytimg.com/vi/a/b.jpg", "lasts": 200 });
        let v = json!({ "t": "now", "song": song(0), "next": (1..400).map(song).collect::<Vec<_>>(), "title": "Song 0", "by": "Ada", "playing": true, "liked": true, "signed": true, "shuffle": false, "repeat": 2 });
        let Some(Said::Now(n)) = said(v) else { panic!() };
        assert_eq!((n.queue.next.len(), n.liked, n.again), (NEXT, Some(true), Some(2)));
        let t = n.queue.now.unwrap();
        assert_eq!((t.uri.as_str(), t.title.as_str(), t.artist.as_str(), t.lasts, t.song()), ("tube:track:id0", "Song 0", "Ada", 200, true));
        assert!(t.by[0].card().is_some_and(|c| c.kind == Kind::Artist));
        // Nobody is signed in: then nobody knows.
        let Some(Said::Now(n)) = said(json!({ "t": "now", "liked": false, "signed": false, "repeat": 9 })) else { panic!() };
        assert_eq!((n.liked, n.queue.now.is_none(), n.again), (None, true, None));
    }
    #[test]
    fn it_says_that_it_is_new() {
        assert_eq!(said(json!({ "t": "hello", "v": "1.0.1" })), Some(Said::Hello("1.0.1".into(), None)));
        assert_eq!(said(json!({ "t": "hello", "v": "1.1.0", "fresh": true, "tabs": 2 })), Some(Said::Hello("1.1.0".into(), Some(2))));
        assert_eq!(said(json!({ "t": "hello", "v": "1.1.0", "fresh": true, "tabs": "<b>" })), Some(Said::Hello("1.1.0".into(), Some(0))));
        assert!(obeys("1.1.0") && obeys("1.10") && obeys("2") && !obeys("1.0.1") && !obeys(""));
    }
    #[test]
    fn nonsense_is_left_out() {
        for bad in ["", "[]", "5", "{}", r#"{"t":5}"#, r#"{"t":"run","cmd":"calc"}"#, r#"{"t":"hello","v":"<b>"}"#, r#"{"t":"reply"}"#, r#"{"t":"reply","n":-1}"#] {
            assert_eq!(read(bad.as_bytes()), None, "{bad}");
        }
        // Deep, long, and more than allowed.
        assert_eq!(read("[".repeat(100_000).as_bytes()), None);
        assert_eq!(read(&vec![b' '; LIMIT + 1]), None);
        let long = "x".repeat(5000);
        let v = json!({ "songs": [5, null, [], { "id": "../../x", "name": "A" }, { "id": "ok", "name": 7 }, { "id": "ok", "name": long, "cover": "https://evil.example/a", "lasts": -5, "album": { "id": "a:b" } }],
            "albums": [{ "kind": "album", "id": "MPREb_a", "name": "B", "year": "20x4" }, { "kind": "program", "id": "a", "name": "C" }], "best": { "kind": "artist", "id": "UCa", "name": "D" }, "more": ["songs", "run", 3] });
        let Some(Answer::Found(f)) = answer(&Ask::Search("a".into()), &v) else { panic!() };
        assert_eq!((f.songs.len(), f.songs[0].title.len(), f.songs[0].cover.is_none(), f.songs[0].lasts, f.songs[0].album.is_none()), (1, 300, true, 0, true));
        assert_eq!((f.albums.len(), f.albums[0].year.as_str(), f.more), (1, "", vec![Only::Songs]));
        assert!(matches!(f.best, Some(Thing::Card(c)) if c.kind == Kind::Artist));
        assert_eq!(answer(&Ask::Search("a".into()), &json!("no")), None);
    }
    #[test]
    fn long_lists_go_on_and_come_to_an_end() {
        let u = "tube:playlist:VLx".to_string();
        let songs = |n: usize| (0..n).map(|i| json!({ "id": format!("s{i}"), "name": "A" })).collect::<Vec<_>>();
        let v = json!({ "card": { "kind": "playlist", "id": "VLy", "name": "Mine" }, "songs": songs(100), "more": true, "total": 250 });
        let Some(Answer::Page(c, Some(all))) = answer(&Ask::Page(u.clone()), &v) else { panic!() };
        assert_eq!((c.uri.as_str(), all.next, all.total, all.songs[99].number), (u.as_str(), Some(100), 250, 100));
        let Some(Answer::More(c)) = answer(&Ask::More(u.clone(), 100), &json!({ "songs": songs(50), "more": false })) else { panic!() };
        assert_eq!((c.songs[0].number, c.next), (101, None));
        let Some(Answer::More(c)) = answer(&Ask::More(u, 100), &json!({ "songs": [], "more": true })) else { panic!() };
        assert_eq!(c.next, None);
        assert!(answer(&Ask::Page("tube:album:MPREb_a".into()), &json!({ "songs": songs(3) })).is_none(), "a page without a name is none");
        // The liked songs need none.
        assert!(matches!(answer(&Ask::Page(LIKED.into()), &json!({ "songs": songs(3) })), Some(Answer::Page(c, _)) if c.kind == Kind::Liked));
    }
    #[test]
    fn only_numbers_of_songs_travel_to_the_page() {
        let q = |a| question(&a).map(|v| v.to_string()).unwrap_or_default();
        assert_eq!(q(Ask::Jump("tube:track:ab-_1".into(), 3)), r#"{"do":"jump","song":"ab-_1","at":3}"#);
        assert_eq!(q(Ask::Play { context: LIKED.into(), from: None }), r#"{"do":"play","id":"VLLM","song":null}"#);
        assert!(question(&Ask::Place).is_none() && question(&Ask::Like("tube:album:a".into(), true)).is_none());
        assert!(uri("tube:track:ab-_1") && uri(LIKED) && !uri("tube:track:a b") && !uri("tube:run:a") && !uri("spotify:track:a") && !uri("tube:track:"));
    }
}
