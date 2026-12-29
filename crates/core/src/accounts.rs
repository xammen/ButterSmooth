// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Signing in to ask somebody: with a ChatGPT account, directly or through the helper program of OpenAI, or with one at
//! OpenRouter. Here is what is said to them and what their answers mean; who goes online is `platform/accounts.rs`.
//!
//! There is no secret of ours in it. Whoever began proves that with PKCE, and what comes back to this computer counts only if it
//! brings along what nobody else was told.
//! See https://developers.openai.com/siwc/token-sharing-open-source and https://openrouter.ai/docs/guides/overview/auth/oauth
use crate::chat::{Maker, Trouble};
use crate::i18n::tr;
use crate::search::encode;
use crate::spotify::{base64url, decode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const OPENAI: &str = "https://auth.openai.com";
pub const ROUTER: &str = "https://openrouter.ai";
/// Who OpenAI's tokens are for.
const RESOURCE: &str = "https://api.openai.com/v1";
/// Without it nothing can be asked with somebody's plan.
const DIRECT: &str = "chatgpt.tokens.use.direct";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// The name of a program OpenAI has not seen on this computer yet. It hands out one of its own.
const NEW: &str = "dynamic_agent_client";
/// Where somebody sees how much of their plan is used up.
pub const USAGE: &str = "https://chatgpt.com/settings/usage";
/// Where somebody says which companies behind OpenRouter may see their questions.
pub const PRIVACY: &str = "https://openrouter.ai/settings/privacy";

/// The ways in that need no key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gate {
    /// With a ChatGPT account, straight to OpenAI.
    ChatGpt,
    /// The same account, through the program of OpenAI: for plans that do not go the straight way.
    Helper,
    Router,
}
impl Gate {
    pub fn maker(self) -> Maker {
        match self {
            Gate::ChatGpt | Gate::Helper => Maker::ChatGpt,
            Gate::Router => Maker::Router,
        }
    }
    /// The name this computer has for the one that comes back, and the place it comes to. Both stay as they are for good: OpenAI
    /// remembers the place.
    fn home(self) -> (&'static str, &'static str) {
        match self {
            Gate::Router => ("localhost", "/callback"),
            _ => ("127.0.0.1", "/chatgpt"),
        }
    }
    pub fn redirect(self, port: u16) -> String {
        let (host, path) = self.home();
        format!("http://{host}:{port}{path}")
    }
}

/// Why nobody is signed in, or the helper is not there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snag {
    Offline,
    /// They said no in the browser.
    Denied,
    /// Nobody came back from there.
    Late,
    /// Nothing on this computer may wait for the browser.
    Shut,
    /// The other side did not do it, or said something odd.
    Odd,
    Busy,
    /// This plan does not go the straight way.
    Plan,
    /// The download stopped in the middle. It goes on from there.
    Cut,
    /// So many megabytes have to be free.
    Room(u32),
    /// What arrived is not what OpenAI has published.
    False,
    /// It is there, but does not run.
    Dead,
    /// Windows did not keep it.
    Lost,
}
impl Snag {
    /// One sentence.
    pub fn says(self, g: Gate) -> String {
        let s = match self {
            Snag::Offline => tr("{} cannot be reached. Check your connection, then try again."),
            Snag::Denied => tr("You cancelled in the browser. Nothing was connected."),
            Snag::Late => tr("Nothing came back from the browser. Its page may have been closed."),
            Snag::Shut => tr("Another program on this PC keeps the browser from coming back here. Restart ButterSmooth, then try again."),
            Snag::Odd => tr("Signing in to {} did not work this time. Try again."),
            Snag::Busy => tr("{} has too much to do right now. Try again in a moment."),
            Snag::Plan => tr("Your ChatGPT plan needs a small program from OpenAI for this. It is fetched once and only runs while it answers."),
            Snag::Cut => tr("The download stopped halfway. It goes on where it was."),
            Snag::Room(mb) => return tr("There is not enough room on this PC. {} MB have to be free for a moment.").replace("{}", &mb.to_string()),
            Snag::False => tr("What arrived was not right, so it was deleted and never opened. Try again."),
            Snag::Dead => tr("The program from OpenAI does not start on this PC."),
            Snag::Lost => tr("Windows could not keep the sign-in. Try again."),
        };
        s.replace("{}", g.maker().name())
    }
    pub fn of(t: Trouble) -> Snag {
        match t {
            Trouble::Offline | Trouble::Lost => Snag::Offline,
            Trouble::Busy | Trouble::Limit(_) => Snag::Busy,
            Trouble::Plan => Snag::Plan,
            _ => Snag::Odd,
        }
    }
}

/// What nobody else knows about one sign-in.
pub struct Secrets {
    pub state: String,
    pub nonce: String,
    pub verifier: String,
}
impl Secrets {
    pub fn new(random: &[u8; 96]) -> Secrets {
        Secrets { state: base64url(&random[..24]), nonce: base64url(&random[24..48]), verifier: base64url(&random[48..]) }
    }
}

/// The page where somebody allows it. `hashed`: the SHA-256 of the verifier.
pub fn page(g: Gate, base: &str, held: &Held, port: u16, s: &Secrets, hashed: &[u8]) -> String {
    let (back, challenge) = (encode(&g.redirect(port)), base64url(hashed));
    if g == Gate::Router {
        return format!("{base}/auth?callback_url={back}&code_challenge={challenge}&code_challenge_method=S256&state={}&key_label={}", s.state, encode(crate::NAME));
    }
    // The name is only said the first time. After that OpenAI knows this computer by what it was given.
    let who = if held.client.is_empty() { format!("client_id={NEW}&agent_name_hint={}", encode(crate::NAME)) } else { format!("client_id={}", encode(&held.client)) };
    format!(
        "{base}/api/accounts/authorize?{who}&ext_agent_host_id={}&response_type=code&redirect_uri={back}&scope={}&resource={}&state={}&nonce={}&code_challenge_method=S256&code_challenge={challenge}",
        encode(&held.host),
        encode(SCOPES),
        encode(RESOURCE),
        s.state,
        s.nonce
    )
}

/// What the browser has brought back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Came {
    /// A code, and the name this program has at OpenAI from now on.
    Code(String, String),
    Denied,
    Failed,
    /// Not what we wait for, whoever it comes from. It changes nothing.
    Foreign,
}
/// Read a request of the browser. `client`: the name this program has there already, if any.
pub fn came(g: Gate, request: &str, port: u16, state: &str, client: &str) -> Came {
    let mut lines = request.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some("GET"), Some(target), Some("HTTP/1.1" | "HTTP/1.0"), None) = (first.next(), first.next(), first.next(), first.next()) else { return Came::Foreign };
    let heads: Vec<(&str, &str)> = lines.take_while(|l| !l.is_empty()).filter_map(|l| l.split_once(':')).map(|(k, v)| (k, v.trim())).collect();
    let head = |name: &str| heads.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map(|h| h.1);
    let (host, path) = g.home();
    // A page elsewhere may have its own name point here, or ask for this without anybody seeing it.
    if head("host") != Some(&format!("{host}:{port}")) || head("sec-fetch-mode").is_some_and(|m| m != "navigate") {
        return Came::Foreign;
    }
    let Some((_, query)) = target.split_once('?').filter(|t| t.0 == path) else { return Came::Foreign };
    // Said twice, it is not from them.
    let value = |name: &str| {
        let mut all = query.split('&').filter_map(|p| p.split_once('=')).filter(|(k, _)| *k == name);
        all.next().filter(|_| all.next().is_none()).and_then(|(_, v)| decode(v))
    };
    let (code, error) = (value("code").filter(|c| !c.is_empty()), value("error"));
    match value("state") {
        Some(s) if !state.is_empty() && s == state => {}
        // OpenRouter does not say who it was when somebody says no. All that can be done with that is to end this.
        None if g == Gate::Router && code.is_none() && error.is_some() => {}
        _ => return Came::Foreign,
    }
    if g != Gate::Router && value("iss").is_some_and(|i| i != OPENAI) {
        return Came::Foreign;
    }
    match (code, error) {
        (Some(code), None) => {
            let given = value("client_id").unwrap_or_default();
            let sound = given.len() <= 200 && given.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b));
            let known = !client.is_empty();
            match g {
                Gate::Router => Came::Code(code, String::new()),
                _ if known && (given.is_empty() || given == client) => Came::Code(code, client.into()),
                _ if !known && !given.is_empty() && sound && given != NEW => Came::Code(code, given),
                _ => Came::Failed,
            }
        }
        (None, Some(e)) if e == "access_denied" => Came::Denied,
        (None, Some(_)) => Came::Failed,
        _ => Came::Foreign,
    }
}

/// What is kept of an account at OpenAI, encrypted for the user of this computer. It cannot be printed, so it cannot end up in a
/// log either.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Held {
    /// How OpenAI tells this computer from others: a number that says nothing.
    pub host: String,
    pub client: String,
    /// Whose it is.
    pub sub: String,
    pub access: String,
    pub refresh: String,
    /// Until when `access` is good.
    pub until: i64,
}
impl Held {
    pub fn signed_in(&self) -> bool {
        !self.refresh.is_empty()
    }
    /// What stays after somebody has signed out: only what makes this the same program the next time.
    pub fn signed_out(&self) -> Held {
        Held { host: self.host.clone(), client: self.client.clone(), ..Default::default() }
    }
    /// It is good for a little longer than a question takes to get there.
    pub fn fresh(&self, now: i64) -> bool {
        !self.access.is_empty() && self.until > now + 60
    }
}
/// `urn:uuid:…` out of 16 bytes nobody can guess.
pub fn host_id(mut b: [u8; 16]) -> String {
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!("urn:uuid:{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

pub fn exchange(client: &str, port: u16, code: &str, verifier: &str) -> String {
    format!(
        "grant_type=authorization_code&client_id={}&code={}&code_verifier={}&redirect_uri={}&resource={}",
        encode(client),
        encode(code),
        encode(verifier),
        encode(&Gate::ChatGpt.redirect(port)),
        encode(RESOURCE)
    )
}
pub fn refresh(h: &Held) -> String {
    format!("grant_type=refresh_token&client_id={}&refresh_token={}&resource={}", encode(&h.client), encode(&h.refresh), encode(RESOURCE))
}
pub fn revoke(h: &Held) -> String {
    format!("token={}&token_type_hint=refresh_token&client_id={}", encode(&h.refresh), encode(&h.client))
}

/// What OpenAI hands out.
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    pub id: String,
    pub lasts: i64,
    /// Their plan may be used from here.
    pub direct: bool,
}
pub fn tokens(body: &[u8]) -> Option<Tokens> {
    let v: Value = serde_json::from_slice(body).ok()?;
    // It goes into a header, so nothing in it may end one.
    let text = |k: &str| v[k].as_str().filter(|s| s.len() < 32 << 10 && s.bytes().all(|b| b.is_ascii_graphic())).unwrap_or("").to_string();
    let access = text("access_token");
    (!access.is_empty()).then(|| Tokens {
        access,
        refresh: text("refresh_token"),
        id: text("id_token"),
        lasts: v["expires_in"].as_i64().unwrap_or(0).clamp(0, 30 * 86400),
        direct: v["scope"].as_str().is_none_or(|s| s.split_whitespace().any(|s| s == DIRECT)),
    })
}
/// What it means that there are no new ones.
pub fn refused(status: u32, body: &[u8]) -> Trouble {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let code = v["error"].as_str().or(v["error"]["code"].as_str()).unwrap_or("");
    const DEAD: [&str; 7] = ["invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused", "invalid_client"];
    match status {
        _ if DEAD.contains(&code) => Trouble::SignIn,
        429 | 500.. => Trouble::Busy,
        401 => Trouble::SignIn,
        _ => Trouble::Odd,
    }
}

/// Who somebody is, as OpenAI has signed it. That still has to be checked against its key with the name `key`.
#[derive(Debug, PartialEq)]
pub struct Signed {
    pub key: String,
    pub said: String,
    pub signature: Vec<u8>,
    pub sub: String,
}
/// `None`: it is for somebody else, from somebody else, too old, or no answer to what we asked.
pub fn signed(jwt: &str, client: &str, nonce: &str, now: i64) -> Option<Signed> {
    let (said, signature) = jwt.rsplit_once('.')?;
    let (head, body) = said.split_once('.')?;
    let read = |s: &str| serde_json::from_slice::<Value>(&unbase64url(s)?).ok();
    let (head, body) = (read(head)?, read(body)?);
    let ours = match &body["aud"] {
        Value::String(s) => s == client,
        Value::Array(a) => a.iter().any(|s| s == client) && (a.len() == 1 || body["azp"] == client),
        _ => false,
    };
    let right = head["alg"] == "RS256" && body["iss"] == OPENAI && ours && !nonce.is_empty() && body["nonce"] == nonce && body["exp"].as_i64()? > now - 60;
    let sub = body["sub"].as_str().filter(|s| !s.is_empty())?;
    right.then_some(Signed { key: head["kid"].as_str()?.into(), said: said.into(), signature: unbase64url(signature)?, sub: sub.into() })
}
/// One of the public keys of OpenAI: its modulus and its exponent.
pub fn public(list: &[u8], name: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    let v: Value = serde_json::from_slice(list).ok()?;
    let k = v["keys"].as_array()?.iter().find(|k| k["kid"] == name && k["kty"] == "RSA")?;
    let part = |p: &str| unbase64url(k[p].as_str()?);
    let (n, e) = (part("n")?, part("e")?);
    ((256..=1024).contains(&n.len()) && (1..=8).contains(&e.len())).then_some((n, e))
}
fn unbase64url(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut n, mut bits) = (0u32, 0);
    for b in s.trim_end_matches('=').bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        n = n << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// What turns a code of OpenRouter into a key.
pub fn router_exchange(code: &str, verifier: &str) -> Vec<u8> {
    json!({"code": code, "code_verifier": verifier, "code_challenge_method": "S256"}).to_string().into_bytes()
}
pub fn router_key(body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    v["key"].as_str().filter(|k| crate::chat::sound(k)).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secrets() -> Secrets {
        Secrets::new(&std::array::from_fn(|i| i as u8))
    }
    fn get(target: &str, host: &str, more: &str) -> String {
        format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n{more}\r\n")
    }

    #[test]
    fn the_page_to_sign_in() {
        let s = secrets();
        let mut held = Held { host: "urn:uuid:1".into(), ..Default::default() };
        let p = page(Gate::ChatGpt, OPENAI, &held, 5000, &s, &[1; 32]);
        for part in [
            "https://auth.openai.com/api/accounts/authorize?client_id=dynamic_agent_client&agent_name_hint=ButterSmooth&",
            "ext_agent_host_id=urn%3Auuid%3A1&",
            "redirect_uri=http%3A%2F%2F127.0.0.1%3A5000%2Fchatgpt&",
            "chatgpt.tokens.use.direct",
            "resource=https%3A%2F%2Fapi.openai.com%2Fv1&",
            &format!("state={}&nonce={}&", s.state, s.nonce),
        ] {
            assert!(p.contains(part), "{part} in {p}");
        }
        assert!(!p.contains(&s.verifier) && s.verifier.len() == 64);
        held.client = "oaiapp_1".into();
        let p = page(Gate::ChatGpt, OPENAI, &held, 5000, &s, &[1; 32]);
        assert!(p.contains("client_id=oaiapp_1&") && !p.contains("agent_name_hint"));
        let p = page(Gate::Router, ROUTER, &held, 5000, &s, &[1; 32]);
        assert!(p.starts_with("https://openrouter.ai/auth?callback_url=http%3A%2F%2Flocalhost%3A5000%2Fcallback&code_challenge=") && p.contains(&s.state) && !p.contains(&s.verifier));
    }
    #[test]
    fn who_comes_back() {
        let of = |g, t: &str, client: &str| came(g, &get(t, if g == Gate::Router { "localhost:7" } else { "127.0.0.1:7" }, ""), 7, "S", client);
        let c = Gate::ChatGpt;
        assert_eq!(of(c, "/chatgpt?code=C%2F1&state=S&client_id=oaiapp_1&iss=https%3A%2F%2Fauth.openai.com", ""), Came::Code("C/1".into(), "oaiapp_1".into()));
        assert_eq!(of(c, "/chatgpt?code=C&state=S", "oaiapp_1"), Came::Code("C".into(), "oaiapp_1".into()));
        assert_eq!(of(c, "/chatgpt?code=C&state=S&client_id=oaiapp_2", "oaiapp_1"), Came::Failed);
        assert_eq!(of(c, "/chatgpt?code=C&state=S", ""), Came::Failed);
        assert_eq!(of(c, "/chatgpt?code=C&state=S&client_id=a%0D%0Ab", ""), Came::Failed);
        assert_eq!(of(c, "/chatgpt?error=access_denied&state=S", ""), Came::Denied);
        assert_eq!(of(c, "/chatgpt?error=server_error&state=S", ""), Came::Failed);
        for t in [
            "/chatgpt?code=C&state=T&client_id=a",
            "/chatgpt?code=C&client_id=a",
            "/chatgpt?error=access_denied",
            "/chatgpt?code=C&state=S&state=S&client_id=a",
            "/chatgpt?code=C&state=S&client_id=a&iss=https%3A%2F%2Fevil.example",
            "/callback?code=C&state=S&client_id=a",
            "/favicon.ico",
            "/chatgpt?state=S",
        ] {
            assert_eq!(of(c, t, ""), Came::Foreign, "{t}");
        }
        let r = Gate::Router;
        assert_eq!(of(r, "/callback?code=C&state=S", ""), Came::Code("C".into(), String::new()));
        assert_eq!(of(r, "/callback?code=C", ""), Came::Foreign);
        assert_eq!(of(r, "/callback?error=access_denied", ""), Came::Denied);
        assert_eq!(of(r, "/callback?error=access_denied&state=T", ""), Came::Foreign);
        // From a page elsewhere: under another name, or as a picture nobody sees.
        let t = "/chatgpt?code=C&state=S&client_id=a";
        assert_eq!(came(c, &get(t, "evil.example:7", ""), 7, "S", ""), Came::Foreign);
        assert_eq!(came(r, &get("/callback?error=access_denied", "localhost:7", "Sec-Fetch-Mode: no-cors\r\n"), 7, "S", ""), Came::Foreign);
        assert!(matches!(came(c, &get(t, "127.0.0.1:7", "Sec-Fetch-Mode: navigate\r\n"), 7, "S", ""), Came::Code(..)));
        assert_eq!(came(c, &get(t, "127.0.0.1:7", "").replace("GET", "POST"), 7, "S", ""), Came::Foreign);
    }
    #[test]
    fn what_is_handed_out() {
        let t = tokens(br#"{"access_token":"A","refresh_token":"R","id_token":"I","expires_in":3600,"scope":"openid chatgpt.tokens.use.direct"}"#).unwrap();
        assert_eq!((t.access.as_str(), t.refresh.as_str(), t.lasts, t.direct), ("A", "R", 3600, true));
        assert!(!tokens(br#"{"access_token":"A","scope":"openid"}"#).unwrap().direct);
        assert!(tokens(br#"{"access_token":"A\r\nX: y"}"#).is_none() && tokens(b"junk").is_none());
        assert_eq!(refused(400, br#"{"error":"invalid_grant"}"#), Trouble::SignIn);
        assert_eq!(refused(401, br#"{"error":{"code":"refresh_token_reused"}}"#), Trouble::SignIn);
        assert_eq!((refused(503, b""), refused(400, b"x")), (Trouble::Busy, Trouble::Odd));
        let h = Held { host: "h".into(), client: "c".into(), sub: "s".into(), access: "a".into(), refresh: "r".into(), until: 100 };
        assert!(h.signed_in() && h.fresh(39) && !h.fresh(40));
        let o = h.signed_out();
        assert!(!o.signed_in() && o.client == "c" && o.host == "h" && o.sub.is_empty() && o.access.is_empty());
        assert_eq!(host_id([0xff; 16]), "urn:uuid:ffffffff-ffff-4fff-bfff-ffffffffffff");
        assert_eq!(router_key(br#"{"key":"sk-or-v1-0123456789abcdef"}"#).as_deref(), Some("sk-or-v1-0123456789abcdef"));
        assert!(router_key(br#"{"key":"a\nb"}"#).is_none());
    }
    #[test]
    fn who_somebody_is() {
        let jwt = |head: Value, body: Value| format!("{}.{}.{}", base64url(head.to_string().as_bytes()), base64url(body.to_string().as_bytes()), base64url(&[7; 5]));
        let head = json!({"alg": "RS256", "kid": "k"});
        let body = json!({"iss": OPENAI, "aud": "c", "exp": 1000, "nonce": "n", "sub": "u"});
        let s = signed(&jwt(head.clone(), body.clone()), "c", "n", 900).unwrap();
        assert_eq!((s.key.as_str(), s.sub.as_str(), s.signature), ("k", "u", vec![7; 5]));
        for (k, v) in [("iss", json!("https://evil.example")), ("aud", json!("d")), ("aud", json!(["c", "d"])), ("exp", json!(10)), ("nonce", json!("m")), ("sub", json!(""))] {
            let mut b = body.clone();
            b[k] = v;
            assert_eq!(signed(&jwt(head.clone(), b), "c", "n", 900), None, "{k}");
        }
        assert_eq!(signed(&jwt(json!({"alg": "none", "kid": "k"}), body), "c", "n", 900), None);
        assert_eq!((signed("a.b", "c", "n", 0), signed("", "c", "n", 0)), (None, None));
        for n in 0..70 {
            let b: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
            assert_eq!(unbase64url(&base64url(&b)), Some(b));
        }
        let list = json!({"keys": [{"kid": "k", "kty": "RSA", "n": base64url(&[1; 256]), "e": "AQAB"}, {"kid": "s", "kty": "RSA", "n": "AQAB", "e": "AQAB"}]}).to_string();
        assert_eq!(public(list.as_bytes(), "k"), Some((vec![1; 256], vec![1, 0, 1])));
        assert_eq!((public(list.as_bytes(), "s"), public(list.as_bytes(), "x")), (None, None));
    }
}
