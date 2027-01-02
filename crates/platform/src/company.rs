// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Who is in the voice channel: the line to the Discord on this computer, over the pipe it has for other programs, and the key
//! to it. One thread does it, and sleeps while there is no call. What is said and what it means is in `core/company.rs`.
//!
//! Nothing that comes over this line is written down, printed or passed on to anybody but the bar. Only which devices were chosen
//! is, for as long as the call lasts.
use crate::image::{self, Pixels};
use crate::tube::End;
use crate::{secret, util, web, Post};
use smooth_core::company::{self as says, Ask, Frames, Held, News, Room, Said, Sound, Tokens, Trouble, ALWAYS, BROAD, PEOPLE, RPC, SPEECH};
use smooth_core::line::MOVES;
use smooth_core::spotify::base64url;
use smooth_core::voice::{is_client, Voice};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::IO::CancelIoEx;

/// How long somebody has to answer the window Discord shows.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
/// And how long Discord has for everything else.
const ANSWER: Duration = Duration::from_secs(10);
/// Somebody looks at the tick while it goes to another device.
const TAKEN: Duration = Duration::from_secs(5);
/// It did not work: again after that long, then after twice as long, up to a minute.
const AGAIN: Duration = Duration::from_secs(2);
const LIMIT: usize = 64 << 10;

/// How much somebody can see of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Want {
    #[default]
    Nothing,
    /// Only the switches.
    Voice,
    /// Who is there. Nobody hears who speaks.
    People,
    Speech,
}

pub enum Event {
    /// The Client ID that is connected now, and whether it may choose the devices.
    Signed(Result<(String, bool), Trouble>),
    /// Who we are, and the channel we are in.
    Room(Option<String>, Option<Room>),
    /// Everybody who speaks right now.
    Speaking(Vec<String>),
    Voice(Option<Voice>),
    /// Whether the devices may be chosen, and which there are if so.
    Sound(Option<bool>, Option<Sound>),
    /// The microphone (`true`) or output that was asked for is in use, or is not.
    Taken(bool, bool),
    /// What was chosen for this call and has to stay so.
    Held(Held),
    Slipped(Slip),
    /// It will not work again by itself.
    Stopped(Trouble),
    /// Whether the key is gone.
    Forgotten(bool),
}

/// What Discord has done of itself, in the middle of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slip {
    /// It has gone back to its own microphone (`true`) or output.
    Back(bool),
    /// The microphone was off, and is not any more.
    Open,
}

enum Cmd {
    Link(String, u64),
    Take(bool, String),
    Hold(Held),
    Want(String, Want),
    Forget(String),
    /// What came over the line of this number, and that it is dead.
    Came(u64, u32, Vec<u8>),
    Gone(u64),
    End,
}

/// The way to the thread.
pub struct Company {
    tx: Sender<Cmd>,
    /// Counts the times somebody connects. One that is not the latest gives up.
    turn: Arc<AtomicU64>,
}
impl Company {
    pub fn start(post: Post<Event>) -> Company {
        Company::with(post, Hosts::default(), PATIENCE)
    }
    fn with(post: Post<Event>, hosts: Hosts, patience: Duration) -> Company {
        let (tx, rx) = channel();
        let turn = Arc::new(AtomicU64::new(0));
        let line = Line {
            rx,
            tx: tx.clone(),
            post,
            hosts,
            patience,
            turn: turn.clone(),
            later: VecDeque::new(),
            client: String::new(),
            want: Want::Nothing,
            access: None,
            unsaved: None,
            stopped: false,
            broad: false,
            wire: None,
            wires: 0,
            asks: 0,
            again: None,
            pause: AGAIN,
            at: None,
            loud: false,
            asked: false,
            held: Held::default(),
            fresh: [None; 2],
            wish: [const { None }; 2],
            warned: false,
            granted: false,
            now: Known::default(),
            told: Known::default(),
            noted: Held::default(),
        };
        util::thread("company", move || line.run());
        Company { tx, turn }
    }
    pub fn link(&self, client: String) {
        let _ = self.tx.send(Cmd::Link(client, self.turn.fetch_add(1, SeqCst) + 1));
    }
    pub fn give_up(&self) {
        self.turn.fetch_add(1, SeqCst);
    }
    pub fn want(&self, client: &str, w: Want) {
        let _ = self.tx.send(Cmd::Want(client.into(), w));
    }
    /// Speak into this microphone (`true`), or listen on this output, for as long as the call lasts.
    pub fn take(&self, mic: bool, id: String) {
        let _ = self.tx.send(Cmd::Take(mic, id));
    }
    /// What was chosen for this call before we were started again.
    pub fn hold(&self, h: Held) {
        let _ = self.tx.send(Cmd::Hold(h));
    }
    pub fn forget(&self, client: String) {
        self.give_up();
        let _ = self.tx.send(Cmd::Forget(client));
    }
}
impl Drop for Company {
    fn drop(&mut self) {
        self.give_up();
        let _ = self.tx.send(Cmd::End);
    }
}

struct Hosts {
    token: String,
    /// The pipes, without their number.
    pipe: String,
    /// Only what Discord itself has opened.
    real: bool,
}
impl Default for Hosts {
    fn default() -> Self {
        Hosts { token: says::TOKEN.into(), pipe: r"\\.\pipe\discord-ipc-".into(), real: true }
    }
}
impl Hosts {
    /// Every Discord that runs. Programs that do as if they were one get to see no key.
    fn open(&self) -> Vec<End> {
        let one = |n: u32| {
            let name = HSTRING::from(format!("{}{n}", self.pipe));
            // It may learn who we are, but not act in our name.
            let how = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
            let end = End(unsafe { CreateFileW(&name, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, how, None) }.ok()?);
            let mut pid = 0;
            let mut real = || unsafe { GetNamedPipeServerProcessId(end.0, &mut pid) }.is_ok() && util::process_path(pid).is_some_and(|p| is_client(&p));
            (!self.real || real()).then_some(end)
        };
        (0..10).filter_map(one).collect()
    }
}

/// An open line. A thread of its own reads what comes, for a pipe says nothing on its own.
struct Wire {
    number: u64,
    end: Arc<End>,
    over: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}
impl Wire {
    fn new(end: End, number: u64, to: Sender<Cmd>) -> Wire {
        let (end, over) = (Arc::new(end), Arc::new(AtomicBool::new(false)));
        let (from, stop) = (end.clone(), over.clone());
        let reader = std::thread::Builder::new().name("company line".into()).stack_size(256 << 10).spawn(move || {
            let (mut f, mut b) = (Frames::default(), vec![0u8; 16 << 10]);
            'all: while !stop.load(SeqCst) {
                match (&*from).read(&mut b) {
                    Ok(n) if n > 0 => f.push(&b[..n]),
                    _ => break,
                }
                loop {
                    match f.take() {
                        Ok(Some((op, body))) => _ = to.send(Cmd::Came(number, op, body)),
                        Ok(None) => break,
                        Err(()) => break 'all,
                    }
                }
            }
            let _ = to.send(Cmd::Gone(number));
        });
        Wire { number, end, over, reader: reader.ok() }
    }
}
impl Drop for Wire {
    fn drop(&mut self) {
        self.over.store(true, SeqCst);
        // It may be about to read again just now, so once is not enough.
        while self.reader.as_ref().is_some_and(|r| !r.is_finished()) {
            let _ = unsafe { CancelIoEx(self.end.0, None) };
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Why a question has no answer: Discord said no, or is not there any more.
enum No {
    Said(Trouble),
    Lost(Trouble),
}
impl No {
    fn why(self) -> Trouble {
        match self {
            No::Said(t) | No::Lost(t) => t,
        }
    }
}

#[derive(Clone, Default, PartialEq)]
struct Known {
    me: Option<String>,
    room: Option<Room>,
    speaking: Vec<String>,
    voice: Option<Voice>,
    /// Discord lets us choose the devices.
    right: Option<bool>,
    sound: Option<Sound>,
}

/// There is no way to print it: it holds keys.
struct Line {
    rx: Receiver<Cmd>,
    tx: Sender<Cmd>,
    post: Post<Event>,
    hosts: Hosts,
    patience: Duration,
    turn: Arc<AtomicU64>,
    /// What was asked of us while we waited for something else.
    later: VecDeque<Cmd>,
    client: String,
    want: Want,
    /// Good for a week; it is never written down.
    access: Option<(String, Instant)>,
    /// A new key Windows did not want to keep. The old one is void, so this has to do until the end.
    unsaved: Option<String>,
    stopped: bool,
    /// Reading alone was not enough for the list of people.
    broad: bool,
    wire: Option<Wire>,
    wires: u64,
    asks: u64,
    again: Option<Instant>,
    pause: Duration,
    /// The channel whose people we hear of, whether we hear them speak, and whether the list of them is up to date.
    at: Option<String>,
    loud: bool,
    asked: bool,
    /// What was chosen. Discord goes back to its own when the line is cut, so it outlasts the line, but not the call.
    held: Held,
    /// When that was. What Discord takes back at once was no choice of anybody.
    fresh: [Option<Instant>; 2],
    /// What was chosen while there was no line, or over which it broke, and whether that has happened before. The next one takes
    /// it along.
    wish: [Option<(String, bool)>; 2],
    /// Somebody was told that it is lost.
    warned: bool,
    /// The keys came with the right to choose devices.
    granted: bool,
    now: Known,
    told: Known,
    noted: Held,
}

fn target(client: &str) -> String {
    format!("ButterSmooth/Discord/{client}")
}

impl Line {
    fn run(mut self) {
        loop {
            let first = match self.later.pop_front() {
                Some(c) => Some(c),
                None => match self.again {
                    Some(t) => match self.rx.recv_timeout(t.saturating_duration_since(Instant::now())) {
                        Ok(c) => Some(c),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => return,
                    },
                    None => match self.rx.recv() {
                        Ok(c) => Some(c),
                        Err(_) => return,
                    },
                },
            };
            // Of many that speak at once all is heard before anything is said.
            let mut next = first;
            while let Some(c) = next {
                if matches!(c, Cmd::End) {
                    return;
                }
                self.obey(c);
                next = self.later.pop_front().or_else(|| self.rx.try_recv().ok());
            }
            self.tend();
            // Once more, if the line broke over it. Each breaks one at most, so this ends.
            while self.wish.iter().any(Option::is_some) {
                self.wishes();
                self.tend();
            }
            self.tell();
        }
    }
    fn obey(&mut self, c: Cmd) {
        match c {
            Cmd::Want(client, w) => {
                if client != self.client {
                    self.change(client);
                }
                if w > self.want && self.wire.is_none() {
                    // A call begins: Discord may well be there now.
                    (self.again, self.pause) = (None, AGAIN);
                }
                self.want = w;
                if w == Want::Nothing {
                    // The call is over, and with it what was chosen for it.
                    (self.held, self.fresh, self.warned) = Default::default();
                }
            }
            Cmd::Take(mic, id) => {
                if self.wire.is_none() {
                    // Somebody waits for it, so the next line is not put off.
                    self.again = None;
                }
                self.wish[!mic as usize] = Some((id, false));
            }
            Cmd::Hold(h) => {
                self.held = h.clone();
                self.noted = h;
                if self.wire.is_some() {
                    self.again_as_before();
                }
            }
            Cmd::Link(client, turn) => {
                let r = self.link(&client, turn);
                self.close();
                // Whoever gave up does not want to hear how it ended.
                if self.turn.load(SeqCst) == turn {
                    (self.post)(Event::Signed(r.map(|()| (client, self.granted))));
                } else if r.is_ok() {
                    self.erase(&client);
                }
            }
            Cmd::Forget(client) => {
                if client == self.client {
                    self.change(String::new());
                }
                let gone = self.erase(&client);
                (self.post)(Event::Forgotten(gone));
            }
            Cmd::Came(n, op, body) => {
                if let Some(Err(_)) = self.came(n, op, &body) {
                    self.lost();
                }
            }
            Cmd::Gone(n) if self.wire.as_ref().is_some_and(|w| w.number == n) => self.lost(),
            Cmd::Gone(_) | Cmd::End => {}
        }
    }
    fn change(&mut self, client: String) {
        self.close();
        (self.client, self.access, self.unsaved, self.stopped, self.broad) = (client, None, None, false, false);
        (self.again, self.pause) = (None, AGAIN);
        (self.held, self.fresh, self.warned, self.granted) = Default::default();
    }
    /// Take back what was allowed, and throw the key away.
    fn erase(&mut self, client: &str) -> bool {
        if let Some(key) = secret::read(&target(client), str::to_owned) {
            let _ = self.form(&format!("{}/revoke", self.hosts.token), &says::revoke(client, &key));
        }
        secret::forget(&target(client))
    }

    // The line.

    fn close(&mut self) {
        self.wire = None;
        (self.at, self.loud, self.asked, self.now) = (None, false, false, Known::default());
    }
    fn lost(&mut self) {
        self.close();
        self.again = Some(Instant::now() + self.pause);
        self.pause = (self.pause * 2).min(Duration::from_secs(60));
    }
    /// See to it that we hear what is wanted, and nothing else.
    fn tend(&mut self) {
        if self.want == Want::Nothing || self.client.is_empty() || self.stopped {
            self.close();
            self.again = None;
            return;
        }
        if self.wire.is_none() {
            if self.again.is_some_and(|t| t > Instant::now()) {
                return;
            }
            self.again = None;
            match self.connect() {
                Ok(()) => self.pause = AGAIN,
                Err(t) => {
                    // Discord is on its own devices now, and for longer than a moment. Or it was closed, and the call is over: that
                    // is known a few seconds later.
                    if t != Trouble::NoDiscord || self.pause > AGAIN * 2 {
                        self.slipped();
                    }
                    return self.failed(t);
                }
            }
        }
        if let Err(t) = self.settle() {
            self.failed(t);
        }
    }
    fn failed(&mut self, t: Trouble) {
        if t.passes() {
            return self.lost();
        }
        self.slipped();
        self.close();
        self.stopped = true;
        (self.post)(Event::Stopped(t));
    }
    fn tell(&mut self) {
        let (now, was) = (&self.now, &self.told);
        if (&now.me, &now.room) != (&was.me, &was.room) {
            (self.post)(Event::Room(now.me.clone(), now.room.clone()));
        }
        if now.speaking != was.speaking {
            (self.post)(Event::Speaking(now.speaking.clone()));
        }
        if now.voice != was.voice {
            (self.post)(Event::Voice(now.voice));
        }
        if (now.right, &now.sound) != (was.right, &was.sound) {
            (self.post)(Event::Sound(now.right, now.sound.clone()));
        }
        self.told = self.now.clone();
        if let Some(v) = self.now.voice {
            self.held.muted = v.muted;
        }
        // Whether the microphone is on is worth a note only beside a choice.
        if self.held != self.noted && (self.held.any() || self.noted.any()) {
            self.noted = self.held.clone();
            (self.post)(Event::Held(self.held.clone()));
        }
    }

    // The devices.

    /// Somebody has chosen some. By now there is a line, or there will not be one soon. Each gets an answer.
    fn wishes(&mut self) {
        for (i, mic) in [(0, true), (1, false)] {
            let Some((id, before)) = self.wish[i].take() else { continue };
            let there = self.now.sound.as_ref().is_some_and(|s| s[i].devices.iter().any(|d| d.0 == id));
            let r = if there { self.set(mic, &id) } else { Ok(false) };
            if r == Err(Trouble::NoDiscord) && !before {
                self.again = None;
                self.wish[i] = Some((id, true));
                // The other one needs a line, too.
                return;
            }
            let done = r == Ok(true);
            if done {
                self.held.devices[i] = Some(id);
                self.fresh[i] = Some(Instant::now());
            }
            self.tell();
            (self.post)(Event::Taken(mic, done));
        }
    }
    /// Let Discord use it, and see whether it does. If it does not answer, it is let go. `Err`: there is no line any more.
    fn set(&mut self, mic: bool, id: &str) -> Result<bool, Trouble> {
        let r = self.ask_for(Ask::Take(mic, id), TAKEN, None).and_then(|v| match says::sound(&v) {
            Some(s) => Ok(Some(s)),
            None => self.ask_for(Ask::Voice, TAKEN, None).map(|v| says::sound(&v)),
        });
        match r {
            Ok(s) => {
                self.now.sound = s;
                Ok(self.now.sound.as_ref().is_some_and(|s| s[!mic as usize].chosen == id))
            }
            Err(No::Said(Trouble::NotEnough)) => {
                (self.now.right, self.now.sound) = (Some(false), None);
                Ok(false)
            }
            Err(No::Said(_)) => Ok(false),
            Err(No::Lost(t)) => {
                self.lost();
                Err(t)
            }
        }
    }
    /// The choice is lost, and not only for a moment.
    fn slipped(&mut self) {
        if self.held.any() && !std::mem::replace(&mut self.warned, true) {
            for (i, mic) in [(0, true), (1, false)] {
                if self.held.devices[i].is_some() {
                    (self.post)(Event::Slipped(Slip::Back(mic)));
                }
            }
        }
    }
    /// The line is new, and Discord has gone back to what it had.
    fn again_as_before(&mut self) {
        if self.held.muted && self.held.any() && self.now.voice.is_some_and(|v| !v.muted) {
            (self.post)(Event::Slipped(Slip::Open));
        }
        for (i, mic) in [(0, true), (1, false)] {
            let Some(id) = self.held.devices[i].clone() else { continue };
            let is = |s: &Self| s.now.sound.as_ref().is_some_and(|s| s[i].chosen == id);
            if !is(self) && self.set(mic, &id) != Ok(true) {
                // The line may have been lost over it. Then there is another try with the next one.
                if self.wire.is_some() {
                    self.held.devices[i] = None;
                }
                if !std::mem::replace(&mut self.warned, self.wire.is_none()) {
                    (self.post)(Event::Slipped(Slip::Back(mic)));
                }
            }
        }
        if self.wire.is_some() {
            self.warned = false;
        }
    }
    /// Discord tells of its devices. Whoever chose another one in Discord itself has the last word.
    fn sounds(&mut self, s: Sound) {
        if self.now.right != Some(true) {
            return;
        }
        for (i, mic) in [(0, true), (1, false)] {
            if self.held.devices[i].as_ref().is_some_and(|id| *id != s[i].chosen) {
                self.held.devices[i] = None;
                if self.fresh[i].take().is_some_and(|t| t.elapsed() < Duration::from_millis(MOVES)) {
                    self.now.sound = Some(s.clone());
                    self.tell();
                    (self.post)(Event::Taken(mic, false));
                }
            }
        }
        self.now.sound = Some(s);
    }

    /// A message has come. `None`: it was news, or nothing for us.
    fn came(&mut self, n: u64, op: u32, body: &[u8]) -> Option<Result<Said, Trouble>> {
        let wire = self.wire.as_ref().filter(|w| w.number == n)?;
        match op {
            says::PING => _ = (&*wire.end).write_all(&says::frame(says::PONG, body)),
            says::CLOSE => return Some(Err(says::hung_up(body))),
            says::TALK => match says::read(body) {
                Said::News(n) => self.heard(n),
                Said::Other => {}
                said => return Some(Ok(said)),
            },
            _ => {}
        }
        None
    }
    fn heard(&mut self, n: News) {
        match n {
            News::Moved(to) => self.asked &= to == self.at,
            News::Voice(v, s) => {
                self.now.voice = v.or(self.now.voice);
                if let Some(s) = s {
                    self.sounds(s);
                }
            }
            News::Speaks(id, on) => {
                self.now.speaking.retain(|s| *s != id);
                if on && self.loud {
                    self.now.speaking.push(id);
                }
            }
            n => {
                if let News::Left(id) = &n {
                    self.now.speaking.retain(|s| s != id);
                }
                if let Some(r) = &mut self.now.room {
                    r.hear(&n);
                }
            }
        }
    }
    /// The next answer. What is not one is seen to on the way, or later. `turn`: somebody may give up on it.
    fn next(&mut self, until: Instant, turn: Option<u64>) -> Result<Said, No> {
        loop {
            if turn.is_some_and(|t| self.turn.load(SeqCst) != t) {
                return Err(No::Lost(Trouble::TimedOut));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(No::Lost(Trouble::TimedOut));
            }
            match self.rx.recv_timeout(if turn.is_some() { left.min(Duration::from_millis(200)) } else { left }) {
                Ok(Cmd::Came(n, op, body)) => match self.came(n, op, &body) {
                    Some(Ok(said)) => return Ok(said),
                    Some(Err(t)) => return Err(No::Lost(t)),
                    None => {}
                },
                Ok(Cmd::Gone(n)) if self.wire.as_ref().is_some_and(|w| w.number == n) => return Err(No::Lost(Trouble::NoDiscord)),
                Ok(Cmd::Gone(_)) => {}
                Ok(c) => self.later.push_back(c),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(No::Lost(Trouble::TimedOut)),
            }
        }
    }
    fn write(&self, b: &[u8]) -> Result<(), No> {
        let gone = || No::Lost(Trouble::NoDiscord);
        (&*self.wire.as_ref().ok_or_else(gone)?.end).write_all(b).map_err(|_| gone())
    }
    fn ask(&mut self, a: Ask) -> Result<serde_json::Value, No> {
        self.ask_for(a, ANSWER, None)
    }
    fn ask_for(&mut self, a: Ask, time: Duration, turn: Option<u64>) -> Result<serde_json::Value, No> {
        self.asks += 1;
        let n = self.asks;
        self.write(&a.frame(n))?;
        let until = Instant::now() + time;
        loop {
            match self.next(until, turn)? {
                Said::Answer(m, v) if m == n => return Ok(v),
                Said::Refused(m, t) if m == n => return Err(No::Said(t)),
                _ => {}
            }
        }
    }
    /// Go in at one of the doors and say who we are.
    fn greet(&mut self, end: End, client: &str) -> Result<(), No> {
        self.close();
        self.wires += 1;
        self.wire = Some(Wire::new(end, self.wires, self.tx.clone()));
        self.write(&says::hello(client))?;
        let until = Instant::now() + ANSWER;
        loop {
            if let Said::Ready(me) = self.next(until, None)? {
                self.now.me = me;
                return Ok(());
            }
        }
    }
    fn sign_in(&mut self, key: &str) -> Result<(), No> {
        let v = self.ask(Ask::SignIn(key))?;
        if let Some(me) = v["user"]["id"].as_str() {
            self.now.me = Some(me.into());
        }
        self.granted = says::may_choose(&v).unwrap_or(self.granted);
        self.now.right = Some(self.granted);
        Ok(())
    }
    /// With the key we have. Of several Discords the one that is in a channel.
    fn connect(&mut self) -> Result<(), Trouble> {
        let mut fresh = self.access.is_none();
        loop {
            let ends = self.hosts.open();
            if ends.is_empty() {
                return Err(Trouble::NoDiscord);
            }
            let (key, client) = (self.key()?, self.client.clone());
            let (many, mut left, mut last) = (ends.len() > 1, ends.len(), Trouble::NoDiscord);
            for end in ends {
                left -= 1;
                let r = self.greet(end, &client).and_then(|()| self.sign_in(&key));
                let r = r.and_then(|()| if many && left > 0 { self.ask(Ask::Channel).map(|v| v.is_null()) } else { Ok(false) });
                match r {
                    Ok(false) => {
                        for what in ALWAYS {
                            self.ask(Ask::Hear(what, None, true)).map_err(No::why)?;
                        }
                        let v = self.ask(Ask::Voice).map_err(No::why)?;
                        self.now.voice = says::voice(&v);
                        self.now.sound = says::sound(&v).filter(|_| self.granted);
                        self.again_as_before();
                        return if self.wire.is_some() { Ok(()) } else { Err(Trouble::TimedOut) };
                    }
                    Ok(true) => {}
                    Err(no) => last = no.why(),
                }
            }
            // The key may have been taken back before its time. A new one is worth one try.
            if last != Trouble::Expired || std::mem::replace(&mut fresh, true) {
                self.close();
                return Err(last);
            }
            self.access = None;
        }
    }
    /// Hear of the people where we are now, and of nobody else.
    fn settle(&mut self) -> Result<(), Trouble> {
        while self.want >= Want::People && !self.asked {
            self.asked = true;
            let room = Room::read(&self.ask(Ask::Channel).map_err(No::why)?);
            let id = room.as_ref().map(|r| r.id.clone());
            if id != self.at {
                self.leave()?;
                if let Some(c) = &id {
                    self.hear(&PEOPLE, c, true)?;
                }
                // Somebody may have come while we asked, so the list is asked for once more.
                self.asked = id.is_none();
                self.at = id;
            }
            self.now.room = room;
        }
        if self.want < Want::People {
            self.leave()?;
            (self.asked, self.now.room) = (false, None);
        }
        let loud = self.want == Want::Speech;
        if let Some(c) = self.at.clone().filter(|_| loud != self.loud) {
            self.loud = loud;
            self.hear(&SPEECH, &c, loud)?;
            self.now.speaking.clear();
        }
        Ok(())
    }
    fn leave(&mut self) -> Result<(), Trouble> {
        if let Some(c) = self.at.take() {
            self.hear(&PEOPLE, &c, false)?;
            if std::mem::take(&mut self.loud) {
                self.hear(&SPEECH, &c, false)?;
            }
        }
        self.now.speaking.clear();
        Ok(())
    }
    fn hear(&mut self, what: &[&'static str], c: &str, on: bool) -> Result<(), Trouble> {
        for w in what {
            match self.ask(Ask::Hear(w, Some(c), on)) {
                // A channel that is gone cannot be left.
                Err(No::Said(_)) if !on => {}
                r => _ = r.map_err(No::why)?,
            }
        }
        Ok(())
    }

    // Keys.

    fn form(&self, url: &str, form: &str) -> Result<web::Reply, Trouble> {
        web::send("POST", url, "Content-Type: application/x-www-form-urlencoded\r\n", form.as_bytes(), LIMIT).map_err(|_| Trouble::Offline)
    }
    fn tokens(&self, form: &str, again: bool) -> Result<Tokens, Trouble> {
        let r = self.form(&self.hosts.token, form)?;
        match r.status {
            200 => says::tokens(&r.body).ok_or(Trouble::Discord),
            s => Err(says::no_tokens(s, &r.body, again)),
        }
    }
    fn key(&mut self) -> Result<String, Trouble> {
        if let Some((key, _)) = self.access.as_ref().filter(|(_, until)| *until > Instant::now()) {
            return Ok(key.clone());
        }
        let kept = self.unsaved.clone().or_else(|| secret::read(&target(&self.client), str::to_owned)).ok_or(Trouble::Expired)?;
        let t = match self.tokens(&says::refresh(&self.client, &kept), true) {
            Ok(t) => t,
            Err(t) => {
                // It will never work again. After anything else it may.
                if t == Trouble::Expired {
                    self.unsaved = None;
                    secret::forget(&target(&self.client));
                }
                return Err(t);
            }
        };
        if t.refresh != kept {
            self.unsaved = (!secret::keep(&target(&self.client), t.refresh.clone())).then_some(t.refresh);
        }
        self.granted = t.chooses;
        self.access = Some((t.access.clone(), Instant::now() + Duration::from_secs(t.lasts.saturating_sub(60))));
        Ok(t.access)
    }

    // Connecting for the first time.

    fn link(&mut self, client: &str, turn: u64) -> Result<(), Trouble> {
        self.close();
        let again = std::mem::take(&mut self.broad) && self.client == client;
        let mut scopes = if again { BROAD } else { RPC };
        // It reads already, and goes on with that if there is no more to be had.
        let reads = secret::read(&target(client), str::len).is_some();
        loop {
            match self.allow(client, scopes, turn) {
                Err(Trouble::NotEnough) if scopes == RPC => scopes = BROAD,
                Err(Trouble::Tester) if reads => return Err(Trouble::NoChoice),
                r => {
                    self.broad = r == Err(Trouble::NotEnough);
                    return r;
                }
            }
        }
    }
    fn allow(&mut self, client: &str, scopes: &[&str], turn: u64) -> Result<(), Trouble> {
        let mut last = Trouble::NoDiscord;
        for end in self.hosts.open() {
            match self.greet(end, client) {
                Ok(()) => return self.admit(client, scopes, turn),
                Err(no) => last = no.why(),
            }
        }
        Err(last)
    }
    fn admit(&mut self, client: &str, scopes: &[&str], turn: u64) -> Result<(), Trouble> {
        let (raw, state) = util::random::<48>().zip(util::random::<24>()).ok_or(Trouble::Discord)?;
        let (verifier, state) = (base64url(&raw), base64url(&state));
        let challenge = util::digest(verifier.as_bytes()).ok_or(Trouble::Discord)?;
        let v = self.ask_for(Ask::Allow { client, scopes, challenge: &challenge, state: &state }, self.patience, Some(turn)).map_err(No::why)?;
        let code = v["code"].as_str().ok_or(Trouble::Discord)?;
        let first = self.tokens(&says::exchange(client, code, &verifier), false)?;
        // Renewed at once: whether that works is seen now, and not in a week.
        let t = self.tokens(&says::refresh(client, &first.refresh), true).map_err(|t| if t == Trouble::Expired { Trouble::Public } else { t })?;
        self.granted = t.chooses;
        let enough = self.sign_in(&t.access).and_then(|()| self.ask(Ask::Channel));
        if let Err(no) = enough {
            let _ = self.form(&format!("{}/revoke", self.hosts.token), &says::revoke(client, &t.refresh));
            return Err(no.why());
        }
        if !secret::keep(&target(client), t.refresh) {
            return Err(Trouble::NotSaved);
        }
        let granted = self.granted;
        self.change(client.into());
        self.granted = granted;
        self.access = Some((t.access, Instant::now() + Duration::from_secs(t.lasts.saturating_sub(60))));
        Ok(())
    }
}

/// The picture of somebody, if it is where Discord keeps those. It is in memory and nowhere else.
pub fn picture(url: &str) -> Option<Pixels> {
    if !says::is_picture(url) {
        return None;
    }
    let b = web::send("GET", url, "", &[], 2 << 20).ok().filter(|r| r.status == 200)?.body;
    image::decode(&b, 64).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::Mutex;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Pipes::*;
    use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};

    /// What the Discord of a test is like, and what it was asked.
    #[derive(Default)]
    struct Play {
        /// Everybody in the channel, and which channel that is.
        room: Option<Value>,
        voice: (bool, bool),
        /// The devices it is set to by its owner, those an app has set, and whether it does as an app says. Both ends have
        /// `default`, `a` and `b`.
        own: [String; 2],
        set: [Option<String>; 2],
        stubborn: bool,
        /// It hangs up when it is asked to go to another device.
        cut: bool,
        /// What was sent to it to set, word for word.
        sent: Vec<Value>,
        /// What the key is good for, whatever was asked for. And it does not know the right to choose.
        grants: Option<&'static str>,
        given: String,
        reads_only: bool,
        /// Unapproved personal app: `rpc` is allowed, `rpc.voice.*` is refused with `invalid_scope`.
        personal: bool,
        /// It says no to these.
        no: Vec<(&'static str, i64, &'static str)>,
        /// The list of people takes more than reading.
        strict: bool,
        asked: Vec<String>,
        scopes: Vec<String>,
        heard: Vec<(String, bool)>,
        keys: Vec<String>,
        /// Every message in pieces of that many bytes.
        piece: usize,
        // The other service, for the keys.
        public: bool,
        void: bool,
        made: u32,
        forms: Vec<String>,
    }
    struct Fake {
        play: Arc<Mutex<Play>>,
        lines: Arc<Mutex<Vec<Arc<End>>>>,
        hosts: (String, String),
        client: String,
    }
    fn send(end: &End, piece: usize, op: u32, v: &Value) {
        let all = says::frame(op, v.to_string().as_bytes());
        for b in all.chunks(piece.max(1)) {
            let _ = (&*end).write_all(b);
        }
    }
    fn person(id: u32, name: &str) -> Value {
        json!({ "voice_state": { "mute": false, "deaf": false, "self_mute": false, "self_deaf": false, "suppress": false },
            "user": { "id": id.to_string(), "username": name, "discriminator": "0", "avatar": "ab", "bot": false }, "nick": name, "volume": 100, "mute": false })
    }
    /// The voice settings as it tells them.
    fn settings(p: &Play) -> Value {
        let end = |i: usize| {
            let id = p.set[i].clone().unwrap_or(p.own[i].clone());
            json!({ "device_id": if id.is_empty() { "default".into() } else { id }, "volume": 49.8,
                "available_devices": [{ "id": "default", "name": "Default" }, { "id": "a", "name": "Microphone (Studio Mic)" }, { "id": "b", "name": "Yeti" }] })
        };
        json!({ "input": end(0), "output": end(1), "mode": { "type": "VOICE_ACTIVITY" }, "mute": p.voice.0, "deaf": p.voice.1 })
    }
    fn room(id: u32, people: &[Value]) -> Option<Value> {
        Some(json!({ "id": id.to_string(), "name": "Den", "type": 2, "voice_states": people, "messages": [{ "content": "not for us" }] }))
    }
    impl Fake {
        fn new(play: Play) -> Fake {
            static COUNT: AtomicU64 = AtomicU64::new(1);
            let n = COUNT.fetch_add(1, SeqCst);
            let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let client = format!("9{:08}{n:09}", std::process::id());
            let f = Fake {
                play: Arc::new(Mutex::new(Play { piece: play.piece.max(1 << 16) * (play.piece == 0) as usize + play.piece, ..play })),
                lines: Default::default(),
                hosts: (format!("http://127.0.0.1:{}/token", door.local_addr().unwrap().port()), format!(r"\\.\pipe\buttersmooth-test-{client}-")),
                client,
            };
            let p = f.play.clone();
            std::thread::spawn(move || {
                for s in door.incoming().flatten() {
                    f_keys(s, &p);
                }
            });
            f.open(0);
            f
        }
        /// Discord starts.
        fn open(&self, n: u32) {
            let (play, lines, name) = (self.play.clone(), self.lines.clone(), HSTRING::from(format!("{}{n}", self.hosts.1)));
            let make = move || Arc::new(End(unsafe { CreateNamedPipeW(&name, PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED, PIPE_TYPE_BYTE, 16, 65536, 65536, 0, None) }));
            let first = make();
            lines.lock().unwrap().push(first.clone());
            std::thread::spawn(move || {
                let mut end = first;
                while !end.0.is_invalid() && end.wait(|o| unsafe { ConnectNamedPipe(end.0, Some(o)) }).is_ok() {
                    let next = make();
                    lines.lock().unwrap().push(next.clone());
                    let (p, e) = (play.clone(), std::mem::replace(&mut end, next));
                    std::thread::spawn(move || talk(&e, &p));
                }
            });
        }
        /// It ends.
        fn quit(&self) {
            for e in self.lines.lock().unwrap().drain(..) {
                // One that only begins to wait is told again.
                while Arc::strong_count(&e) > 1 {
                    e.let_go();
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
        /// Something happens in it.
        fn tell(&self, evt: &str, data: Value) {
            let piece = self.play.lock().unwrap().piece;
            for e in self.lines.lock().unwrap().iter() {
                send(e, piece, says::TALK, &json!({ "cmd": "DISPATCH", "evt": evt, "data": data, "nonce": null }));
            }
        }
        fn start(&self) -> (Company, Arc<Mutex<Vec<Event>>>) {
            let told: Arc<Mutex<Vec<Event>>> = Default::default();
            let to = told.clone();
            let hosts = Hosts { token: self.hosts.0.clone(), pipe: self.hosts.1.clone(), real: false };
            (Company::with(Arc::new(move |e| to.lock().unwrap().push(e)), hosts, Duration::from_secs(4)), told)
        }
        /// Connected, and in a call.
        fn linked(&self) -> (Company, Arc<Mutex<Vec<Event>>>) {
            let (c, told) = self.start();
            c.link(self.client.clone());
            assert_eq!(signed(&told), Ok(self.client.clone()));
            c.want(&self.client, Want::Speech);
            until("the room", || last(&told).room.is_some());
            (c, told)
        }
        /// Somebody changes its devices in its own settings.
        fn choose(&self, i: usize, id: &str) {
            let v = {
                let mut p = self.play.lock().unwrap();
                (p.set[i], p.own[i]) = (None, id.into());
                settings(&p)
            };
            self.tell("VOICE_SETTINGS_UPDATE", v);
        }
        /// The devices it uses now.
        fn uses(&self) -> [String; 2] {
            let v = settings(&self.play.lock().unwrap());
            ["input", "output"].map(|e| v[e]["device_id"].as_str().unwrap().to_string())
        }
        fn asked(&self, what: &str) -> usize {
            self.play.lock().unwrap().asked.iter().filter(|a| *a == what).count()
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            secret::forget(&target(&self.client));
        }
    }
    fn talk(end: &End, play: &Mutex<Play>) {
        let mut rules = false;
        chat(end, play, &mut rules);
        if rules {
            // As it is written down: what an app has set is over when the app goes.
            play.lock().unwrap().set = Default::default();
        }
    }
    fn chat(end: &End, play: &Mutex<Play>, rules: &mut bool) {
        let (mut f, mut b) = (Frames::default(), [0u8; 4096]);
        let mut known = false;
        while let Ok(n) = (&*end).read(&mut b) {
            f.push(&b[..n]);
            while let Ok(Some((op, body))) = f.take() {
                let v: Value = serde_json::from_slice(&body).unwrap();
                let mut p = play.lock().unwrap();
                let piece = p.piece;
                if op == says::HELLO {
                    if v["client_id"].as_str().is_some_and(|c| c.starts_with('8')) {
                        send(end, piece, says::CLOSE, &json!({ "code": 4000, "message": "Invalid Client ID" }));
                        // What was said is heard before the line is cut.
                        let _ = unsafe { FlushFileBuffers(end.0) };
                        end.let_go();
                        return;
                    }
                    // Whoever knocks is asked whether they are there, too.
                    send(end, piece, says::PING, &json!({}));
                    send(end, piece, says::TALK, &json!({ "cmd": "DISPATCH", "evt": "READY", "data": { "v": 1, "user": { "id": "1" } }, "nonce": null }));
                }
                if op != says::TALK {
                    continue;
                }
                let cmd = v["cmd"].as_str().unwrap().to_string();
                p.asked.push(cmd.clone());
                let answer = |evt: Value, data: Value| send(end, piece, says::TALK, &json!({ "cmd": cmd, "evt": evt, "data": data, "nonce": v["nonce"] }));
                let no = |code: i64, message: &str| answer(json!("ERROR"), json!({ "code": code, "message": message }));
                if let Some((_, code, message)) = p.no.iter().find(|n| n.0 == cmd) {
                    // Of whom nothing is said, nothing comes.
                    if *code != 0 {
                        no(*code, message);
                    }
                    continue;
                }
                match cmd.as_str() {
                    "AUTHORIZE" => {
                        let s = &v["args"]["scopes"];
                        let s = s.as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect::<Vec<_>>().join(" ");
                        p.scopes.push(s.clone());
                        if (p.reads_only && s.split(' ').any(|s| s == "rpc" || s == "rpc.voice.write")) || (p.personal && s.contains("rpc.voice.")) {
                            no(5000, "OAuth2 Error: invalid_scope: The requested scope is invalid, unknown, or malformed.");
                            continue;
                        }
                        p.given = s;
                        assert_eq!(v["args"]["code_challenge_method"], "S256");
                        answer(Value::Null, json!({ "code": format!("code:{}", v["args"]["code_challenge"].as_str().unwrap()) }));
                    }
                    "AUTHENTICATE" => {
                        let key = v["args"]["access_token"].as_str().unwrap().to_string();
                        known = p.keys.contains(&key);
                        if known {
                            answer(Value::Null, json!({ "user": { "id": "1" }, "scopes": grants(&p).split(' ').collect::<Vec<_>>() }))
                        } else {
                            no(4009, "Invalid token")
                        }
                    }
                    _ if !known => no(4006, "Not authenticated"),
                    "GET_SELECTED_VOICE_CHANNEL" if p.strict && !p.scopes.last().unwrap().starts_with("rpc ") => no(4006, "Invalid Permissions"),
                    "GET_SELECTED_VOICE_CHANNEL" => answer(Value::Null, p.room.clone().unwrap_or_default()),
                    "GET_VOICE_SETTINGS" => answer(Value::Null, settings(&p)),
                    "SET_VOICE_SETTINGS" if !grants(&p).split(' ').any(|s| s == "rpc" || s == "rpc.voice.write") => no(4006, "Not authenticated or invalid scope"),
                    "SET_VOICE_SETTINGS" => {
                        p.sent.push(v["args"].clone());
                        if p.cut {
                            end.let_go();
                            return;
                        }
                        if !p.stubborn {
                            *rules = true;
                            for (i, e) in ["input", "output"].iter().enumerate() {
                                if let Some(id) = v["args"][e]["device_id"].as_str() {
                                    p.set[i] = Some(id.into());
                                }
                            }
                        }
                        answer(Value::Null, settings(&p));
                    }
                    "SUBSCRIBE" | "UNSUBSCRIBE" => {
                        let what = format!("{}{}", v["evt"].as_str().unwrap(), v["args"]["channel_id"].as_str().map_or(String::new(), |c| format!(" {c}")));
                        let on = cmd == "SUBSCRIBE";
                        p.heard.retain(|h| h.0 != what);
                        if on {
                            p.heard.push((what, true));
                        }
                        answer(Value::Null, json!({ "evt": v["evt"] }));
                    }
                    _ => no(4002, "Invalid command"),
                }
            }
        }
    }
    /// What the last key is good for.
    fn grants(p: &Play) -> String {
        p.grants.map_or_else(|| p.given.clone(), String::from)
    }
    fn f_keys(mut s: std::net::TcpStream, play: &Mutex<Play>) {
        let mut said = vec![];
        let mut b = [0u8; 4096];
        let body = loop {
            let Ok(n) = s.read(&mut b) else { return };
            said.extend_from_slice(&b[..n]);
            let text = String::from_utf8_lossy(&said).into_owned();
            let Some((head, body)) = text.split_once("\r\n\r\n") else {
                if n == 0 {
                    return;
                }
                continue;
            };
            let long: usize = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length: ")?.parse().ok()).unwrap_or(0);
            if body.len() >= long {
                break format!("{} {body}", head.lines().next().unwrap());
            }
        };
        let mut p = play.lock().unwrap();
        assert!(!body.contains("client_secret"));
        let part = |k: &str| body.split(['&', ' ']).find_map(|x| x.strip_prefix(k)?.strip_prefix('=')).unwrap_or("").to_string();
        let (status, text) = if body.contains("/token/revoke") {
            p.keys.clear();
            (200, "{}".to_string())
        } else {
            let renew = part("grant_type") == "refresh_token";
            let good = if renew {
                part("refresh_token") == format!("renew{}", p.made) && !p.void
            } else {
                // The code goes with the verifier whose sum was sent before.
                let sum = util::digest(part("code_verifier").as_bytes()).unwrap();
                part("code") == format!("code%3A{}", base64url(&sum)) && part("redirect_uri") == "http%3A%2F%2F127.0.0.1%2Fcallback"
            };
            if renew && !p.public {
                (401, r#"{"error":"invalid_client"}"#.to_string())
            } else if !good {
                (400, r#"{"error":"invalid_grant"}"#.to_string())
            } else {
                p.made += 1;
                let n = p.made;
                p.keys = vec![format!("key{n}")];
                (200, format!(r#"{{"access_token":"key{n}","token_type":"Bearer","expires_in":604800,"refresh_token":"renew{n}","scope":"{}"}}"#, grants(&p)))
            }
        };
        p.forms.push(body);
        drop(p);
        let _ = s.write_all(format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len()).as_bytes());
    }
    fn until(what: &str, ok: impl Fn() -> bool) {
        let t = Instant::now();
        while !ok() {
            assert!(t.elapsed() < Duration::from_secs(15), "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn signed(told: &Mutex<Vec<Event>>) -> Result<String, Trouble> {
        let find = || told.lock().unwrap().iter().rev().find_map(|e| if let Event::Signed(r) = e { Some(r.clone().map(|r| r.0)) } else { None });
        until("an end", || find().is_some());
        find().unwrap()
    }
    fn last(told: &Mutex<Vec<Event>>) -> Known {
        let mut k = Known::default();
        for e in told.lock().unwrap().iter() {
            match e {
                Event::Room(me, r) => (k.me, k.room) = (me.clone(), r.clone()),
                Event::Speaking(s) => k.speaking = s.clone(),
                Event::Voice(v) => k.voice = *v,
                Event::Sound(r, s) => (k.right, k.sound) = (*r, s.clone()),
                _ => {}
            }
        }
        k
    }
    fn names(told: &Mutex<Vec<Event>>) -> Vec<String> {
        last(told).room.map_or(vec![], |r| r.people.into_iter().map(|p| p.name).collect())
    }
    fn stopped(told: &Mutex<Vec<Event>>) -> Option<Trouble> {
        told.lock().unwrap().iter().rev().find_map(|e| if let Event::Stopped(t) = e { Some(*t) } else { None })
    }

    #[test]
    fn a_call_from_the_first_to_the_last() {
        let f = Fake::new(Play { public: true, room: room(9, &[person(1, "Me"), person(2, "Ada")]), piece: 7, ..Default::default() });
        let (c, told) = f.linked();
        assert_eq!(f.play.lock().unwrap().scopes, ["rpc"], "what Discord grants to a personal app");
        until("everybody", || names(&told) == ["Me", "Ada"]);
        assert_eq!(last(&told).me.as_deref(), Some("1"));
        assert_eq!(last(&told).voice, Some(Voice { muted: false, deafened: false }));
        f.tell("VOICE_STATE_CREATE", person(3, "\u{202e}שלום 😀"));
        until("somebody comes", || names(&told).len() == 3);
        assert_eq!(names(&told)[2], "שלום 😀");
        f.tell("SPEAKING_START", json!({ "user_id": "3", "channel_id": "9" }));
        until("and speaks", || last(&told).speaking == ["3"]);
        f.tell("SPEAKING_STOP", json!({ "user_id": "3", "channel_id": "9" }));
        until("and is silent", || last(&told).speaking.is_empty());
        let mut muted = person(2, "Ada");
        muted["voice_state"]["self_mute"] = json!(true);
        f.tell("VOICE_STATE_UPDATE", muted);
        until("muted", || last(&told).room.is_some_and(|r| r.people[1].muted));
        f.tell("VOICE_SETTINGS_UPDATE", json!({ "mute": true, "deaf": false }));
        until("we too", || last(&told).voice.is_some_and(|v| v.muted));
        f.tell("VOICE_STATE_DELETE", person(2, "Ada"));
        until("somebody goes", || names(&told).len() == 2);
        // Another channel, with its own people.
        f.play.lock().unwrap().room = room(10, &(1..=25).map(|i| person(i, &format!("P{i}"))).collect::<Vec<_>>());
        f.tell("VOICE_CHANNEL_SELECT", json!({ "channel_id": "10", "guild_id": "5" }));
        until("the next room", || names(&told).len() == 25);
        until("only what is said there", || f.play.lock().unwrap().heard.len() == 7);
        assert!(f.play.lock().unwrap().heard.iter().all(|h| !h.0.contains(' ') || h.0.ends_with(" 10")));
        // Nobody sees it any more: nobody hears them speak, and then not even who is there.
        c.want(&f.client, Want::People);
        until("quiet", || f.play.lock().unwrap().heard.len() == 5);
        c.want(&f.client, Want::Voice);
        until("no names", || f.play.lock().unwrap().heard.len() == 2 && last(&told).room.is_none());
        c.want(&f.client, Want::Speech);
        until("again", || names(&told).len() == 25);
        f.play.lock().unwrap().room = None;
        f.tell("VOICE_CHANNEL_SELECT", json!({ "channel_id": null, "guild_id": null }));
        until("left", || last(&told).room.is_none());
        c.want(&f.client, Want::Nothing);
        until("nothing is known", || last(&told) == Known::default());
        c.forget(f.client.clone());
        until("forgotten", || told.lock().unwrap().iter().any(|e| matches!(e, Event::Forgotten(true))));
        assert!(f.play.lock().unwrap().forms.last().unwrap().contains("/revoke"));
        assert!(secret::read(&target(&f.client), str::len).is_none());
    }

    #[test]
    fn discord_starts_again_and_the_key_is_renewed() {
        let f = Fake::new(Play { public: true, room: room(9, &[person(1, "Me"), person(2, "Ada")]), ..Default::default() });
        let (c, told) = f.linked();
        f.quit();
        until("it is gone", || last(&told).room.is_none());
        // While it was gone its key ran out, but it can be renewed.
        f.play.lock().unwrap().keys.clear();
        f.open(3);
        until("it is back", || names(&told).len() == 2);
        assert_eq!(f.play.lock().unwrap().made, 3, "one for the code, one to see whether it can be renewed, and this");
        drop(c);
        // The next start of the program knows only what is in the safe.
        let (c, told) = f.start();
        c.want(&f.client, Want::People);
        until("the people", || names(&told).len() == 2);
        assert_eq!(f.play.lock().unwrap().scopes.len(), 1, "nobody is asked again");
        // Taken back in Discord's own settings.
        (f.play.lock().unwrap().void, f.play.lock().unwrap().keys) = (true, vec![]);
        f.quit();
        f.open(0);
        until("it is over", || stopped(&told) == Some(Trouble::Expired));
        assert!(last(&told) == Known::default() && secret::read(&target(&f.client), str::len).is_none());
        let n = f.asked("AUTHENTICATE");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(f.asked("AUTHENTICATE"), n, "it does not knock forever");
    }

    #[test]
    fn what_can_go_wrong_has_a_name() {
        let end = |p: Play, client: Option<&str>| {
            let f = Fake::new(p);
            let (c, told) = f.start();
            c.link(client.map_or(f.client.clone(), String::from));
            let r = signed(&told).map(|_| ());
            assert!(r.is_ok() || secret::read(&target(&f.client), str::len).is_none(), "no key is left behind");
            (r, f)
        };
        let good = || Play { public: true, ..Default::default() };
        let deny = |code, message| Play { no: vec![("AUTHORIZE", code, message)], ..good() };
        let t = Instant::now();
        std::thread::scope(|s| {
            let all: Vec<(Play, Option<&str>, Result<(), Trouble>)> = vec![
                (good(), None, Ok(())),
                (good(), Some("8000000000000000001"), Err(Trouble::Client)),
                (deny(5000, "OAuth2 Error: access_denied: denied"), None, Err(Trouble::Denied)),
                (deny(5000, "OAuth2 Error: invalid_scope: no"), None, Err(Trouble::Tester)),
                // Nobody answers the window.
                (deny(0, ""), None, Err(Trouble::TimedOut)),
                (Play { public: false, ..good() }, None, Err(Trouble::Public)),
                (Play { no: vec![("GET_SELECTED_VOICE_CHANNEL", 4006, "Invalid Permissions")], ..good() }, None, Err(Trouble::NotEnough)),
            ];
            for (p, client, want) in all {
                s.spawn(move || assert_eq!(end(p, client).0, want, "{want:?}"));
            }
            s.spawn(move || {
                // `rpc` alone does not do: the voice scopes are asked alongside it, once.
                let (r, f) = end(Play { strict: true, ..good() }, None);
                assert_eq!((r, f.play.lock().unwrap().scopes.join("|")), (Ok(()), "rpc|rpc rpc.voice.read rpc.voice.write".into()));
            });
            s.spawn(|| {
                let f = Fake::new(good());
                f.quit();
                std::thread::sleep(Duration::from_millis(50));
                let (c, told) = f.start();
                c.link(f.client.clone());
                assert_eq!(signed(&told), Err(Trouble::NoDiscord));
            });
            s.spawn(move || {
                // Given up while Discord waits for an answer: nobody hears how it ended.
                let f = Fake::new(deny(0, ""));
                let (c, told) = f.start();
                c.link(f.client.clone());
                until("the window", || f.asked("AUTHORIZE") == 1);
                c.give_up();
                std::thread::sleep(Duration::from_millis(600));
                assert!(told.lock().unwrap().is_empty());
            });
        });
        assert!(t.elapsed() < Duration::from_secs(12));
    }

    /// The devices with the tick, as the bar was told.
    fn ticks(told: &Mutex<Vec<Event>>) -> Option<[String; 2]> {
        last(told).sound.map(|s| s.map(|e| e.chosen))
    }
    /// How each choice ended, and what Discord did of itself.
    fn taken(told: &Mutex<Vec<Event>>) -> Vec<(bool, bool)> {
        told.lock().unwrap().iter().filter_map(|e| if let Event::Taken(m, ok) = e { Some((*m, *ok)) } else { None }).collect()
    }
    fn slips(told: &Mutex<Vec<Event>>) -> Vec<Slip> {
        told.lock().unwrap().iter().filter_map(|e| if let Event::Slipped(s) = e { Some(*s) } else { None }).collect()
    }
    fn held(told: &Mutex<Vec<Event>>) -> Held {
        told.lock().unwrap().iter().rev().find_map(|e| if let Event::Held(h) = e { Some(h.clone()) } else { None }).unwrap_or_default()
    }
    fn is(a: &str, b: &str) -> [String; 2] {
        [a.into(), b.into()]
    }
    fn in_a_call() -> Play {
        Play { public: true, room: room(9, &[person(1, "Me")]), own: is("a", "default"), ..Default::default() }
    }

    #[test]
    fn a_device_is_chosen_in_discord_and_held_for_the_call() {
        let f = Fake::new(Play { piece: 11, ..in_a_call() });
        let (c, told) = f.linked();
        until("its own list", || ticks(&told) == Some(is("a", "default")));
        let k = last(&told);
        assert_eq!((k.right, k.sound.unwrap()[0].devices.len()), (Some(true), 3));
        assert!(f.play.lock().unwrap().sent.is_empty(), "nothing is set unless somebody chooses");
        c.take(true, "b".into());
        until("the other microphone", || taken(&told) == [(true, true)]);
        assert_eq!((ticks(&told), f.uses()), (Some(is("b", "default")), is("b", "default")));
        assert_eq!(f.play.lock().unwrap().sent, [json!({ "input": { "device_id": "b" } })], "one field, and nothing beside it");
        // Nobody looks at it any more, and it stays.
        c.want(&f.client, Want::Voice);
        until("no people", || last(&told).room.is_none());
        assert_eq!(f.uses(), is("b", "default"));
        // One that is not there is not even asked for.
        c.take(false, "nowhere".into());
        until("no", || taken(&told).last() == Some(&(false, false)));
        assert_eq!(f.play.lock().unwrap().sent.len(), 1);
        // Another program takes the line away for a moment, and Discord goes back to its own. It is set again.
        f.quit();
        until("its own", || f.uses() == is("a", "default"));
        f.open(0);
        until("again as before", || f.uses() == is("b", "default") && ticks(&told) == Some(is("b", "default")));
        assert!(held(&told).devices == [Some("b".into()), None]);
        // The call is over: it is as if nobody had been there.
        c.want(&f.client, Want::Nothing);
        until("its own again", || f.uses() == is("a", "default") && !held(&told).any());
        c.want(&f.client, Want::Voice);
        until("the next call", || ticks(&told) == Some(is("a", "default")));
        assert_eq!(f.play.lock().unwrap().sent.len(), 2, "and nothing is set in it");
    }

    #[test]
    fn whoever_chooses_in_discord_has_the_last_word() {
        let f = Fake::new(in_a_call());
        let (c, told) = f.linked();
        until("its own list", || ticks(&told).is_some());
        f.choose(1, "a");
        until("the tick follows", || ticks(&told) == Some(is("a", "a")));
        c.take(true, "b".into());
        until("ours", || taken(&told) == [(true, true)]);
        // Taken back at once is no choice of anybody: it did not hold.
        f.choose(0, "a");
        until("it did not hold", || taken(&told) == [(true, true), (true, false)]);
        assert_eq!((ticks(&told), held(&told).any()), (Some(is("a", "a")), false));
        c.take(true, "b".into());
        until("ours again", || taken(&told).len() == 3);
        std::thread::sleep(Duration::from_millis(MOVES + 100));
        f.choose(0, "default");
        until("theirs", || ticks(&told) == Some(is("default", "a")));
        assert_eq!((taken(&told).len(), held(&told).any()), (3, false));
        // It is not ours any more, so nothing is set again.
        let n = f.play.lock().unwrap().sent.len();
        f.quit();
        until("gone", || ticks(&told).is_none());
        f.open(0);
        until("back", || ticks(&told).is_some());
        assert_eq!((f.play.lock().unwrap().sent.len(), slips(&told)), (n, vec![]));
    }

    #[test]
    fn a_choice_that_fails_is_said() {
        let refuse = |code, message| Play { no: vec![("SET_VOICE_SETTINGS", code, message)], ..in_a_call() };
        std::thread::scope(|s| {
            for (what, p) in [("no", refuse(5000, "locked by another app")), ("something else", Play { stubborn: true, ..in_a_call() })] {
                s.spawn(move || {
                    let f = Fake::new(p);
                    let (c, told) = f.linked();
                    until("the list", || ticks(&told).is_some());
                    c.take(true, "b".into());
                    until(what, || taken(&told) == [(true, false)]);
                    assert_eq!((ticks(&told), held(&told).any()), (Some(is("a", "default")), false), "{what}");
                });
            }
            s.spawn(move || {
                // It says nothing at all. It is let go, and asked again from the start.
                let f = Fake::new(refuse(0, ""));
                let (c, told) = f.linked();
                until("the list", || ticks(&told).is_some());
                c.take(true, "b".into());
                until("silence", || taken(&told) == [(true, false)]);
                until("the list again", || ticks(&told).is_some());
                assert!(slips(&told).is_empty() && stopped(&told).is_none());
            });
            s.spawn(move || {
                // It hangs up in the middle of it.
                let f = Fake::new(Play { cut: true, ..in_a_call() });
                let (c, told) = f.linked();
                until("the list", || ticks(&told).is_some());
                c.take(false, "a".into());
                until("cut", || taken(&told) == [(false, false)]);
                until("the list again", || ticks(&told) == Some(is("a", "default")));
                f.play.lock().unwrap().cut = false;
                c.take(false, "a".into());
                until("now it works", || taken(&told).last() == Some(&(false, true)));
            });
        });
    }

    /// There is a moment without a line whenever somebody has signed in anew, or Discord has hung up. Whoever chooses just then
    /// is not told no: the choice waits for the next line, and that one is not put off.
    #[test]
    fn a_choice_without_a_line_waits_for_the_next() {
        let f = Fake::new(in_a_call());
        let (c, told) = f.linked();
        until("the list", || ticks(&told).is_some());
        f.quit();
        until("no line", || ticks(&told).is_none());
        f.open(0);
        let t = Instant::now();
        c.take(true, "b".into());
        until("the next line", || taken(&told) == [(true, true)]);
        assert!(t.elapsed() < AGAIN && f.uses() == is("b", "default"), "{:?}", t.elapsed());
        // Both while somebody signs in once more.
        c.link(f.client.clone());
        c.take(true, "a".into());
        c.take(false, "b".into());
        until("both", || taken(&told).len() == 3);
        assert_eq!((taken(&told)[1..].to_vec(), f.uses()), (vec![(true, true), (false, true)], is("a", "b")));
        // Nobody is there: that is said at once.
        f.quit();
        until("no line", || ticks(&told).is_none());
        c.take(true, "b".into());
        until("no", || taken(&told).last() == Some(&(true, false)));
    }

    #[test]
    fn what_slips_is_said() {
        std::thread::scope(|s| {
            s.spawn(|| {
                let f = Fake::new(Play { voice: (true, false), ..in_a_call() });
                let (c, told) = f.linked();
                until("the list", || ticks(&told).is_some());
                c.take(true, "b".into());
                until("ours", || held(&told) == Held { devices: [Some("b".into()), None], muted: true });
                // It is started again with the microphone open, and does not take ours any more.
                f.quit();
                (f.play.lock().unwrap().voice, f.play.lock().unwrap().stubborn) = ((false, false), true);
                until("nobody is there", || slips(&told) == [Slip::Back(true)]);
                f.open(0);
                until("the microphone is open", || slips(&told).contains(&Slip::Open) && !held(&told).any());
            });
            s.spawn(|| {
                // The bar is started again in the middle of a call.
                let f = Fake::new(in_a_call());
                let (c, told) = f.linked();
                until("the list", || ticks(&told).is_some());
                c.take(true, "b".into());
                c.take(false, "a".into());
                until("ours", || taken(&told).len() == 2);
                let kept = held(&told);
                drop(c);
                until("its own", || f.uses() == is("a", "default"));
                let (c, told) = f.start();
                c.want(&f.client, Want::Voice);
                c.hold(kept);
                until("as before", || ticks(&told) == Some(is("b", "a")) && f.uses() == is("b", "a"));
                assert!(slips(&told).is_empty());
            });
        });
    }

    #[test]
    fn the_right_to_choose_can_come_later_or_never() {
        std::thread::scope(|s| {
            s.spawn(|| {
                // Connected when there was only reading.
                let f = Fake::new(Play { grants: Some("rpc.voice.read"), ..in_a_call() });
                let (c, told) = f.linked();
                until("it may not", || last(&told).right == Some(false));
                assert!(ticks(&told).is_none() && names(&told) == ["Me"], "everything else works");
                c.take(true, "b".into());
                until("no", || taken(&told) == [(true, false)]);
                assert_eq!(f.asked("SET_VOICE_SETTINGS"), 0);
                // Discord does not know the right: what was there is still there.
                f.play.lock().unwrap().reads_only = true;
                c.link(f.client.clone());
                until("no choice", || told.lock().unwrap().iter().any(|e| matches!(e, Event::Signed(Err(Trouble::NoChoice)))));
                until("the people again", || names(&told) == ["Me"]);
                // It does, and somebody allows it.
                (f.play.lock().unwrap().reads_only, f.play.lock().unwrap().grants) = (false, None);
                c.link(f.client.clone());
                until("the list", || ticks(&told).is_some());
                c.take(true, "b".into());
                until("ours", || taken(&told).last() == Some(&(true, true)));
            });
            s.spawn(|| {
                // A personal app without Discord's `rpc.voice.*` approval connects on the first try with `rpc`.
                let f = Fake::new(Play { personal: true, ..in_a_call() });
                let (c, told) = f.linked();
                assert!(told.lock().unwrap().iter().any(|e| matches!(e, Event::Signed(Ok((_, true))))));
                assert_eq!(f.play.lock().unwrap().scopes, ["rpc"]);
                until("the list", || ticks(&told).is_some());
                c.take(true, "b".into());
                until("ours", || taken(&told) == [(true, true)]);
            });
        });
    }

    #[test]
    fn of_two_discords_the_one_with_the_call() {
        let f = Fake::new(Play { public: true, ..Default::default() });
        let (c, told) = f.start();
        c.link(f.client.clone());
        signed(&told).unwrap();
        // The first one is in no channel. The second knows the same keys, for a test that is enough.
        f.open(4);
        c.want(&f.client, Want::People);
        until("both were asked", || f.asked("AUTHENTICATE") >= 3 && f.asked("GET_VOICE_SETTINGS") == 1);
        assert!(last(&told).room.is_none() && stopped(&told).is_none());
    }

    /// What it costs while ten people talk at once, three times a second each.
    #[test]
    #[ignore = "takes a while"]
    fn ten_people_talk() {
        let f = Fake::new(Play { public: true, room: room(9, &(1..=10).map(|i| person(i, "x")).collect::<Vec<_>>()), ..Default::default() });
        // The time of the thread that posts is that of the line itself.
        let spent = Arc::new(AtomicU64::new(0));
        let n = Arc::new(AtomicU64::new(0));
        let (s, k) = (spent.clone(), n.clone());
        let hosts = Hosts { token: f.hosts.0.clone(), pipe: f.hosts.1.clone(), real: false };
        let c = Company::with(
            Arc::new(move |_| {
                let mut t = [FILETIME::default(); 4];
                let [a, b, x, u] = &mut t;
                unsafe { GetThreadTimes(GetCurrentThread(), a, b, x, u) }.unwrap();
                s.store([t[2], t[3]].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) / 10_000).sum(), SeqCst);
                k.fetch_add(1, SeqCst);
            }),
            hosts,
            PATIENCE,
        );
        c.link(f.client.clone());
        c.want(&f.client, Want::Speech);
        until("everything", || f.play.lock().unwrap().heard.len() == 7);
        let (was, posts) = (spent.load(SeqCst), n.load(SeqCst));
        let t = Instant::now();
        let mut i = 0u32;
        while t.elapsed() < Duration::from_secs(20) {
            f.tell(if i / 10 % 2 == 0 { "SPEAKING_START" } else { "SPEAKING_STOP" }, json!({ "user_id": (i % 10 + 1).to_string(), "channel_id": "9" }));
            i += 1;
            std::thread::sleep(Duration::from_millis(16));
        }
        println!("{i} times somebody began or stopped in 20 s: {} news, {} ms of processor time on the line", n.load(SeqCst) - posts, spent.load(SeqCst) - was);
        c.want(&f.client, Want::People);
        until("quiet", || f.play.lock().unwrap().heard.len() == 5);
    }
}
