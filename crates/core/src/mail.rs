// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What is said to a mail server, without a connection: which server an address belongs to, and the conversation itself.
//! The inbox is opened for reading only. Nothing in it can change before somebody has asked for that with a click.
use crate::letter::{self, Head, Letter};
use crate::{config::Mailbox, mime};
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

pub fn domain(address: &str) -> String {
    address.trim().rsplit_once('@').map_or("", |(_, domain)| domain).to_ascii_lowercase()
}

pub fn guess(address: &str) -> &'static str {
    match domain(address).as_str() {
        "gmail.com" | "googlemail.com" => "imap.gmail.com",
        "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com",
        "proton.me" | "protonmail.com" | "protonmail.ch" | "pm.me" => "127.0.0.1:1143",
        "yahoo.com" | "yahoo.fr" | "yahoo.co.uk" | "yahoo.de" | "yahoo.it" | "yahoo.es" | "ymail.com" | "rocketmail.com" => "imap.mail.yahoo.com",
        "fastmail.com" | "fastmail.fm" => "imap.fastmail.com",
        "orange.fr" | "wanadoo.fr" => "imap.orange.fr",
        "free.fr" => "imap.free.fr",
        "sfr.fr" | "neuf.fr" => "imap.sfr.fr",
        "laposte.net" => "imap.laposte.net",
        "gmx.de" | "gmx.net" | "gmx.at" | "gmx.ch" => "imap.gmx.net",
        "gmx.com" | "gmx.fr" | "gmx.us" | "gmx.co.uk" => "imap.gmx.com",
        _ => "",
    }
}

/// The server behind a domain of somebody's own, by the names of the machines that take its mail. `None`: nobody known.
/// Microsoft has one as well, which `microsoft` turns away.
pub fn behind(exchanges: &[String]) -> Option<&'static str> {
    const HOUSES: [(&str, &str); 9] = [
        ("google.com", "imap.gmail.com"),
        ("googlemail.com", "imap.gmail.com"),
        ("mail.icloud.com", "imap.mail.me.com"),
        ("protonmail.ch", "127.0.0.1:1143"),
        ("yahoodns.net", "imap.mail.yahoo.com"),
        ("messagingengine.com", "imap.fastmail.com"),
        ("mail.protection.outlook.com", "outlook.office365.com"),
        ("ovh.net", "ssl0.ovh.net"),
        ("gandi.net", "mail.gandi.net"),
    ];
    exchanges.iter().find_map(|x| {
        let x = x.trim_end_matches('.').to_ascii_lowercase();
        HOUSES.iter().find(|(house, _)| x.strip_suffix(house).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))).map(|h| h.1)
    })
}

/// Where the mail of an account can be read in a browser, and the message itself where the provider has an address for it.
pub fn page(account: &Mailbox, id: &str) -> Option<String> {
    Some(match account.server.as_str() {
        "imap.gmail.com" => {
            let user = encoded(&account.user);
            let search = if id.is_empty() { "inbox".into() } else { format!("search/rfc822msgid%3A{}", encoded(id)) };
            format!("https://mail.google.com/mail/?authuser={user}#{search}")
        }
        "imap.mail.me.com" => "https://www.icloud.com/mail".into(),
        "imap.mail.yahoo.com" => "https://mail.yahoo.com/".into(),
        "imap.fastmail.com" => "https://app.fastmail.com/".into(),
        "imap.orange.fr" => "https://messagerie.orange.fr/".into(),
        "imap.free.fr" => "https://webmail.free.fr/".into(),
        "imap.sfr.fr" => "https://webmail.sfr.fr/".into(),
        "imap.laposte.net" => "https://www.laposte.net/accueil".into(),
        "imap.gmx.net" => "https://www.gmx.net/".into(),
        "imap.gmx.com" => "https://www.gmx.com/".into(),
        _ if bridge_port(&account.server).is_some() => "https://mail.proton.me/".into(),
        _ => return None,
    })
}
fn encoded(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// The page of Google where passwords for programs are made, for this address: who has several accounts there would otherwise
/// end up in the wrong one.
pub fn passwords(address: &str) -> String {
    format!("https://accounts.google.com/AccountChooser?Email={}&continue={}", encoded(address), encoded("https://myaccount.google.com/apppasswords"))
}
/// An answer is written where mail is written: on the page of Google, or in the program Windows has for it.
pub fn reply(account: &Mailbox, head: &Head) -> Option<String> {
    if !address(&head.address) {
        return None;
    }
    let again = head.subject.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("re:"));
    let subject = encoded(&if again { head.subject.clone() } else { format!("Re: {}", head.subject) });
    let to = encoded(&head.address);
    Some(match account.server.as_str() {
        "imap.gmail.com" => format!("https://mail.google.com/mail/?authuser={}&view=cm&fs=1&to={to}&su={subject}", encoded(&account.user)),
        _ => format!("mailto:{}?subject={subject}", to.replace("%40", "@")),
    })
}

pub fn microsoft(address: &str, server: &str) -> bool {
    matches!(domain(address).as_str(), "outlook.com" | "outlook.fr" | "hotmail.com" | "hotmail.fr" | "hotmail.co.uk" | "live.com" | "live.fr" | "msn.com")
        || matches!(server.trim().trim_end_matches('.').to_ascii_lowercase().as_str(), "outlook.office365.com" | "imap-mail.outlook.com" | "outlook.office.com")
}

pub fn bridge_port(server: &str) -> Option<u16> {
    server.strip_prefix("127.0.0.1:")?.parse().ok().filter(|&port| port != 0)
}

pub fn address(user: &str) -> bool {
    user.len() <= 254 && user.split_once('@').is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty()) && !user.chars().any(|ch| ch.is_control() || ch.is_whitespace())
}

/// The names to sign in with, one after the other. Apple wants the part before the @ and only if that fails the whole address.
pub fn names(account: &Mailbox) -> Vec<&str> {
    let user = account.user.as_str();
    match user.split_once('@') {
        Some((name, _)) if account.server == "imap.mail.me.com" && guess(user) == account.server => vec![name, user],
        _ => vec![user],
    }
}

pub fn valid(account: &Mailbox) -> bool {
    let Mailbox { user, server, .. } = account;
    let bridge = bridge_port(server).is_some();
    address(user)
        && (bridge
            || (bridge_port(guess(user)).is_none()
                && account.fingerprint.is_none()
                && server.len() <= 253
                && server.contains('.')
                && server.split('.').all(|label| (1..=63).contains(&label.len()) && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'))))
        && !microsoft(user, server)
}

pub fn login(user: &str, password: &str) -> Option<String> {
    if password.is_empty() || user.contains(['\r', '\n', '\0']) || password.contains(['\r', '\n', '\0']) {
        return None;
    }
    let quote = |value: &str| value.replace('\\', "\\\\").replace('"', "\\\"");
    Some(format!("L LOGIN \"{}\" \"{}\"\r\n", quote(user), quote(password)))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Rejected,
    /// The server says that this needs a password made for programs.
    AppPassword,
    /// The mailbox lets no other program in until somebody allows it.
    ImapOff,
    Protocol,
    Closed,
    ChangedCertificate,
}

/// Where a message goes that has been dealt with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Place {
    Archive,
    Trash,
}
/// Something somebody has asked for, about the message with this number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Open(u32),
    /// See whether there is a login code in it. That leaves it as it is, unread too.
    Glance(u32),
    Seen(u32, bool),
    Move(u32, Place),
}

#[derive(PartialEq, Eq, Debug)]
pub enum Action {
    Login,
    Upgrade,
    Send(String),
    Connected,
    /// A code in a message that has just come.
    Code(u32, String),
    /// What looking for a code has found.
    Glanced(u32, Option<String>),
    /// Whether there is somewhere to put what is archived, and what is deleted.
    Places(bool, bool),
    /// The last messages, and the series their numbers belong to.
    List(u32, Vec<Head>),
    New(Head),
    Gone(u32),
    Seen(u32, bool),
    Letter(u32, Letter),
    Done(Order),
    Failed(Order),
    /// The inbox as it is now has been told.
    Fresh,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Greeting,
    BridgeGreeting,
    StartTls,
    Verifying,
    Login,
    Capability,
    Examine,
    Folders,
    List,
    Starting,
    Idle,
    Done,
    Poll,
    Noop,
    Fetch,
    /// Open the inbox once more, this time so that something in it can change.
    Select,
    Open(u32),
    Glance(u32),
    Store(Order),
    Copy(Order),
    /// It has been copied, and the one here is marked as deleted.
    Mark(Order),
    Expunge(Order),
    /// Between two questions, see `Session::asking`.
    Rest,
    /// The number the next message will have, and nothing else.
    Status,
}

/// How a connection that only asks has put its last question.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Way {
    #[default]
    Noop,
    /// By opening the inbox anew.
    Opened,
    Status,
}

/// How far the wish to see the inbox as it is now has got.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Again {
    #[default]
    No,
    /// Ask the server for news.
    Ask,
    /// Read the list once more. Not every server tells what was read or moved elsewhere.
    Look,
    /// All is there, and only has to be said.
    Tell,
}

/// Where a series of messages goes on, for somebody who has been there before.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Mark {
    pub series: u32,
    /// The number the next message will have.
    pub next: u32,
}
/// What came while nobody listened is still looked into for a code if it is not older than this, in seconds.
pub const MISSED: i64 = 600;

/// How many messages the list begins with.
const LAST: u32 = 50;

#[derive(Default)]
pub struct Session {
    phase: Phase,
    /// What the server can do.
    able: Vec<String>,
    idle: bool,
    exists: u32,
    next: u32,
    validity: u32,
    changed: bool,
    writable: bool,
    /// The numbers of messages never change, but servers count them from the first one when one is gone.
    counted: BTreeMap<u32, u32>,
    /// What for, the name, and how far in it lies; 0 if the server has said what it is for.
    folders: Vec<(Place, String, usize)>,
    heads: Vec<Head>,
    orders: VecDeque<Order>,
    again: Again,
    line: Vec<u8>,
    /// The beginning of an answer that is still coming, and the parts of it that were announced by their length.
    text: String,
    blobs: Vec<Vec<u8>>,
    /// How much of the last part is still to come, and how much of it is kept. A stranger decides how long a subject is.
    remaining: usize,
    kept: usize,
    /// The question for new messages has been sent together with what was sent before it.
    ahead: bool,
    /// And nothing of its answer has come yet.
    lone: bool,
    /// Every question waits for the answer to the last one: this server forgets what it is told too soon.
    pub patient: bool,
    /// The line may be dead, and somebody wants to know soon.
    probing: bool,
    /// Where the last connection had got to, and what time it is.
    since: Option<(Mark, i64)>,
    /// What has been told of a message that is still coming.
    early: Option<(u32, String)>,
    /// How often has been asked: this connection does nothing else. See `asking`.
    asked: Option<u32>,
    way: Way,
    /// One small question at a time, and the message only when there is one. Otherwise both go together, for whoever waits.
    pub quiet: bool,
    /// The number that a `STATUS` has told and that was followed already. A filter may have taken that message elsewhere.
    followed: u32,
    /// It has told of one that nobody has followed.
    behind: bool,
}

fn number(line: &str, key: &str) -> Option<u32> {
    let mut tokens = line.split([' ', '\t', '(', ')', '[', ']']).filter(|token| !token.is_empty());
    tokens.find(|&token| token == key)?;
    tokens.next()?.parse().ok()
}
/// When a message has reached the mailbox, by the clock of the server.
fn came(upper: &str) -> i64 {
    upper.split_once("INTERNALDATE").and_then(|x| letter::arrival(&word(x.1)?.0)).unwrap_or(0)
}
/// What stands between the brackets after `key`.
fn list<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split_once(key)?.1.trim_start().strip_prefix('(')?.split_once(')').map(|x| x.0)
}
/// The next word of an answer, or what stands in quotes, and what comes after it.
fn word(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    let Some(inner) = s.strip_prefix('"') else {
        let end = s.find(char::is_whitespace).unwrap_or(s.len());
        return (end > 0).then(|| (s[..end].into(), &s[end..]));
    };
    let mut out = String::new();
    let mut signs = inner.char_indices();
    while let Some((at, c)) = signs.next() {
        match c {
            '"' => return Some((out, &inner[at + 1..])),
            '\\' => out.extend(signs.next().map(|x| x.1)),
            c => out.push(c),
        }
    }
    None
}
/// The name of a folder as people read it. Servers write everything but English in letters of a code of their own.
fn readable(name: &str) -> String {
    let mut out = String::new();
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let Some((code, tail)) = after.split_once('-') else { break };
        if code.is_empty() {
            out.push('&');
        } else {
            let units: Vec<u16> = mime::base64(code.replace(',', "/").as_bytes()).as_chunks().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
            out.push_str(&String::from_utf16_lossy(&units));
        }
        rest = tail;
    }
    out + rest
}
/// What a folder is for, if its name says so.
fn meant(name: &str, separator: &str) -> Option<Place> {
    let name = readable(name).to_lowercase();
    let last = if separator.is_empty() { name.as_str() } else { name.rsplit(separator).next().unwrap_or("") };
    match last {
        "archive" | "archives" | "archiv" | "archiwum" | "all mail" => Some(Place::Archive),
        "trash" | "bin" | "corbeille" | "deleted" | "deleted items" | "deleted messages" | "éléments supprimés" | "messages supprimés" | "papierkorb" | "gelöscht" | "kosz" => Some(Place::Trash),
        _ => None,
    }
}

/// How servers say that they cannot tell right now whether a password is good.
const LATER: [&str; 11] =
    ["[UNAVAILABLE]", "[INUSE]", "[LIMIT]", "[SERVERBUG]", "[OVERQUOTA]", "TOO MANY SIMULTANEOUS", "TEMPORAR", "SERVER UNAVAILABLE", "INTERNAL SERVER ERROR", "AGAIN LATER", "BANDWIDTH LIMITS"];
impl Session {
    pub fn bridge() -> Self {
        Self { phase: Phase::BridgeGreeting, ..Self::default() }
    }

    /// Goes on where the last connection ended: what came in between is new. `now`: seconds since 1970, UTC.
    pub fn since(mut self, mark: Option<Mark>, now: i64) -> Self {
        self.since = mark.map(|m| (m, now));
        self
    }
    /// A connection that only asks for new messages, at the pace of whoever drives it and until it is dropped. Google tells those in `IDLE` late.
    /// Whether it tells who asks any sooner nobody has written down, nor which question it answers best. So both take turns, and
    /// the log says which of them it was.
    pub fn asking(mark: Mark) -> Self {
        Self { asked: Some(0), next: mark.next, validity: mark.series, ..Self::default() }
    }
    /// Where a new connection would go on.
    pub fn mark(&self) -> Option<Mark> {
        (self.validity > 0 && self.next > 0).then_some(Mark { series: self.validity, next: self.next })
    }
    /// Those in `IDLE` may hear of a message long after it has come, or there is no `IDLE` at all.
    pub fn tells_late(&self) -> bool {
        !self.idle || self.googles()
    }
    /// It is Google's, whatever its address is.
    pub fn googles(&self) -> bool {
        self.can("X-GM-EXT-1")
    }
    /// Which question was the last one.
    pub fn way(&self) -> Way {
        self.way
    }
    /// There is no question on its way: `elapsed` asks the next one.
    pub fn resting(&self) -> bool {
        self.phase == Phase::Rest
    }
    /// The line went while there was no answer at all to what was sent together with something else.
    pub fn forgotten(&self) -> bool {
        self.lone && self.phase == Phase::Fetch
    }
    /// It is not certain that anybody is there at all, and somebody may be waiting for something: ask, and do not wait for long.
    pub fn probe(&mut self) -> Vec<Action> {
        if !matches!(self.phase, Phase::Idle | Phase::Poll | Phase::Starting) {
            return vec![];
        }
        (self.probing, self.changed) = (true, true);
        self.stir()
    }

    pub fn verify(&mut self, fingerprint: &str, expected: Option<&str>) -> Result<bool, Error> {
        if self.phase != Phase::Verifying || fingerprint.len() != 64 || !fingerprint.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Error::Protocol);
        }
        let Some(pin) = expected else { return Ok(false) };
        if !pin.eq_ignore_ascii_case(fingerprint) {
            return Err(Error::ChangedCertificate);
        }
        self.phase = Phase::Login;
        Ok(true)
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(match self.phase {
            Phase::Idle => 25 * 60,
            Phase::Poll => 120,
            // Somebody is waiting, and a line that is dead says nothing at all.
            Phase::Done | Phase::Fetch | Phase::Noop if self.probing => 5,
            Phase::Rest => 1,
            _ if self.asked.is_some() || self.forgotten() => 10,
            Phase::Done | Phase::Noop if self.refreshing() => 15,
            _ => 45,
        })
    }

    pub fn elapsed(&mut self) -> Result<Action, Error> {
        if self.phase == Phase::Rest {
            return Ok(self.ask());
        }
        if matches!(self.phase, Phase::Idle | Phase::Poll) {
            // The answer also shows that nothing has been missed until then.
            self.again = Again::Tell;
        }
        match self.phase {
            Phase::Idle => Ok(self.send(Phase::Done, "DONE")),
            Phase::Poll => Ok(self.send(Phase::Noop, "N NOOP")),
            _ => Err(Error::Closed),
        }
    }

    /// Do something about a message of this series. If something else is going on, it is done after that.
    pub fn order(&mut self, series: u32, order: Order) -> Vec<Action> {
        if series != self.validity {
            return vec![Action::Failed(order)];
        }
        // Looking for codes can wait, somebody who wants something does not.
        let glance = |o: &Order| matches!(o, Order::Glance(_));
        let at = self.orders.iter().position(glance).filter(|_| !glance(&order)).unwrap_or(self.orders.len());
        self.orders.insert(at, order);
        self.stir()
    }
    /// Tell what is in the inbox now. Asked for again while that is under way, nothing more happens.
    pub fn refresh(&mut self) -> Vec<Action> {
        use Phase::*;
        if !matches!(self.again, Again::Ask | Again::Look) {
            // At the beginning the list comes anyway.
            let begins = matches!(self.phase, Greeting | BridgeGreeting | StartTls | Verifying | Login | Capability | Examine | Folders | List);
            self.again = if begins { Again::Tell } else { Again::Ask };
        }
        self.stir()
    }
    /// Is somebody still waiting for that?
    pub fn refreshing(&self) -> bool {
        self.again != Again::No
    }
    /// There is something to do: do not wait for the server any longer.
    fn stir(&mut self) -> Vec<Action> {
        let mut actions = vec![];
        match self.phase {
            Phase::Idle => self.rise(&mut actions),
            Phase::Poll => self.wait(&mut actions),
            _ => {}
        }
        actions
    }
    /// What was still to be done when the connection ended.
    pub fn undone(&mut self) -> Vec<Order> {
        let at = match self.phase {
            Phase::Open(uid) if uid != 0 => Some(Order::Open(uid)),
            Phase::Glance(uid) if uid != 0 => Some(Order::Glance(uid)),
            Phase::Store(o) | Phase::Copy(o) | Phase::Mark(o) => Some(o),
            _ => None,
        };
        at.into_iter().chain(self.orders.drain(..)).collect()
    }

    fn send(&mut self, phase: Phase, command: &str) -> Action {
        self.phase = phase;
        Action::Send(format!("{command}\r\n"))
    }
    /// The question for all that has come since.
    fn news(&self) -> String {
        format!("F UID FETCH {}:4294967295 (UID FLAGS INTERNALDATE BODY.PEEK[]<0.{}>)", self.next, mime::LIMIT)
    }
    /// Stop listening. If something has come it is asked for in the same breath, which saves the way there and back.
    fn rise(&mut self, actions: &mut Vec<Action>) {
        let mut all = "DONE".to_string();
        if self.changed && !self.patient {
            all = all + "\r\n" + &self.news();
            (self.changed, self.ahead) = (false, true);
        }
        actions.push(self.send(Phase::Done, &all));
    }
    /// The next question of a connection that only asks.
    fn ask(&mut self) -> Action {
        let n = self.asked.unwrap_or(0);
        self.asked = Some(n.wrapping_add(1));
        // The first one opens the inbox.
        let other = n % 2 == 0;
        if self.quiet && n > 0 {
            // The first sees what this connection is told, the second what the server has counted.
            (self.way, self.ahead) = (if other { Way::Status } else { Way::Noop }, false);
            return if other { self.send(Phase::Status, "U STATUS INBOX (UIDNEXT)") } else { self.send(Phase::Noop, "N NOOP") };
        }
        self.way = if other { Way::Opened } else { Way::Noop };
        self.together(other)
    }
    /// A question, and in the same breath the one for all that has come.
    fn together(&mut self, anew: bool) -> Action {
        self.ahead = true;
        let (phase, first) = if anew { (Phase::Examine, "E EXAMINE INBOX") } else { (Phase::Noop, "N NOOP") };
        let all = format!("{first}\r\n{}", self.news());
        self.send(phase, &all)
    }
    /// What was asked for together with this comes now.
    fn follows(&mut self) -> bool {
        let ahead = std::mem::take(&mut self.ahead);
        if ahead {
            (self.phase, self.lone) = (Phase::Fetch, true);
            // What has come until here is in the answer.
            self.changed &= self.asked.is_none();
        }
        ahead
    }
    fn can(&self, what: &str) -> bool {
        self.able.iter().any(|a| a == what)
    }

    fn wait(&mut self, actions: &mut Vec<Action>) {
        self.probing = false;
        if self.asked.is_some() {
            if std::mem::take(&mut self.behind) {
                return actions.push(self.together(true));
            }
            if std::mem::take(&mut self.changed) {
                let fetch = self.news();
                return actions.push(self.send(Phase::Fetch, &fetch));
            }
            self.phase = Phase::Rest;
            return;
        }
        while let Some(order) = self.orders.pop_front() {
            let glance = matches!(order, Order::Glance(_));
            if glance && (self.changed || self.refreshing()) {
                self.orders.push_front(order);
                break;
            }
            if !glance && !matches!(order, Order::Open(_)) && !self.writable {
                self.orders.push_front(order);
                self.counted.clear();
                return actions.push(self.send(Phase::Select, "E SELECT INBOX"));
            }
            let (phase, command) = match order {
                Order::Open(uid) => (Phase::Open(uid), format!("B UID FETCH {uid} (UID BODY.PEEK[]<0.{}>)", letter::LIMIT)),
                Order::Glance(uid) => (Phase::Glance(uid), format!("B UID FETCH {uid} (UID BODY.PEEK[]<0.{}>)", mime::LIMIT)),
                Order::Seen(uid, on) => (Phase::Store(order), format!("T UID STORE {uid} {}FLAGS.SILENT (\\Seen)", if on { '+' } else { '-' })),
                Order::Move(uid, place) => {
                    let Some((_, name, _)) = self.folders.iter().find(|f| f.0 == place) else {
                        actions.push(Action::Failed(order));
                        continue;
                    };
                    let name = name.replace('\\', "\\\\").replace('"', "\\\"");
                    if self.can("MOVE") {
                        (Phase::Store(order), format!("T UID MOVE {uid} \"{name}\""))
                    } else {
                        (Phase::Copy(order), format!("T UID COPY {uid} \"{name}\""))
                    }
                }
            };
            return actions.push(self.send(phase, &command));
        }
        if std::mem::take(&mut self.changed) {
            let fetch = self.news();
            return actions.push(self.send(Phase::Fetch, &fetch));
        }
        match self.again {
            Again::No => {}
            Again::Ask => {
                self.again = Again::Look;
                return actions.push(self.send(Phase::Noop, "N NOOP"));
            }
            Again::Look => {
                self.again = Again::Tell;
                return self.look(actions);
            }
            Again::Tell => {
                self.again = Again::No;
                actions.push(Action::Fresh);
                // Now there is time for what could wait.
                return self.wait(actions);
            }
        }
        if self.idle {
            actions.push(self.send(Phase::Starting, "I IDLE"));
        } else {
            self.phase = Phase::Poll;
        }
    }
    /// The last messages, only what the list shows of them.
    fn look(&mut self, actions: &mut Vec<Action>) {
        self.heads.clear();
        if self.exists == 0 {
            actions.push(Action::List(self.validity, vec![]));
            return self.wait(actions);
        }
        let from = self.exists.saturating_sub(LAST - 1).max(1);
        let fetch = format!("H FETCH {from}:* (UID FLAGS INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)])");
        actions.push(self.send(Phase::List, &fetch));
    }

    pub fn receive(&mut self, mut bytes: &[u8]) -> Result<Vec<Action>, Error> {
        let mut actions = Vec::new();
        while !bytes.is_empty() {
            if self.remaining > 0 {
                let count = bytes.len().min(self.remaining);
                if let Some(blob) = self.blobs.last_mut() {
                    let room = self.kept.saturating_sub(blob.len());
                    blob.extend_from_slice(&bytes[..count.min(room)]);
                }
                self.remaining -= count;
                bytes = &bytes[count..];
                continue;
            }
            let count = bytes.iter().position(|&byte| byte == b'\n').map_or(bytes.len(), |pos| pos + 1);
            if self.line.len() + count > 16 * 1024 || self.text.len() > 64 * 1024 {
                return Err(Error::Protocol);
            }
            self.line.extend_from_slice(&bytes[..count]);
            bytes = &bytes[count..];
            if self.line.ends_with(b"\n") {
                let line = String::from_utf8_lossy(&self.line).trim_end_matches(['\r', '\n']).to_string();
                self.line.clear();
                self.text.push_str(&line);
                if let Some((size, kept)) = self.announced()? {
                    (self.remaining, self.kept) = (size, kept);
                    self.blobs.push(Vec::with_capacity(size.min(kept)));
                    // Its place in the answer. No server has a reason to send this sign itself.
                    let kept = self.text.rfind('{').unwrap_or(0);
                    self.text.truncate(kept);
                    self.text.push('\u{1a}');
                    continue;
                }
                let (text, blobs) = (std::mem::take(&mut self.text), std::mem::take(&mut self.blobs));
                self.response(text.trim(), blobs, &mut actions)?;
                if self.phase == Phase::Verifying {
                    break;
                }
            }
        }
        self.look_ahead(&mut actions);
        Ok(actions)
    }
    /// A new message is still coming: if its code can be known by now, nobody waits for the rest of it.
    fn look_ahead(&mut self, actions: &mut Vec<Action>) {
        let ([blob], true, None) = (&self.blobs[..], self.phase == Phase::Fetch && self.remaining > 0, &self.early) else { return };
        let upper = self.text.to_ascii_uppercase();
        let Some(uid) = number(&upper, "UID").filter(|uid| *uid >= self.next) else { return };
        let Some(flags) = list(&upper, "FLAGS").filter(|f| !f.contains("\\DELETED")) else { return };
        let Some(code) = mime::code_so_far(blob) else { return };
        actions.push(Action::New(Head::read(uid, came(&upper), flags.contains("\\SEEN"), blob)));
        actions.push(Action::Code(uid, code.clone()));
        self.early = Some((uid, code));
    }
    /// How many bytes come next that belong to the answer, whatever they are, and how many of them anybody wants.
    fn announced(&self) -> Result<Option<(usize, usize)>, Error> {
        let Some((before, size)) = self.text.strip_suffix('}').and_then(|t| t.rsplit_once('{')) else { return Ok(None) };
        let upper = before.get(..64.min(before.len())).unwrap_or(before).to_ascii_uppercase();
        let mut words = upper.split_ascii_whitespace();
        if words.next() != Some("*") || !(words.next() == Some("LIST") || words.next() == Some("FETCH")) {
            return Ok(None);
        }
        let most = match self.phase {
            Phase::Fetch | Phase::Glance(_) => mime::LIMIT,
            Phase::Open(_) => letter::LIMIT,
            Phase::List => mime::LIMIT,
            Phase::Folders => 1024,
            _ => 0,
        };
        if self.blobs.len() > 8 {
            return Err(Error::Protocol);
        }
        // More than any server takes in one message is no length.
        size.parse::<usize>().ok().filter(|&size| size <= 256 << 20).map(|size| Some((size, most))).ok_or(Error::Protocol)
    }

    /// News about one message.
    fn message(&mut self, count: u32, text: &str, blob: Option<Vec<u8>>, actions: &mut Vec<Action>) -> Result<(), Error> {
        let upper = text.to_ascii_uppercase();
        let Some(uid) = number(&upper, "UID").or_else(|| self.counted.get(&count).copied()) else { return Ok(()) };
        self.counted.insert(count, uid);
        let flags = list(&upper, "FLAGS").map(|f| (f.contains("\\SEEN"), f.contains("\\DELETED")));
        let (seen, deleted) = flags.unwrap_or_default();
        let at = || came(&upper);
        match (self.phase, blob) {
            (Phase::Open(wanted), Some(blob)) if wanted == uid => {
                self.phase = Phase::Open(0);
                actions.push(Action::Letter(uid, Letter::read(&blob)));
            }
            (Phase::Glance(wanted), Some(blob)) if wanted == uid => {
                self.phase = Phase::Glance(0);
                actions.push(Action::Glanced(uid, mime::code(&blob)));
            }
            (Phase::List, Some(blob)) if !deleted => self.heads.push(Head::read(uid, at(), seen, &blob)),
            (Phase::Fetch, Some(blob)) if uid >= self.next => {
                self.next = uid.checked_add(1).ok_or(Error::Protocol)?;
                let told = self.early.take().filter(|e| e.0 == uid).map(|e| e.1);
                if !deleted && told.is_none() {
                    actions.push(Action::New(Head::read(uid, at(), seen, &blob)));
                }
                if let Some(code) = mime::code(&blob).filter(|c| Some(c) != told.as_ref()) {
                    actions.push(Action::Code(uid, code));
                }
            }
            (_, None) if flags.is_some() => actions.push(if deleted { Action::Gone(uid) } else { Action::Seen(uid, seen) }),
            _ => {}
        }
        Ok(())
    }
    /// One message less, and those after it count one less.
    fn expunged(&mut self, count: u32, actions: &mut Vec<Action>) {
        self.exists = self.exists.saturating_sub(1);
        let after = self.counted.split_off(&count);
        for (n, uid) in after {
            if n == count {
                actions.push(Action::Gone(uid));
            } else {
                self.counted.insert(n - 1, uid);
            }
        }
    }
    /// A folder, and what the server or its name says it is for.
    fn folder(&mut self, text: &str, blobs: &[Vec<u8>]) {
        let Some((_, rest)) = text.split_once('(') else { return };
        let Some((flags, rest)) = rest.split_once(')') else { return };
        let Some((separator, rest)) = word(rest) else { return };
        let Some((name, _)) = word(rest) else { return };
        let name = if name == "\u{1a}" { blobs.first().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default() } else { name };
        let flags = flags.to_ascii_uppercase();
        let is = |f: &str| flags.split_ascii_whitespace().any(|x| x == f);
        if name.is_empty() || name.chars().any(char::is_control) || is("\\NOSELECT") || is("\\NONEXISTENT") {
            return;
        }
        // At Google everything lies in one place, and the inbox is only a label on it.
        let said = match () {
            _ if is("\\TRASH") => Some(Place::Trash),
            _ if is("\\ARCHIVE") || is("\\ALL") && self.can("X-GM-EXT-1") => Some(Place::Archive),
            _ => None,
        };
        let separator = if separator.eq_ignore_ascii_case("NIL") { "" } else { &separator };
        let Some(place) = said.or_else(|| meant(&name, separator)) else { return };
        // What the server says counts more than a name. Of several names the one furthest out is meant: the archive in the folder
        // of a project, or that of somebody who shares theirs, is another one.
        let deep = if said.is_some() { 0 } else { 1 + if separator.is_empty() { 0 } else { name.matches(separator).count() } };
        match self.folders.iter_mut().find(|f| f.0 == place) {
            Some(f) if deep < f.2 || deep == 0 => (f.1, f.2) = (name, deep),
            Some(_) => {}
            None => self.folders.push((place, name, deep)),
        }
    }

    fn response(&mut self, text: &str, mut blobs: Vec<Vec<u8>>, actions: &mut Vec<Action>) -> Result<(), Error> {
        use Error::*;
        use Phase::*;
        let line = text.to_ascii_uppercase();
        let mut words = line.split_ascii_whitespace();
        let (Some(tag), status) = (words.next(), words.next().unwrap_or("")) else { return Ok(()) };
        if tag == "*" && status == "BYE" {
            return Err(Closed);
        }
        if matches!(self.phase, Greeting | BridgeGreeting) {
            if (tag, status) != ("*", "OK") {
                return Err(Protocol);
            }
            if self.phase == BridgeGreeting {
                actions.push(self.send(StartTls, "S STARTTLS"));
            } else {
                self.phase = Login;
                actions.push(Action::Login);
            }
        } else if tag == "*" {
            match status {
                "CAPABILITY" if self.phase == Capability => {
                    self.able = words.map(Into::into).collect();
                    self.idle = self.can("IDLE");
                }
                "OK" if self.phase == Examine && self.asked.is_some() => {
                    // Where to go on is known, as long as the numbers mean the same.
                    if number(&line, "UIDVALIDITY").is_some_and(|series| series != self.validity) {
                        return Err(Closed);
                    }
                }
                "OK" if matches!(self.phase, Examine | Select) => {
                    if let Some(next) = number(&line, "UIDNEXT") {
                        // What came in between is fetched as new.
                        self.changed |= self.phase == Select && next > self.next;
                        self.next = if self.phase == Select { self.next.min(next) } else { next };
                    }
                    if let Some(series) = number(&line, "UIDVALIDITY") {
                        if self.phase == Select && series != self.validity {
                            return Err(Closed);
                        }
                        self.validity = series;
                    }
                }
                "STATUS" if self.phase == Status => {
                    if let Some(next) = number(&line, "UIDNEXT").filter(|n| *n > self.next.max(self.followed)) {
                        (self.followed, self.behind) = (next, true);
                    }
                }
                "LIST" if self.phase == Folders => self.folder(text, &blobs),
                _ => match words.next() {
                    Some("EXISTS") => {
                        let count = status.parse().map_err(|_| Protocol)?;
                        self.changed |= !matches!(self.phase, Examine | Select) && count > self.exists;
                        self.exists = count;
                        if self.changed && self.phase == Idle {
                            self.rise(actions);
                        } else if self.changed && self.phase == Poll {
                            self.wait(actions);
                        }
                    }
                    Some("EXPUNGE") => self.expunged(status.parse().map_err(|_| Protocol)?, actions),
                    Some("FETCH") => {
                        self.lone = false;
                        self.message(status.parse().map_err(|_| Protocol)?, text, blobs.pop(), actions)?
                    }
                    _ => {}
                },
            }
        } else if tag == "+" && self.phase == Starting {
            self.phase = Idle;
            if self.changed || self.refreshing() || !self.orders.is_empty() {
                self.rise(actions);
            }
        } else {
            match (self.phase, tag, status) {
                (StartTls, "S", "OK") => {
                    self.phase = Verifying;
                    actions.push(Action::Upgrade);
                }
                (Login, "L", "OK") if self.asked.is_some() => actions.push(self.ask()),
                (Login, "L", "OK") => actions.push(self.send(Capability, "C CAPABILITY")),
                (Login, "L", "NO") => {
                    // The words of the server are read here and go no further.
                    let says = |w: &str| line.contains(w);
                    return Err(match () {
                        _ if says("APPLICATION-SPECIFIC PASSWORD") || says("APP PASSWORD") || says("APP-SPECIFIC PASSWORD") => AppPassword,
                        _ if says("IMAP") && (says("NOT ENABLED") || says("DISABLED") || says("NOT ACTIVATED") || says("DEACTIVATED")) => ImapOff,
                        // Nothing about the password. Only with "later": some say "try again" to a wrong one, and trying that again
                        // and again would lock the account, or keep it locked.
                        _ if LATER.iter().any(|w| line.contains(w)) && !says("LOCKED") => Closed,
                        _ => Rejected,
                    });
                }
                (Capability, "C", "OK") => actions.push(self.send(Examine, "E EXAMINE INBOX")),
                (Examine, "E", "OK") if self.follows() => {}
                (Examine, "E", "OK") if self.next > 0 => {
                    actions.push(Action::Connected);
                    actions.push(self.send(Folders, "D LIST \"\" \"*\""));
                }
                // Without folders mail can still be read.
                (Folders, "D", "OK" | "NO" | "BAD") => {
                    let has = |place| self.folders.iter().any(|f| f.0 == place);
                    actions.push(Action::Places(has(Place::Archive), has(Place::Trash)));
                    self.look(actions);
                }
                (List, "H", "OK" | "NO") => {
                    let heads = std::mem::take(&mut self.heads);
                    if let Some((mark, now)) = self.since.take().filter(|s| s.0.series == self.validity) {
                        let missed = heads.iter().filter(|h| h.uid >= mark.next && h.at > now - MISSED).map(|h| h.uid).min();
                        if let Some(uid) = missed {
                            (self.next, self.changed) = (self.next.min(uid), true);
                        }
                    }
                    actions.push(Action::List(self.validity, heads));
                    self.wait(actions);
                }
                (Select, "E", "OK") => {
                    self.writable = true;
                    // They may count differently by now.
                    self.look(actions);
                }
                (Select, "E", "NO") => return Err(Closed),
                (Starting, "I", "NO" | "BAD") => {
                    self.idle = false;
                    self.wait(actions);
                }
                (Open(uid), "B", _) => {
                    // It has not come, so it is gone.
                    if uid != 0 {
                        actions.push(Action::Failed(Order::Open(uid)));
                    }
                    self.wait(actions);
                }
                (Glance(uid), "B", _) => {
                    if uid != 0 {
                        actions.push(Action::Failed(Order::Glance(uid)));
                    }
                    self.wait(actions);
                }
                (Copy(order @ Order::Move(uid, _)), "T", "OK") => {
                    let command = format!("T UID STORE {uid} +FLAGS.SILENT (\\Deleted)");
                    actions.push(self.send(Mark(order), &command));
                }
                (Mark(order @ Order::Move(uid, _)), "T", "OK") => {
                    actions.push(Action::Done(order));
                    // Without this the server could only remove everything that is marked, also by others.
                    if self.can("UIDPLUS") {
                        actions.push(self.send(Expunge(order), &format!("T UID EXPUNGE {uid}")));
                    } else {
                        self.wait(actions);
                    }
                }
                (Store(order), "T", "OK") => {
                    actions.push(Action::Done(order));
                    self.wait(actions);
                }
                (Expunge(_), "T", _) => self.wait(actions),
                (Store(order) | Copy(order) | Mark(order), "T", _) => {
                    actions.push(Action::Failed(order));
                    self.wait(actions);
                }
                // Some of it may not have come. It is asked for again with the next one.
                (Done, "I", "OK") | (Noop, "N", "OK") if self.follows() => {}
                (Done, "I", "OK") | (Fetch, "F", "OK" | "NO") | (Noop, "N", "OK") => {
                    (self.lone, self.early) = (false, None);
                    self.wait(actions);
                }
                // It cannot do that now, which says nothing about later.
                (Status, "U", "OK") => self.wait(actions),
                (Capability | Examine | List | Fetch | Noop | Done | Select | Status, _, "NO" | "BAD") => return Err(Closed),
                _ => return Err(Protocol),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    const HEADS: &str = "(UID FLAGS INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)])";
    const NEW: &str = "F UID FETCH 81:4294967295 (UID FLAGS INTERNALDATE BODY.PEEK[]<0.65536>)\r\n";
    fn say(command: &str) -> Action {
        Send(format!("{command}\r\n"))
    }
    fn message(count: u32, uid: u32, flags: &str, what: &str, body: &str) -> String {
        format!("* {count} FETCH (UID {uid} FLAGS ({flags}) INTERNALDATE \"17-Jul-2026 10:00:00 +0200\" {what} {{{}}}\r\n{body})\r\n", body.len())
    }
    fn head(uid: u32, subject: &str, seen: bool) -> Head {
        Head { uid, name: "Anne".into(), address: "a@x.fr".into(), subject: subject.into(), at: letter::arrival("17-Jul-2026 08:00:00 +0000").unwrap(), seen, id: String::new() }
    }
    fn from(subject: &str) -> String {
        format!("From: Anne <a@x.fr>\r\nSubject: {subject}\r\n\r\n")
    }
    /// An inbox with two messages at the end, on a server that can do this.
    fn opened(able: &str, folders: &str) -> Session {
        let mut s = Session::default();
        assert_eq!(s.receive(b"* OK greeting\r\n").unwrap(), [Login]);
        assert_eq!(s.receive(b"L OK logged in\r\n").unwrap(), [say("C CAPABILITY")]);
        assert_eq!(s.receive(format!("* CAPABILITY IMAP4rev1 {able}\r\nC OK\r\n").as_bytes()).unwrap(), [say("E EXAMINE INBOX")]);
        let inbox = "* 170 EXISTS\r\n* OK [UIDVALIDITY 7] series\r\n* OK [UIDNEXT 81] next\r\nE OK [READ-ONLY] inbox\r\n";
        assert_eq!(s.receive(inbox.as_bytes()).unwrap(), [Connected, say("D LIST \"\" \"*\"")]);
        let has = |x: &str| !folders.is_empty() && folders.to_lowercase().contains(x);
        let first = say(&format!("H FETCH 121:* {HEADS}"));
        assert_eq!(s.receive(format!("{folders}D OK\r\n").as_bytes()).unwrap(), [Places(has("archive") || has("\\all"), has("trash") || has("corbeille")), first]);
        let two = message(169, 79, "\\Seen", "BODY[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)]", &from("Old")) + &message(170, 80, "", "BODY[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)]", &from("New {5}"));
        let mut expected = vec![List(7, vec![head(79, "Old", true), head(80, "New {5}", false)])];
        if able.contains("IDLE") {
            expected.push(say("I IDLE"));
        }
        assert_eq!(s.receive(format!("{two}H OK\r\n").as_bytes()).unwrap(), expected);
        s
    }
    fn open(idle: bool) -> Session {
        opened(if idle { "IDLE" } else { "" }, "")
    }
    fn idling(able: &str, folders: &str) -> Session {
        let mut s = opened(&format!("IDLE {able}"), folders);
        assert!(s.receive(b"+ idling\r\n").unwrap().is_empty());
        s
    }
    /// The first change opens the inbox again, so that something in it can change.
    fn writable(s: &mut Session) -> Vec<Action> {
        assert_eq!(s.receive(b"I OK\r\n").unwrap(), [say("E SELECT INBOX")]);
        let again = s.receive(b"* 170 EXISTS\r\n* OK [UIDVALIDITY 7] series\r\n* OK [UIDNEXT 81] next\r\nE OK [READ-WRITE]\r\n").unwrap();
        assert_eq!(again, [say(&format!("H FETCH 121:* {HEADS}"))]);
        let one = message(170, 80, "", "BODY[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)]", &from("New"));
        let mut out = s.receive(format!("{one}H OK\r\n").as_bytes()).unwrap();
        assert_eq!(out.remove(0), List(7, vec![head(80, "New", false)]));
        out
    }

    #[test]
    fn only_new_mail_even_with_fragmented_literals_and_uid_after_body() {
        let mut session = open(true);
        assert!(session.receive(b"* 171 EXISTS\r\n").unwrap().is_empty());
        // Both at once: nobody waits for an answer that says nothing.
        assert_eq!(session.receive(b"+ idling\r\n").unwrap(), [Send(format!("DONE\r\n{NEW}"))]);
        assert!(session.receive(b"I ok\r\n").unwrap().is_empty());
        let mut actions = Vec::new();
        for uid in [80, 81, 81] {
            let body = format!("From: Anne <a@x.fr>\r\nSubject: Login code 4829{uid}\r\n\r\n* BYE\r\n");
            let reply = format!("* 171 FETCH (INTERNALDATE \"17-Jul-2026 10:00:00 +0200\" BODY[]<0> {{{}}}\r\n{body} UID {uid})\r\n", body.len());
            for byte in reply.bytes() {
                actions.extend(session.receive(&[byte]).unwrap());
            }
        }
        assert_eq!(actions, [New(head(81, "Login code 482981", false)), Code(81, "482981".into())]);
        assert_eq!(session.receive(b"F OK done\r\n+ ready\r\n").unwrap(), [say("I IDLE")]);
        assert_eq!(session.elapsed(), Ok(say("DONE")));
        // Listening anew also shows that nothing was missed.
        assert_eq!(session.receive(b"I OK\r\n").unwrap(), [Fresh, say("I IDLE")]);
    }

    #[test]
    fn poll_only_without_idle() {
        let mut session = open(false);
        assert_eq!(session.elapsed(), Ok(say("N NOOP")));
        assert_eq!(session.receive(b"* 1 EXPUNGE\r\n* 170 EXISTS\r\nN OK\r\n").unwrap(), [Send(NEW.into())]);
        // More than was asked for is read past, but not without an end.
        assert_eq!(session.receive(b"* 170 FETCH (UID 81 BODY[] {65537}\r\n"), Ok(vec![]));
        assert_eq!((session.remaining, session.kept), (65537, mime::LIMIT));
        let mut session = open(false);
        assert_eq!(session.receive(b"* 170 FETCH (UID 81 BODY[] {999999999}\r\n"), Err(Error::Protocol));
        let mut session = open(true);
        session.receive(b"I BAD unsupported\r\n").unwrap();
        assert_eq!(session.elapsed(), Ok(say("N NOOP")));
    }

    #[test]
    fn what_other_programs_do_is_followed() {
        let mut s = idling("", "");
        // The one before it goes: this one counts one less from then on.
        assert_eq!(s.receive(b"* 169 EXPUNGE\r\n* 169 FETCH (FLAGS (\\Seen))\r\n").unwrap(), [Gone(79), Seen(80, true)]);
        assert_eq!(s.receive(b"* 169 FETCH (FLAGS (\\Seen \\Deleted))\r\n").unwrap(), [Gone(80)]);
        assert!(s.receive(b"* 3 FETCH (FLAGS (\\Seen))\r\n* 4 EXPUNGE\r\n* OK still here {12}\r\n").unwrap().is_empty());
        assert_eq!(s.receive(b"* 169 EXISTS\r\n").unwrap(), [Send(format!("DONE\r\n{NEW}"))]);
    }

    #[test]
    fn an_empty_inbox_is_no_trouble() {
        let mut s = Session::default();
        s.receive(b"* OK\r\nL OK\r\n* CAPABILITY IDLE\r\nC OK\r\n* 0 EXISTS\r\n* OK [UIDVALIDITY 3] x\r\n* OK [UIDNEXT 1] x\r\nE OK\r\n").unwrap();
        assert_eq!(s.receive(b"D NO not today\r\n").unwrap(), [Places(false, false), List(3, vec![]), say("I IDLE")]);
    }

    #[test]
    fn a_message_is_opened_without_being_marked() {
        let mut s = idling("", "");
        assert_eq!(s.order(7, Order::Open(80)), [say("DONE")]);
        assert_eq!(s.order(6, Order::Open(80)), [Failed(Order::Open(80))]);
        assert_eq!(s.receive(b"I OK\r\n").unwrap(), [say("B UID FETCH 80 (UID BODY.PEEK[]<0.262144>)")]);
        // Another one is asked for before this one is there.
        assert!(s.order(7, Order::Open(12)).is_empty());
        let got = s.receive(message(170, 80, "", "BODY[]<0>", "Subject: x\r\n\r\nBonjour").as_bytes()).unwrap();
        assert!(matches!(&got[..], [Letter(80, l)] if l.blocks == [letter::Block::Text("Bonjour".into())]));
        assert_eq!(s.receive(b"B OK\r\n").unwrap(), [say("B UID FETCH 12 (UID BODY.PEEK[]<0.262144>)")]);
        assert_eq!(s.receive(b"B OK\r\n").unwrap(), [Failed(Order::Open(12)), say("I IDLE")]);
    }

    #[test]
    fn a_code_is_found_without_opening_anything() {
        let mut s = idling("", "");
        let look = |uid: u32| say(&format!("B UID FETCH {uid} (UID BODY.PEEK[]<0.65536>)"));
        assert_eq!(s.order(7, Order::Glance(80)), [say("DONE")]);
        assert!(s.order(7, Order::Glance(79)).is_empty() && s.order(7, Order::Glance(78)).is_empty());
        assert_eq!(s.receive(b"I OK\r\n").unwrap(), [look(80)]);
        // Somebody opens one meanwhile, and that comes first.
        assert!(s.order(7, Order::Open(12)).is_empty());
        let code = message(170, 80, "", "BODY[]<0>", "Subject: Hello\r\n\r\nYour login code is 482 913.");
        assert_eq!(s.receive(code.as_bytes()).unwrap(), [Glanced(80, Some("482913".into()))]);
        assert_eq!(s.receive(b"B OK\r\n").unwrap(), [say("B UID FETCH 12 (UID BODY.PEEK[]<0.262144>)")]);
        assert_eq!(s.receive(b"B OK\r\n").unwrap(), [Failed(Order::Open(12)), look(79)]);
        // Something new is told before the others are looked at.
        s.receive(b"* 171 EXISTS\r\n").unwrap();
        let none = message(169, 79, "", "BODY[]<0>", "Subject: Your order\r\n\r\nOrder 482913, call 01 44 55 66 77.");
        assert_eq!(s.receive(format!("{none}B OK\r\n").as_bytes()).unwrap(), [Glanced(79, None), Send(NEW.into())]);
        assert_eq!(s.receive(b"F OK\r\n").unwrap(), [look(78)]);
        // It is gone. Nothing has been marked, and the inbox was never opened for changes.
        assert_eq!(s.receive(b"B OK\r\n").unwrap(), [Failed(Order::Glance(78)), say("I IDLE")]);
        assert!(!s.writable);
        s.receive(b"+ idling\r\n").unwrap();
        s.order(7, Order::Glance(80));
        s.receive(b"I OK\r\n").unwrap();
        assert_eq!(s.undone(), [Order::Glance(80)]);
    }

    #[test]
    fn seeing_what_there_is_now() {
        let mut s = idling("", "");
        let list = say(&format!("H FETCH 122:* {HEADS}"));
        assert_eq!(s.refresh(), [say("DONE")]);
        assert_eq!(s.timeout().as_secs(), 15);
        // Asked for again and again, it is still done once.
        assert!(s.refresh().is_empty());
        assert_eq!(s.receive(b"I OK\r\n").unwrap(), [say("N NOOP")]);
        assert!(s.refresh().is_empty() && s.refreshing());
        assert_eq!(s.receive(b"* 171 EXISTS\r\nN OK\r\n").unwrap(), [Send(NEW.into())]);
        assert_eq!(s.order(7, Order::Glance(80)), []);
        assert_eq!(s.receive(b"F OK\r\n").unwrap(), [list]);
        assert!(s.refresh().is_empty());
        let one = message(170, 80, "\\Seen", "BODY[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)]", &from("New"));
        assert_eq!(s.receive(format!("{one}H OK\r\n").as_bytes()).unwrap(), [List(7, vec![head(80, "New", true)]), Fresh, say("B UID FETCH 80 (UID BODY.PEEK[]<0.65536>)")]);
        assert!(!s.refreshing());
        assert_eq!(s.receive(b"B OK\r\n+ idling\r\n").unwrap(), [Failed(Order::Glance(80)), say("I IDLE")]);
        assert_eq!(s.refresh(), [say("DONE")]);
        // The line is dead.
        assert_eq!(s.elapsed(), Err(Error::Closed));

        // While it is only beginning the list comes anyway.
        let mut s = Session::default();
        assert!(s.refresh().is_empty());
        s.receive(b"* OK\r\nL OK\r\n* CAPABILITY IDLE\r\nC OK\r\n* 0 EXISTS\r\n* OK [UIDVALIDITY 3] x\r\n* OK [UIDNEXT 1] x\r\nE OK\r\n").unwrap();
        assert_eq!(s.receive(b"D OK\r\n").unwrap(), [Places(false, false), List(3, vec![]), Fresh, say("I IDLE")]);
        // A server that only answers does so at once.
        let mut s = opened("", "");
        assert_eq!(s.refresh(), [say("N NOOP")]);
        // Between listening and listening it comes too.
        let mut s = opened("IDLE", "");
        assert!(s.refresh().is_empty());
        assert_eq!(s.receive(b"+ idling\r\n").unwrap(), [say("DONE")]);
    }

    #[test]
    fn marking_and_moving_the_way_google_means_it() {
        let folders = "* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n* LIST (\\All \\HasNoChildren) \"/\" \"[Gmail]/Tous les messages\"\r\n* LIST (\\Trash) \"/\" {17}\r\n[Gmail]/Corbeille\r\n* LIST (\\NoSelect) \"/\" \"Archive\"\r\n";
        let mut s = idling("MOVE UIDPLUS X-GM-EXT-1", folders);
        assert_eq!(s.order(7, Order::Seen(80, true)), [say("DONE")]);
        assert_eq!(writable(&mut s), [say("T UID STORE 80 +FLAGS.SILENT (\\Seen)")]);
        assert_eq!(s.receive(b"T OK\r\n+ idling\r\n").unwrap(), [Done(Order::Seen(80, true)), say("I IDLE")]);
        // From now on it is.
        assert_eq!(s.order(7, Order::Move(80, Place::Archive)), [say("DONE")]);
        assert_eq!(s.receive(b"I OK\r\n").unwrap(), [say("T UID MOVE 80 \"[Gmail]/Tous les messages\"")]);
        assert!(s.order(7, Order::Move(79, Place::Trash)).is_empty());
        assert_eq!(s.receive(b"* 170 EXPUNGE\r\nT OK\r\n").unwrap(), [Gone(80), Done(Order::Move(80, Place::Archive)), say("T UID MOVE 79 \"[Gmail]/Corbeille\"")]);
        assert_eq!(s.receive(b"T NO [CANNOT]\r\n").unwrap(), [Failed(Order::Move(79, Place::Trash)), say("I IDLE")]);
    }

    #[test]
    fn moving_where_the_server_cannot_do_it_in_one() {
        // Without a word about what they are for, their names have to do.
        let folders = "* LIST () \".\" INBOX.Archives\r\n* LIST () \".\" \"INBOX.Trash\"\r\n";
        let mut s = idling("UIDPLUS", folders);
        s.order(7, Order::Move(80, Place::Trash));
        assert_eq!(writable(&mut s), [say("T UID COPY 80 \"INBOX.Trash\"")]);
        assert_eq!(s.receive(b"T OK\r\n").unwrap(), [say("T UID STORE 80 +FLAGS.SILENT (\\Deleted)")]);
        assert_eq!(s.receive(b"T OK\r\n").unwrap(), [Done(Order::Move(80, Place::Trash)), say("T UID EXPUNGE 80")]);
        assert_eq!(s.receive(b"* 170 EXPUNGE\r\nT OK\r\n").unwrap(), [Gone(80), say("I IDLE")]);
        // If it could not be copied, it is not removed here either.
        let mut s = idling("", folders);
        s.order(7, Order::Move(80, Place::Archive));
        assert_eq!(writable(&mut s), [say("T UID COPY 80 \"INBOX.Archives\"")]);
        assert_eq!(s.receive(b"T NO full\r\n").unwrap(), [Failed(Order::Move(80, Place::Archive)), say("I IDLE")]);
        // And never with a command that would remove what others have marked.
        s.receive(b"+ idling\r\n").unwrap();
        s.order(7, Order::Move(80, Place::Archive));
        s.receive(b"I OK\r\nT OK\r\n").unwrap();
        assert_eq!(s.receive(b"T OK\r\n").unwrap(), [Done(Order::Move(80, Place::Archive)), say("I IDLE")]);
        // Nowhere to put it: nothing is done.
        let mut s = idling("MOVE", "");
        s.order(7, Order::Move(80, Place::Trash));
        assert_eq!(writable(&mut s), [Failed(Order::Move(80, Place::Trash)), say("I IDLE")]);
    }

    #[test]
    fn folders_by_their_names() {
        assert_eq!(readable("&AMk-l&AOk-ments supprim&AOk-s &- co"), "Éléments supprimés & co");
        assert_eq!(meant("&AMk-l&AOk-ments supprim&AOk-s", "/"), Some(Place::Trash));
        assert_eq!(meant("INBOX.Archive", "."), Some(Place::Archive));
        assert_eq!(meant("Archive/2024", "/"), None);
        for bad in ["&", "&AMk", "&-", "&!!-x"] {
            readable(bad);
        }
        assert_eq!(word("\"a \\\"b\" c"), Some(("a \"b".into(), " c")));
        assert_eq!(word("\"a"), None);
    }

    #[test]
    fn what_was_asked_for_is_given_back_when_the_line_drops() {
        let mut s = idling("MOVE", "* LIST (\\Trash) \"/\" T\r\n");
        s.order(7, Order::Move(80, Place::Trash));
        s.order(7, Order::Open(80));
        writable(&mut s);
        assert_eq!(s.undone(), [Order::Move(80, Place::Trash), Order::Open(80)]);
        assert!(s.undone().len() == 1 && Session::default().undone().is_empty());
    }

    #[test]
    fn login_is_quoted_and_rejection_is_distinct() {
        assert!(login("a@b.c", "a\nb").is_none());
        assert_eq!(login("a@b.c", "a\"b\\c").as_deref(), Some("L LOGIN \"a@b.c\" \"a\\\"b\\\\c\"\r\n"));
        assert_eq!(Session::default().receive(b"* OK\r\nL NO [AUTHENTICATIONFAILED] denied\r\n"), Err(Error::Rejected));
        let no = |why: &str| Session::default().receive(format!("* OK\r\nL NO {why}\r\n").as_bytes());
        assert_eq!(no("[ALERT] Application-specific password required: https://support.google.com/accounts/answer/185833 (Failure)"), Err(Error::AppPassword));
        assert_eq!(no("[ALERT] Your account is not enabled for IMAP use. Please visit your Gmail settings page. (Failure)"), Err(Error::ImapOff));
        assert_eq!(no("[UNAVAILABLE] Temporary problem"), Err(Error::Closed));
        // None of these says anything about the password.
        for later in [
            "[SERVERBUG] Internal error occurred",
            "Temporary authentication failure",
            "[OVERQUOTA] slow down",
            "Server Unavailable. 15",
            "Please try again later",
            "[ALERT] Account exceeded command or bandwidth limits. (Failure)",
        ] {
            assert_eq!(no(later), Err(Error::Closed), "{later}");
        }
        for wrong in ["Wrong password, please try again", "Account temporarily locked"] {
            assert_eq!(no(wrong), Err(Error::Rejected), "asked again and again it would lock the account");
        }
        assert_eq!(Session::default().receive(b"* BYE\r\n"), Err(Error::Closed));
        assert_eq!(Session::default().receive(&[b'a'; 17000]), Err(Error::Protocol));
    }

    #[test]
    fn account_settings() {
        assert_eq!(guess("test@GMAIL.COM"), "imap.gmail.com");
        assert_eq!(guess("test@personal.example"), "");
        let mx = |names: &[&str]| behind(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(mx(&["ASPMX.L.GOOGLE.COM.", "alt1.aspmx.l.google.com"]), Some("imap.gmail.com"));
        assert_eq!(mx(&["mx01.mail.icloud.com"]), Some("imap.mail.me.com"));
        assert_eq!(mx(&["mail.protonmail.ch"]), Some("127.0.0.1:1143"));
        assert!(microsoft("a@my.example", mx(&["my-example.mail.protection.outlook.com"]).unwrap()));
        assert_eq!(mx(&["mail.notgoogle.com", "mx.my.example"]), None);
        assert!(microsoft("test@outlook.com", ""));
        assert!(microsoft("test@example.com", "Outlook.Office365.com"));
        assert_eq!(bridge_port(guess("test@pm.me")), Some(1143));
        assert_eq!(bridge_port("127.0.0.1.evil.org:1143"), None);
        assert_eq!(bridge_port("192.168.1.1:1143"), None);
        let config = crate::config::Config::parse("[[mail.accounts]]\nuser='a@b.c'\nserver='imap.b.c'\npassword='not-stored'");
        assert!(!config.mail.accounts[0].enabled);
        assert!(valid(&config.mail.accounts[0]));
        assert!(!toml::to_string(&config).unwrap().contains("not-stored"));
    }

    #[test]
    fn where_to_read_and_answer_in_a_browser() {
        let of = |user: &str| Mailbox { user: user.into(), server: guess(user).into(), ..Default::default() };
        assert_eq!(page(&of("a@gmail.com"), "x+1@mail.fr").unwrap(), "https://mail.google.com/mail/?authuser=a%40gmail.com#search/rfc822msgid%3Ax%2B1%40mail.fr");
        assert_eq!(page(&of("a@orange.fr"), "x").unwrap(), "https://messagerie.orange.fr/");
        assert_eq!(page(&of("a@my.example"), "x"), None);
        let mut h = head(1, "Déjeuner & café?", true);
        assert_eq!(reply(&of("a@free.fr"), &h).unwrap(), "mailto:a@x.fr?subject=Re%3A%20D%C3%A9jeuner%20%26%20caf%C3%A9%3F");
        h.subject = "RE: x".into();
        assert!(reply(&of("a@gmail.com"), &h).unwrap().ends_with("&to=a%40x.fr&su=RE%3A%20x"));
        h.address = "nobody".into();
        assert_eq!(reply(&of("a@free.fr"), &h), None);
    }

    #[test]
    fn only_icloud_has_a_second_name() {
        let of = |user: &str, server: &str| Mailbox { user: user.into(), server: server.into(), ..Default::default() };
        assert_eq!(names(&of("ann@icloud.com", "imap.mail.me.com")), ["ann", "ann@icloud.com"]);
        assert_eq!(names(&of("ann@my.example", "imap.mail.me.com")), ["ann@my.example"]);
        assert_eq!(names(&of("ann@gmail.com", "imap.gmail.com")), ["ann@gmail.com"]);
    }

    #[test]
    fn three_mailboxes_round_trip_without_sharing_pins() {
        let mut config = crate::config::Config::default();
        assert!(config.mail.accounts.is_empty());
        for user in ["a@gmail.com", "b@icloud.com", "c@protonmail.com"] {
            let server = guess(user);
            let fingerprint = bridge_port(server).map(|_| "f1".repeat(32));
            let account = Mailbox { user: user.into(), server: server.into(), fingerprint, enabled: true, ..Default::default() };
            assert!(valid(&account));
            config.mail.accounts.push(account);
        }
        crate::boxes::colour(&mut config.mail.accounts);
        config.mail.accounts[1].name = "Family".into();
        assert_eq!(crate::config::Config::parse(&toml::to_string(&config).unwrap()).mail, config.mail);
        config.mail.accounts[2].server = "mail.example.com".into();
        assert!(!valid(&config.mail.accounts[2]));
        config.mail.accounts[2].server = "127.0.0.1:4143".into();
        assert!(valid(&config.mail.accounts[2]));
    }

    #[test]
    fn bridge_never_logs_in_before_pinned_tls() {
        let mut session = Session::bridge();
        assert_eq!(session.receive(b"* OK ready\r\n").unwrap(), [Send("S STARTTLS\r\n".into())]);
        assert_eq!(session.receive(b"S NO disabled\r\n"), Err(Error::Protocol));
        let mut session = Session::bridge();
        session.receive(b"* OK ready\r\n").unwrap();
        assert_eq!(session.receive(b"S OK upgrade\r\nL OK fake login\r\n* BYE\r\nL O").unwrap(), [Upgrade]);
        let pin = "ab".repeat(32);
        assert_eq!(session.verify(&pin, None), Ok(false));
        assert_eq!(session.verify(&pin, Some(&"cd".repeat(32))), Err(Error::ChangedCertificate));
        assert_eq!(session.verify(&pin, Some(&pin)), Ok(true));
        assert_eq!(session.receive(b"L OK real login\r\n").unwrap(), [Send("C CAPABILITY\r\n".into())]);
    }

    #[test]
    fn the_archive_is_the_one_furthest_out() {
        let list = |l: &[&str]| {
            let mut s = opened("MOVE", "");
            s.phase = Phase::Folders;
            for x in l {
                s.receive(format!("* LIST {x}\r\n").as_bytes()).unwrap();
            }
            s.folders.iter().map(|f| f.1.clone()).collect::<Vec<_>>()
        };
        assert_eq!(list(&[r#"() "/" "Projects/Old/Archive""#, r#"() "/" "Archive""#, r#"() "/" "Other Users/bob/Archive""#]), ["Archive"]);
        assert_eq!(list(&[r#"() "/" "Trash""#, r#"(\Trash) "/" "Mail/Bin""#, r#"() "/" "Deleted""#]), ["Mail/Bin"]);
    }
    #[test]
    fn a_code_does_not_wait_for_the_rest_of_its_mail() {
        let mut s = idling("", "");
        s.receive(b"* 171 EXISTS\r\nI OK\r\n").unwrap();
        let mail = message(171, 81, "", "BODY[]<0>", "From: Anne <a@x.fr>\r\nSubject: 482913 is your login code\r\n\r\nHello and welcome\r\n");
        let (first, rest) = mail.split_at(mail.find("Hello").unwrap() + 3);
        let told = [New(head(81, "482913 is your login code", false)), Code(81, "482913".into())];
        assert_eq!(s.receive(first.as_bytes()).unwrap(), told);
        // Once is enough.
        assert!(s.receive(rest.as_bytes()).unwrap().is_empty());
        assert_eq!(s.receive(b"F OK\r\n").unwrap(), [say("I IDLE")]);
        assert_eq!(s.mark(), Some(Mark { series: 7, next: 82 }));
    }

    #[test]
    fn a_server_that_forgets_is_asked_one_thing_after_the_other() {
        let mut s = idling("", "");
        s.receive(b"* 171 EXISTS\r\n").unwrap();
        assert!(!s.forgotten());
        s.receive(b"I OK\r\n").unwrap();
        assert!(s.forgotten() && s.timeout().as_secs() == 10);
        assert_eq!(s.elapsed(), Err(Error::Closed));
        let mut s = idling("", "");
        s.patient = true;
        assert_eq!(s.receive(b"* 171 EXISTS\r\n").unwrap(), [say("DONE")]);
        assert_eq!(s.receive(b"I OK\r\n").unwrap(), [Send(NEW.into())]);
        assert!(!s.forgotten());
    }

    #[test]
    fn a_line_that_may_be_dead_is_tried() {
        let mut s = idling("", "");
        assert_eq!(s.probe(), [Send(format!("DONE\r\n{NEW}"))]);
        assert_eq!(s.timeout().as_secs(), 5);
        assert!(s.probe().is_empty());
        assert_eq!(s.receive(b"I OK\r\nF OK\r\n").unwrap(), [say("I IDLE")]);
        s.receive(b"+ idling\r\n").unwrap();
        assert_eq!(s.timeout().as_secs(), 25 * 60);
        s.probe();
        assert_eq!(s.elapsed(), Err(Error::Closed));
    }

    #[test]
    fn what_came_while_the_line_was_down_is_new() {
        let begin = |mark, minutes: i64| {
            let now = head(80, "", false).at + minutes * 60;
            let mut s = Session::default().since(mark, now);
            s.receive(b"* OK\r\nL OK\r\n* CAPABILITY IDLE\r\nC OK\r\n* 170 EXISTS\r\n* OK [UIDVALIDITY 7] x\r\n* OK [UIDNEXT 81] x\r\nE OK\r\nD OK\r\n").unwrap();
            let two = message(169, 79, "", "BODY[]", &from("Old")) + &message(170, 80, "", "BODY[]", &from("New"));
            s.receive(format!("{two}H OK\r\n").as_bytes()).unwrap().pop().unwrap()
        };
        let mark = |series, next| Some(Mark { series, next });
        assert_eq!(begin(mark(7, 80), 2), Send(NEW.replace("81:", "80:")));
        assert_eq!(begin(mark(7, 81), 2), say("I IDLE"));
        // It is too old for a code, the numbers mean something else now, or nobody was there before.
        for (mark, minutes) in [(mark(7, 80), 20), (mark(6, 80), 2), (None, 2)] {
            assert_eq!(begin(mark, minutes), say("I IDLE"));
        }
    }

    #[test]
    fn asking_again_and_again() {
        let mut s = Session::asking(Mark { series: 7, next: 81 });
        assert_eq!(s.receive(b"* OK\r\n").unwrap(), [Login]);
        let anew = Send(format!("E EXAMINE INBOX\r\n{NEW}"));
        assert_eq!(s.receive(b"L OK\r\n").unwrap(), [anew]);
        let inbox = b"* 170 EXISTS\r\n* OK [UIDVALIDITY 7] x\r\n* OK [UIDNEXT 85] x\r\nE OK\r\nF OK\r\n";
        assert!(s.receive(inbox).unwrap().is_empty() && s.way() == Way::Opened);
        assert_eq!(s.timeout().as_secs(), 1);
        assert_eq!(s.elapsed().unwrap(), Send(format!("N NOOP\r\n{NEW}")));
        let code = message(171, 81, "", "BODY[]<0>", &from("482913 is your login code"));
        let got = s.receive(format!("* 171 EXISTS\r\nN OK\r\n{code}F OK\r\n").as_bytes()).unwrap();
        assert_eq!(got, [New(head(81, "482913 is your login code", false)), Code(81, "482913".into())]);
        assert_eq!(s.elapsed().unwrap(), Send(format!("E EXAMINE INBOX\r\n{}", NEW.replace("81:", "82:"))));
        assert_eq!(s.receive(b"* OK [UIDVALIDITY 8] x\r\n"), Err(Error::Closed));
    }

    /// One small question at a time, and nothing more as long as nothing has come.
    #[test]
    fn asking_quietly() {
        let mut s = Session { quiet: true, ..Session::asking(Mark { series: 7, next: 81 }) };
        s.receive(b"* OK\r\nL OK\r\n").unwrap();
        assert!(s.receive(b"* 170 EXISTS\r\n* OK [UIDVALIDITY 7] x\r\n* OK [UIDNEXT 81] x\r\nE OK\r\nF OK\r\n").unwrap().is_empty() && s.resting());
        assert_eq!(s.elapsed().unwrap(), say("N NOOP"));
        assert!(s.receive(b"N OK\r\n").unwrap().is_empty() && s.resting());
        let status = say("U STATUS INBOX (UIDNEXT)");
        assert_eq!(s.elapsed().unwrap(), status);
        assert!(s.receive(b"* STATUS \"INBOX\" (UIDNEXT 81)\r\nU OK\r\n").unwrap().is_empty() && s.resting());
        // The first way.
        assert_eq!(s.elapsed().unwrap(), say("N NOOP"));
        assert_eq!(s.receive(b"* 171 EXISTS\r\nN OK\r\n").unwrap(), [Send(NEW.into())]);
        let code = |n, uid| message(n, uid, "", "BODY[]<0>", &from("482913 is your login code"));
        let got = s.receive(format!("{}F OK\r\n", code(171, 81)).as_bytes()).unwrap();
        assert!(got.len() == 2 && got[1] == Code(81, "482913".into()) && s.way() == Way::Noop && s.resting());
        // The other one. The inbox is opened anew, or this connection would not see what the server has counted.
        assert_eq!(s.elapsed().unwrap(), status);
        let anew = Send(format!("E EXAMINE INBOX\r\n{}", NEW.replace("81:", "82:")));
        assert_eq!(s.receive(b"* STATUS \"INBOX\" (UIDNEXT 84)\r\nU OK\r\n").unwrap(), [anew]);
        let got = s.receive(format!("* 172 EXISTS\r\n* OK [UIDVALIDITY 7] x\r\nE OK\r\n{}F OK\r\n", code(172, 82)).as_bytes()).unwrap();
        assert!(got.len() == 2 && s.way() == Way::Status && s.resting());
        // The number 83 is not there: a filter has put it elsewhere. Nobody runs after it for ever.
        s.elapsed().unwrap();
        s.receive(b"N OK\r\n").unwrap();
        assert_eq!(s.elapsed().unwrap(), status);
        assert!(s.receive(b"* STATUS INBOX (UIDNEXT 84)\r\nU OK\r\n").unwrap().is_empty() && s.resting());
        // Somebody waits for a code now: all in one breath.
        s.quiet = false;
        assert_eq!(s.elapsed().unwrap(), Send(format!("N NOOP\r\n{}", NEW.replace("81:", "83:"))));
        assert_eq!(s.receive(b"N NO [LIMIT] too many\r\n"), Err(Error::Closed));
    }

    #[test]
    fn a_no_is_not_the_end() {
        let mut s = idling("", "");
        // Google says so when a message cannot be had right now.
        assert_eq!(s.receive(b"* 171 EXISTS\r\nI OK\r\n").unwrap(), [Send(format!("DONE\r\n{NEW}"))]);
        assert_eq!(s.receive(b"F NO Some messages could not be FETCHed (Failure)\r\n").unwrap(), [say("I IDLE")]);
        let mut s = Session { phase: Phase::Examine, ..Session::default() };
        assert_eq!(s.receive(b"E NO [UNAVAILABLE] try later\r\n"), Err(Error::Closed));
    }
}
