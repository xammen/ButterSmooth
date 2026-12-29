// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Signs somebody in to ask ChatGPT with their plan, or the models at OpenRouter: opens a door for the browser, trades what it
//! brings for keys, and keeps those where only this user can read them. What is said is in `core/accounts.rs`.
//!
//! The key of OpenRouter goes to Windows Credential Manager like any other. Those of OpenAI are too long for it and lie in one
//! file, encrypted by Windows for this user.
use crate::chat::{self, Event, Stop, Way};
use crate::door::{self, Page};
use crate::web;
use crate::{secret, util, Post};
use smooth_core::accounts::{self as says, Came, Gate, Held, Secrets, Snag};
use smooth_core::chat::{Maker, Model, Trouble};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// How long somebody has to sign in. Making an account first takes a while.
const PATIENCE: Duration = Duration::from_secs(15 * 60);
const LIMIT: usize = 1 << 20;
const FORM: &str = "Content-Type: application/x-www-form-urlencoded\r\n";

/// How far a sign-in has come.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// So much of the helper is here, of so much.
    Fetching(u64, u64),
    /// It is all here, and is being looked at and unpacked.
    Checking,
    /// The helper is ready to be used.
    Here,
    /// This page has to be opened in the browser.
    Page(String),
    /// Signed in. The models, if they are known already.
    Done(Option<Vec<Model>>),
    Failed(Snag),
}

/// Whom we talk to. Tests have servers of their own.
#[derive(Clone)]
pub(crate) struct Line {
    auth: String,
    router: String,
    /// In place of where questions go.
    api: Option<String>,
    file: PathBuf,
    /// What the key of OpenRouter is called in Credential Manager.
    key: String,
    patience: Duration,
}
impl Line {
    fn real() -> Line {
        Line { auth: says::OPENAI.into(), router: says::ROUTER.into(), api: None, file: util::data_dir().join("chat").join("account"), key: chat::name(Maker::Router), patience: PATIENCE }
    }

    // What is kept.

    fn held(&self) -> Held {
        if let Some((_, h)) = unsaved().iter().find(|u| u.0 == self.file) {
            return h.clone();
        }
        let all = std::fs::read(&self.file).ok().and_then(|b| secret::open(&b));
        all.and_then(|mut b| {
            let h = serde_json::from_slice(&b).ok();
            secret::wipe(&mut b);
            h
        })
        .unwrap_or_default()
    }
    fn keep(&self, h: &Held) -> bool {
        let Ok(mut b) = serde_json::to_vec(h) else { return false };
        let sealed = secret::seal(&b);
        secret::wipe(&mut b);
        let _ = self.file.parent().map(std::fs::create_dir_all);
        let kept = sealed.is_some_and(|s| smooth_core::store::write_atomic(&self.file, &s).is_ok());
        if kept {
            unsaved().retain(|u| u.0 != self.file);
        }
        kept
    }
    /// The key before it is used up by now, so this one must not get lost, even if the disk is full: then it is kept here until
    /// there is room for it.
    fn hold(&self, h: &Held) {
        if !self.keep(h) {
            let mut all = unsaved();
            all.retain(|u| u.0 != self.file);
            all.push((self.file.clone(), h.clone()));
        }
    }

    // Signing in.

    fn enter(&self, g: Gate, page: &Page, still: &dyn Fn() -> bool, say: &dyn Fn(Step)) -> Result<Vec<Model>, Snag> {
        let secrets = Secrets::new(&util::random().ok_or(Snag::Odd)?);
        let hashed = util::digest(secrets.verifier.as_bytes()).ok_or(Snag::Odd)?;
        let mut held = Held::default();
        if g == Gate::ChatGpt {
            held = self.held();
            if held.host.is_empty() {
                held.host = says::host_id(util::random().ok_or(Snag::Odd)?);
            }
        }
        let (doors, port) = door::open().ok_or(Snag::Shut)?;
        let base = if g == Gate::Router { &self.router } else { &self.auth };
        say(Step::Page(says::page(g, base, &held, port, &secrets, &hashed)));
        let read = |said: &str| Some(says::came(g, said, port, &secrets.state, &held.client)).filter(|c| *c != Came::Foreign);
        let (visitor, came) = door::wait(&doors, self.patience, still, &read).ok_or(Snag::Late)?;
        drop(doors);
        let r = match came {
            Came::Code(code, _) if g == Gate::Router => self.router(&code, &secrets.verifier),
            Came::Code(code, client) => self.openai(Held { client, ..held }, port, &code, &secrets),
            Came::Denied => Err(Snag::Denied),
            _ => Err(Snag::Odd),
        };
        door::reply(visitor, "200 OK", &page.sheet(r.is_ok()));
        r
    }
    fn router(&self, code: &str, verifier: &str) -> Result<Vec<Model>, Snag> {
        let a = web::send("POST", &format!("{}/api/v1/auth/keys", self.router), "Content-Type: application/json\r\n", &says::router_exchange(code, verifier), LIMIT).map_err(|_| Snag::Offline)?;
        let key = match a.status {
            200 => says::router_key(&a.body).ok_or(Snag::Odd)?,
            429 | 500.. => return Err(Snag::Busy),
            _ => return Err(Snag::Odd),
        };
        if !secret::keep(&self.key, key.clone()) {
            return Err(Snag::Lost);
        }
        // Without the list it is signed in all the same.
        Ok(chat::models(Maker::Router, key, self.api.as_deref()).unwrap_or_default())
    }
    fn openai(&self, mut held: Held, port: u16, code: &str, secrets: &Secrets) -> Result<Vec<Model>, Snag> {
        let form = says::exchange(&held.client, port, code, &secrets.verifier);
        let a = secret::wiped(form, |f| web::send("POST", &format!("{}/api/accounts/oauth/token", self.auth), FORM, f.as_bytes(), LIMIT)).map_err(|_| Snag::Offline)?;
        if a.status != 200 {
            return Err(match says::refused(a.status, &a.body) {
                Trouble::Busy => Snag::Busy,
                _ => Snag::Odd,
            });
        }
        let t = says::tokens(&a.body).filter(|t| !t.refresh.is_empty()).ok_or(Snag::Odd)?;
        let who = says::signed(&t.id, &held.client, &secrets.nonce, util::now()).ok_or(Snag::Odd)?;
        let list = web::send("GET", &format!("{}/.well-known/jwks.json", self.auth), "", &[], LIMIT).map_err(|_| Snag::Offline)?;
        let key = says::public(&list.body, &who.key).filter(|_| list.status == 200).ok_or(Snag::Odd)?;
        if !vouched(&who, &key) {
            return Err(Snag::Odd);
        }
        (held.sub, held.access, held.refresh, held.until) = (who.sub, t.access, t.refresh, util::now() + t.lasts);
        // Whether their plan can be used shows before anybody is told that all is well.
        let models = if t.direct { chat::models(Maker::ChatGpt, held.access.clone(), self.api.as_deref()) } else { Err(Trouble::Plan) };
        match models {
            Ok(m) => {
                if self.keep(&held) {
                    Ok(m)
                } else {
                    self.revoke(&held);
                    Err(Snag::Lost)
                }
            }
            Err(e) => {
                // Keys nobody can use are given back.
                self.revoke(&held);
                self.keep(&held.signed_out());
                Err(Snag::of(e))
            }
        }
    }
    fn revoke(&self, h: &Held) {
        if h.signed_in() {
            let _ = secret::wiped(says::revoke(h), |f| web::send("POST", &format!("{}/api/accounts/oauth/revoke", self.auth), FORM, f.as_bytes(), LIMIT));
        }
    }
    fn leave(&self) -> bool {
        let _alone = alone();
        let h = self.held();
        // First here, so that it is gone even without a network.
        unsaved().retain(|u| u.0 != self.file);
        let gone = self.keep(&h.signed_out()) || std::fs::remove_file(&self.file).is_ok() || !self.file.exists();
        self.revoke(&h);
        gone
    }

    /// What a question takes along. `again`: the last one was refused.
    fn access(&self, again: Option<&str>) -> Result<String, Trouble> {
        // One at a time: each new key takes the place of the one before, and using an old one twice ends them all.
        let _alone = alone();
        let mut h = self.held();
        if !h.signed_in() {
            return Err(Trouble::SignIn);
        }
        if unsaved().iter().any(|u| u.0 == self.file) {
            self.keep(&h);
        }
        if h.fresh(util::now()) && again.is_none_or(|a| a != h.access) {
            return Ok(h.access);
        }
        let a = secret::wiped(says::refresh(&h), |f| web::send("POST", &format!("{}/api/accounts/oauth/token", self.auth), FORM, f.as_bytes(), LIMIT)).map_err(|_| Trouble::Offline)?;
        if a.status != 200 {
            let t = says::refused(a.status, &a.body);
            if t == Trouble::SignIn {
                self.keep(&h.signed_out());
            }
            return Err(t);
        }
        let t = says::tokens(&a.body).ok_or(Trouble::Odd)?;
        (h.access, h.until) = (t.access, util::now() + t.lasts);
        if !t.refresh.is_empty() {
            h.refresh = t.refresh;
        }
        self.hold(&h);
        Ok(h.access)
    }
}
/// Keys that could not be written, by the file they belong in.
fn unsaved() -> MutexGuard<'static, Vec<(PathBuf, Held)>> {
    static ALL: Mutex<Vec<(PathBuf, Held)>> = Mutex::new(vec![]);
    ALL.lock().unwrap_or_else(|e| e.into_inner())
}
fn alone() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether OpenAI has signed that.
fn vouched(who: &says::Signed, (n, e): &(Vec<u8>, Vec<u8>)) -> bool {
    use windows::Win32::Security::Cryptography::*;
    let mut blob = vec![];
    for v in [BCRYPT_RSAPUBLIC_MAGIC.0, n.len() as u32 * 8, e.len() as u32, n.len() as u32, 0, 0] {
        blob.extend(v.to_le_bytes());
    }
    blob.extend(e);
    blob.extend(n);
    let Some(hash) = util::digest(who.said.as_bytes()) else { return false };
    let pad = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
    unsafe {
        let mut key = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_RSA_ALG_HANDLE, None, BCRYPT_RSAPUBLIC_BLOB, &mut key, &blob, 0).is_err() {
            return false;
        }
        let ok = BCryptVerifySignature(key, Some(&pad as *const _ as _), &hash, &who.signature, BCRYPT_PAD_PKCS1).is_ok();
        let _ = BCryptDestroyKey(key);
        ok
    }
}

/// Whether somebody is signed in with a ChatGPT account.
pub fn signed_in() -> bool {
    Line::real().held().signed_in()
}
pub(crate) fn access(again: Option<&str>) -> Result<String, Trouble> {
    Line::real().access(again)
}

/// Let somebody sign in. What becomes of it arrives through `post` with this number, and ends with `Done` or `Failed`, unless it
/// was stopped. `page`: what the browser shows in the end.
pub fn enter(g: Gate, number: u64, page: Page, post: Post<Event>) -> Stop {
    let (stop, end) = Stop::new();
    util::thread("sign in", move || {
        let still = || !end.is_over();
        let say = |s: Step| {
            if still() {
                post(Event::Gate(number, s));
            }
        };
        let r = match g {
            // It has said so itself, and stays for a moment longer than we need it.
            Gate::Helper => match crate::helper::sign_in(&end, &say) {
                Ok(()) => return,
                Err(s) => Err(s),
            },
            g => Line::real().enter(g, &page, &still, &say).map(|m| Some(m).filter(|m| !m.is_empty())),
        };
        say(r.map_or_else(Step::Failed, Step::Done));
    });
    stop
}
/// Fetch the helper of OpenAI. Ends with `Here` or `Failed`; stopped, it goes on from there the next time.
pub fn fetch(number: u64, post: Post<Event>) -> Stop {
    let (stop, end) = Stop::new();
    util::thread("helper", move || {
        let say = |s: Step| {
            if !end.is_over() {
                post(Event::Gate(number, s));
            }
        };
        let r = crate::helper::fetch(&end, &say);
        say(r.map_or_else(Step::Failed, |_| Step::Here));
    });
    stop
}
/// Sign out: here at once, and there as soon as they can be reached. `Left` says whether anything of it is still on this computer.
pub fn leave(way: Way, m: Maker, post: Post<Event>) {
    util::thread("sign out", move || {
        let gone = match way {
            Way::Program => crate::helper::remove(),
            Way::Account => Line::real().leave(),
            Way::Key => chat::forget_key(m),
        };
        post(Event::Left(m, gone));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::spotify::base64url;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use windows::Win32::Security::Cryptography::*;

    /// OpenAI and OpenRouter in one, with a key of its own to sign with.
    struct Fake {
        at: String,
        heard: Arc<Mutex<Vec<String>>>,
    }
    type Answer = Box<dyn Fn(&str, &str) -> (u32, String) + Send>;
    impl Fake {
        fn new(answer: Answer) -> Fake {
            let door = TcpListener::bind("127.0.0.1:0").unwrap();
            let at = format!("http://{}", door.local_addr().unwrap());
            let heard = Arc::new(Mutex::new(vec![]));
            let h = heard.clone();
            std::thread::spawn(move || {
                for mut s in door.incoming().flatten() {
                    let said = hear(&mut s);
                    let (line, body) = (said.lines().next().unwrap_or("").to_string(), said.split_once("\r\n\r\n").map_or("", |s| s.1).to_string());
                    h.lock().unwrap().push(said);
                    let (code, b) = answer(&line, &body);
                    let _ = s.write_all(format!("HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len()).as_bytes());
                }
            });
            Fake { at, heard }
        }
        fn count(&self, what: &str) -> usize {
            self.heard.lock().unwrap().iter().filter(|h| h.contains(what)).count()
        }
    }
    fn hear(s: &mut TcpStream) -> String {
        let (mut all, mut b) = (vec![], [0u8; 4096]);
        loop {
            let n = s.read(&mut b).unwrap_or(0);
            all.extend_from_slice(&b[..n]);
            let text = String::from_utf8_lossy(&all).into_owned();
            let long = text.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:")?.trim().parse::<usize>().ok()).unwrap_or(0);
            if n == 0 || text.split_once("\r\n\r\n").is_some_and(|(_, r)| r.len() >= long) {
                return text;
            }
        }
    }
    /// A key to sign with, and its public half as a list.
    struct Signer(BCRYPT_KEY_HANDLE, String);
    unsafe impl Send for Signer {}
    unsafe impl Sync for Signer {}
    impl Signer {
        fn new() -> Signer {
            unsafe {
                let mut k = BCRYPT_KEY_HANDLE::default();
                BCryptGenerateKeyPair(BCRYPT_RSA_ALG_HANDLE, &mut k, 2048, 0).ok().unwrap();
                BCryptFinalizeKeyPair(k, 0).ok().unwrap();
                let (mut b, mut n) = (vec![0u8; 1024], 0);
                BCryptExportKey(k, None, BCRYPT_RSAPUBLIC_BLOB, Some(&mut b), &mut n, 0).ok().unwrap();
                let e = u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize;
                let list = format!(r#"{{"keys":[{{"kid":"k1","kty":"RSA","e":"{}","n":"{}"}}]}}"#, base64url(&b[24..24 + e]), base64url(&b[24 + e..n as usize]));
                Signer(k, list)
            }
        }
        fn jwt(&self, client: &str, nonce: &str) -> String {
            let body = format!(r#"{{"iss":"https://auth.openai.com","aud":"{client}","exp":{},"nonce":"{nonce}","sub":"user-1"}}"#, util::now() + 600);
            let said = format!("{}.{}", base64url(br#"{"alg":"RS256","kid":"k1"}"#), base64url(body.as_bytes()));
            let hash = util::digest(said.as_bytes()).unwrap();
            let pad = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
            let (mut sig, mut n) = (vec![0u8; 256], 0);
            unsafe { BCryptSignHash(self.0, Some(&pad as *const _ as _), &hash, Some(&mut sig), &mut n, BCRYPT_PAD_PKCS1) }.ok().unwrap();
            format!("{said}.{}", base64url(&sig))
        }
    }
    struct Desk(Line);
    impl Desk {
        fn new(name: &str, at: &str) -> Desk {
            let dir = std::env::temp_dir().join(format!("buttersmooth-account-{}-{name}", std::process::id()));
            Desk(Line {
                auth: at.into(),
                router: at.into(),
                api: Some(at.into()),
                file: dir.join("account"),
                key: format!("ButterSmooth/Test/Router/{}/{name}", std::process::id()),
                patience: Duration::from_secs(10),
            })
        }
    }
    impl Drop for Desk {
        fn drop(&mut self) {
            secret::forget(&self.0.key);
            let _ = std::fs::remove_dir_all(self.0.file.parent().unwrap());
        }
    }
    const PAGE: Page = Page { language: "fr", good: ("GOOD", ""), bad: ("BAD", "") };
    fn part(url: &str, name: &str) -> String {
        url.split(['?', '&']).find_map(|p| p.strip_prefix(&format!("{name}="))).unwrap_or_default().replace("%3A", ":").replace("%2F", "/")
    }
    /// The browser: goes to where the page would send it, with what `query` makes of that page. Hands on what it is shown.
    fn browse(page: &str, query: impl Fn(&str) -> String) -> std::thread::JoinHandle<String> {
        let back = Some(part(page, "redirect_uri")).filter(|s| !s.is_empty()).unwrap_or_else(|| part(page, "callback_url"));
        let (host, path) = back.trim_start_matches("http://").split_once('/').unwrap();
        let line = format!("GET /{path}?{} HTTP/1.1\r\nHost: {host}\r\nSec-Fetch-Mode: navigate\r\n\r\n", query(page));
        let port = host.rsplit(':').next().unwrap().parse::<u16>().unwrap();
        std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(line.as_bytes()).unwrap();
            let mut all = String::new();
            let _ = s.read_to_string(&mut all);
            all
        })
    }
    fn go(d: &Desk, g: Gate, query: impl Fn(&str) -> String) -> (Result<Vec<Model>, Snag>, String) {
        let shown = Mutex::new(None);
        let r = d.0.enter(g, &PAGE, &|| true, &|s| {
            if let Step::Page(p) = s {
                *shown.lock().unwrap() = Some(browse(&p, &query));
            }
        });
        (r, shown.into_inner().unwrap().unwrap().join().unwrap())
    }
    const LIST: &str = r#"{"models":[{"slug":"gpt-x","display_name":"GPT X","visibility":"list"}]}"#;

    /// All that OpenAI says to somebody whose plan can be used, or with `scope` and `models` to somebody else.
    fn openai(scope: &'static str, models: (u32, &'static str), honest: bool) -> (Fake, Arc<Mutex<String>>) {
        let nonce = Arc::new(Mutex::new(String::new()));
        let (signer, other, n) = (Signer::new(), Signer::new(), nonce.clone());
        let count = Mutex::new(0);
        let f = Fake::new(Box::new(move |line, body| {
            let token = |id: &str, k: u32| format!(r#"{{"access_token":"A{k}","refresh_token":"R{k}","expires_in":3600,"scope":"{scope}","id_token":"{id}"}}"#);
            match line.split(' ').nth(1).unwrap_or("") {
                "/api/accounts/oauth/token" if body.contains("grant_type=refresh_token") => {
                    let mut c = count.lock().unwrap();
                    *c += 1;
                    if body.contains("refresh_token=R0&") || body.contains("refresh_token=R1&") {
                        (200, token("", *c))
                    } else {
                        (400, r#"{"error":"invalid_grant"}"#.into())
                    }
                }
                "/api/accounts/oauth/token" => (200, token(&if honest { &signer } else { &other }.jwt("oaiapp_9", &n.lock().unwrap()), 0)),
                "/.well-known/jwks.json" => (200, signer.1.clone()),
                "/v1/models" => (models.0, models.1.into()),
                _ => (200, String::new()),
            }
        }));
        (f, nonce)
    }
    const ALL: &str = "openid offline_access chatgpt.tokens.use.direct";

    #[test]
    fn from_one_click_to_the_models() {
        let (f, nonce) = openai(ALL, (200, LIST), true);
        let d = Desk::new("in", &f.at);
        let yes = |p: &str| {
            *nonce.lock().unwrap() = part(p, "nonce");
            assert!(p.contains("client_id=dynamic_agent_client") && part(p, "ext_agent_host_id").starts_with("urn:uuid:"));
            format!("code=C&state={}&client_id=oaiapp_9", part(p, "state"))
        };
        let (r, shown) = go(&d, Gate::ChatGpt, yes);
        assert_eq!(r.unwrap()[0].name, "GPT X");
        assert!(shown.starts_with("HTTP/1.1 200 OK") && shown.contains("GOOD"));
        // It is kept, and nobody can read it in the file.
        let raw = std::fs::read(&d.0.file).unwrap();
        let h = d.0.held();
        assert!(h.signed_in() && h.client == "oaiapp_9" && !raw.windows(8).any(|w| w == b"oaiapp_9"));
        assert_eq!(d.0.access(None).unwrap(), "A0");
        // Refused once: a new one, and only one, however many ask for it.
        assert_eq!(d.0.access(Some("A0")).unwrap(), "A1");
        assert_eq!(d.0.access(Some("A0")).unwrap(), "A1");
        assert_eq!((d.0.held().refresh.as_str(), f.count("grant_type=refresh_token")), ("R1", 1));
        // Signed out: given back there, and gone here but for the name.
        let host = d.0.held().host;
        assert!(d.0.leave() && f.count("oauth/revoke") == 1 && f.count("token=R1&") >= 1);
        assert!(!d.0.held().signed_in() && d.0.held().host == host && d.0.held().client == "oaiapp_9");
        assert_eq!(d.0.access(None), Err(Trouble::SignIn));
        // The next time OpenAI knows this program.
        let again = |p: &str| {
            *nonce.lock().unwrap() = part(p, "nonce");
            assert!(p.contains("client_id=oaiapp_9") && !p.contains("agent_name_hint"));
            format!("code=C&state={}", part(p, "state"))
        };
        assert!(go(&d, Gate::ChatGpt, again).0.is_ok());
    }
    #[test]
    fn a_full_disk_does_not_sign_anybody_out() {
        use std::os::windows::fs::OpenOptionsExt;
        let (f, nonce) = openai(ALL, (200, LIST), true);
        let d = Desk::new("full", &f.at);
        let (r, _) = go(&d, Gate::ChatGpt, |p| {
            *nonce.lock().unwrap() = part(p, "nonce");
            format!("code=C&state={}&client_id=oaiapp_9", part(p, "state"))
        });
        assert!(r.is_ok());
        // Whoever holds it like that lets others read it, and nobody write or replace it.
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&d.0.file).unwrap();
        assert_eq!(d.0.access(Some("A0")).unwrap(), "A1");
        // The key before it is used up: asked with that one, OpenAI ends the whole sign-in.
        assert_eq!(d.0.held().refresh, "R1");
        assert_eq!(d.0.access(None).unwrap(), "A1");
        drop(lock);
        assert_eq!(d.0.access(None).unwrap(), "A1");
        assert!(unsaved().iter().all(|u| u.0 != d.0.file), "it is in its file now");
        assert_eq!((d.0.held().refresh.as_str(), f.count("grant_type=refresh_token")), ("R1", 1));
    }
    #[test]
    fn a_plan_that_does_not_go_this_way() {
        for (scope, models) in [("openid", (200, LIST)), (ALL, (403, r#"{"error":{"code":"subscription_sharing_user_not_eligible"}}"#))] {
            let (f, nonce) = openai(scope, models, true);
            let d = Desk::new(&format!("plan{}", models.0), &f.at);
            let (r, shown) = go(&d, Gate::ChatGpt, |p| {
                *nonce.lock().unwrap() = part(p, "nonce");
                format!("code=C&state={}&client_id=oaiapp_9", part(p, "state"))
            });
            assert_eq!(r, Err(Snag::Plan));
            assert!(shown.contains("BAD") && !d.0.held().signed_in() && f.count("oauth/revoke") == 1);
        }
    }
    #[test]
    fn whoever_is_not_openai_is_nobody() {
        // Another one has signed it, or it answers another question.
        let (f, nonce) = openai(ALL, (200, LIST), false);
        let d = Desk::new("forged", &f.at);
        let query = |p: &str| {
            *nonce.lock().unwrap() = part(p, "nonce");
            format!("code=C&state={}&client_id=oaiapp_9", part(p, "state"))
        };
        assert_eq!(go(&d, Gate::ChatGpt, query).0, Err(Snag::Odd));
        let (f, _) = openai(ALL, (200, LIST), true);
        let d = Desk::new("replayed", &f.at);
        assert_eq!(go(&d, Gate::ChatGpt, |p| format!("code=C&state={}&client_id=oaiapp_9", part(p, "state"))).0, Err(Snag::Odd));
        assert!(!d.0.held().signed_in());
    }
    #[test]
    fn openrouter_hands_out_a_key() {
        let f = Fake::new(Box::new(|line, body| match line {
            l if l.starts_with("POST /api/v1/auth/keys") && body.contains(r#""code":"C""#) => (200, r#"{"key":"sk-or-v1-0123456789abcdef"}"#.into()),
            l if l.starts_with("GET /api/v1/models") => (200, r#"{"data":[]}"#.into()),
            _ => (400, "{}".into()),
        }));
        let d = Desk::new("router", &f.at);
        let (r, shown) = go(&d, Gate::Router, |p| format!("code=C&state={}", part(p, "state")));
        assert!(r.is_ok() && shown.contains("GOOD"));
        assert_eq!(secret::read(&d.0.key, str::to_owned).as_deref(), Some("sk-or-v1-0123456789abcdef"));
        assert_eq!(go(&d, Gate::Router, |_| "error=access_denied".into()).0, Err(Snag::Denied));
        assert_eq!(go(&d, Gate::Router, |p| format!("code=D&state={}", part(p, "state"))).0, Err(Snag::Odd));
        // Nobody comes, or it is given up.
        let late = Line { patience: Duration::from_millis(200), ..d.0.clone() };
        assert_eq!(late.enter(Gate::Router, &PAGE, &|| true, &|_| {}), Err(Snag::Late));
        // Nobody is there to trade it.
        let off = Line { router: "http://127.0.0.1:9".into(), ..d.0.clone() };
        let r = off.enter(Gate::Router, &PAGE, &|| true, &|s| {
            if let Step::Page(p) = s {
                browse(&p, |p| format!("code=C&state={}", part(p, "state")));
            }
        });
        assert_eq!(r, Err(Snag::Offline));
    }
}
