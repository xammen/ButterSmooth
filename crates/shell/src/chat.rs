// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The chat with ChatGPT, Claude, Gemini and those at OpenRouter: who can be asked, the conversations, and the answers on their way. What is
//! asked and how it is read is in `core/chat.rs`, who carries it in `platform/chat.rs`; where everything stands is in
//! `sheet.rs`, how it is shown in `speech.rs` and `views/chat.rs`. How somebody signs in is in `chat/enter.rs`.
//!
//! Nothing here runs unless an answer is coming, and nothing is looked up before the panel is opened for the first time.
use crate::app::{App, Tick};
use crate::jobs::{Link, Msg};
use crate::overlay::Slot;
use crate::sheet::{Coming, Item, Sheet, Shelf};
use crate::state::*;
use crate::views::topic;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, Bitmap, Rich, Voice};
use smooth_core::accounts::{self as ways, Gate};
use smooth_core::chat::{self, End, Known, Maker, Message, Model, Pace, Picture, Remedy, Said, Talk, Trouble};
use smooth_core::config::{ChatCfg, ChatKey};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_platform::chat::{self as os, Event, Question, Stop, Vault, Way};
use smooth_platform::image::{self, Pixels};
use smooth_platform::util::{data_dir, now, random, thread};
use smooth_platform::{accounts, clipboard, helper};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How often words are let out. More often nobody could tell: each fades in for longer than that.
const STEP: u64 = 70;
/// How long it is said that something was copied, and how long something deleted can be had back.
const COPIED: u64 = 1600;
const UNDO: u64 = 10_000;
/// How long a list of models is good for.
const FRESH: i64 = 24 * 3600;
/// The longer side of a picture that is sent: more is not looked at by anybody. And how many at once.
const LARGE: u32 = 1568;
pub const MOST: usize = 6;
/// How large it is shown.
const SMALL: u32 = 480;

/// Something to do in the chat.
#[derive(Clone, Debug, PartialEq)]
pub enum Chatting {
    Send,
    Stop,
    New,
    Open(String),
    /// The list of conversations comes and goes.
    List,
    /// The choice of who is asked opens and closes.
    Choose,
    Ask(Maker),
    Model(Maker, String),
    /// All of the models.
    More,
    /// Another answer to the last question, or the same question in other words.
    Again,
    Edit,
    Leave,
    /// A message by its number, and a piece of code.
    Copy(usize),
    CopyCode(usize),
    /// Tell us that an answer is not all right.
    Report(usize),
    /// One that an answer has. It opens in the browser, and only when somebody clicks it.
    Link(String),
    Name(String),
    Delete(String),
    Undo,
    /// Take a picture away again before it is sent.
    Drop(usize),
    /// Somebody new is to be reached: where that is done.
    SetUp(Maker),
    KeyPage(Maker),
    Billing(Maker),
    KeepKey(Maker),
    ForgetKey(Maker),
    /// Continue with an account, fetch the helper of OpenAI for it, open the page in the browser once more, or let it be.
    Enter(Gate),
    Fetch,
    Browser,
    Halt,
    /// Whoever has signed in has to know that there are other ways than this one.
    Offer,
    /// Sign out of this way, and leave nothing of it.
    Out(Maker, Way),
    /// The page that says how much of somebody's plan is used up, and the one where they say who may see their questions.
    Usage,
    Privacy,
    /// The same question to somebody else.
    Instead(Maker),
    Look(Maker),
    /// Everything that was ever said. Asks once more.
    Clear,
    /// Go on where the answer was cut off.
    GoOn,
    /// From Start: ask this.
    Hand(Maker, String),
    /// The same as long as nobody can be asked yet.
    Begin(String),
}

/// Something that comes from another thread.
pub enum News {
    Here(Event),
    /// A picture that was pasted or dropped, ready to be sent: its bytes and how it looks.
    Picture(Option<(Vec<u8>, Pixels)>),
    /// One of a conversation of before.
    Seen(String, Option<Pixels>),
}

/// Whether somebody can be reached, and how.
#[derive(Default)]
pub struct Site {
    pub key: bool,
    /// Which models there are, or why not. `None`: nobody has asked yet.
    pub models: Option<Result<Vec<Model>, Trouble>>,
    pub asking: bool,
    asked: i64,
}

/// An answer on its way.
struct Live {
    talk: String,
    number: u64,
    /// Letting go of it ends it.
    stop: Option<Stop>,
    /// All that has come, how much of it is shown, and whether that was all.
    text: String,
    shown: usize,
    end: Option<End>,
    pace: Pace,
    at: Instant,
}

/// Something copied a moment ago.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copied {
    Message(usize),
    Code(usize),
}

/// One end of what is marked: the thing on the sheet, and the letter in it.
pub type Spot = (usize, u32);

#[derive(Default)]
pub struct Chat {
    /// The one that was used last comes first.
    pub talks: Vec<Talk>,
    /// The one on show; none: a new one.
    pub open: Option<String>,
    pub sites: [Site; 4],
    /// Whether somebody is signed in with a ChatGPT account, and how it stands with the helper of OpenAI.
    pub signed: bool,
    pub helper: helper::State,
    /// Somebody is signing in.
    pub entry: Option<Entry>,
    /// What is asked as soon as they have.
    pub held: Option<Held>,
    /// When something was last typed.
    pub typed: Option<Instant>,
    looked: bool,
    loaded: bool,
    live: Vec<Live>,
    count: u64,
    pub list: bool,
    /// The first row of the list that can be seen.
    pub first: usize,
    pub found: Vec<usize>,
    pub choosing: bool,
    pub more: bool,
    pub naming: Option<String>,
    /// The last question is being asked in other words, and what stood in the field before.
    pub editing: Option<String>,
    pub gone: Option<Talk>,
    pub pictures: Vec<(Picture, Rc<Bitmap>)>,
    pub bringing: usize,
    /// How pictures look, by their file.
    pub seen: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<Vec<String>>,
    bytes: Arc<Mutex<HashMap<String, Arc<Vec<u8>>>>>,
    /// From where to where something is marked.
    pub marked: Option<(Spot, Spot)>,
    pub copied: Option<Copied>,
    /// Where an answer has come while nobody looked.
    pub unseen: Option<String>,
    /// "Delete everything" was pressed once.
    pub sure: bool,
    /// Where a conversation was left: how far down, or `None` for its end.
    places: HashMap<String, Option<f32>>,
    /// Another number whenever there is something else to see.
    pub turn: u64,
    /// The key that was typed is none, or could not be kept.
    pub bad: Option<Maker>,
    /// When and where was pressed last, to know a double click.
    pressed: Option<(Instant, f32, f32)>,
    /// The next painting goes to the end: something new was asked.
    end: bool,
    /// How much a wheel has turned over the list.
    turned: i32,
    keeper: Option<Keeper>,
    shelf: Shelf,
    sheet: RefCell<Option<(u64, Rc<Sheet>)>>,
    composed: RefCell<Option<(String, u32, Rc<Rich>)>>,
}
/// How large the question is written, and from one line to the next.
pub const WRITE: Voice = Voice { size: 15.0, weight: 400, line: 22.0, align: Align::Left, mono: false };

impl Chat {
    pub fn talk(&self) -> Option<&Talk> {
        self.open.as_ref().and_then(|id| self.talks.iter().find(|t| t.id == *id))
    }
    fn talk_mut(&mut self, id: &str) -> Option<&mut Talk> {
        self.talks.iter_mut().find(|t| t.id == id)
    }
    /// An answer is on its way in the conversation on show.
    pub fn answering(&self) -> bool {
        self.open.as_ref().is_some_and(|id| self.live.iter().any(|l| l.talk == *id))
    }
    pub fn answers(&self, id: &str) -> bool {
        self.live.iter().any(|l| l.talk == id)
    }
    /// Anywhere at all.
    pub fn busy(&self) -> bool {
        !self.live.is_empty()
    }
    pub fn way(&self, cfg: &ChatCfg, m: Maker) -> Way {
        match m {
            Maker::ChatGpt if cfg.codex => Way::Program,
            Maker::ChatGpt if self.signed => Way::Account,
            _ => Way::Key,
        }
    }
    /// Whether somebody is set up, as far as anybody knows.
    pub fn ready(&self, cfg: &ChatCfg, m: Maker) -> bool {
        let s = &self.sites[m as usize];
        let there = match self.way(cfg, m) {
            Way::Key => s.key,
            Way::Account => self.signed,
            Way::Program => self.helper.version.is_some() && self.helper.signed_in,
        };
        use Trouble::*;
        there && !matches!(s.models, Some(Err(SignIn | Metered | NoProgram | OldProgram | BadKey | NoKey | Plan)))
    }
    /// Whether somebody has answered before, at least to say which models there are.
    pub fn answered(&self, cfg: &ChatCfg, m: Maker) -> bool {
        self.ready(cfg, m) && !self.models(m).is_empty()
    }
    /// Who is asked next: the one that was chosen, or whoever can be.
    pub fn who(&self, cfg: &ChatCfg) -> Option<Maker> {
        [cfg.maker].into_iter().chain(Maker::ALL).find(|m| self.ready(cfg, *m))
    }
    pub fn models(&self, m: Maker) -> &[Model] {
        match &self.sites[m as usize].models {
            Some(Ok(v)) => v,
            _ => &[],
        }
    }
    pub fn model(&self, cfg: &ChatCfg, m: Maker) -> Option<&Model> {
        chat::chosen(self.models(m), cfg.model(m))
    }
    /// Somebody would rather see the page that says how to begin, or is on the way through it.
    pub fn first_time(&self, cfg: &ChatCfg) -> bool {
        self.open.is_none() && (self.who(cfg).is_none() || self.entry.is_some())
    }

    /// Where everything of the conversation on show stands.
    pub fn sheet(&self, sh: &Shared, w: f32) -> Rc<Sheet> {
        let mut last = self.sheet.borrow_mut();
        if let Some((_, s)) = last.as_ref().filter(|(n, s)| *n == self.turn && s.w == w) {
            return s.clone();
        }
        let all: Vec<&Message> = self.talk().map_or(vec![], |t| t.messages.iter().collect());
        let live = self.open.as_ref().and_then(|id| self.live.iter().find(|l| l.talk == *id));
        let coming = live.map(|l| Coming { open: l.end.is_none() || l.shown < l.text.len() });
        let s = Rc::new(Sheet::new(sh, &self.shelf, w, &all, coming));
        *last = Some((self.turn, s.clone()));
        s
    }
    /// The one that was made last.
    pub fn laid(&self) -> Option<Rc<Sheet>> {
        self.sheet.borrow().as_ref().map(|s| s.1.clone())
    }
    /// Whoever opens it again waits a few milliseconds for it.
    pub fn let_go(&mut self) {
        self.shelf.clear();
        self.sheet.take();
        self.composed.take();
    }
    /// Another typeface.
    pub fn letters_changed(&mut self) {
        self.shelf.clear();
        *self.composed.borrow_mut() = None;
        self.turn += 1;
    }
    /// What stands in the field, broken into lines.
    pub fn composed(&self, sh: &Shared, text: &str, w: f32) -> Option<Rc<Rich>> {
        let mut last = self.composed.borrow_mut();
        if let Some((_, _, r)) = last.as_ref().filter(|l| l.0 == text && l.1 == w.to_bits()) {
            return Some(r.clone());
        }
        let r = Rc::new(sh.rich(text, WRITE, &[], w).ok()?);
        *last = Some((text.into(), w.to_bits(), r.clone()));
        Some(r)
    }
    /// Where the conversation on show was left; `None`: at its end.
    pub fn place(&self) -> Option<f32> {
        self.open.as_ref().and_then(|id| self.places.get(id).copied()).flatten()
    }
    /// What is marked, from the top down, if it is anything.
    pub fn marks(&self) -> Option<(Spot, Spot)> {
        self.marked.map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, b)| a != b)
    }
    /// How a picture looks. It is fetched if nobody has seen it yet.
    pub fn look(&self, p: &Picture) -> Option<Rc<Bitmap>> {
        let mut seen = self.seen.borrow_mut();
        if let Some(b) = seen.get(&p.file) {
            return b.clone();
        }
        seen.insert(p.file.clone(), None);
        self.wanted.borrow_mut().push(p.file.clone());
        None
    }
    /// Pressed again at once, in the same place.
    pub fn twice(&mut self, x: f32, y: f32) -> bool {
        let time = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
        let was = self.pressed.replace((Instant::now(), x, y));
        let twice = was.is_some_and(|w| w.0.elapsed() < time && (w.1 - x).hypot(w.2 - y) < 4.0);
        if twice {
            self.pressed = None;
        }
        twice
    }
    fn vault() -> Vault {
        Vault::new(data_dir().join("chat"))
    }
    fn forget_later(&mut self) -> Option<Talk> {
        self.gone.take()
    }
}

/// Writes and deletes one thing after the other, away from the interface.
struct Keeper(Sender<Job>);
enum Job {
    Keep(Box<Talk>),
    Picture(String, Arc<Vec<u8>>),
    Forget(Box<Talk>),
    Clear,
    Models(String),
    /// Everything before this is done.
    Done(Sender<()>),
}
impl Keeper {
    fn start() -> Keeper {
        let (to, jobs) = channel();
        thread("chat files", move || {
            let v = Chat::vault();
            while let Ok(j) = jobs.recv() {
                match j {
                    Job::Keep(t) => _ = v.keep(&t),
                    Job::Picture(f, b) => _ = v.keep_picture(&f, &b),
                    Job::Forget(t) => v.forget(&t),
                    Job::Clear => _ = v.clear(),
                    Job::Models(s) => _ = smooth_core::store::write_atomic(&models_file(), s.as_bytes()),
                    Job::Done(to) => _ = to.send(()),
                }
            }
        });
        Keeper(to)
    }
}
fn models_file() -> PathBuf {
    data_dir().join("chat").join("models.json")
}

/// Ready to be sent, and small enough to be shown.
fn ready(p: Pixels) -> Option<(Vec<u8>, Pixels)> {
    let fit = |most: u32| {
        let k = (most as f32 / p.w.max(p.h) as f32).min(1.0);
        p.shrink((p.w as f32 * k).round() as u32, (p.h as f32 * k).round() as u32)
    };
    let small = fit(SMALL);
    let bytes = image::png(&fit(LARGE)).ok()?;
    (bytes.len() < 5 << 20).then_some((bytes, small))
}
/// For a picture of it: conversations nobody had, and an answer on its way in the one that is open.
pub fn pretend(c: &mut Chat, talks: Vec<Talk>, open: Option<usize>, coming: bool) {
    (c.found, c.open) = ((0..talks.len()).collect(), open.map(|i| talks[i].id.clone()));
    (c.talks, c.looked, c.loaded) = (talks, true, true);
    if let Some(id) = c.open.clone().filter(|_| coming) {
        c.live.push(Live { talk: id, number: 0, stop: None, text: String::new(), shown: 0, end: None, pace: Pace::default(), at: Instant::now() });
    }
    c.turn += 1;
}
fn bitmap(p: Pixels) -> Rc<Bitmap> {
    Bitmap::new(p.w, p.h, p.bgra)
}

impl App {
    fn chat_post(&self) -> smooth_platform::Post<Event> {
        let link: Link = self.link.clone();
        Arc::new(move |e| link.send(Msg::Chat(News::Here(e))))
    }
    fn keeper(&mut self, j: Job) {
        // Automatic checks leave no trace of what they talk about.
        if !self.run.hands_off {
            let _ = self.st.chat.keeper.get_or_insert_with(Keeper::start).0.send(j);
        }
    }
    pub fn chat_shown(&self) -> bool {
        self.panel() == Some(&What::Chat)
    }
    fn chat_changed(&mut self) {
        self.st.chat.turn += 1;
        self.dirty |= topic::VIEW;
    }

    /// The panel has been opened.
    pub fn open_chat(&mut self) {
        self.chat_looks();
        // Whoever comes because an answer is there wants to see it.
        if let Some(id) = self.st.chat.unseen.take().filter(|id| self.st.chat.talks.iter().any(|t| t.id == *id)) {
            self.st.chat.open = Some(id);
        }
        self.st.drafts.entry(Field::Chat).or_insert_with(|| TextBox::tall(""));
        self.set_field(Some(Field::Chat));
        if !self.st.chat.loaded && !self.run.hands_off {
            Chat::vault().load(self.chat_post());
        }
        self.st.chat.loaded = true;
        if self.st.chat.busy() {
            self.later(Tick::Flow, 0);
        }
        self.st.chat.turn += 1;
    }
    /// Whom Start can offer to ask. Whoever has never asked anybody pays nothing for it but a look for one file.
    pub fn chat_known(&mut self) {
        if self.run.hands_off || std::mem::replace(&mut self.st.chat.looked, true) {
            return;
        }
        let Ok(known) = std::fs::read(models_file()) else { return };
        self.chat_ways(move |a| {
            let known: HashMap<String, Known> = serde_json::from_slice(&known).unwrap_or_default();
            for (name, k) in known {
                let Some(m) = Maker::ALL.into_iter().find(|m| m.name() == name) else { continue };
                let way = a.st.chat.way(&a.st.cfg.chat, m);
                if k.program == (way == Way::Program) && k.account == (way == Way::Account) && !k.models.is_empty() {
                    let s = &mut a.st.chat.sites[m as usize];
                    (s.models, s.asked) = (Some(Ok(k.models)), k.at);
                }
            }
        });
    }
    /// How somebody can reach them: only the store of Windows knows about the keys and the account. `then` can go by it.
    fn chat_ways(&mut self, then: impl FnOnce(&mut App) + Send + 'static) {
        let read = || (accounts::signed_in(), helper::state(), Maker::ALL.map(|m| (m, os::has_key(m))));
        self.ask_store(true, read, move |a, (signed, helper, keys)| {
            let c = &mut a.st.chat;
            let other = (c.signed, &c.helper) != (signed, &helper) || keys.iter().any(|(m, k)| c.sites[*m as usize].key != *k);
            (c.signed, c.helper) = (signed, helper);
            keys.into_iter().for_each(|(m, k)| c.sites[m as usize].key = k);
            then(a);
            if other {
                a.chat_changed();
            }
        });
    }
    /// Who can be reached. Asks nobody who was asked today.
    pub fn chat_looks(&mut self) {
        if self.run.hands_off {
            return;
        }
        self.chat_known();
        self.chat_ways(|a| {
            for m in Maker::ALL {
                let s = &a.st.chat.sites[m as usize];
                if a.st.chat.ready(&a.st.cfg.chat, m) && (now() - s.asked > FRESH || !matches!(s.models, Some(Ok(_)))) {
                    a.ask_models(m);
                }
            }
            a.entry_left();
        });
    }
    fn ask_models(&mut self, m: Maker) {
        let s = &mut self.st.chat.sites[m as usize];
        if !std::mem::replace(&mut s.asking, true) {
            os::look(m, self.st.chat.way(&self.st.cfg.chat, m), self.chat_post());
        }
    }
    /// The panel has been closed. An answer goes on without anybody looking.
    pub fn close_chat(&mut self, at: Option<(f32, bool)>) {
        self.remember_place(at);
        let c = &mut self.st.chat;
        (c.choosing, c.more, c.naming, c.marked, c.copied) = (false, false, None, None, None);
        self.cancel(Tick::Flow);
        for i in (0..self.st.chat.live.len()).rev() {
            self.chat_flow(i, true);
        }
        self.forget_talk();
    }
    fn remember_place(&mut self, at: Option<(f32, bool)>) {
        if let (Some(id), Some((y, end))) = (self.st.chat.open.clone(), at) {
            self.st.chat.places.insert(id, (!end).then_some(y));
        }
    }
    /// How far the conversation on show is scrolled, and whether that is its end.
    pub fn chat_place(&self) -> Option<(f32, bool)> {
        self.screens.iter().find_map(|s| {
            let f = [Slot::Sheet, Slot::Pop].into_iter().find_map(|x| s.surface(x).filter(|f| f.what == What::Chat))?;
            f.page.standing()
        })
    }

    pub fn chat_news(&mut self, n: News) {
        match n {
            News::Here(Event::Said(n, s)) => self.chat_said(n, s),
            News::Here(Event::Withdrawn(n)) => {
                if let Some(l) = self.st.chat.live.iter_mut().find(|l| l.number == n) {
                    (l.shown, l.end) = (0, None);
                    l.text.clear();
                    let id = l.talk.clone();
                    if let Some(m) = self.st.chat.talk_mut(&id).and_then(|t| t.messages.last_mut()) {
                        m.text.clear();
                    }
                    self.chat_changed();
                }
            }
            News::Here(Event::Models(m, way, r)) => {
                if way != self.st.chat.way(&self.st.cfg.chat, m) {
                    self.st.chat.sites[m as usize].asking = false;
                    return;
                }
                let s = &mut self.st.chat.sites[m as usize];
                s.asking = false;
                let bad = r.as_ref().err().copied();
                match r {
                    // Without a network the list of yesterday is as good as any.
                    Err(Trouble::Offline | Trouble::Busy | Trouble::Limit(_) | Trouble::Lost) if matches!(s.models, Some(Ok(_))) => {}
                    r => {
                        s.asked = if r.is_ok() { now() } else { 0 };
                        s.models = Some(r);
                    }
                }
                self.keep_models();
                // Whoever has asked before that was known.
                self.chat_waiting(m, bad);
                self.chat_changed();
            }
            News::Here(Event::Gate(n, s)) => self.gate_news(n, s),
            News::Here(Event::Left(m, gone)) => self.has_left(m, gone),
            News::Here(Event::Kept(all)) => {
                let c = &mut self.st.chat;
                for mut t in all {
                    // The program was closed before the answer came.
                    if let Some(m) = t.messages.last_mut().filter(|m| !m.mine && m.text.is_empty() && m.end == End::Whole) {
                        m.end = End::Stopped;
                    }
                    if !c.talks.iter().any(|x| x.id == t.id) {
                        c.talks.push(t);
                    }
                }
                c.talks.sort_by_key(|t| std::cmp::Reverse(t.used));
                self.find_talks();
                self.chat_changed();
            }
            News::Picture(p) => {
                self.st.chat.bringing = self.st.chat.bringing.saturating_sub(1);
                if let Some((bytes, small)) = p.filter(|_| self.st.chat.pictures.len() < MOST) {
                    let file = format!("{}.picture", name());
                    let pic = Picture { file: file.clone(), kind: "image/png".into(), w: small.w, h: small.h };
                    let b = bitmap(small);
                    self.st.chat.seen.borrow_mut().insert(file.clone(), Some(b.clone()));
                    self.st.chat.bytes.lock().unwrap_or_else(|e| e.into_inner()).insert(file, Arc::new(bytes));
                    self.st.chat.pictures.push((pic, b));
                }
                self.dirty |= topic::VIEW;
            }
            News::Seen(file, p) => {
                self.st.chat.seen.borrow_mut().insert(file, p.map(bitmap));
                self.dirty |= topic::VIEW;
            }
        }
    }
    /// So that nobody has to wait for them the next time.
    fn keep_models(&mut self) {
        let known: HashMap<&str, Known> = Maker::ALL
            .into_iter()
            .filter_map(|m| {
                let s = &self.st.chat.sites[m as usize];
                let Some(Ok(v)) = &s.models else { return None };
                let way = self.st.chat.way(&self.st.cfg.chat, m);
                Some((m.name(), Known { program: way == Way::Program, account: way == Way::Account, at: s.asked, models: v.clone() }))
            })
            .collect();
        if let Ok(s) = serde_json::to_string(&known) {
            self.keeper(Job::Models(s));
        }
    }
    /// After painting: pictures that somebody looks at and nobody has fetched.
    pub fn chat_wanted(&mut self) {
        let all = std::mem::take(&mut *self.st.chat.wanted.borrow_mut());
        if all.is_empty() || self.run.hands_off {
            return;
        }
        let link = self.link.clone();
        thread("chat pictures", move || {
            for f in all {
                let p = Chat::vault().picture(&f).and_then(|b| image::decode(&b, SMALL).ok());
                link.send(Msg::Chat(News::Seen(f, p)));
            }
        });
    }

    /// Ask what stands in the field.
    fn chat_send(&mut self) {
        let text = self.st.draft(Field::Chat).trim().to_string();
        let c = &self.st.chat;
        if (text.is_empty() && c.pictures.is_empty()) || c.answering() || c.bringing > 0 {
            return;
        }
        let Some(m) = c.who(&self.st.cfg.chat) else { return self.hold_question() };
        // What has failed, or has just been said, is over with the next question.
        if c.entry.as_ref().is_some_and(|e| matches!(e.stage, Stage::Failed(_) | Stage::Ready)) {
            self.cancel(Tick::ChatEntered);
            self.st.chat.entry = None;
        }
        self.st.chat.held = None;
        let pictures: Vec<Picture> = std::mem::take(&mut self.st.chat.pictures).into_iter().map(|p| p.0).collect();
        let model = self.st.chat.model(&self.st.cfg.chat, m).map_or(String::new(), |m| m.name.clone());
        self.st.drafts.insert(Field::Chat, TextBox::tall(""));
        let c = &mut self.st.chat;
        if c.editing.take().is_some() {
            let id = c.open.clone().unwrap_or_default();
            if let Some(t) = c.talk_mut(&id) {
                t.take_back();
            }
        }
        if c.talk().is_none() {
            let id = name();
            c.talks.insert(0, Talk { id: id.clone(), ..Default::default() });
            c.open = Some(id);
        }
        let id = c.open.clone().unwrap_or_default();
        if let Some(t) = c.talk_mut(&id) {
            t.ask(&text, pictures, m, &model, now());
        }
        (c.choosing, c.more, c.marked) = (false, false, None);
        self.chat_begin(&id, m);
    }
    /// The last question of a conversation stands there, and the place for its answer.
    fn chat_begin(&mut self, id: &str, m: Maker) {
        let c = &mut self.st.chat;
        c.count += 1;
        c.live.push(Live { talk: id.into(), number: c.count, stop: None, text: String::new(), shown: 0, end: None, pace: Pace::default(), at: Instant::now() });
        c.talks.sort_by_key(|t| std::cmp::Reverse(t.used));
        c.places.remove(id);
        self.st.chat.end = true;
        self.find_talks();
        self.keep_talk(id, true);
        if self.st.chat.model(&self.st.cfg.chat, m).is_none() {
            // It goes on when it is known what to ask for.
            self.ask_models(m);
        } else {
            self.chat_go(id);
        }
        self.chat_changed();
    }
    /// Those that have waited for the names of the models.
    fn chat_waiting(&mut self, m: Maker, bad: Option<Trouble>) {
        let c = &self.st.chat;
        let waits: Vec<(String, u64)> = c
            .live
            .iter()
            .filter(|l| l.stop.is_none() && l.end.is_none())
            .filter(|l| c.talks.iter().any(|t| t.id == l.talk && t.messages.last().is_some_and(|a| a.maker == m)))
            .map(|l| (l.talk.clone(), l.number))
            .collect();
        for (id, n) in waits {
            match bad.filter(|_| self.st.chat.model(&self.st.cfg.chat, m).is_none()) {
                Some(t) => self.chat_said(n, Said::End(End::Trouble(t))),
                None => self.chat_go(&id),
            }
        }
    }
    fn chat_go(&mut self, id: &str) {
        let post = self.chat_post();
        let c = &mut self.st.chat;
        let Some(t) = c.talks.iter().find(|t| t.id == id) else { return };
        let Some(m) = t.messages.last().map(|a| a.maker) else { return };
        let Some(model) = chat::chosen(c.models(m), self.st.cfg.chat.model(m)).cloned() else { return };
        let said: Vec<Message> = t.said().cloned().collect();
        let name = model.name.clone();
        let bytes = c.bytes.clone();
        let vault = Chat::vault();
        let look = Box::new(move |p: &Picture| {
            let here = bytes.lock().unwrap_or_else(|e| e.into_inner()).get(&p.file).cloned();
            here.map(|b| b.to_vec()).or_else(|| vault.picture(&p.file))
        });
        if let Some(a) = c.talk_mut(id).and_then(|t| t.messages.last_mut()) {
            a.model = name;
        }
        let way = c.way(&self.st.cfg.chat, m);
        let hands_off = self.run.hands_off;
        if let Some(l) = c.live.iter_mut().find(|l| l.talk == id).filter(|_| !hands_off) {
            l.stop = Some(os::ask(Question { number: l.number, maker: m, way, model, said, look }, post));
        }
    }
    /// Something of an answer has come.
    pub fn chat_said(&mut self, n: u64, s: Said) {
        let shown = self.chat_shown();
        let c = &mut self.st.chat;
        let Some(i) = c.live.iter().position(|l| l.number == n) else { return };
        let l = &mut c.live[i];
        match s {
            Said::Text(t) => l.text += &t,
            Said::End(e) => l.end = Some(e),
        }
        let looked_at = shown && c.open.as_deref() == Some(c.live[i].talk.as_str());
        if !looked_at {
            self.chat_flow(i, true);
        } else if !self.waiting(Tick::Flow) {
            self.st.chat.live[i].at = Instant::now();
            self.later(Tick::Flow, 0);
        }
    }
    /// Let out a few more words of what has come. `all`: nobody looks.
    fn chat_flow(&mut self, i: usize, all: bool) -> bool {
        let c = &mut self.st.chat;
        let l = &mut c.live[i];
        let over = l.end.is_some();
        let from = l.shown;
        if all {
            l.shown = l.text.len();
        } else {
            let dt = l.at.elapsed().as_secs_f32().min(0.3);
            l.at = Instant::now();
            let waiting = l.text[l.shown..].chars().count();
            let n = l.pace.step(dt, waiting, over);
            l.shown = Pace::cut(&l.text, l.shown, n, over).end;
        }
        let (id, more, done) = (l.talk.clone(), l.shown > from, over && l.shown == l.text.len());
        let text = l.text[from..l.shown].to_string();
        let end = l.end;
        if let Some(m) = c.talk_mut(&id).and_then(|t| t.messages.last_mut()).filter(|_| more || done) {
            m.text += &text;
            if let Some(e) = end.filter(|_| done) {
                m.end = e;
                m.at = now();
            }
        }
        if done {
            c.live.remove(i);
            // A key that is refused is no key, and somebody who is signed out has to know.
            if let Some(End::Trouble(t @ (Trouble::BadKey | Trouble::SignIn | Trouble::NoProgram | Trouble::Plan))) = end {
                if let Some(m) = c.talk_mut(&id).and_then(|t| t.messages.last()).map(|m| m.maker) {
                    c.sites[m as usize].models = Some(Err(t));
                }
            }
            if all && !self.chat_shown() && end != Some(End::Stopped) {
                self.st.chat.unseen = Some(id.clone());
            }
            self.keep_talk(&id, false);
            self.chat_changed();
        }
        more || done
    }
    /// The next step of whatever is on its way.
    pub fn chat_step(&mut self) {
        if !self.chat_shown() {
            return;
        }
        let Some(i) = self.st.chat.open.as_ref().and_then(|id| self.st.chat.live.iter().position(|l| l.talk == *id)) else { return };
        let begun = Instant::now();
        if self.chat_flow(i, false) {
            self.st.chat.turn += 1;
            self.show_words();
        }
        // A very long answer takes longer to lay out. The bar has to have the most of the time all the same.
        let step = STEP.max(4 * begun.elapsed().as_millis() as u64);
        // Until there is more to say, nothing is to be done here.
        let c = &self.st.chat;
        if c.open.as_ref().and_then(|id| c.live.iter().find(|l| l.talk == *id)).is_some_and(|l| l.shown < l.text.len() || l.end.is_some()) {
            self.after(Tick::Flow, step);
        }
    }
    /// The page takes over what has been written since. Only that is painted.
    fn show_words(&mut self) {
        for n in 0..self.screens.len() {
            for slot in [Slot::Sheet, Slot::Pop] {
                if self.screens[n].surface(slot).is_some_and(|s| s.what == What::Chat) {
                    let done = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.write(cx, &What::Chat).unwrap_or(false));
                    if done != Some(true) {
                        self.dirty |= topic::VIEW;
                    }
                }
            }
        }
    }
    /// After painting: to the end, if something new was asked.
    pub fn chat_painted(&mut self) {
        self.chat_wanted();
        if !self.chat_shown() || !std::mem::take(&mut self.st.chat.end) {
            return;
        }
        for n in 0..self.screens.len() {
            for slot in [Slot::Sheet, Slot::Pop] {
                if self.screens[n].surface(slot).is_some_and(|s| s.what == What::Chat) {
                    let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll(cx, &What::Chat, 1e7));
                }
            }
        }
    }
    fn chat_stop(&mut self) {
        let Some(i) = self.st.chat.open.as_ref().and_then(|id| self.st.chat.live.iter().position(|l| l.talk == *id)) else { return };
        let l = &mut self.st.chat.live[i];
        l.stop = None;
        // What nobody has seen yet was not wanted any more.
        l.text.truncate(l.shown);
        l.end = Some(End::Stopped);
        self.chat_flow(i, true);
    }

    fn keep_talk(&mut self, id: &str, pictures: bool) {
        if !self.st.cfg.chat.keep {
            return;
        }
        let Some(t) = self.st.chat.talks.iter().find(|t| t.id == id).cloned() else { return };
        if let Some(m) = t.last_question().and_then(|i| t.messages.get(i)).filter(|_| pictures) {
            for p in &m.pictures {
                let b = self.st.chat.bytes.lock().unwrap_or_else(|e| e.into_inner()).get(&p.file).cloned();
                if let Some(b) = b {
                    self.keeper(Job::Picture(p.file.clone(), b));
                }
            }
        }
        self.keeper(Job::Keep(Box::new(t)));
    }
    /// What was deleted is gone for good now.
    pub fn forget_talk(&mut self) {
        if let Some(t) = self.st.chat.forget_later() {
            self.keeper(Job::Forget(Box::new(t)));
            if self.chat_shown() {
                self.dirty |= topic::VIEW;
            }
        }
    }
    /// The program ends: what is to be kept is kept, and nobody works for us any more.
    pub fn leave_chat(&mut self) {
        for i in (0..self.st.chat.live.len()).rev() {
            let l = &mut self.st.chat.live[i];
            l.stop = None;
            l.end.get_or_insert(End::Stopped);
            self.chat_flow(i, true);
        }
        self.forget_talk();
        self.st.chat.entry = None;
        if let Some(k) = self.st.chat.keeper.take() {
            let (to, done) = channel();
            let _ = k.0.send(Job::Done(to));
            let _ = done.recv_timeout(Duration::from_secs(2));
        }
    }
    fn find_talks(&mut self) {
        let c = &mut self.st.chat;
        c.found = chat::find(&c.talks, self.st.drafts.get(&Field::ChatFind).map_or("", |t| t.text.as_str()));
        c.first = c.first.min(c.found.len().saturating_sub(1));
    }
    pub fn talks_typed(&mut self) {
        self.st.chat.first = 0;
        self.find_talks();
        self.dirty |= topic::VIEW;
    }
    fn show_talk(&mut self, id: Option<String>) {
        if self.st.chat.open == id {
            return;
        }
        let at = self.chat_place();
        self.remember_place(at);
        self.leave_edit();
        let c = &mut self.st.chat;
        (c.open, c.marked, c.choosing, c.more) = (id, None, false, false);
        self.set_field(Some(Field::Chat));
        if self.st.chat.answering() {
            self.later(Tick::Flow, 0);
        }
        self.chat_changed();
    }
    fn leave_edit(&mut self) {
        if let Some(was) = self.st.chat.editing.take() {
            self.st.drafts.insert(Field::Chat, TextBox::tall(&was));
            self.st.chat.pictures.clear();
            self.dirty |= topic::VIEW | topic::EDIT;
        }
    }
    fn say_copied(&mut self, c: Copied) {
        self.st.chat.copied = Some(c);
        self.later(Tick::ChatCopied, COPIED);
        self.dirty |= topic::VIEW;
    }
    /// It has been said for long enough.
    pub fn chat_copied(&mut self) {
        (self.st.chat.copied, self.st.chat.sure) = (None, false);
        self.dirty |= topic::VIEW;
    }

    pub fn chatting(&mut self, c: Chatting, monitor: isize) {
        match c {
            Chatting::Send => self.chat_send(),
            Chatting::Stop => self.chat_stop(),
            Chatting::New => self.show_talk(None),
            Chatting::Open(id) => self.show_talk(Some(id)),
            Chatting::List => {
                self.st.chat.list ^= true;
                self.st.drafts.remove(&Field::ChatFind);
                self.st.chat.naming = None;
                self.find_talks();
                self.set_field(Some(Field::Chat));
                self.dirty |= topic::VIEW;
            }
            Chatting::Choose => {
                self.st.chat.choosing ^= true;
                self.st.chat.more = false;
                self.dirty |= topic::VIEW;
            }
            Chatting::Ask(m) => self.set(|c| c.chat.maker = m),
            Chatting::Model(m, id) => {
                self.set(|c| c.chat.choose(m, &id));
                (self.st.chat.choosing, self.st.chat.more) = (false, false);
                self.set_field(Some(Field::Chat));
                self.dirty |= topic::VIEW;
            }
            Chatting::More => {
                self.st.chat.more ^= true;
                self.dirty |= topic::VIEW;
            }
            Chatting::Again => {
                let Some(id) = self.st.chat.open.clone().filter(|_| !self.st.chat.answering()) else { return };
                let Some(m) = self.st.chat.who(&self.st.cfg.chat) else { return self.chatting(Chatting::SetUp(self.st.cfg.chat.maker), monitor) };
                let model = self.st.chat.model(&self.st.cfg.chat, m).map_or(String::new(), |m| m.name.clone());
                self.st.chat.marked = None;
                if self.st.chat.talk_mut(&id).is_some_and(|t| t.again(m, &model, now())) {
                    self.chat_begin(&id, m);
                }
            }
            Chatting::Edit => {
                let Some(q) = self.st.chat.talk().and_then(|t| t.messages.get(t.last_question()?)).cloned().filter(|_| !self.st.chat.answering()) else { return };
                let was = self.st.draft(Field::Chat).to_string();
                self.st.chat.editing.get_or_insert(was);
                self.st.chat.pictures = q.pictures.iter().filter_map(|p| Some((p.clone(), self.st.chat.look(p)?))).collect();
                self.st.drafts.insert(Field::Chat, TextBox::tall(&q.text));
                self.set_field(Some(Field::Chat));
                self.dirty |= topic::VIEW | topic::EDIT;
            }
            Chatting::Leave => self.leave_edit(),
            Chatting::Copy(n) => {
                if let Some(t) = self.st.chat.talk().and_then(|t| t.messages.get(n)).map(|m| m.text.clone()) {
                    self.copy(&t);
                    self.say_copied(Copied::Message(n));
                }
            }
            Chatting::Report(n) => {
                if let Some(m) = self.st.chat.talk().and_then(|t| t.messages.get(n)).filter(|m| !m.mine).cloned() {
                    self.report_answer(&m);
                }
            }
            Chatting::CopyCode(n) => {
                if let Some(i) = self.st.chat.laid().and_then(|s| Some(s.items.get(n)?.2.clone())) {
                    self.copy(&i.text);
                    self.say_copied(Copied::Code(n));
                }
            }
            Chatting::Link(to) => {
                if smooth_core::markdown::leads(&to) {
                    self.act(Act::Url(to), self.keyboard());
                }
            }
            Chatting::Name(id) => {
                let Some(t) = self.st.chat.talks.iter().find(|t| t.id == id).map(|t| t.title.clone()) else { return };
                let mut b = TextBox::new(&t);
                b.select_all();
                self.st.drafts.insert(Field::ChatName, b);
                self.st.chat.naming = Some(id);
                self.st.chat.list = true;
                self.set_field(Some(Field::ChatName));
                self.dirty |= topic::VIEW;
            }
            Chatting::Delete(id) => {
                self.forget_talk();
                if self.st.chat.open.as_ref() == Some(&id) {
                    self.chat_stop();
                    self.show_talk(None);
                }
                let c = &mut self.st.chat;
                c.live.retain(|l| l.talk != id);
                if let Some(i) = c.talks.iter().position(|t| t.id == id) {
                    c.gone = Some(c.talks.remove(i));
                }
                self.find_talks();
                self.later(Tick::ChatGone, UNDO);
                self.chat_changed();
            }
            Chatting::Undo => {
                if let Some(t) = self.st.chat.gone.take() {
                    let id = t.id.clone();
                    self.st.chat.talks.push(t);
                    self.st.chat.talks.sort_by_key(|t| std::cmp::Reverse(t.used));
                    self.cancel(Tick::ChatGone);
                    self.find_talks();
                    self.show_talk(Some(id));
                }
            }
            Chatting::Drop(i) => {
                if i < self.st.chat.pictures.len() {
                    self.st.chat.pictures.remove(i);
                    self.dirty |= topic::VIEW;
                }
            }
            Chatting::SetUp(m) => {
                if !self.st.unfolded.contains(&WAYS) {
                    self.st.unfolded.push(WAYS);
                }
                self.open(What::Settings(Page::Chat), Some(monitor), None);
                self.set_field(Field::key_of(m));
            }
            Chatting::KeyPage(m) => self.act(Act::Url(m.keys().into()), self.keyboard()),
            Chatting::Billing(m) => self.act(Act::Url(m.billing().into()), self.keyboard()),
            Chatting::KeepKey(m) => self.keep_key(m),
            Chatting::ForgetKey(m) => {
                if !self.run.hands_off {
                    self.ask_store(false, move || os::forget_key(m), |_, _| ());
                }
                let s = &mut self.st.chat.sites[m as usize];
                (s.key, s.models) = (false, None);
                self.chat_changed();
            }
            Chatting::Enter(g) => {
                self.show_entry(monitor);
                self.enter(g);
            }
            Chatting::Fetch => {
                self.show_entry(monitor);
                self.fetch_helper();
            }
            Chatting::Browser => self.browser_again(),
            Chatting::Halt => self.halt(),
            Chatting::Offer => self.other_ways(),
            Chatting::Out(m, way) => self.sign_out(m, way),
            Chatting::Usage => self.act(Act::Url(ways::USAGE.into()), self.keyboard()),
            Chatting::Privacy => self.act(Act::Url(ways::PRIVACY.into()), self.keyboard()),
            Chatting::Instead(m) => {
                self.set(|c| c.chat.maker = m);
                self.chatting(Chatting::Again, monitor);
            }
            Chatting::Look(m) => {
                self.st.chat.sites[m as usize].models = None;
                self.look_again(m);
                self.chat_changed();
            }
            Chatting::Clear => {
                if !std::mem::replace(&mut self.st.chat.sure, true) {
                    self.later(Tick::ChatCopied, 6000);
                    self.dirty |= topic::VIEW;
                    return;
                }
                let c = &mut self.st.chat;
                c.live.clear();
                c.talks.clear();
                (c.open, c.gone, c.sure, c.marked) = (None, None, false, None);
                c.places.clear();
                c.seen.borrow_mut().clear();
                c.bytes.lock().unwrap_or_else(|e| e.into_inner()).clear();
                c.pictures.clear();
                self.cancel(Tick::ChatCopied);
                self.find_talks();
                self.keeper(Job::Clear);
                self.chat_changed();
            }
            Chatting::GoOn => {
                self.st.drafts.insert(Field::Chat, TextBox::tall(tr("Go on")));
                self.chat_send();
            }
            Chatting::Hand(m, text) => {
                self.st.chat.open = None;
                if self.st.cfg.chat.maker != m {
                    self.set(|c| c.chat.maker = m);
                }
                self.open(What::Chat, Some(monitor), None);
                self.st.drafts.insert(Field::Chat, TextBox::tall(&text));
                self.chat_send();
            }
            Chatting::Begin(text) => {
                self.st.chat.open = None;
                self.open(What::Chat, Some(monitor), None);
                self.st.drafts.insert(Field::Chat, TextBox::tall(&text));
                self.chat_send();
            }
        }
    }
    fn look_again(&mut self, m: Maker) {
        if !self.run.hands_off {
            self.ask_models(m);
        }
    }
    /// A key was typed or pasted. It is in nothing but Windows' own store after that.
    pub fn keep_key(&mut self, m: Maker) {
        let Some(f) = Field::key_of(m) else { return };
        let Some(t) = self.st.drafts.remove(&f).map(|t| t.text).filter(|t| !t.trim().is_empty()) else { return };
        let hands_off = self.run.hands_off;
        // Nothing of it stays in memory.
        let keep = move || smooth_platform::secret::wiped(t, |t| if hands_off { chat::sound(t.trim()) } else { os::keep_key(m, t) });
        self.ask_store(false, keep, move |a, ok| a.key_kept(m, ok));
    }
    fn key_kept(&mut self, m: Maker, ok: bool) {
        self.st.chat.bad = (!ok).then_some(m);
        if ok {
            self.set_field(None);
            let s = &mut self.st.chat.sites[m as usize];
            (s.key, s.models, s.asking) = (true, None, false);
            // A key somebody has just added is what they want to use.
            if m == Maker::ChatGpt && self.st.cfg.chat.codex && !self.st.chat.helper.signed_in {
                self.set(|c| c.chat.codex = false);
            }
            if self.st.chat.who(&self.st.cfg.chat).is_none_or(|w| w != self.st.cfg.chat.maker) {
                self.set(|c| c.chat.maker = m);
            }
            self.look_again(m);
        }
        self.chat_changed();
    }
    /// The name of a conversation has been typed.
    pub fn name_talk(&mut self) {
        let Some(id) = self.st.chat.naming.take() else { return };
        let text = self.st.draft(Field::ChatName).trim().to_string();
        if let Some(t) = self.st.chat.talk_mut(&id).filter(|_| !text.is_empty()) {
            (t.title, t.named) = (text, true);
            self.keep_talk(&id, false);
        }
        self.dirty |= topic::VIEW;
    }

    /// Pictures and files that are to go along with the question. `false`: there was nothing one could look at.
    pub fn bring(&mut self, c: clipboard::Clip) -> bool {
        let link = self.link.clone();
        let send = move |p: Option<(Vec<u8>, Pixels)>| link.send(Msg::Chat(News::Picture(p)));
        let room = MOST.saturating_sub(self.st.chat.pictures.len() + self.st.chat.bringing);
        let n = match c {
            clipboard::Clip::Image(p) if room > 0 => {
                thread("chat picture", move || send(ready(p)));
                1
            }
            clipboard::Clip::Png(b) if room > 0 => {
                thread("chat picture", move || send(image::decode(&b, LARGE).ok().and_then(ready)));
                1
            }
            clipboard::Clip::Files(f) => {
                let pic = |f: &String| ["png", "jpg", "jpeg", "gif", "bmp", "webp", "heic", "tif", "tiff"].iter().any(|e| f.to_lowercase().ends_with(&format!(".{e}")));
                let f: Vec<String> = f.into_iter().filter(pic).take(room).collect();
                let n = f.len();
                if n > 0 {
                    thread("chat picture", move || f.iter().for_each(|f| send(image::load(f, LARGE).ok().and_then(ready))));
                }
                n
            }
            _ => 0,
        };
        self.st.chat.bringing += n;
        if n > 0 {
            self.dirty |= topic::VIEW;
        }
        n > 0
    }

    /// Something was dropped on the open chat.
    pub fn chat_dropped(&mut self, files: &[String], text: Option<&str>) -> bool {
        if !files.is_empty() {
            return self.bring(clipboard::Clip::Files(files.to_vec()));
        }
        let Some(t) = text.filter(|t| !t.trim().is_empty()) else { return false };
        self.set_field(Some(Field::Chat));
        self.st.drafts.entry(Field::Chat).or_insert_with(|| Field::Chat.blank()).insert(t);
        self.dirty |= topic::EDIT;
        true
    }
    /// The wheel over the list of conversations.
    pub fn wheel_talks(&mut self, n: usize, slot: Slot, x: f32, delta: i32) -> bool {
        let over = self.st.chat.list && self.screens[n].surface(slot).is_some_and(|s| s.what == What::Chat && x - s.rect.x < crate::views::chat::LIST);
        if over {
            self.st.chat.turned += delta;
            let steps = self.st.chat.turned / 60;
            self.st.chat.turned -= steps * 60;
            let room = crate::views::chat::rows(&self.st);
            let c = &mut self.st.chat;
            let last = c.found.len().saturating_sub(room);
            let first = (c.first as i32 - steps).clamp(0, last as i32) as usize;
            if first != c.first {
                c.first = first;
                self.dirty |= topic::VIEW;
            }
        }
        over
    }
    /// Keys while the chat is open. `false`: they are for somebody else.
    pub fn chat_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        if !self.chat_shown() || self.shown.menu.is_some() {
            return false;
        }
        let field = self.st.field;
        let writing = field == Some(Field::Chat) && self.focus.is_none();
        match k {
            VK_ESCAPE if self.st.chat.marked.is_some() => {
                self.st.chat.marked = None;
                self.show_marks();
            }
            VK_ESCAPE if self.st.chat.naming.is_some() => {
                self.st.chat.naming = None;
                self.set_field(Some(Field::Chat));
                self.dirty |= topic::VIEW;
            }
            VK_ESCAPE if self.st.chat.choosing => self.chatting(Chatting::Choose, 0),
            VK_ESCAPE if self.st.chat.editing.is_some() => self.leave_edit(),
            VK_ESCAPE if field == Some(Field::ChatFind) => {
                self.st.drafts.remove(&Field::ChatFind);
                self.talks_typed();
                self.set_field(Some(Field::Chat));
            }
            VK_RETURN if writing && shift => {
                self.st.drafts.entry(Field::Chat).or_insert_with(|| TextBox::tall("")).insert("\n");
                self.dirty |= topic::EDIT;
            }
            VK_RETURN if writing => self.chat_send(),
            VK_RETURN if field == Some(Field::ChatName) && self.focus.is_none() => {
                self.name_talk();
                self.set_field(Some(Field::Chat));
            }
            VK_RETURN if field == Some(Field::ChatFind) && self.focus.is_none() => {
                if let Some(id) = self.st.chat.found.first().and_then(|i| self.st.chat.talks.get(*i)).map(|t| t.id.clone()) {
                    self.show_talk(Some(id));
                }
            }
            VK_C | VK_INSERT if ctrl && self.st.chat.marks().is_some() && !self.st.field.and_then(|f| self.st.drafts.get(&f)).is_some_and(|t| t.caret != t.anchor) => self.copy_marked(),
            VK_V if ctrl && writing => {
                // Text that comes with a picture of itself is text.
                let read = |host| clipboard::read_text(host).filter(|t| !t.is_empty()).map(clipboard::Clip::Text).or_else(|| clipboard::read(host));
                self.ask_clipboard(read, |a, c| match c {
                    Some(clipboard::Clip::Text(t)) => a.pasted(Field::Chat, Some(t)),
                    Some(c) => _ = a.bring(c),
                    None => {}
                });
            }
            VK_N if ctrl => self.chatting(Chatting::New, 0),
            VK_B if ctrl => self.chatting(Chatting::List, 0),
            VK_F if ctrl && !self.st.chat.talks.is_empty() => {
                if !self.st.chat.list {
                    self.chatting(Chatting::List, 0);
                }
                self.set_field(Some(Field::ChatFind));
            }
            VK_F2 => {
                if let Some(id) = self.st.chat.open.clone() {
                    self.chatting(Chatting::Name(id), 0);
                }
            }
            VK_Z if ctrl && self.st.chat.gone.is_some() && self.st.draft(Field::Chat).is_empty() => self.chatting(Chatting::Undo, 0),
            VK_UP if writing && self.st.draft(Field::Chat).is_empty() && self.st.chat.editing.is_none() && self.st.chat.open.is_some() => self.chatting(Chatting::Edit, 0),
            VK_UP | VK_DOWN | VK_HOME | VK_END if writing && !ctrl => self.caret_goes(k, shift),
            VK_PRIOR | VK_NEXT => {
                let by = if k == VK_PRIOR { -0.85 } else { 0.85 };
                for n in 0..self.screens.len() {
                    for slot in [Slot::Sheet, Slot::Pop] {
                        if self.screens[n].surface(slot).is_some_and(|s| s.what == What::Chat) {
                            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll(cx, &What::Chat, s.page.view() * by));
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
    /// To the line above or below, or to an end of this one.
    fn caret_goes(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let sh = self.gfx.shared.clone();
        let Some(w) = self.st.chat.composed.borrow().as_ref().map(|c| f32::from_bits(c.1)) else { return };
        let Some(t) = self.st.drafts.get(&Field::Chat) else { return };
        let Some(r) = self.st.chat.composed(&sh, &t.text, w) else { return };
        let at = moved(&t.text, &r, t.caret, k);
        if let Some(t) = self.st.drafts.get_mut(&Field::Chat) {
            t.place(at, shift);
        }
        self.dirty |= topic::EDIT;
    }
    /// The pointer is at a place of the question, seen from where its words begin.
    pub fn chat_caret(&mut self, x: f32, y: f32, select: bool) {
        let at = {
            let c = self.st.chat.composed.borrow();
            let (Some((text, _, r)), Some(t)) = (c.as_ref(), self.st.drafts.get(&Field::Chat)) else { return };
            if *text != t.text {
                return;
            }
            letters(text, r.at(x, y))
        };
        if let Some(t) = self.st.drafts.get_mut(&Field::Chat) {
            t.place(at, select);
        }
        self.dirty |= topic::EDIT;
    }

    // Marking words with the pointer.

    /// Begin at a point of the sheet, or go on to it.
    pub fn mark_words(&mut self, x: f32, y: f32, begin: bool) {
        let Some(at) = self.st.chat.laid().and_then(|s| s.at(x, y)) else { return };
        let c = &mut self.st.chat;
        c.marked = match c.marked.filter(|_| !begin) {
            Some((a, _)) => Some((a, at)),
            None => Some((at, at)),
        };
        self.show_marks();
    }
    /// The word at a point, or with `all` the whole paragraph.
    pub fn mark_word(&mut self, x: f32, y: f32) {
        let Some((n, at)) = self.st.chat.laid().and_then(|s| s.at(x, y)) else { return };
        let Some(i) = self.st.chat.laid().and_then(|s| s.items.get(n).map(|i| i.2.clone())) else { return };
        let (a, b) = word(&i, at);
        self.st.chat.marked = Some(((n, a), (n, b)));
        self.show_marks();
    }
    pub fn unmark(&mut self) {
        if self.st.chat.marked.take().is_some() {
            self.show_marks();
        }
    }
    fn show_marks(&mut self) {
        for n in 0..self.screens.len() {
            for slot in [Slot::Sheet, Slot::Pop] {
                if self.screens[n].surface(slot).is_some_and(|s| s.what == What::Chat) {
                    let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.mark_up(cx));
                }
            }
        }
    }
    fn copy_marked(&mut self) {
        if let Some((s, (a, b))) = self.st.chat.laid().zip(self.st.chat.marks()) {
            self.copy(&s.part(a, b));
        }
    }
    /// Which key opens the chat.
    pub fn chat_letter(&self) -> u16 {
        match self.st.cfg.chat.key {
            ChatKey::Y => 0x59,
            ChatKey::C => 0x43,
            ChatKey::J => 0x4a,
            ChatKey::Off => 0,
        }
    }
}
impl Field {
    /// Where the key of somebody is typed.
    pub fn key_of(m: Maker) -> Option<Field> {
        Some(match m {
            Maker::Claude => Field::ClaudeKey,
            Maker::ChatGpt => Field::ChatGptKey,
            Maker::Gemini => Field::GeminiKey,
            Maker::Router => return None,
        })
    }
}

/// A name for a file that says nothing.
fn name() -> String {
    random::<12>().unwrap_or_else(|| std::array::from_fn(|i| (now() >> (i % 8 * 8)) as u8)).iter().map(|b| format!("{b:02x}")).collect()
}
/// How many units of Windows so many letters are, and the other way round.
pub fn units(s: &str, letters: usize) -> u32 {
    s.chars().take(letters).map(|c| c.len_utf16() as u32).sum()
}
/// Where the caret goes in several lines with a key that means a line.
pub fn moved(text: &str, r: &Rich, caret: usize, k: VIRTUAL_KEY) -> usize {
    let (x, y, h) = r.caret(units(text, caret));
    let to = match k {
        VK_HOME => r.at(0.0, y + h / 2.0),
        VK_END => r.at(1e5, y + h / 2.0),
        VK_UP if y < h / 2.0 => 0,
        VK_UP => r.at(x, y - h / 2.0),
        _ if y + h * 1.5 > r.h => r.len,
        _ => r.at(x, y + h * 1.5),
    };
    letters(text, to)
}
pub fn letters(s: &str, units: u32) -> usize {
    let mut n = 0;
    s.chars()
        .take_while(|c| {
            n += c.len_utf16() as u32;
            n <= units
        })
        .count()
}
/// From where to where the word at `at` goes.
fn word(i: &Item, at: u32) -> (u32, u32) {
    let all: Vec<u16> = i.text.encode_utf16().collect();
    let part = |n: usize| all.get(n).is_some_and(|c| char::from_u32(*c as u32).is_none_or(|c| c.is_alphanumeric() || c == '_' || c == '’' || c == '\''));
    let (mut a, mut b) = (at as usize, at as usize);
    while a > 0 && part(a - 1) {
        a -= 1;
    }
    while part(b) {
        b += 1;
    }
    (a as u32, if b == a { (b + 1).min(all.len()) } else { b } as u32)
}
/// What went wrong, in one sentence.
pub fn says(st: &State, m: &Message) -> String {
    match m.end {
        End::Trouble(t) => t.says(m.maker, |at| {
            let at = smooth_platform::util::to_local(at);
            let day = smooth_core::date::Date::of(at);
            let time = smooth_core::date::clock(smooth_core::date::minutes(at), st.h24());
            match day.days() - st.today().days() {
                0 => tr("at {}").replace("{}", &time),
                1 => tr("tomorrow at {}").replace("{}", &time),
                _ => tr("on {day} at {time}").replace("{day}", &smooth_core::i18n::long_date(day)).replace("{time}", &time),
            }
        }),
        _ => tr("The answer was too long to be finished. Ask {} to go on.").replace("{}", m.maker.name()),
    }
}
/// And what somebody can do about it: one thing, and sometimes another one.
pub fn helps(st: &State, m: &Message) -> (String, Chatting, Option<(String, Chatting)>) {
    let one = |label: &str, c: Chatting| (label.to_string(), c, None);
    let End::Trouble(t) = m.end else { return one(tr("Go on"), Chatting::GoOn) };
    let gate = st.chat.gate(m.maker);
    match t.remedy() {
        Remedy::Again => one(tr("Try again"), Chatting::Again),
        Remedy::Key => one(tr("Open settings"), Chatting::SetUp(m.maker)),
        Remedy::Billing => one(tr("Open the page"), Chatting::Billing(m.maker)),
        Remedy::Model => one(tr("Choose another model"), Chatting::Choose),
        Remedy::New => one(tr("New conversation"), Chatting::New),
        Remedy::SignIn if t == Trouble::NoProgram => one(tr("Fetch it again"), Chatting::Fetch),
        Remedy::SignIn => gate.map_or_else(|| one(tr("Open settings"), Chatting::SetUp(m.maker)), |g| one(tr("Sign in again"), Chatting::Enter(g))),
        Remedy::Way => one(tr("See the other ways"), Chatting::Offer),
        Remedy::Privacy => one(tr("Open the page"), Chatting::Privacy),
        Remedy::Used => {
            // Somebody who can be asked at once, or else the way in that is left.
            let other = st.chat.instead(&st.cfg.chat, m.maker);
            let other = match other {
                Some(o) => (tr("Ask {}").replace("{}", o.name()), Chatting::Instead(o)),
                None if m.maker == Maker::Router => (tr("Continue with ChatGPT").into(), Chatting::Enter(st.chat.gate(Maker::ChatGpt).unwrap_or(Gate::ChatGpt))),
                None => (tr("Continue with OpenRouter").into(), Chatting::Enter(Gate::Router)),
            };
            if m.maker == Maker::ChatGpt {
                (tr("See my usage").into(), Chatting::Usage, Some(other))
            } else {
                (other.0, other.1, None)
            }
        }
    }
}

mod enter;
pub use enter::{Entry, Held, Stage};
/// What the other ways in are folded under in the settings.
pub const WAYS: &str = "ways";

#[cfg(test)]
mod film;
#[cfg(test)]
pub(crate) mod tests;
