// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Carries questions to Claude, ChatGPT, Gemini and OpenRouter and their answers back: with a key, with the account somebody has
//! signed in with (`accounts.rs`), or through the helper of OpenAI (`helper.rs`). What is said there is in `core/chat.rs`.
//! Keys live in Windows Credential Manager and are only ever read for the moment a request is made; conversations lie in files
//! that only this user can open on this computer.
use crate::accounts::{self, Step};
use crate::util::{thread, to_local};
use crate::web::{self, Leash};
use crate::{
    secret::{self, wiped},
    Post,
};
use smooth_core::chat::{self, End, Maker, Message, Model, Picture, Reader, Said, Talk, Trouble};
use smooth_core::codex::{Out, Wish};
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Arc, Mutex};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::JobObjects::*;

/// How somebody is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    /// A key somebody has made, or that OpenRouter has handed out.
    Key,
    /// With a ChatGPT account, straight to OpenAI.
    Account,
    /// The same account, through the helper of OpenAI.
    Program,
}

#[derive(Debug)]
pub enum Event {
    /// Something of the answer with this number.
    Said(u64, Said),
    /// What it has said does not count any more.
    Withdrawn(u64),
    /// Whether somebody can be reached this way, and with which models.
    Models(Maker, Way, std::result::Result<Vec<Model>, Trouble>),
    /// How far the sign-in with this number has come.
    Gate(u64, Step),
    /// Somebody has signed out there; `false`: something of it is still on this computer.
    Left(Maker, bool),
    /// The conversations that were kept.
    Kept(Vec<Talk>),
}

pub(crate) fn name(m: Maker) -> String {
    format!("ButterSmooth/Chat/{}", m.name())
}
pub fn has_key(m: Maker) -> bool {
    secret::read(&name(m), |_| ()).is_some()
}
/// `false`: this cannot be a key, or Windows did not keep it.
pub fn keep_key(m: Maker, key: &str) -> bool {
    let key = key.trim();
    chat::sound(key) && secret::keep(&name(m), key.into())
}
pub fn forget_key(m: Maker) -> bool {
    secret::forget(&name(m))
}

/// What ends an answer before it has ended by itself. Letting go of it does too.
pub struct Stop(Arc<Ending>);
impl Stop {
    pub(crate) fn new() -> (Stop, Arc<Ending>) {
        let end = Arc::new(Ending::default());
        (Stop(end.clone()), end)
    }
}
#[derive(Default)]
pub(crate) struct Ending {
    leash: Arc<Leash>,
    job: Mutex<Option<Job>>,
}
impl Ending {
    pub(crate) fn leash(&self) -> &Arc<Leash> {
        &self.leash
    }
    /// Nobody wants it any more.
    pub(crate) fn is_over(&self) -> bool {
        self.leash.is_cut()
    }
    pub(crate) fn end(&self) {
        self.leash.cut();
        self.let_go();
    }
    /// Whatever was started ends here.
    pub(crate) fn let_go(&self) {
        self.job.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
    /// From now on this one ends when that is wanted. `false`: it cannot be held, and has been ended.
    pub(crate) fn hold(&self, c: &mut Child) -> bool {
        let Ok(job) = Job::of(c) else {
            let _ = c.kill();
            return false;
        };
        *self.job.lock().unwrap_or_else(|e| e.into_inner()) = Some(job);
        if self.leash.is_cut() {
            self.let_go();
        }
        true
    }
}
impl Drop for Stop {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// The bytes of a picture.
type Look = dyn Fn(&Picture) -> Option<Vec<u8>> + Send;

/// A question on its way.
pub struct Question {
    pub number: u64,
    pub maker: Maker,
    pub way: Way,
    pub model: Model,
    pub said: Vec<Message>,
    pub look: Box<Look>,
}

/// Ask. What comes of it arrives through `post`, and always ends with an `End`, unless it was stopped.
pub fn ask(q: Question, post: Post<Event>) -> Stop {
    let (stop, end) = Stop::new();
    thread("chat", move || {
        let n = q.number;
        let still = {
            let end = end.clone();
            move || !end.leash.is_cut()
        };
        let say = |e: Event| {
            if still() {
                post(e);
            }
        };
        match q.way {
            Way::Key | Way::Account => {
                let end = by_key(&q, &end.leash, None, &mut |s| say(Event::Said(n, s)));
                say(Event::Said(n, Said::End(end)));
            }
            Way::Program => {
                let look = q.look;
                let gone = crate::helper::talk(Wish::Ask { model: q.model.id, said: q.said }, look, &end, &mut |o| match o {
                    Out::Said(s) => say(Event::Said(n, s)),
                    Out::Withdrawn => say(Event::Withdrawn(n)),
                    _ => {}
                });
                if let Some(t) = gone {
                    say(Event::Said(n, Said::End(End::Trouble(t))));
                }
            }
        }
    });
    stop
}

/// `door`: another server in place of the real one, in tests.
fn at(url: String, door: Option<&str>) -> String {
    match door {
        Some(d) => format!("{d}/{}", url.splitn(4, '/').nth(3).unwrap_or("")),
        None => url,
    }
}
fn by_key(q: &Question, leash: &Arc<Leash>, door: Option<&str>, say: &mut dyn FnMut(Said)) -> End {
    let account = q.way == Way::Account;
    let key = |again: Option<&str>| match (door, account) {
        (Some(_), _) => Ok("a-key-for-the-test".to_string()),
        (None, true) => accounts::access(again),
        (None, false) => secret::read(&name(q.maker), str::to_owned).ok_or(if q.maker == Maker::Router { Trouble::SignIn } else { Trouble::NoKey }),
    };
    let first = match key(None) {
        Ok(k) => k,
        Err(t) => return End::Trouble(t),
    };
    let end = with_key(q, &first, leash, door, say);
    // It may have been taken back before its time. Nothing has been said yet, so it can be asked once more.
    let end = match end {
        End::Trouble(Trouble::BadKey) if account => match key(Some(&first)) {
            Ok(k) => wiped(k, |k| with_key(q, k, leash, door, say)),
            Err(t) => End::Trouble(t),
        },
        e => e,
    };
    wiped(first, |_| ());
    match end {
        End::Trouble(Trouble::BadKey) if account => End::Trouble(Trouble::SignIn),
        e => e,
    }
}
fn with_key(q: &Question, key: &str, leash: &Arc<Leash>, door: Option<&str>, say: &mut dyn FnMut(Said)) -> End {
    let (url, body) = chat::question(q.maker, &q.model, &q.said, |p| (q.look)(p));
    let mut r = Reader::new(q.maker);
    let mut over = None;
    let heard = wiped(q.maker.headers(key), |h| {
        web::listen(&at(url, door), h, &body, leash, |b| {
            for s in r.feed(b) {
                match s {
                    Said::End(e) => over = Some(e),
                    s => say(s),
                }
            }
            // Whatever comes after its end is not listened to.
            over.is_none()
        })
    });
    match heard {
        Ok(Err(a)) => End::Trouble(chat::trouble(q.maker, a.status, a.wait, &a.body, crate::util::now())),
        Err(_) if over.is_none() => End::Trouble(if r.begun() { Trouble::Lost } else { Trouble::Offline }),
        _ => over.unwrap_or_else(|| {
            let (rest, end) = r.done();
            rest.into_iter().for_each(say);
            end
        }),
    }
}
/// Ask which models there are. That also tells whether a key is right, or who is signed in.
pub fn look(m: Maker, way: Way, post: Post<Event>) {
    thread("chat models", move || {
        let r = match way {
            Way::Key => match secret::read(&name(m), str::to_owned) {
                Some(k) => models(m, k, None),
                None => Err(Trouble::NoKey),
            },
            Way::Account => accounts::access(None).and_then(|k| match models(m, k.clone(), None) {
                Err(Trouble::BadKey) => accounts::access(Some(&k)).and_then(|k| models(m, k, None)).map_err(|t| if t == Trouble::BadKey { Trouble::SignIn } else { t }),
                r => r,
            }),
            Way::Program => {
                let (mut all, mut bad) = (None, None);
                let gone = crate::helper::talk(Wish::Look, |_| None, &Ending::default(), &mut |o| match o {
                    Out::Models(v) => all = Some(v),
                    Out::Said(Said::End(End::Trouble(t))) => bad = Some(t),
                    _ => {}
                });
                all.ok_or(bad.or(gone).unwrap_or(Trouble::Odd))
            }
        };
        post(Event::Models(m, way, r));
    });
}
pub(crate) fn models(m: Maker, key: String, door: Option<&str>) -> std::result::Result<Vec<Model>, Trouble> {
    let headers = wiped(key, |k| m.headers(k));
    wiped(headers, |h| {
        let (mut lists, mut after) = (vec![], None);
        // Nobody has more pages than this.
        for _ in 0..8 {
            let a = web::send("GET", &at(chat::list_url(m, after.as_deref()), door), h, &[], 16 << 20).map_err(|_| Trouble::Offline)?;
            if a.status != 200 {
                return Err(chat::trouble(m, a.status, a.wait, &a.body, crate::util::now()));
            }
            let v = serde_json::from_slice(&a.body).map_err(|_| Trouble::Odd)?;
            after = chat::list_next(m, &v);
            lists.push(v);
            if after.is_none() {
                break;
            }
        }
        let today = smooth_core::date::Date::of(to_local(crate::util::now())).key();
        let all = chat::models(m, &lists, &today);
        if all.is_empty() {
            Err(Trouble::Odd)
        } else {
            Ok(all)
        }
    })
}

/// Whatever is started in it ends with it, with all that it has started.
struct Job(HANDLE);
unsafe impl Send for Job {}
impl Job {
    fn of(c: &Child) -> Result<Job> {
        unsafe {
            let j = Job(CreateJobObjectW(None, PCWSTR::null())?);
            let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(j.0, JobObjectExtendedLimitInformation, &l as *const _ as _, size_of_val(&l) as u32)?;
            AssignProcessToJobObject(j.0, HANDLE(c.as_raw_handle()))?;
            Ok(j)
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = TerminateJobObject(self.0, 1);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Only this user can open it, on this computer.
fn lock(plain: &[u8]) -> Option<Vec<u8>> {
    turn(plain, true)
}
fn unlock(b: &[u8]) -> Option<Vec<u8>> {
    turn(b, false)
}
fn turn(b: &[u8], on: bool) -> Option<Vec<u8>> {
    let blob = |b: &[u8]| CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
    // So that nothing else that was locked for this user passes for a conversation. The name before this one stays: with any
    // other word here, none of the conversations somebody already has could be opened again.
    let (from, ours, mut to) = (blob(b), blob(b"BetterSmooth/chat"), CRYPT_INTEGER_BLOB::default());
    unsafe {
        let quiet = CRYPTPROTECT_UI_FORBIDDEN;
        if on {
            CryptProtectData(&from, w!("ButterSmooth"), Some(&ours), None, None, quiet, &mut to).ok()?;
        } else {
            CryptUnprotectData(&from, None, Some(&ours), None, None, quiet, &mut to).ok()?;
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Some(out)
    }
}

/// Where the conversations are: a file for each, and one for each picture in them.
#[derive(Clone)]
pub struct Vault(PathBuf);
impl Vault {
    pub fn new(dir: PathBuf) -> Vault {
        Vault(dir)
    }
    fn talk(&self, id: &str) -> PathBuf {
        self.0.join(format!("{id}.talk"))
    }
    /// The newest first. One that cannot be read stays where it is and is not shown.
    pub fn all(&self) -> Vec<Talk> {
        let files = std::fs::read_dir(&self.0).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "talk"));
        let mut v: Vec<Talk> =
            files.filter_map(|p| serde_json::from_slice::<Talk>(&unlock(&std::fs::read(&p).ok()?)?).ok().filter(|t| Some(t.id.as_str()) == p.file_stem().and_then(|s| s.to_str()))).collect();
        v.sort_by(|a, b| b.used.cmp(&a.used).then(a.id.cmp(&b.id)));
        v
    }
    pub fn keep(&self, t: &Talk) -> bool {
        let Some(b) = serde_json::to_vec(t).ok().and_then(|b| lock(&b)) else { return false };
        smooth_core::store::write_atomic(&self.talk(&t.id), &b).is_ok()
    }
    pub fn keep_picture(&self, file: &str, b: &[u8]) -> bool {
        lock(b).is_some_and(|b| smooth_core::store::write_atomic(&self.0.join(file), &b).is_ok())
    }
    pub fn picture(&self, file: &str) -> Option<Vec<u8>> {
        // The name comes out of a file.
        let plain = !file.is_empty() && file.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.') && !file.contains("..");
        unlock(&std::fs::read(self.0.join(plain.then_some(file)?)).ok()?)
    }
    pub fn forget(&self, t: &Talk) {
        let _ = std::fs::remove_file(self.talk(&t.id));
        for p in t.messages.iter().flat_map(|m| &m.pictures).filter(|p| self.picture(&p.file).is_some()) {
            let _ = std::fs::remove_file(self.0.join(&p.file));
        }
    }
    /// Everything that was ever kept, also what cannot be read. `true`: nothing is left.
    pub fn clear(&self) -> bool {
        let ours = |p: &PathBuf| p.extension().is_some_and(|e| e == "talk" || e == "picture" || e == "tmp");
        let all = || std::fs::read_dir(&self.0).into_iter().flatten().flatten().map(|e| e.path()).filter(ours);
        all().for_each(|p| _ = std::fs::remove_file(p));
        all().next().is_none()
    }
    pub fn load(&self, post: Post<Event>) {
        let me = self.clone();
        thread("chat files", move || post(Event::Kept(me.all())));
    }
}

/// How long somebody who writes the answers of a server slowly may take, in tests.
#[cfg(test)]
const SLOW: std::time::Duration = std::time::Duration::from_millis(30);

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    /// A server that hears one request after the other and says what `answer` makes of each, in the pieces it gives.
    fn server(n: usize, answer: impl Fn(&str) -> Vec<Vec<u8>> + Send + 'static) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = format!("http://127.0.0.1:{}", door.local_addr().unwrap().port());
        let t = std::thread::spawn(move || (0..n).map(|_| serve(door.accept().unwrap().0, &answer)).collect());
        (at, t)
    }
    fn serve(mut s: TcpStream, answer: &impl Fn(&str) -> Vec<Vec<u8>>) -> String {
        let (mut all, mut b) = (vec![], [0u8; 4096]);
        loop {
            let text = String::from_utf8_lossy(&all).into_owned();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let want = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse::<usize>().unwrap())).unwrap_or(0);
                if body.len() >= want {
                    break;
                }
            }
            let n = s.read(&mut b).unwrap();
            all.extend_from_slice(&b[..n]);
        }
        let said = String::from_utf8_lossy(&all).into_owned();
        for p in answer(&said) {
            if s.write_all(&p).and_then(|_| s.flush()).is_err() {
                break;
            }
            std::thread::sleep(SLOW);
        }
        said
    }
    fn ok(events: &[&str]) -> Vec<Vec<u8>> {
        std::iter::once("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n".to_string())
            .chain(events.iter().map(|e| format!("data: {e}\n\n")))
            .map(String::into_bytes)
            .collect()
    }
    fn question(m: Maker) -> Question {
        let said = vec![Message { mine: true, text: "Réponds juste : oui".into(), ..Default::default() }];
        Question { number: 1, maker: m, way: Way::Key, model: Model { id: "m-1".into(), eyes: true, ..Default::default() }, said, look: Box::new(|_| None) }
    }
    fn hear(m: Maker, door: &str) -> (Vec<String>, End) {
        let mut said = vec![];
        let end = by_key(&question(m), &Arc::default(), Some(door), &mut |s| {
            if let Said::Text(t) = s {
                said.push(t)
            }
        });
        (said, end)
    }

    #[test]
    fn all_are_asked_and_heard() {
        let claude = [
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"O"}}"#,
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"ui"}}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#,
        ];
        let gpt = [r#"{"type":"response.output_text.delta","delta":"O"}"#, r#"{"type":"response.output_text.delta","delta":"ui"}"#, r#"{"type":"response.completed"}"#];
        let router = [r#"{"choices":[{"delta":{"content":"O"}}]}"#, r#"{"choices":[{"delta":{"content":"ui"},"finish_reason":"stop"}]}"#];
        let gemini = [r#"{"candidates":[{"content":{"parts":[{"text":"O"}]}}]}"#, r#"{"candidates":[{"content":{"parts":[{"text":"ui"}]},"finishReason":"STOP"}]}"#];
        for (m, events, first, key) in [
            (Maker::Claude, &claude[..], "POST /v1/messages HTTP/1.1", "x-api-key: a-key-for-the-test"),
            (Maker::ChatGpt, &gpt[..], "POST /v1/responses HTTP/1.1", "Authorization: Bearer a-key-for-the-test"),
            (Maker::Gemini, &gemini[..], "POST /v1beta/models/m-1:streamGenerateContent?alt=sse HTTP/1.1", "x-goog-api-key: a-key-for-the-test"),
            (Maker::Router, &router[..], "POST /api/v1/chat/completions HTTP/1.1", "Authorization: Bearer a-key-for-the-test"),
        ] {
            let events: Vec<String> = events.iter().map(|s| s.to_string()).collect();
            let (door, t) = server(1, move |_| ok(&events.iter().map(|s| s.as_str()).collect::<Vec<_>>()));
            assert_eq!(hear(m, &door), (vec!["O".into(), "ui".into()], End::Whole), "{m:?}");
            let said = t.join().unwrap().remove(0);
            assert!(said.starts_with(first) && said.contains(key) && said.contains("Réponds juste"), "{said}");
            assert!(!said.lines().next().unwrap().contains("key"), "a key belongs in no address");
        }
    }
    #[test]
    fn servers_that_say_no_go_away_or_send_elsewhere() {
        let no = |code: u32, more: &str, body: &str| format!("HTTP/1.1 {code} X\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes();
        let (a, b) = (no(429, "Retry-After-Ms: 1500\r\nRetry-After: 9\r\n", r#"{"error":{"code":"rate_limit_exceeded"}}"#), no(307, "Location: http://127.0.0.1:9/\r\n", ""));
        let (door, t) = server(1, move |_| vec![a.clone()]);
        let now = crate::util::now();
        assert!(matches!(hear(Maker::ChatGpt, &door).1, End::Trouble(Trouble::Limit(Some(t))) if (now + 1..now + 5).contains(&t)));
        t.join().unwrap();
        // The headers hold a key: nobody is followed anywhere.
        let (door, t) = server(1, move |_| vec![b.clone()]);
        assert_eq!(hear(Maker::Claude, &door).1, End::Trouble(Trouble::Odd));
        t.join().unwrap();
        let (door, t) = server(1, |_| ok(&[r#"{"type":"response.output_text.delta","delta":"O"}"#]));
        assert_eq!(hear(Maker::ChatGpt, &door), (vec!["O".into()], End::Trouble(Trouble::Lost)));
        t.join().unwrap();
        assert_eq!(hear(Maker::Gemini, "http://127.0.0.1:9").1, End::Trouble(Trouble::Offline));
    }
    /// The key of an account may be refused before its time: it is asked once more with a new one, and only once.
    #[test]
    fn an_account_gets_a_second_try() {
        let no = || vec![format!("HTTP/1.1 401 X\r\nContent-Length: 38\r\nConnection: close\r\n\r\n{}", r#"{"error":{"code":"invalid_api_key"}}  "#).into_bytes()];
        let ask = |door: &str| {
            let q = Question { way: Way::Account, ..question(Maker::ChatGpt) };
            by_key(&q, &Arc::default(), Some(door), &mut |_| {})
        };
        let n = std::sync::atomic::AtomicU32::new(0);
        let (door, t) = server(2, move |_| if n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 { no() } else { ok(&[r#"{"type":"response.completed"}"#]) });
        assert_eq!(ask(&door), End::Whole);
        t.join().unwrap();
        let (door, t) = server(2, move |_| no());
        assert_eq!(ask(&door), End::Trouble(Trouble::SignIn));
        t.join().unwrap();
    }
    #[test]
    fn it_can_be_stopped_while_nothing_comes() {
        let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = format!("http://127.0.0.1:{}", door.local_addr().unwrap().port());
        let leash = Arc::new(Leash::default());
        let l = leash.clone();
        let t = std::thread::spawn(move || by_key(&question(Maker::Claude), &l, Some(&at), &mut |_| {}));
        let (_open, _) = door.accept().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let begun = Instant::now();
        leash.cut();
        t.join().unwrap();
        assert!(begun.elapsed() < Duration::from_secs(2), "{:?}", begun.elapsed());
        // Stopped before it began: nobody is asked.
        assert!(matches!(by_key(&question(Maker::Claude), &leash, Some("http://127.0.0.1:9"), &mut |_| {}), End::Trouble(_)));
    }
    #[test]
    fn the_models_come_in_pages() {
        let page = |b: &str| format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len()).into_bytes();
        let a = page(r#"{"data":[{"id":"claude-b-1","display_name":"Claude B 1","created_at":"2026-01-01"}],"has_more":true,"last_id":"claude-b-1"}"#);
        let b = page(r#"{"data":[{"id":"claude-opus-9","display_name":"Claude Opus 9","created_at":"2025-01-01"}],"has_more":false}"#);
        let (door, t) = server(2, move |s| vec![if s.contains("after_id=claude-b-1") { b.clone() } else { a.clone() }]);
        let v = models(Maker::Claude, "a-key-for-the-test".into(), Some(&door)).unwrap();
        assert_eq!(v.iter().map(|m| (m.name.as_str(), m.first)).collect::<Vec<_>>(), [("B 1", false), ("Opus 9", true)]);
        assert!(t.join().unwrap().iter().all(|s| s.starts_with("GET /v1/models?limit=1000")));
    }
    #[test]
    fn keys_are_kept_by_windows() {
        // Not under the names of the real ones.
        let name = format!("ButterSmooth/Test/Chat/{}", std::process::id());
        assert!(chat::sound("sk-test-0123456789") && secret::keep(&name, "sk-test-0123456789".into()));
        assert_eq!(secret::read(&name, str::len), Some(18));
        assert!(secret::forget(&name));
    }

    #[test]
    fn conversations_are_locked_and_come_back() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-vault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let v = Vault::new(dir.clone());
        assert!(v.all().is_empty() && v.clear());
        let mut t = Talk { id: "a1".into(), ..Default::default() };
        t.ask("Le secret de Zoé", vec![Picture { file: "a1-0.picture".into(), kind: "image/png".into(), w: 1, h: 1 }], Maker::Claude, "Opus", 5);
        assert!(v.keep_picture("a1-0.picture", b"pixels") && v.keep(&t));
        let raw: Vec<u8> = std::fs::read_dir(&dir).unwrap().flatten().flat_map(|e| std::fs::read(e.path()).unwrap()).collect();
        assert!(!raw.windows(6).any(|w| w == b"secret" || w == b"pixels"));
        let u = Talk { id: "b2".into(), used: 9, ..Default::default() };
        assert!(v.keep(&u));
        assert_eq!(v.all(), [u.clone(), t.clone()]);
        assert_eq!(v.picture("a1-0.picture").as_deref(), Some(&b"pixels"[..]));
        assert_eq!((v.picture("../a1.talk"), v.picture("")), (None, None));
        // One that somebody has changed, or renamed, is not taken for another.
        std::fs::write(dir.join("c3.talk"), b"junk").unwrap();
        std::fs::copy(dir.join("a1.talk"), dir.join("d4.talk")).unwrap();
        assert_eq!(v.all().len(), 2);
        v.forget(&t);
        assert!(v.all() == [u] && !dir.join("a1-0.picture").exists());
        assert!(v.clear() && v.all().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
