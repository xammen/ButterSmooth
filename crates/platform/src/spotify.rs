// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Spotify: signing in through the browser, keeping the key, and asking the Web API. One thread does it all, one thing
//! after the other, and sleeps when nobody asks. What is said and what it means is in `core/spotify.rs`.
use crate::door::{self, Page};
use crate::image::Pixels;
use crate::{image, secret, util, web, Post};
use smooth_core::music::Trouble;
use smooth_core::spotify::{self as says, Answer, Ask, Callback, Fault};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long somebody has to sign in.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
/// More than any answer needs.
const LIMIT: usize = 6 << 20;

pub enum Event {
    /// The page where somebody signs in, to be opened.
    Page(String),
    /// The Client ID that is connected now.
    Signed(Result<String, Trouble>),
    Answer(Ask, Result<Box<Answer>, Fault>),
    /// Whether the key is gone.
    Forgotten(bool),
    /// Whether playlists made with others were allowed.
    Shared(bool),
}

enum Cmd {
    SignIn(String, Page, u64),
    Ask(String, Ask),
    /// The panel is closed. Whether the bar still waits for the queue.
    Quiet(bool),
    Forget(String),
}

/// The way to the thread.
pub struct Spotify {
    tx: Sender<Cmd>,
    /// Counts sign-ins. One that is not the latest gives up.
    turn: Arc<AtomicU64>,
}
impl Spotify {
    pub fn start(post: Post<Event>) -> Spotify {
        let (tx, rx) = channel();
        let turn = Arc::new(AtomicU64::new(0));
        let line = Line { client: String::new(), access: None, unsaved: None, blocked: None, shared: None, turn: turn.clone(), hosts: Hosts::default(), patience: PATIENCE };
        util::thread("spotify", move || work(rx, line, &*post));
        Spotify { tx, turn }
    }
    pub fn sign_in(&self, client: String, page: Page) {
        let _ = self.tx.send(Cmd::SignIn(client, page, self.turn.fetch_add(1, SeqCst) + 1));
    }
    pub fn give_up(&self) {
        self.turn.fetch_add(1, SeqCst);
    }
    pub fn ask(&self, client: &str, a: Ask) {
        let _ = self.tx.send(Cmd::Ask(client.into(), a));
    }
    pub fn quiet(&self, queue: bool) {
        let _ = self.tx.send(Cmd::Quiet(queue));
    }
    pub fn forget(&self, client: String) {
        self.give_up();
        let _ = self.tx.send(Cmd::Forget(client));
    }
}

fn work(rx: Receiver<Cmd>, mut line: Line, post: &dyn Fn(Event)) {
    let mut asks: Vec<Ask> = vec![];
    let mut told = None;
    loop {
        let mut next = if asks.is_empty() { rx.recv().ok() } else { rx.try_recv().ok() };
        if next.is_none() && asks.is_empty() {
            return;
        }
        while let Some(c) = next {
            match c {
                Cmd::Ask(client, a) => {
                    if client != line.client {
                        line.change(client);
                        asks.clear();
                    }
                    asks.push(a);
                }
                Cmd::Quiet(queue) => says::hush(&mut asks, queue),
                Cmd::Forget(client) => {
                    asks.clear();
                    line.change(String::new());
                    post(Event::Forgotten(secret::forget(&target(&client))));
                }
                Cmd::SignIn(client, page, turn) => {
                    asks.clear();
                    let r = line.sign_in(&client, &page, turn, post);
                    // Whoever gave up does not want to hear how it ended.
                    if line.turn.load(SeqCst) == turn {
                        post(Event::Signed(r.map(|()| client)));
                    }
                }
            }
            next = rx.try_recv().ok();
        }
        says::tidy(&mut asks);
        if !asks.is_empty() {
            let a = asks.remove(0);
            let r = line.ask(&a);
            post(Event::Answer(a, r.map(Box::new)));
        }
        if line.shared != told {
            told = line.shared;
            if let Some(s) = told {
                post(Event::Shared(s));
            }
        }
    }
}

fn target(client: &str) -> String {
    format!("ButterSmooth/Spotify/{client}")
}

struct Hosts {
    accounts: String,
    api: String,
    open: String,
}
impl Default for Hosts {
    fn default() -> Self {
        Hosts { accounts: says::ACCOUNTS.into(), api: says::API.into(), open: says::OPEN.into() }
    }
}

/// The connection of one Client ID. There is no way to print it: it holds keys.
struct Line {
    client: String,
    /// Good for an hour; it is never written down.
    access: Option<(String, Instant)>,
    /// A new key Windows did not want to keep. The old one is void, so this has to do until the end.
    unsaved: Option<String>,
    /// Spotify wants to be left alone until then, and why.
    blocked: Option<(Instant, Fault)>,
    /// Whether playlists made with others were allowed, once a key has told.
    shared: Option<bool>,
    turn: Arc<AtomicU64>,
    hosts: Hosts,
    patience: Duration,
}

impl Line {
    fn change(&mut self, client: String) {
        (self.client, self.access, self.unsaved, self.blocked, self.shared) = (client, None, None, None, None);
    }

    // Asking.

    fn ask(&mut self, a: &Ask) -> Result<Answer, Fault> {
        match a {
            Ask::Mine { from, song, luck } => return self.mine(*from, song.as_deref(), *luck),
            Ask::Named(uri) => return self.named(a, uri),
            _ => {}
        }
        self.plain(a)
    }
    /// Spotify starts albums and playlists by their address, but not the liked songs. So it gets a list of them.
    fn mine(&mut self, from: u32, song: Option<&str>, luck: Option<u64>) -> Result<Answer, Fault> {
        let mut part = |from| match self.plain(&Ask::Mine { from, song: None, luck: None })? {
            Answer::More(c) => Ok(c),
            _ => Err(Fault::Odd),
        };
        let first = part(from)?;
        let mut all = vec![];
        for p in says::parts(first.total, from, luck) {
            all.extend(if p == from { first.songs.clone() } else { part(p)?.songs });
        }
        let run = says::run(&all, song, luck);
        if run.is_empty() {
            return Ok(Answer::Nothing);
        }
        let (verb, path, body) = says::start(&run);
        self.call(verb, &path, &body)?;
        Ok(Answer::Done)
    }
    /// Of the playlists it makes for somebody, Spotify tells other programs nothing. What everybody may show of them,
    /// it says without a key.
    fn named(&mut self, a: &Ask, uri: &str) -> Result<Answer, Fault> {
        match self.plain(a) {
            Err(Fault::Gone | Fault::Refused | Fault::Odd) => {}
            r => return r,
        }
        let r = web::send("GET", &says::embed(&self.hosts.open, uri), "", &[], LIMIT).map_err(|_| Fault::Offline)?;
        match r.status {
            200 => says::shown(uri, &r.body).map(Answer::Named).ok_or(Fault::Odd),
            s => Err(says::fault(s, &r.body, r.wait)),
        }
    }
    fn plain(&mut self, a: &Ask) -> Result<Answer, Fault> {
        let (verb, path, body) = a.request();
        let answer = a.answer(&self.call(verb, &path, &body)?).ok_or(Fault::Odd)?;
        let (Ask::Jump(uri, seen), Answer::Queue(now)) = (a, &answer) else { return Ok(answer) };
        let Some(n) = says::skips(now, uri, *seen) else {
            let Answer::Queue(now) = answer else { return Err(Fault::Odd) };
            return Ok(Answer::Moved(now));
        };
        for _ in 0..n {
            // One after the other: Spotify does not promise to keep the order of requests that overtake each other.
            self.call(says::SKIP.0, says::SKIP.1, "")?;
        }
        Ok(Answer::Done)
    }

    fn call(&mut self, verb: &str, path: &str, body: &str) -> Result<Vec<u8>, Fault> {
        if let Some((until, f)) = self.blocked {
            let left = until.saturating_duration_since(Instant::now()).as_secs() + 1;
            if until > Instant::now() {
                return Err(match f {
                    Fault::Quota(Some(_)) => Fault::Quota(Some(left)),
                    Fault::Busy(_) => Fault::Busy(left),
                    f => f,
                });
            }
            self.blocked = None;
        }
        let r = self.try_call(verb, path, body);
        if let Err(f) = r {
            self.blocked = f.wait().map(|s| (Instant::now() + Duration::from_secs(s), f));
        }
        r
    }
    fn try_call(&mut self, verb: &str, path: &str, body: &str) -> Result<Vec<u8>, Fault> {
        let mut once = true;
        loop {
            let key = self.key()?;
            let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
            let r = web::send(verb, &format!("{}{path}", self.hosts.api), &format!("Authorization: Bearer {key}\r\n{kind}"), body.as_bytes(), LIMIT).map_err(|_| Fault::Offline)?;
            match r.status {
                200..=299 => return Ok(r.body),
                // The key may have been taken back before its hour was over. A new one is worth one try.
                401 if once => self.access = None,
                // To ask twice does no harm, to skip twice does.
                500.. if once && verb == "GET" => std::thread::sleep(Duration::from_millis(400)),
                s => return Err(says::fault(s, &r.body, r.wait)),
            }
            once = false;
        }
    }

    // Keys.

    fn key(&mut self) -> Result<String, Fault> {
        if let Some((key, _)) = self.access.as_ref().filter(|(_, until)| *until > Instant::now()) {
            return Ok(key.clone());
        }
        let kept = self.unsaved.clone().or_else(|| secret::read(&target(&self.client), str::to_owned)).ok_or(Fault::SignIn)?;
        let t = match self.token(&says::refresh(&self.client, &kept)) {
            Ok(t) => t,
            Err(f) => {
                // It will never work again. After anything else it may.
                if f == Fault::SignIn {
                    self.unsaved = None;
                    secret::forget(&target(&self.client));
                }
                return Err(f);
            }
        };
        self.shared = t.shared.or(self.shared);
        if let Some(new) = t.refresh.filter(|r| *r != kept) {
            self.unsaved = (!secret::keep(&target(&self.client), new.clone())).then_some(new);
        }
        Ok(self.unlocked(t.access, t.lasts))
    }
    fn unlocked(&mut self, access: String, lasts: u64) -> String {
        self.access = Some((access.clone(), Instant::now() + Duration::from_secs(lasts.saturating_sub(30))));
        access
    }
    fn token(&self, form: &str) -> Result<says::Tokens, Fault> {
        let r = web::send("POST", &format!("{}/api/token", self.hosts.accounts), "Content-Type: application/x-www-form-urlencoded\r\n", form.as_bytes(), LIMIT).map_err(|_| Fault::Offline)?;
        match r.status {
            200 => says::tokens(&r.body).ok_or(Fault::Odd),
            s => Err(says::token_fault(s, &r.body, r.wait)),
        }
    }

    // Signing in.

    fn sign_in(&mut self, client: &str, page: &Page, turn: u64, post: &dyn Fn(Event)) -> Result<(), Trouble> {
        let (Some(raw), Some(state)) = (util::random::<48>(), util::random::<24>()) else { return Err(Trouble::Spotify) };
        let (verifier, state) = (says::base64url(&raw), says::base64url(&state));
        let challenge = util::digest(verifier.as_bytes()).ok_or(Trouble::Spotify)?;
        // Only programs on this computer can reach it, and only until somebody has answered.
        let door = TcpListener::bind((Ipv4Addr::LOCALHOST, says::PORT)).or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)));
        let door = door.and_then(|d| d.set_nonblocking(true).map(|()| d)).map_err(|_| Trouble::Listen)?;
        let port = door.local_addr().map_err(|_| Trouble::Listen)?.port();
        post(Event::Page(says::authorize(&self.hosts.accounts, client, port, &state, &challenge)));
        let (visitor, answer) =
            door::wait(std::slice::from_ref(&door), self.patience, &|| self.turn.load(SeqCst) == turn, &|said| Some(says::callback(said, port, &state)).filter(|c| *c != Callback::Foreign))
                .ok_or(Trouble::TimedOut)?;
        drop(door);
        let r = match answer {
            Callback::Code(code) => self.admit(client, port, &code, &verifier),
            Callback::Denied => Err(Trouble::Denied),
            _ => Err(Trouble::Spotify),
        };
        door::reply(visitor, "200 OK", &page.sheet(r.is_ok()));
        r
    }
    fn admit(&mut self, client: &str, port: u16, code: &str, verifier: &str) -> Result<(), Trouble> {
        let t = self.token(&says::exchange(client, port, code, verifier)).map_err(|f| match f {
            Fault::Offline => Trouble::Offline,
            Fault::Client => Trouble::Client,
            _ => Trouble::Spotify,
        })?;
        if !t.enough {
            return Err(Trouble::NotEnough);
        }
        let key = t.refresh.ok_or(Trouble::Spotify)?;
        if !secret::keep(&target(client), key) {
            return Err(Trouble::NotSaved);
        }
        self.change(client.into());
        self.shared = t.shared;
        self.unlocked(t.access, t.lasts);
        Ok(())
    }
}

/// The picture of an album or a playlist, if it is where Spotify keeps those.
pub fn cover(url: &str, max: u32) -> Option<Pixels> {
    image::decode(&picture(url)?, max).ok()
}
/// The same as the file it is.
pub fn picture(url: &str) -> Option<Vec<u8>> {
    if !says::picture(url) {
        return None;
    }
    web::send("GET", url, "", &[], LIMIT).ok().filter(|r| r.status == 200).map(|r| r.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Mutex;

    /// A server that answers what it is told to, in that order, and remembers what it heard.
    struct Fake {
        at: String,
        heard: Arc<Mutex<Vec<String>>>,
    }
    impl Fake {
        fn new(answers: Vec<(&'static str, &'static str)>) -> Fake {
            let door = TcpListener::bind("127.0.0.1:0").unwrap();
            let at = format!("http://{}", door.local_addr().unwrap());
            let heard = Arc::new(Mutex::new(vec![]));
            let h = heard.clone();
            std::thread::spawn(move || {
                for (status, body) in answers {
                    let Ok((mut s, _)) = door.accept() else { return };
                    let mut said = vec![];
                    let mut b = [0u8; 4096];
                    loop {
                        let n = s.read(&mut b).unwrap_or(0);
                        said.extend_from_slice(&b[..n]);
                        let text = String::from_utf8_lossy(&said);
                        let long = text.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:")?.trim().parse::<usize>().ok()).unwrap_or(0);
                        if n == 0 || text.split_once("\r\n\r\n").is_some_and(|(_, rest)| rest.len() >= long) {
                            break;
                        }
                    }
                    h.lock().unwrap().push(String::from_utf8_lossy(&said).into_owned());
                    let _ = s.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
                }
            });
            Fake { at, heard }
        }
        fn heard(&self) -> Vec<String> {
            self.heard.lock().unwrap().clone()
        }
        fn lines(&self) -> Vec<String> {
            self.heard().iter().map(|h| h.lines().next().unwrap_or("").trim_end_matches(" HTTP/1.1").to_string()).collect()
        }
        fn line(&self, client: &str) -> Line {
            Line {
                client: client.into(),
                access: None,
                unsaved: None,
                blocked: None,
                shared: None,
                turn: Default::default(),
                hosts: Hosts { accounts: self.at.clone(), api: self.at.clone(), open: self.at.clone() },
                patience: Duration::from_secs(20),
            }
        }
    }
    /// Its own entry in Credential Manager, gone in the end whatever happens.
    struct Kept(String);
    impl Kept {
        fn new(name: &str, key: Option<&str>) -> Kept {
            let client = format!("test-{name}-{}", std::process::id());
            if let Some(k) = key {
                assert!(secret::keep(&target(&client), k.into()));
            }
            Kept(client)
        }
        fn key(&self) -> Option<String> {
            secret::read(&target(&self.0), str::to_owned)
        }
    }
    impl Drop for Kept {
        fn drop(&mut self) {
            secret::forget(&target(&self.0));
        }
    }
    const TOKEN: &str = r#"{"access_token":"A1","token_type":"Bearer","expires_in":3600,"refresh_token":"R2","scope":"user-read-playback-state user-modify-playback-state user-library-read user-library-modify playlist-read-private"}"#;
    const PART: &str = r#"{"access_token":"A1","token_type":"Bearer","expires_in":3600,"refresh_token":"R2","scope":"user-library-read"}"#;
    const EMPTY: &str = r#"{"currently_playing":null,"queue":[]}"#;
    const QUEUE: &str = r#"{"currently_playing":null,"queue":[{"uri":"spotify:track:a","name":"A"},{"uri":"spotify:track:b","name":"B"},{"uri":"spotify:track:c","name":"C"}]}"#;

    /// The browser: goes where it is sent and comes back with what `query` makes of the state.
    fn browse(url: &str, query: impl Fn(&str) -> Vec<String>) -> Vec<String> {
        let part = |k: &str| url.split(['?', '&']).find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).unwrap().to_string();
        let port = part("redirect_uri").replace("%3A", ":").replace("%2F", "/").trim_end_matches("/callback").rsplit(':').next().unwrap().to_string();
        // It knocks first without saying anything, as browsers do.
        let _silent = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        let go = |q: String| {
            let mut s = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
            write!(s, "GET {q} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            out
        };
        query(&part("state")).into_iter().map(go).collect()
    }
    fn sign_in(line: &mut Line, client: &str, query: impl Fn(&str) -> Vec<String> + Send + Clone + 'static) -> (Result<(), Trouble>, Vec<String>, String) {
        let (tx, rx) = channel();
        let page = Page { language: "en", good: ("Yes", "."), bad: ("No", ".") };
        let r = line.sign_in(client, &page, 0, &move |e| {
            if let Event::Page(url) = e {
                let (tx, query) = (tx.clone(), query.clone());
                std::thread::spawn(move || tx.send((browse(&url, query), url)));
            }
        });
        let (pages, url) = rx.recv_timeout(Duration::from_secs(20)).unwrap();
        (r, pages, url)
    }

    #[test]
    fn somebody_signs_in() {
        let kept = Kept::new("sign-in", None);
        let fake = Fake::new(vec![("200 OK", TOKEN), ("200 OK", EMPTY)]);
        let mut line = fake.line("");
        let (r, pages, url) = sign_in(&mut line, &kept.0, |s| vec!["/favicon.ico".into(), "/callback?code=stolen&state=guess".into(), format!("/callback?code=the%2Fcode&state={s}")]);
        assert_eq!(r, Ok(()));
        assert!(pages[0].starts_with("HTTP/1.1 404") && pages[1].starts_with("HTTP/1.1 404"));
        assert!(pages[2].starts_with("HTTP/1.1 200") && pages[2].contains("<h1>Yes</h1>") && pages[2].contains("default-src 'none'") && !pages[2].contains("the/code"));
        assert_eq!(kept.key().as_deref(), Some("R2"));
        // What was shown to the browser is the hash of what is said now.
        let form = fake.heard()[0].split_once("\r\n\r\n").unwrap().1.to_string();
        let verifier = form.split("code_verifier=").nth(1).unwrap();
        assert!((43..=128).contains(&verifier.len()));
        assert!(url.contains(&format!("code_challenge={}", says::base64url(&util::digest(verifier.as_bytes()).unwrap()))));
        assert!(form.contains("code=the%2Fcode") && !form.contains("secret") && !url.contains(verifier));
        // The key is used at once, and the door is shut.
        assert_eq!(line.ask(&Ask::Queue), Ok(Answer::Queue(Default::default())));
        assert!(fake.heard()[1].contains("Authorization: Bearer A1"));
    }
    #[test]
    fn signing_in_can_go_wrong() {
        let kept = Kept::new("wrong", None);
        let fake = Fake::new(vec![("400 Bad Request", r#"{"error":"invalid_client"}"#), ("200 OK", PART), ("200 OK", "<html>")]);
        let mut line = fake.line("");
        let code = |s: &str| vec![format!("/callback?code=c&state={s}")];
        let (r, pages, _) = sign_in(&mut line, &kept.0, |s| vec![format!("/callback?error=access_denied&state={s}")]);
        assert_eq!(r, Err(Trouble::Denied));
        assert!(pages[0].contains("<h1>No</h1>") && fake.heard().is_empty());
        assert_eq!(sign_in(&mut line, &kept.0, code).0, Err(Trouble::Client));
        assert_eq!(sign_in(&mut line, &kept.0, code).0, Err(Trouble::NotEnough));
        assert_eq!(sign_in(&mut line, &kept.0, code).0, Err(Trouble::Spotify));
        // Nobody comes, or only strangers do.
        line.patience = Duration::from_millis(600);
        let began = Instant::now();
        assert_eq!(sign_in(&mut line, &kept.0, |_| vec!["/callback?code=c&state=x".into()]).0, Err(Trouble::TimedOut));
        assert!(began.elapsed() < Duration::from_secs(10));
        // Somebody gave up.
        line.patience = PATIENCE;
        line.turn.store(1, SeqCst);
        assert_eq!(line.sign_in(&kept.0, &Page::default(), 0, &|_| {}), Err(Trouble::TimedOut));
        assert_eq!(kept.key(), None);
    }
    #[test]
    fn a_new_key_is_fetched_when_the_old_one_is_worn_out() {
        let kept = Kept::new("renew", Some("R1"));
        let fake = Fake::new(vec![("200 OK", TOKEN), ("401 Unauthorized", ""), ("200 OK", TOKEN), ("200 OK", EMPTY), ("401 Unauthorized", ""), ("400 Bad Request", r#"{"error":"invalid_grant"}"#)]);
        let mut line = fake.line(&kept.0);
        assert!(line.ask(&Ask::Queue).is_ok());
        assert!(fake.heard()[0].ends_with("&refresh_token=R1") && fake.heard()[2].ends_with("&refresh_token=R2"), "{:?}", fake.heard());
        assert_eq!(kept.key().as_deref(), Some("R2"));
        // It was taken back for good: what is left of it goes too.
        assert_eq!(line.ask(&Ask::Queue), Err(Fault::SignIn));
        assert_eq!(kept.key(), None);
        assert_eq!(line.ask(&Ask::Queue), Err(Fault::SignIn));
        assert_eq!(fake.heard().len(), 6, "without a key nothing is asked");
    }
    #[test]
    fn without_a_network_the_key_stays() {
        let kept = Kept::new("offline", Some("R1"));
        // A port nobody is given by chance, unlike the one a server of another test has just left.
        let nobody = Fake { at: "http://127.0.0.1:9".into(), heard: Default::default() };
        let mut line = nobody.line(&kept.0);
        assert_eq!(line.ask(&Ask::Queue), Err(Fault::Offline));
        assert_eq!(kept.key().as_deref(), Some("R1"));
    }
    #[test]
    fn it_leaves_spotify_alone_when_told_to() {
        let fake = Fake::new(vec![
            ("429 Too Many Requests\r\nRetry-After: 1", ""),
            ("200 OK", EMPTY),
            ("429 Too Many Requests\r\nRetry-After: 7200", r#"{"error":{"status":429,"reason":"QUOTA_EXCEEDED"}}"#),
        ]);
        let mut line = fake.line("x");
        line.unlocked("A".into(), 3600);
        assert_eq!(line.ask(&Ask::Queue), Err(Fault::Busy(1)));
        assert_eq!(line.ask(&Ask::Playlists(0)), Err(Fault::Busy(1)));
        assert_eq!(fake.heard().len(), 1);
        std::thread::sleep(Duration::from_millis(1100));
        assert!(line.ask(&Ask::Queue).is_ok());
        assert_eq!(line.ask(&Ask::Queue), Err(Fault::Quota(Some(7200))));
        assert!(matches!(line.ask(&Ask::Queue), Err(Fault::Quota(Some(7100..=7200)))));
        assert_eq!(fake.heard().len(), 3);
    }
    #[test]
    fn a_place_in_the_queue_is_reached_by_skipping() {
        let fake = Fake::new(vec![("200 OK", QUEUE), ("204 No Content", ""), ("204 No Content", ""), ("200 OK", QUEUE), ("200 OK", QUEUE), ("500 Oh", "")]);
        let mut line = fake.line("x");
        line.unlocked("A".into(), 3600);
        assert_eq!(line.ask(&Ask::Jump("spotify:track:b".into(), 1)), Ok(Answer::Done));
        assert_eq!(fake.lines(), ["GET /me/player/queue", "POST /me/player/next", "POST /me/player/next"]);
        assert!(fake.heard()[1].to_ascii_lowercase().contains("content-length: 0"));
        assert!(matches!(line.ask(&Ask::Jump("spotify:track:z".into(), 1)), Ok(Answer::Moved(q)) if q.next.len() == 3));
        assert_eq!(fake.lines().len(), 4);
        // A skip that may or may not have worked is not repeated.
        assert_eq!(line.ask(&Ask::Jump("spotify:track:c".into(), 2)), Err(Fault::Server));
        assert_eq!(fake.lines().len(), 6);
    }
    #[test]
    fn what_is_sent_arrives_whole() {
        let fake =
            Fake::new(vec![("204 No Content", ""), ("200 OK", ""), ("200 OK", ""), ("500 Oh", ""), ("200 OK", "[true]"), ("302 Found\r\nLocation: http://127.0.0.1:1/", ""), ("200 OK", "junk")]);
        let mut line = fake.line("x");
        line.unlocked("A".into(), 3600);
        assert_eq!(line.ask(&Ask::Play { context: "spotify:playlist:p".into(), from: None }), Ok(Answer::Done));
        assert!(fake.heard()[0].starts_with("PUT /me/player/play ") && fake.heard()[0].ends_with(r#"{"context_uri":"spotify:playlist:p"}"#) && fake.heard()[0].contains("application/json"));
        assert_eq!(line.ask(&Ask::Like("spotify:track:a".into(), true)), Ok(Answer::Done));
        assert_eq!(line.ask(&Ask::Like("spotify:track:a".into(), false)), Ok(Answer::Done));
        assert_eq!(&fake.lines()[1..], ["PUT /me/library?uris=spotify%3Atrack%3Aa", "DELETE /me/library?uris=spotify%3Atrack%3Aa"]);
        assert_eq!(line.ask(&Ask::Liked("spotify:track:a".into())), Ok(Answer::Liked(true)), "a look is repeated once");
        assert_eq!(line.ask(&Ask::Queue), Err(Fault::Odd), "the key is not taken elsewhere");
        assert_eq!(line.ask(&Ask::Queue), Err(Fault::Odd));
    }
    #[test]
    fn albums_and_lists_are_looked_into() {
        const FOUND: &str = r#"{"best_match":{"items":[{"type":"album","uri":"spotify:album:a","name":"A","album_type":"album","artists":[{"name":"B","uri":"spotify:artist:b"}],"release_date":"1999-01-02"}]},
            "tracks":{"items":[],"next":null},"albums":{"items":[null,{"uri":"spotify:album:a","name":"A","album_type":"album"}],"next":null},"artists":{"items":[]},"playlists":{"items":[null]}}"#;
        const ALBUM: &str = r#"{"type":"album","uri":"spotify:album:a","name":"A","album_type":"album","tracks":{"total":51,"next":"x","items":[{"type":"track","uri":"spotify:track:1","name":"One","track_number":1,"disc_number":1}]}}"#;
        const REST: &str = r#"{"total":51,"next":null,"items":[{"type":"track","uri":"spotify:track:2","name":"Two","track_number":51,"disc_number":1}]}"#;
        const LIST: &str = r#"{"type":"playlist","uri":"spotify:playlist:p","name":"P","owner":{"display_name":"Spotify"}}"#;
        let fake = Fake::new(vec![("200 OK", FOUND), ("200 OK", ALBUM), ("200 OK", REST), ("200 OK", LIST), ("404 Not Found", ""), ("204 No Content", ""), ("204 No Content", "")]);
        let mut line = fake.line("x");
        line.unlocked("A".into(), 3600);
        let Ok(Answer::Found(f)) = line.ask(&Ask::Search("a b".into())) else { panic!() };
        assert_eq!((f.albums.len(), f.playlists.len(), f.best.is_some()), (1, 0, true), "one request finds all sorts");
        let album = "spotify:album:a".to_string();
        let Ok(Answer::Page(c, Some(on))) = line.ask(&Ask::Page(album.clone())) else { panic!() };
        assert_eq!((c.name.as_str(), on.songs.len(), on.total), ("A", 1, 51));
        assert!(matches!(line.ask(&Ask::More(album.clone(), 50)), Ok(Answer::More(on)) if on.songs[0].number == 51 && on.next.is_none()));
        // A list whose songs Spotify keeps to itself is a page all the same, and one that is gone is not.
        assert!(matches!(line.ask(&Ask::Page("spotify:playlist:p".into())), Ok(Answer::Page(_, Some(on))) if on.closed));
        assert!(line.ask(&Ask::Page("spotify:playlist:gone".into())).is_err());
        assert_eq!(line.ask(&Ask::Shuffle(true)), Ok(Answer::Done));
        assert_eq!(line.ask(&Ask::Play { context: album, from: Some("spotify:track:2".into()) }), Ok(Answer::Done));
        let lines = fake.lines();
        assert!(lines[0].starts_with("GET /search?type=track%2Calbum%2Cartist%2Cplaylist&"), "{lines:?}");
        assert_eq!(lines[2], "GET /albums/a/tracks?limit=50&offset=50");
        assert_eq!(&lines[5..], ["PUT /me/player/shuffle?state=true", "PUT /me/player/play"]);
        assert!(fake.heard()[6].contains(r#""offset":{"uri":"spotify:track:2"}"#));
    }
    #[test]
    fn liked_songs_are_handed_over_as_a_list() {
        const FIRST: &str = r#"{"total":61,"next":"x","items":[{"track":{"uri":"spotify:track:a","name":"A"}},{"track":{"uri":"spotify:track:b","name":"B"}}]}"#;
        const REST: &str = r#"{"total":61,"next":null,"items":[{"track":{"uri":"spotify:track:c","name":"C"}}]}"#;
        const NONE: &str = r#"{"total":0,"next":null,"items":[]}"#;
        let fake = Fake::new(vec![("200 OK", FIRST), ("200 OK", REST), ("204 No Content", ""), ("200 OK", NONE), ("200 OK", FIRST), ("403 Forbidden", "")]);
        let mut line = fake.line("x");
        line.unlocked("A".into(), 3600);
        assert_eq!(line.ask(&Ask::Mine { from: 5, song: Some("spotify:track:b".into()), luck: None }), Ok(Answer::Done));
        assert_eq!(fake.lines(), ["GET /me/tracks?limit=50&offset=5", "GET /me/tracks?limit=50&offset=55", "PUT /me/player/play"]);
        assert!(fake.heard()[2].ends_with(r#"{"uris":["spotify:track:b","spotify:track:c"]}"#));
        assert_eq!(line.ask(&Ask::Mine { from: 0, song: None, luck: Some(3) }), Ok(Answer::Nothing));
        // A part that does not come: nothing is started.
        assert_eq!(line.ask(&Ask::Mine { from: 0, song: None, luck: None }), Err(Fault::Refused));
        assert_eq!(fake.lines().len(), 6);
    }
    #[test]
    fn a_playlist_spotify_keeps_to_itself_still_has_a_name() {
        let fake = Fake::new(vec![
            ("200 OK", r#"{"uri":"spotify:playlist:p","name":"P","owner":{"display_name":"Bo"}}"#),
            ("404 Not Found", r#"{"error":{"status":404,"message":"Resource not found"}}"#),
            ("200 OK", r#"{"title":"Discover Weekly","thumbnail_url":"https://pickasso.spotifycdn.com/image/a"}"#),
            ("404 Not Found", ""),
            ("404 Not Found", ""),
        ]);
        let mut line = fake.line("x");
        line.unlocked("SECRET".into(), 3600);
        let mut name = |id: &str| line.ask(&Ask::Named(format!("spotify:playlist:{id}")));
        assert!(matches!(name("p"), Ok(Answer::Named(c)) if c.name == "P"));
        assert!(matches!(name("dw"), Ok(Answer::Named(c)) if c.name == "Discover Weekly" && c.uri == "spotify:playlist:dw" && c.cover.is_some()));
        assert_eq!(name("gone"), Err(Fault::Gone));
        let heard = fake.heard();
        assert!(heard[2].starts_with("GET /oembed?url=https%3A%2F%2Fopen.spotify.com%2Fplaylist%2Fdw "), "{heard:?}");
        assert!(!heard[2].contains("SECRET") && !heard[2].contains("Authorization"), "everybody may ask this, so nobody says who they are");
    }
    #[test]
    fn whoever_connected_before_stays_connected() {
        let kept = Kept::new("before", Some("R1"));
        let fake = Fake::new(vec![("200 OK", TOKEN), ("200 OK", r#"{"total":0,"next":null,"items":[]}"#)]);
        let mut line = fake.line(&kept.0);
        assert!(matches!(line.ask(&Ask::Playlists(0)), Ok(Answer::Part(_))));
        assert_eq!(line.shared, Some(false), "it is only known that one thing was not asked for then");
    }
    #[test]
    fn too_much_is_not_read() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", door.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = door.accept().unwrap();
            let _ = s.read(&mut [0; 4096]);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
            while s.write_all(&[b'x'; 65536]).is_ok() {}
        });
        assert!(web::send("GET", &url, "", &[], 100_000).is_err());
        assert!(cover("https://evil.example/a.jpg", 64).is_none());
    }
}
