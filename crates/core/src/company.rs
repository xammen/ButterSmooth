// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Who else is in the voice channel, as Discord itself tells over its pipe on this computer. This is what travels over that pipe,
//! what is made of it, and how somebody connects an app of their own to it step by step.
//!
//! One thing can be set in it: the microphone and the output, and only when somebody chooses one. Discord lets one program at a time
//! change its voice settings, locks them for all others while it is there, and puts them back when it goes. So a choice is held for
//! as long as the call lasts (`Held`), and nothing else is ever set: a microphone could open by itself.
//!
//! Of the people there is nothing to be printed: their names cannot end up in a log.
use crate::search::encode;
use crate::spotify::base64url;
use crate::voice::Voice;
use serde_json::{json, Value};
use std::fmt;

/// Where somebody makes an app of their own.
pub const PORTAL: &str = "https://discord.com/developers/applications";
/// Nobody is sent there: Discord answers over the pipe. But it has to be written in the app, and said again with the code.
pub const REDIRECT: &str = "http://127.0.0.1/callback";
pub const TOKEN: &str = "https://discord.com/api/oauth2/token";
const CHOOSES: &str = "rpc.voice.write";
/// What is asked for: to read the voice settings and hear of the voice channel, and to choose the devices. Should that not do for
/// the list of people, because Discord does not write down which of its commands needs what, everything the pipe can do is asked
/// for instead. And should Discord not let the app choose, reading alone is still worth it.
pub const NARROW: &[&str] = &["rpc.voice.read", CHOOSES];
pub const BROAD: &[&str] = &["rpc", "rpc.voice.read", CHOOSES];
pub const READING: &[&str] = &["rpc.voice.read"];
/// Is it enough to choose the devices?
fn chooses<'a>(mut scopes: impl Iterator<Item = &'a str>) -> bool {
    scopes.any(|s| s == CHOOSES || s == "rpc")
}

// What travels: a number for the sort of message, its length, and the message.

pub const HELLO: u32 = 0;
pub const TALK: u32 = 1;
pub const CLOSE: u32 = 2;
pub const PING: u32 = 3;
pub const PONG: u32 = 4;
/// A channel with its last messages is far below this.
const LONGEST: usize = 4 << 20;

pub fn frame(op: u32, body: &[u8]) -> Vec<u8> {
    [&op.to_le_bytes()[..], &(body.len() as u32).to_le_bytes(), body].concat()
}
/// Puts together what comes in pieces.
#[derive(Default)]
pub struct Frames(Vec<u8>);
impl Frames {
    pub fn push(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
    /// The next whole message. `Err`: this is no Discord, or we have lost the thread.
    #[allow(clippy::result_unit_err)]
    pub fn take(&mut self) -> Result<Option<(u32, Vec<u8>)>, ()> {
        let Some(head) = self.0.first_chunk::<8>() else { return Ok(None) };
        let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        let (op, n) = (word(0), word(4) as usize);
        if op > PONG || n > LONGEST {
            return Err(());
        }
        if self.0.len() < 8 + n {
            return Ok(None);
        }
        let rest = self.0.split_off(8 + n);
        let mut all = std::mem::replace(&mut self.0, rest);
        Ok(Some((op, all.split_off(8))))
    }
}

// What we say.

pub fn hello(client: &str) -> Vec<u8> {
    frame(HELLO, json!({ "v": 1, "client_id": client }).to_string().as_bytes())
}
fn command(n: u64, cmd: &str, args: Value) -> Vec<u8> {
    frame(TALK, json!({ "cmd": cmd, "args": args, "nonce": n.to_string() }).to_string().as_bytes())
}
/// Something to ask Discord. Each gets an answer with its number.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ask<'a> {
    /// Discord shows its owner a window. `challenge` is the SHA-256 of the verifier.
    Allow {
        client: &'a str,
        scopes: &'a [&'a str],
        challenge: &'a [u8],
        state: &'a str,
    },
    /// With the key that was given for it.
    SignIn(&'a str),
    /// The voice channel its owner is in, with everybody in it.
    Channel,
    Voice,
    /// Take this microphone (`true`) or output. Nothing else is touched, not even how loud it is.
    Take(bool, &'a str),
    /// Hear of something, or no longer. In a channel or everywhere.
    Hear(&'static str, Option<&'a str>, bool),
}
impl Ask<'_> {
    pub fn frame(&self, n: u64) -> Vec<u8> {
        match self {
            Ask::Allow { client, scopes, challenge, state } => {
                command(n, "AUTHORIZE", json!({ "client_id": client, "scopes": scopes, "code_challenge": base64url(challenge), "code_challenge_method": "S256", "state": state }))
            }
            Ask::SignIn(key) => command(n, "AUTHENTICATE", json!({ "access_token": key })),
            Ask::Channel => command(n, "GET_SELECTED_VOICE_CHANNEL", json!({})),
            Ask::Voice => command(n, "GET_VOICE_SETTINGS", json!({})),
            Ask::Take(mic, id) => command(n, "SET_VOICE_SETTINGS", json!({ (END[!mic as usize]): { "device_id": id } })),
            Ask::Hear(what, of, on) => {
                let args = of.map_or(json!({}), |c| json!({ "channel_id": c }));
                let cmd = if *on { "SUBSCRIBE" } else { "UNSUBSCRIBE" };
                frame(TALK, json!({ "cmd": cmd, "evt": what, "args": args, "nonce": n.to_string() }).to_string().as_bytes())
            }
        }
    }
}
/// What Discord calls the two ends of a call.
const END: [&str; 2] = ["input", "output"];
/// Its owner goes to another channel; the microphone or the sound is turned off or on, or goes to another device.
pub const ALWAYS: [&str; 2] = ["VOICE_CHANNEL_SELECT", "VOICE_SETTINGS_UPDATE"];
/// Somebody comes, changes or goes.
pub const PEOPLE: [&str; 3] = ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE"];
/// Many times a second. Only heard while somebody can see it.
pub const SPEECH: [&str; 2] = ["SPEAKING_START", "SPEAKING_STOP"];

// The keys. With the number of the app alone, for a secret in a program is none.

pub fn exchange(client: &str, code: &str, verifier: &str) -> String {
    format!("grant_type=authorization_code&client_id={}&redirect_uri={}&code={}&code_verifier={}", encode(client), encode(REDIRECT), encode(code), encode(verifier))
}
pub fn refresh(client: &str, key: &str) -> String {
    format!("grant_type=refresh_token&client_id={}&refresh_token={}", encode(client), encode(key))
}
/// Takes back all that was allowed.
pub fn revoke(client: &str, key: &str) -> String {
    format!("client_id={}&token_type_hint=refresh_token&token={}", encode(client), encode(key))
}
/// There is no way to print them.
pub struct Tokens {
    pub access: String,
    /// How many seconds it is good for.
    pub lasts: u64,
    pub refresh: String,
    /// They are good for choosing the devices.
    pub chooses: bool,
}
pub fn tokens(body: &[u8]) -> Option<Tokens> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let key = |name: &str| v[name].as_str().filter(|s| (1..=2048).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())).map(String::from);
    if !v["token_type"].as_str()?.eq_ignore_ascii_case("bearer") {
        return None;
    }
    Some(Tokens {
        access: key("access_token")?,
        lasts: v["expires_in"].as_u64().unwrap_or(3600).clamp(60, 30 * 86_400),
        refresh: key("refresh_token")?,
        chooses: chooses(v["scope"].as_str().unwrap_or("").split(' ')),
    })
}
/// What it means when there are none. `again`: they were to be renewed.
pub fn no_tokens(status: u32, body: &[u8], again: bool) -> Trouble {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let says = |s: &str| v["error_description"].as_str().is_some_and(|d| d.contains(s));
    match (status, v["error"].as_str()) {
        (429 | 500.., _) => Trouble::Discord,
        // A code may be turned into keys by anybody who has its verifier, but only a public app may renew them.
        (_, Some("invalid_client" | "unauthorized_client")) => Trouble::Public,
        _ if says("redirect_uri") => Trouble::Redirect,
        (_, Some("invalid_grant")) if again => Trouble::Expired,
        (_, Some("invalid_grant")) => Trouble::Redirect,
        _ => Trouble::Discord,
    }
}

// What Discord says.

#[derive(Clone, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    pub name: String,
    /// Where their picture is.
    pub picture: String,
    pub muted: bool,
    pub deafened: bool,
}
impl fmt::Debug for Person {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("somebody")
    }
}
impl Person {
    fn read(v: &Value) -> Option<Person> {
        let (u, s) = (&v["user"], &v["voice_state"]);
        let id = number(&u["id"])?;
        let name = ["nick", "global_name", "username"].into_iter().zip([v, u, u]).find_map(|(k, v)| v[k].as_str().map(tidy).filter(|n| !n.is_empty()));
        let on = |k: &str| s[k].as_bool().unwrap_or(false);
        Some(Person {
            name: name.unwrap_or_else(|| "?".into()),
            picture: picture(&id, u["avatar"].as_str(), u["discriminator"].as_str()),
            muted: on("mute") || on("self_mute") || on("suppress"),
            deafened: on("deaf") || on("self_deaf"),
            id,
        })
    }
    /// What stands for them until their picture is there.
    pub fn letter(&self) -> String {
        self.name.chars().find(|c| c.is_alphanumeric()).or(self.name.chars().next()).map_or("?".into(), |c| c.to_uppercase().collect())
    }
}
fn number(v: &Value) -> Option<String> {
    v.as_str().filter(|s| (1..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())).map(String::from)
}
const PICTURES: &str = "https://cdn.discordapp.com/";
/// Their own, or the one Discord gives to those who have none.
fn picture(id: &str, avatar: Option<&str>, old: Option<&str>) -> String {
    match avatar.filter(|a| !a.is_empty() && a.len() <= 64 && a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
        Some(a) => format!("{PICTURES}avatars/{id}/{a}.png?size=64"),
        None => {
            let which = match old.and_then(|d| d.parse::<u64>().ok()).filter(|d| *d > 0) {
                Some(d) => d % 5,
                None => (id.parse::<u64>().unwrap_or(0) >> 22) % 6,
            };
            format!("{PICTURES}embed/avatars/{which}.png")
        }
    }
}
/// Is this one of them?
pub fn is_picture(url: &str) -> bool {
    url.strip_prefix(PICTURES)
        .is_some_and(|p| (p.starts_with("avatars/") || p.starts_with("embed/avatars/")) && !p.contains("..") && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_.?=".contains(&b)))
}
/// Names are written by strangers. They are one line, turn nothing around them, and do not reach into the lines above and below.
fn tidy(s: &str) -> String {
    let turns = |c: char| matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    let (mut out, mut marks, mut n) = (String::new(), 0, 0);
    for c in s.chars().filter(|c| !turns(*c)) {
        let c = if c.is_whitespace() || c.is_control() { ' ' } else { c };
        marks = if matches!(c, '\u{300}'..='\u{36f}' | '\u{489}' | '\u{1ab0}'..='\u{1aff}' | '\u{20d0}'..='\u{20ff}') { marks + 1 } else { 0 };
        if marks > 2 || c == ' ' && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        n += 1;
        if n > 80 {
            break;
        }
        out.push(c);
    }
    let seen = |c: char| !matches!(c, ' ' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{3164}' | '\u{ad}' | '\u{fe0f}');
    out.trim_end_matches(|c| !seen(c)).to_string()
}

/// The channel its owner is in, and everybody in it, the owner too. Whoever comes stands at the end, and nobody changes places.
#[derive(Clone, PartialEq, Eq)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub people: Vec<Person>,
}
impl fmt::Debug for Room {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "a room with {}", self.people.len())
    }
}
impl Room {
    /// The answer to `Ask::Channel`. `None`: in no channel.
    pub fn read(v: &Value) -> Option<Room> {
        let mut r = Room { id: number(&v["id"])?, name: tidy(v["name"].as_str().unwrap_or("")), people: vec![] };
        for p in v["voice_states"].as_array().into_iter().flatten().filter_map(Person::read) {
            r.here(p);
        }
        Some(r)
    }
    fn here(&mut self, p: Person) {
        match self.people.iter_mut().find(|o| o.id == p.id) {
            Some(o) => *o = p,
            None => self.people.push(p),
        }
    }
    /// Something has happened in it.
    pub fn hear(&mut self, n: &News) {
        match n {
            News::Here(p) => self.here(p.clone()),
            News::Left(id) => self.people.retain(|p| p.id != *id),
            _ => {}
        }
    }
    /// Those besides `me`, in their order.
    pub fn others<'a>(&'a self, me: Option<&'a str>) -> impl Iterator<Item = &'a Person> {
        self.people.iter().filter(move |p| Some(p.id.as_str()) != me)
    }
}

/// One end of the call as Discord has it: the devices it offers, by number and name, and the number of the one it is set to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct End {
    pub devices: Vec<(String, String)>,
    pub chosen: String,
}
/// Into what is spoken, and on what is listened.
pub type Sound = [End; 2];
/// The one that is whatever Windows has for calls.
pub const DEFAULT: &str = "default";
/// Nobody has more of them.
const DEVICES: usize = 64;

/// What was said about the devices, however strange. `None`: nothing was.
pub fn sound(v: &Value) -> Option<Sound> {
    let id = |v: &Value| v.as_str().filter(|s| (1..=512).contains(&s.len()) && !s.chars().any(char::is_control)).map(String::from);
    let end = |v: &Value| {
        let mut e = End { devices: vec![], chosen: id(&v["device_id"])? };
        for d in v["available_devices"].as_array()?.iter().take(DEVICES) {
            let Some(id) = id(&d["id"]) else { continue };
            let name = model(&tidy(d["name"].as_str().unwrap_or(""))).to_string();
            if !name.is_empty() && e.devices.iter().all(|o| o.0 != id) {
                e.devices.push((id, name));
            }
        }
        Some(e)
    };
    Some([end(&v[END[0]])?, end(&v[END[1]])?])
}
/// Without the numbers some programs write behind a name: “Yeti (046d:0ab7)”.
fn model(name: &str) -> &str {
    let numbers = |s: &str| s.len() == 9 && s.bytes().enumerate().all(|(i, b)| if i == 4 { b == b':' } else { b.is_ascii_hexdigit() });
    name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).filter(|(n, last)| numbers(last) && !n.is_empty()).map_or(name, |(n, _)| n)
}

/// What was chosen here for this call. Discord goes back to its own devices when the line to it is cut, so it is set again when
/// there is a new one, also after the bar itself was started again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub devices: [Option<String>; 2],
    /// The microphone was off. Should Discord have opened it, somebody has to be told.
    pub muted: bool,
}
impl Held {
    pub fn any(&self) -> bool {
        self.devices.iter().any(Option::is_some)
    }
    /// To be written down for as long as the call lasts. `left`: the bar ends in the middle of it. Times are seconds since 1970.
    pub fn write(&self, client: &str, now: i64, left: bool) -> String {
        json!({ "client": client, "at": now, "left": left, "devices": self.devices, "muted": self.muted }).to_string()
    }
    /// What was written down, for a bar that finds itself in a call when it begins, and whether it may be set again. When a call
    /// began does not tell which one it is: with another device the microphone is opened anew. So it is set again only by a bar
    /// that was hardly away. After anything else somebody is told that Discord has its own devices.
    pub fn read(text: &str, client: &str, now: i64) -> Option<(Held, bool)> {
        let v: Value = serde_json::from_str(text).ok()?;
        let of = |i: usize| v["devices"][i].as_str().filter(|s| (1..=512).contains(&s.len())).map(String::from);
        let h = Held { devices: [of(0), of(1)], muted: v["muted"].as_bool()? };
        let away = now - v["at"].as_i64()?;
        (v["client"] == client && h.any() && (0..=OLD).contains(&away)).then_some((h, v["left"] == true && away <= AWAY))
    }
}
/// A restart takes a few seconds, an update a little longer.
const AWAY: i64 = 120;
/// Nobody is in the same call after that.
const OLD: i64 = 12 * 3600;

#[derive(Clone, PartialEq, Eq)]
pub enum News {
    /// Its owner is in this channel now, or in none.
    Moved(Option<String>),
    Here(Person),
    Left(String),
    /// Somebody begins to speak or stops.
    Speaks(String, bool),
    /// Of the switches and of the devices, whichever was said.
    Voice(Option<Voice>, Option<Sound>),
}
pub enum Said {
    /// It knows our app, and this is who sits at it.
    Ready(Option<String>),
    /// The answer to what had this number.
    Answer(u64, Value),
    /// The same if it did not work.
    Refused(u64, Trouble),
    News(News),
    Other,
}
/// Whether the key is good for choosing the devices, as Discord says when we sign in.
pub fn may_choose(v: &Value) -> Option<bool> {
    let all = v["scopes"].as_array().filter(|a| !a.is_empty())?;
    Some(chooses(all.iter().filter_map(Value::as_str)))
}
pub fn voice(v: &Value) -> Option<Voice> {
    let deafened = v["deaf"].as_bool()?;
    // Without sound nobody is heard either.
    Some(Voice { muted: v["mute"].as_bool()? || deafened, deafened })
}
pub fn read(body: &[u8]) -> Said {
    let Ok(mut v) = serde_json::from_slice::<Value>(body) else { return Said::Other };
    let n = v["nonce"].as_str().and_then(|n| n.parse::<u64>().ok());
    let evt = v["evt"].as_str().unwrap_or("").to_string();
    let data = v.get_mut("data").map(Value::take).unwrap_or_default();
    if let Some(n) = n {
        return if evt == "ERROR" { Said::Refused(n, refused(&data)) } else { Said::Answer(n, data) };
    }
    let who = |v: &Value| number(&v["user"]["id"]);
    let news = match evt.as_str() {
        "READY" => return Said::Ready(who(&data)),
        "VOICE_CHANNEL_SELECT" => Some(News::Moved(number(&data["channel_id"]))),
        "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE" => Person::read(&data).map(News::Here),
        "VOICE_STATE_DELETE" => who(&data).map(News::Left),
        "SPEAKING_START" | "SPEAKING_STOP" => number(&data["user_id"]).map(|id| News::Speaks(id, evt == "SPEAKING_START")),
        "VOICE_SETTINGS_UPDATE" => Some(News::Voice(voice(&data), sound(&data))),
        _ => None,
    };
    news.map_or(Said::Other, Said::News)
}
/// What it means when Discord does not do as asked, and when it hangs up. The words are for people and may change; they only
/// tell apart what has the same number.
fn refused(v: &Value) -> Trouble {
    let says = v["message"].as_str().unwrap_or("").to_ascii_lowercase();
    match v["code"].as_i64().unwrap_or(0) {
        4007 => Trouble::Client,
        4009 => Trouble::Expired,
        4006 => Trouble::NotEnough,
        _ if says.contains("scope") => Trouble::Tester,
        _ if says.contains("redirect") => Trouble::Redirect,
        // Closed, or answered with no.
        5000 if says.contains("denied") || says.contains("cancel") || says.contains("closed") => Trouble::Denied,
        5000 => Trouble::Tester,
        _ => Trouble::Discord,
    }
}
pub fn hung_up(body: &[u8]) -> Trouble {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    match v["code"].as_i64() {
        Some(4000) => Trouble::Client,
        Some(4003) => Trouble::Expired,
        _ => Trouble::Discord,
    }
}

// Connecting.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Create,
    /// The two things to set in it.
    Set,
    ClientId,
    Allow,
}
impl Step {
    pub const ALL: [Step; 4] = [Step::Create, Step::Set, Step::ClientId, Step::Allow];
}
/// 17 to 20 digits. Whatever stands around them when it was copied is taken off.
pub fn client_id(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(['"', '\'']);
    ((17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.into())
}

/// What stands in the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// What was pasted is no Client ID.
    NotAnId,
    /// Discord does not know it.
    Client,
    /// Discord does not run here, or only in the browser.
    NoDiscord,
    Denied,
    /// Nobody has answered.
    TimedOut,
    /// Discord lets only those use this who have made the app or were invited to test it. An app of a team has no such owner.
    Tester,
    /// It was allowed, but not all that is needed.
    NotEnough,
    /// It may read, but Discord does not let it choose the devices.
    NoChoice,
    /// The app is not switched to “Public Client”, so its keys would be over after a week.
    Public,
    Redirect,
    /// Somebody took it back, or nobody has used it for long.
    Expired,
    Offline,
    Discord,
    NotSaved,
}
impl Trouble {
    pub const ALL: [Trouble; 14] = [
        Self::NotAnId,
        Self::Client,
        Self::NoDiscord,
        Self::Denied,
        Self::TimedOut,
        Self::Tester,
        Self::NotEnough,
        Self::NoChoice,
        Self::Public,
        Self::Redirect,
        Self::Expired,
        Self::Offline,
        Self::Discord,
        Self::NotSaved,
    ];
    /// The step where it is put right.
    pub fn step(self) -> Step {
        match self {
            Self::NotAnId | Self::Client => Step::ClientId,
            Self::Public | Self::Redirect => Step::Set,
            Self::Tester => Step::Create,
            _ => Step::Allow,
        }
    }
    /// It passes by itself: what was allowed is still good.
    pub fn passes(self) -> bool {
        matches!(self, Self::NoDiscord | Self::TimedOut | Self::Offline | Self::Discord)
    }
}

/// Where somebody has got to. It outlasts the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guide {
    pub step: Step,
    pub opened: bool,
    /// Something wrong in the field of this step.
    pub trouble: Option<Trouble>,
    /// The value copied last, so that it can say so.
    pub copied: Option<&'static str>,
    /// It is connected and may only read. This one step lets it choose the devices, too.
    pub more: bool,
}
impl Guide {
    pub fn at(step: Step) -> Guide {
        Guide { step, opened: false, trouble: None, copied: None, more: false }
    }
    /// Counted from one.
    pub fn place(&self) -> usize {
        Step::ALL.iter().position(|s| *s == self.step).map_or(1, |i| i + 1)
    }
    pub fn back(&self) -> Option<Step> {
        self.place().checked_sub(2).map(|i| Step::ALL[i])
    }
    pub fn next(&self) -> Option<Step> {
        Step::ALL.get(self.place()).copied()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Out,
    /// Discord shows its window.
    Waiting,
    On,
    Stopped(Trouble),
}

/// May it choose the devices?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Right {
    /// Discord has not said so yet.
    #[default]
    Unknown,
    /// Nobody has been asked for it.
    Missing,
    /// Discord did not want to.
    Refused,
    Given,
}

/// All the shell knows of it.
#[derive(Clone, Debug, Default)]
pub struct Company {
    pub link: Link,
    pub guide: Option<Guide>,
    pub me: Option<String>,
    pub room: Option<Room>,
    /// Who speaks right now, by number.
    pub speaking: Vec<String>,
    /// The switches, which Discord tells of here even while it is minimised.
    pub voice: Option<Voice>,
    pub right: Right,
    /// The devices as Discord has them, while they can be chosen.
    pub sound: Option<Sound>,
    /// What was chosen last at this end has not worked.
    pub missed: Option<usize>,
}
impl Company {
    /// What was seen last says nothing any more.
    pub fn forget(&mut self) {
        (self.me, self.room, self.voice, self.sound, self.missed) = Default::default();
        self.speaking.clear();
    }
    pub fn others(&self) -> Vec<&Person> {
        self.room.iter().flat_map(|r| r.others(self.me.as_deref())).collect()
    }
    pub fn speaks(&self, p: &Person) -> bool {
        !p.muted && !p.deafened && self.speaking.contains(&p.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(id: &str, nick: &str, muted: bool) -> Value {
        json!({ "voice_state": { "mute": false, "deaf": false, "self_mute": muted, "self_deaf": false, "suppress": false },
            "user": { "id": id, "username": "user", "discriminator": "0", "avatar": null, "bot": false }, "nick": nick, "volume": 100, "mute": false })
    }
    fn event(evt: &str, data: Value) -> Vec<u8> {
        json!({ "cmd": "DISPATCH", "evt": evt, "data": data, "nonce": null }).to_string().into_bytes()
    }
    fn news(evt: &str, data: Value) -> News {
        match read(&event(evt, data)) {
            Said::News(n) => n,
            _ => panic!("{evt} is news"),
        }
    }

    #[test]
    fn messages_come_in_pieces() {
        let all = [frame(TALK, b"one"), frame(PING, b""), frame(CLOSE, "zwei €".as_bytes())].concat();
        for piece in 1..all.len() {
            let (mut f, mut got) = (Frames::default(), vec![]);
            for b in all.chunks(piece) {
                f.push(b);
                while let Some(m) = f.take().unwrap() {
                    got.push(m);
                }
            }
            assert_eq!(got, [(TALK, b"one".to_vec()), (PING, vec![]), (CLOSE, "zwei €".as_bytes().to_vec())]);
        }
        // Something else sits at the other end.
        for bad in [&b"HTTP/1.1 400 Bad"[..], &[1, 0, 0, 0, 255, 255, 255, 255]] {
            let mut f = Frames::default();
            f.push(bad);
            assert!(f.take().is_err());
        }
    }

    #[test]
    fn asks_as_it_is_written_down() {
        let said = |a: Ask| -> Value { serde_json::from_slice(&a.frame(7)[8..]).unwrap() };
        let v = said(Ask::Allow { client: "1", scopes: NARROW, challenge: &[1, 2, 3], state: "s" });
        assert_eq!((v["cmd"].as_str(), v["args"]["scopes"][0].as_str(), v["args"]["code_challenge"].as_str()), (Some("AUTHORIZE"), Some("rpc.voice.read"), Some("AQID")));
        // One field, and nothing beside it.
        assert_eq!(said(Ask::Take(true, "b"))["args"], json!({ "input": { "device_id": "b" } }));
        assert_eq!(said(Ask::Take(false, "default")), json!({ "cmd": "SET_VOICE_SETTINGS", "args": { "output": { "device_id": "default" } }, "nonce": "7" }));
        assert_eq!((v["args"]["code_challenge_method"].as_str(), v["nonce"].as_str()), (Some("S256"), Some("7")));
        let v = said(Ask::Hear(SPEECH[0], Some("5"), false));
        assert_eq!((v["cmd"].as_str(), v["evt"].as_str(), v["args"]["channel_id"].as_str()), (Some("UNSUBSCRIBE"), Some("SPEAKING_START"), Some("5")));
        assert_eq!(&hello("1")[..4], [0; 4]);
        let form = exchange("1", "c&d", "v");
        assert!(form.contains("code=c%26d") && form.contains("redirect_uri=http%3A%2F%2F127.0.0.1%2Fcallback") && !form.contains("secret"), "{form}");
    }

    #[test]
    fn people_come_change_and_go() {
        let mut r = Room::read(&json!({ "id": "9", "name": "Den", "type": 2, "voice_states": [state("1", "Ada", false), state("2", "Bo", true), state("1", "Ada", false)] })).unwrap();
        assert_eq!((r.people.len(), r.people[1].muted), (2, true));
        r.hear(&news("VOICE_STATE_CREATE", state("3", "Cy", false)));
        r.hear(&news("VOICE_STATE_UPDATE", state("1", "Ada", true)));
        assert_eq!(r.people.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Ada", "Bo", "Cy"], "nobody changes places");
        assert!(r.people[0].muted);
        assert_eq!(r.others(Some("2")).count(), 2);
        r.hear(&news("VOICE_STATE_DELETE", state("2", "Bo", true)));
        assert_eq!(r.people.len(), 2);
        assert!(news("VOICE_CHANNEL_SELECT", json!({ "channel_id": null, "guild_id": null })) == News::Moved(None));
        assert!(news("SPEAKING_START", json!({ "user_id": "1", "channel_id": "9" })) == News::Speaks("1".into(), true));
        assert!(news("VOICE_SETTINGS_UPDATE", json!({ "mute": false, "deaf": true })) == News::Voice(Some(Voice { muted: true, deafened: true }), None));
        assert!(Room::read(&Value::Null).is_none());
        // Whoever turns the microphone off does not speak any more, whatever came last.
        let mut c = Company { room: Some(r), speaking: vec!["1".into(), "3".into()], me: Some("3".into()), ..Default::default() };
        assert!(!c.speaks(&c.room.as_ref().unwrap().people[0]) && c.speaks(&c.room.as_ref().unwrap().people[1]));
        assert_eq!(c.others().len(), 1);
        c.forget();
        assert!(c.others().is_empty() && c.speaking.is_empty());
    }

    #[test]
    fn names_are_written_by_strangers() {
        let name = |n: &str| Person::read(&state("1", n, false)).unwrap().name;
        assert_eq!(name("  Ada\r\n\tLovelace  "), "Ada Lovelace");
        assert_eq!(name("\u{202e}evil\u{202c}"), "evil");
        assert_eq!(name("שלום"), "שלום");
        assert_eq!(name("👩\u{200d}🚀 Zoé"), "👩\u{200d}🚀 Zoé");
        assert_eq!(name(&format!("a{}b", "\u{301}".repeat(50))), "a\u{301}\u{301}b");
        assert_eq!(name(&"x".repeat(500)).len(), 80);
        // Nothing to be seen of it: the next best.
        for empty in ["", "   ", "\u{200b}\u{200b}", "\u{3164}"] {
            assert_eq!(name(empty), "user", "{empty:?}");
        }
        let p = |n: &str| Person::read(&state("1", n, false)).unwrap().letter();
        assert_eq!([p("ada"), p("★ émile"), p("ß"), p("🦊")], ["A", "É", "SS", "🦊"]);
        assert_eq!(format!("{:?}", Person::read(&state("1", "Ada", false))), "Some(somebody)");
    }

    #[test]
    fn pictures_come_from_discord_and_nowhere_else() {
        let of = |id: &str, a: Option<&str>, d: Option<&str>| picture(id, a, d);
        assert_eq!(of("190320984123768832", Some("a_b004"), None), "https://cdn.discordapp.com/avatars/190320984123768832/a_b004.png?size=64");
        assert_eq!(of("190320984123768832", None, Some("7479")), "https://cdn.discordapp.com/embed/avatars/4.png");
        assert!(of("190320984123768832", Some("../../x"), Some("0")).contains("/embed/avatars/"));
        for ok in [of("1", Some("ab"), None), of("1", None, None)] {
            assert!(is_picture(&ok), "{ok}");
        }
        for bad in
            ["https://evil.example/avatars/1/a.png", "https://cdn.discordapp.com/attachments/1/a.png", "https://cdn.discordapp.com/avatars/../a", "http://cdn.discordapp.com/avatars/1/a.png", ""]
        {
            assert!(!is_picture(bad), "{bad}");
        }
    }

    #[test]
    fn devices_are_read_as_they_come() {
        let end = |all: Value, id: Value| json!({ "device_id": id, "volume": 50.0, "available_devices": all });
        let good = end(json!([{ "id": "default", "name": "Default" }, { "id": "{a}", "name": "Yeti (046d:0ab7)" }]), json!("{a}"));
        // The switches are missing, as in Discord's own example of this news.
        let News::Voice(None, Some([mic, out])) = news("VOICE_SETTINGS_UPDATE", json!({ "input": good, "output": good })) else { panic!() };
        assert_eq!((mic.chosen.as_str(), mic.devices.len(), mic.devices[1].1.as_str()), ("{a}", 2, "Yeti"));
        assert_eq!(mic, out);
        // One twice, some that are none, a name that turns the line around, and far too many.
        let odd = json!([{ "id": "a", "name": "\u{202e}A\n" }, { "id": "a", "name": "B" }, { "id": 7, "name": "C" }, { "id": "", "name": "D" }, { "id": "e" }, "f", null]);
        let [odd, many] = sound(&json!({ "input": end(odd, json!("gone")), "output": end((0..500).map(|i| json!({ "id": i.to_string(), "name": "x".repeat(500) })).collect(), json!("1")) })).unwrap();
        assert_eq!(odd, End { devices: vec![("a".into(), "A".into())], chosen: "gone".into() });
        assert!(many.devices.len() == DEVICES && many.devices[0].1.len() == 80);
        for none in [json!(null), json!({ "input": good }), json!({ "input": good, "output": { "device_id": 1 } }), json!({ "input": [], "output": "x" })] {
            assert!(sound(&none).is_none(), "{none}");
        }
        for name in ["Yeti (Blue)", "HDMI (1:2)", "(046d:0ab7)"] {
            assert_eq!(model(name), name);
        }
    }

    #[test]
    fn what_was_chosen_is_kept_for_this_call() {
        let h = Held { devices: [Some("{a}".into()), None], muted: true };
        let text = h.write("1", 1000, true);
        assert_eq!(Held::read(&text, "1", 1005), Some((h.clone(), true)));
        assert_eq!(Held::read(&text, "1", 1000 + AWAY + 1), Some((h.clone(), false)), "it may be another call by now");
        assert_eq!(Held::read(&h.write("1", 1000, false), "1", 1005), Some((h, false)), "nobody knows how long it was away");
        assert_eq!([Held::read(&text, "2", 1005), Held::read(&text, "1", 1001 + OLD), Held::read(&text, "1", 999)], [None, None, None]);
        for bad in ["", "{}", "[]", &Held::default().write("1", 1000, true)] {
            assert_eq!(Held::read(bad, "1", 1000), None, "{bad}");
        }
    }

    #[test]
    fn a_no_is_understood() {
        let no = |code: i64, message: &str| match read(json!({ "cmd": "AUTHORIZE", "evt": "ERROR", "data": { "code": code, "message": message }, "nonce": "3" }).to_string().as_bytes()) {
            Said::Refused(3, t) => t,
            _ => panic!(),
        };
        assert_eq!(no(5000, "OAuth2 Error: access_denied: The resource owner or authorization server denied the request"), Trouble::Denied);
        assert_eq!(no(5000, "OAuth2 Error: invalid_scope: The requested scope is invalid"), Trouble::Tester);
        assert_eq!(no(4006, "Not authenticated or invalid scope"), Trouble::NotEnough);
        assert_eq!(no(4009, "Invalid token"), Trouble::Expired);
        assert_eq!(hung_up(br#"{"code":4000,"message":"Invalid Client ID"}"#), Trouble::Client);
        let t = |status, body: &str, again| no_tokens(status, body.as_bytes(), again);
        assert_eq!(t(401, r#"{"error":"invalid_client"}"#, true), Trouble::Public);
        assert_eq!(t(400, r#"{"error":"invalid_grant"}"#, true), Trouble::Expired);
        assert_eq!(t(400, r#"{"error":"invalid_request","error_description":"Invalid \"redirect_uri\" in request."}"#, false), Trouble::Redirect);
        assert_eq!(t(503, "", true), Trouble::Discord);
        assert!(tokens(br#"{"access_token":"a","token_type":"Bearer","expires_in":604800,"refresh_token":"r","scope":"rpc"}"#).is_some_and(|t| t.lasts == 604_800 && t.chooses));
        assert_eq!([json!(["rpc.voice.read"]), json!(["rpc.voice.read", "rpc.voice.write"]), json!([])].map(|s| may_choose(&json!({ "scopes": s }))), [Some(false), Some(true), None]);
        assert!(tokens(br#"{"access_token":"a\nb","token_type":"Bearer","refresh_token":"r"}"#).is_none());
    }

    #[test]
    fn the_guide_leads_on() {
        assert_eq!((Guide::at(Step::Create).back(), Guide::at(Step::Create).next()), (None, Some(Step::Set)));
        assert_eq!(Guide::at(Step::Allow).next(), None);
        assert_eq!(client_id(" 190320984123768832\r\n").as_deref(), Some("190320984123768832"));
        for bad in ["", "123", "19032098412376883x", "0123456789abcdef0123456789abcdef"] {
            assert_eq!(client_id(bad), None);
        }
    }
}
