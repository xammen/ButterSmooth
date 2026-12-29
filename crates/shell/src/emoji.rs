// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The emojis beside what was copied: opening them, going through them, putting one where the user was writing, and the thread
//! that draws them. All of it is there only while they are on show.
use crate::app::{file, App, Tick};
use crate::clips::{along, Pasting};
use crate::jobs::{Link, Msg};
use crate::state::*;
use crate::views::{emoji as view, topic};
use crate::win;
use smooth_compose::{Bitmap, Painter};
use smooth_core::emoji::{Book, Cell, Used};
use smooth_core::i18n::{language_code, tr};
use smooth_core::{store, Rect};
use smooth_platform::image::Pixels;
use smooth_platform::{clipboard, emoji, util};
use std::cell::{Cell as Shared, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Made by `tools/emoji.mjs`.
const PACKED: &[u8] = include_bytes!("../res/emoji/emoji.zst");
/// What they are called in the languages the program speaks besides English.
fn own(code: &str) -> Option<&'static [u8]> {
    Some(match code {
        "de" => include_bytes!("../res/emoji/de.zst"),
        "es" => include_bytes!("../res/emoji/es.zst"),
        "fr" => include_bytes!("../res/emoji/fr.zst"),
        "it" => include_bytes!("../res/emoji/it.zst"),
        "pl" => include_bytes!("../res/emoji/pl.zst"),
        "pt" => include_bytes!("../res/emoji/pt.zst"),
        "ru" => include_bytes!("../res/emoji/ru.zst"),
        "zh-cn" => include_bytes!("../res/emoji/zh-cn.zst"),
        _ => return None,
    })
}
fn book(code: &str) -> Option<Book> {
    let own = own(code).and_then(emoji::unpack);
    Some(Book::read(&emoji::unpack(PACKED)?, own.as_deref()))
}
/// So many of those used lately are shown.
const LATELY: usize = 28;
/// So many pictures stay in memory while they are on show, and so many of them are let go when there are more.
const MOST: usize = 900;
const LESS: usize = 250;
/// So many of them lie on one sheet, in lines of `ACROSS`.
const SHEET: usize = 64;
const ACROSS: usize = 8;
/// How far above and below what is on show they are fetched, in lines of them.
const AHEAD: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Emojing {
    /// Open the panel with them.
    Open,
    /// They, or what was copied.
    Place(bool),
    /// The first one of a kind.
    Kind(u8),
    /// Put it where the user was writing.
    Put(usize),
    Tone(u8),
}
#[derive(Default)]
pub struct Emojis {
    pub on: bool,
    pub book: Book,
    /// The book is there. It may be empty.
    pub ready: bool,
    pub cells: Vec<Cell>,
    pub at: usize,
    /// A kind was chosen: its name comes to the top.
    pub jumped: bool,
    pub used: Used,
    read: bool,
    faces: RefCell<HashMap<String, Option<Face>>>,
    wanted: RefCell<HashSet<String>>,
    /// How large a picture is on its sheet.
    side: Shared<u32>,
    looks: Shared<u64>,
    /// The thread that draws, and which one it is.
    to: Option<Sender<Vec<String>>>,
    turn: u64,
}
/// Where the picture of one is: on which sheet, and its number there.
#[derive(Clone)]
struct Face(Rc<Bitmap>, u32);

/// Several pictures of one size, laid out on one.
fn sheet(all: &[(String, Option<Pixels>)]) -> Option<Rc<Bitmap>> {
    let side = all.iter().find_map(|p| p.1.as_ref())?.w as usize;
    let (cols, rows) = (all.len().min(ACROSS), all.len().div_ceil(ACROSS));
    let mut bgra = vec![0; cols * rows * side * side * 4];
    for (n, p) in all.iter().enumerate() {
        let Some(p) = &p.1 else { continue };
        for (y, line) in p.bgra.chunks_exact(side * 4).enumerate() {
            let at = ((n / ACROSS * side + y) * cols + n % ACROSS) * side * 4;
            bgra[at..at + side * 4].copy_from_slice(line);
        }
    }
    Some(Bitmap::new((cols * side) as u32, (rows * side) as u32, bgra))
}
impl Emojis {
    /// Paint it. `false`: it is not there yet, and will be asked for.
    pub fn paint(&self, p: &Painter, sign: &str, at: Rect) -> bool {
        match self.faces.borrow().get(sign) {
            Some(Some(Face(b, n))) => {
                self.asked(b);
                p.image_of(b, self.side.get(), *n, at);
                true
            }
            Some(None) => false,
            None => {
                self.wanted.borrow_mut().insert(sign.into());
                false
            }
        }
    }
    fn lay_out(&self, all: Vec<(String, Option<Pixels>)>) {
        let mut faces = self.faces.borrow_mut();
        for all in all.chunks(SHEET) {
            let b = sheet(all);
            b.iter().for_each(|b| self.asked(b));
            for (n, (s, p)) in all.iter().enumerate() {
                p.iter().for_each(|p| self.side.set(p.w));
                faces.insert(s.clone(), b.clone().filter(|_| p.is_some()).map(|b| Face(b, n as u32)));
            }
        }
    }
    fn asked(&self, b: &Bitmap) {
        self.looks.set(self.looks.get() + 1);
        b.asked.set(self.looks.get());
    }
    fn list(&mut self, typed: &str) {
        self.cells = self.book.cells(typed, &self.used, LATELY);
        self.at = self.at.min(self.cells.len().saturating_sub(1));
    }
    /// What a picture of the panel shows, all of it at once.
    pub fn stand(&mut self, typed: &str, scale: f32) {
        let Some((mut book, mut pen)) = begin(scale, false) else { return };
        book.keep(|e| !e.late || pen.has(&e.sign));
        (self.on, self.ready, self.book) = (true, true, book);
        self.list(typed);
        let signs = self.cells.iter().take(400).map(|c| c.sign.clone()).chain(view::tones());
        let all: Vec<_> = signs.map(|s| (s.clone(), pen.picture(&s))).collect();
        self.lay_out(all);
    }
    /// How many were asked for and are not there.
    #[cfg(test)]
    pub fn missing(&self) -> usize {
        self.faces.borrow().values().filter(|b| b.is_none()).count() + self.wanted.borrow().len()
    }
    /// How many pictures there are, and how many bytes they take.
    #[cfg(test)]
    pub fn weight(&self) -> (usize, usize) {
        let f = self.faces.borrow();
        let sheets: HashMap<_, _> = f.values().flatten().map(|b| (Rc::as_ptr(&b.0), b.0.bgra.len())).collect();
        (f.len(), sheets.values().sum())
    }
}

/// What the thread that draws has to say.
pub enum Drawn {
    Book(Book),
    Faces(Vec<(String, Option<Pixels>)>),
}
fn begin(scale: f32, keep: bool) -> Option<(Book, emoji::Pen)> {
    let dir = file("emoji");
    let pen = emoji::Pen::new((view::FACE * scale).round() as u32, keep.then_some(&*dir)).ok()?;
    Some((book(language_code())?, pen))
}
/// Draws what is asked for, the latest first, and in between whatever is not in the file yet. It ends with the panel.
fn draw(link: Link, turn: u64, scale: f32, rx: Receiver<Vec<String>>) {
    let send = |d| link.send(Msg::Emoji(turn, d));
    let Some((mut book, mut pen)) = begin(scale, true) else { return send(Drawn::Book(Book::default())) };
    book.keep(|e| !e.late || pen.has(&e.sign));
    let mut left: Vec<String> = book.all().iter().rev().map(|e| e.sign.clone()).filter(|s| !pen.is_kept(s)).collect();
    send(Drawn::Book(book));
    let (mut asked, mut done, mut since): (Vec<String>, Vec<_>, _) = (vec![], vec![], Instant::now());
    loop {
        let idle = asked.is_empty() && done.is_empty() && left.is_empty();
        let more = if idle { rx.recv().map_err(|_| TryRecvError::Disconnected) } else { rx.try_recv() };
        match more {
            Ok(m) => {
                if asked.is_empty() && done.is_empty() {
                    since = Instant::now();
                }
                asked.extend(m.into_iter().rev());
                continue;
            }
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) => {}
        }
        match asked.pop() {
            Some(s) => {
                let p = pen.picture(&s);
                done.push((s, p));
            }
            None if done.is_empty() => {
                if let Some(s) = left.pop().filter(|s| !pen.is_kept(s)) {
                    pen.picture(&s);
                }
            }
            None => {}
        }
        // Those that come one after the other are shown together.
        if !done.is_empty() && (asked.is_empty() || done.len() == SHEET || since.elapsed() > Duration::from_millis(90)) {
            send(Drawn::Faces(std::mem::take(&mut done)));
            since = Instant::now();
        }
    }
}

impl App {
    pub fn emoji(&mut self, e: Emojing, monitor: isize) {
        match e {
            Emojing::Open => {
                self.open(What::Clips, Some(monitor), None);
                self.emoji_place(true);
            }
            Emojing::Place(on) => self.emoji_place(on),
            Emojing::Kind(k) => {
                if let Some(i) = self.st.emoji.cells.iter().position(|c| c.kind == k) {
                    self.choose_emoji(i);
                    self.st.emoji.jumped = true;
                }
            }
            Emojing::Put(i) => self.put_emoji(i, false),
            Emojing::Tone(t) => {
                self.st.emoji.used.tone = t;
                self.unsaved.emoji = true;
                self.after(Tick::Save, 500);
                let typed = self.st.draft(Field::Clips).to_string();
                self.st.emoji.list(&typed);
                self.st.settled = true;
                self.dirty |= topic::VIEW;
            }
        }
    }
    /// From what was copied to them, or back.
    pub fn emoji_place(&mut self, on: bool) {
        if self.panel() != Some(&What::Clips) || self.st.emoji.on == on {
            return;
        }
        (self.st.picked, self.st.anchor, self.st.closer) = (vec![], None, false);
        if on {
            // It may have been opened just now, and not be on the glass yet.
            let on = self.shown.panel.as_ref().map(|p| p.monitor);
            let Some(scale) = self.screens.iter().find(|s| Some(s.m.id) == on).map(|s| s.scale) else { return };
            let e = &mut self.st.emoji;
            if !std::mem::replace(&mut e.read, true) {
                e.used = store::load(&file("emoji.json"));
            }
            let (tx, rx) = channel();
            (e.on, e.to, e.turn) = (true, Some(tx), e.turn + 1);
            let (link, turn) = (self.link.clone(), e.turn);
            util::urgent_thread("emoji", move || draw(link, turn, scale, rx));
        } else {
            self.st.emoji.leave();
        }
        self.st.settled = false;
        self.first_clip();
    }
    /// All of them, or what is found, from the top.
    pub fn first_emoji(&mut self) {
        let typed = self.st.draft(Field::Clips).to_string();
        (self.st.emoji.at, self.st.emoji.jumped, self.st.pointing) = (0, false, false);
        self.st.emoji.list(&typed);
        self.reveal = true;
        self.dirty |= topic::VIEW | topic::LISTS;
    }
    pub fn emoji_drawn(&mut self, turn: u64, d: Drawn) {
        if !self.st.emoji.on || turn != self.st.emoji.turn {
            return;
        }
        match d {
            Drawn::Book(b) => {
                (self.st.emoji.book, self.st.emoji.ready) = (b, true);
                self.first_emoji();
            }
            Drawn::Faces(f) => {
                let e = &self.st.emoji;
                e.lay_out(f);
                let mut faces = e.faces.borrow_mut();
                if faces.len() > MOST {
                    let mut old: Vec<u64> = faces.values().flatten().map(|b| b.0.asked.get()).collect();
                    old.sort_unstable();
                    // Whole sheets, or nothing would be gained.
                    let from = old.get(LESS).copied().unwrap_or(0);
                    faces.retain(|_, b| b.as_ref().is_none_or(|b| b.0.asked.get() > from));
                }
                drop(faces);
                self.dirty |= topic::ICONS;
            }
        }
    }
    /// Have those drawn that are missing, and those that come next.
    pub fn fetch_emojis(&mut self) {
        let e = &self.st.emoji;
        let Some(to) = e.to.as_ref().filter(|_| e.ready) else { return };
        let mut all: Vec<String> = vec![];
        if let Some((from, view, wide)) = self.emojis_seen() {
            let far = AHEAD * view::CELL;
            // What is seen comes first, as it is read.
            for (from, to) in [(from, from + view), (from + view, from + view + far), (from - far, from)] {
                all.extend(view::near(&self.st, wide, (from, to)).map(|c| c.sign.clone()));
            }
        }
        all.extend(e.wanted.borrow_mut().drain());
        let mut faces = e.faces.borrow_mut();
        // Remember that they are on their way.
        all.retain(|s| !faces.contains_key(s) && faces.insert(s.clone(), None).is_none());
        if !all.is_empty() {
            let _ = to.send(all);
        }
    }
    /// How far they are scrolled, how much of them is seen at once, and how wide that is.
    fn emojis_seen(&self) -> Option<(f32, f32, f32)> {
        let (n, slot) = self.front()?;
        let s = self.screens[n].surface(slot).filter(|s| s.what == What::Clips)?;
        Some((s.page.scrolled(), s.page.view(), s.rect.w))
    }
    fn choose_emoji(&mut self, i: usize) {
        (self.st.emoji.at, self.st.emoji.jumped) = (i, false);
        (self.st.pointing, self.st.steering) = (false, true);
        self.reveal = true;
        self.dirty |= topic::VIEW;
    }
    pub fn point_emoji(&mut self, a: &Act) {
        let Act::Emoji(Emojing::Put(i)) = *a else { return };
        if i != self.st.emoji.at || !self.st.pointing {
            (self.st.emoji.at, self.st.emoji.jumped, self.st.pointing) = (i, false, true);
            self.dirty |= topic::VIEW;
        }
    }
    /// The keyboard among them; `false` when the key means nothing there.
    pub fn emoji_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        let (n, at, shift) = (self.st.emoji.cells.len(), self.st.emoji.at, win::held(VK_SHIFT));
        if k == VK_TAB && ctrl {
            self.emoji_place(false);
            return true;
        }
        let marked = self.st.drafts.get(&Field::Clips).is_some_and(|t| !t.selected().is_empty());
        if n == 0 {
            return matches!(k, VK_TAB | VK_RETURN | VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT);
        }
        let (_, view, wide) = self.emojis_seen().unwrap_or((0.0, 0.0, 0.0));
        let page = (view / view::CELL).max(1.0) as isize;
        let lines = |by| view::grid(&self.st, wide).down(at, by);
        let to = match k {
            VK_UP => lines(-1),
            VK_DOWN => lines(1),
            VK_PRIOR => lines(-page),
            VK_NEXT => lines(page),
            VK_TAB => {
                let mut kinds: Vec<u8> = self.st.emoji.cells.iter().map(|c| c.kind).collect();
                kinds.dedup();
                let i = kinds.iter().position(|k| *k == self.st.emoji.cells[at].kind).unwrap_or(0);
                let to = kinds[(i + if shift { kinds.len() - 1 } else { 1 }) % kinds.len()];
                self.emoji(Emojing::Kind(to), 0);
                return true;
            }
            VK_RETURN => {
                self.put_emoji(at, ctrl);
                return true;
            }
            VK_C if ctrl && !marked => {
                self.put_emoji(at, true);
                return true;
            }
            // What is written keeps the keys that select in it.
            _ if shift => return false,
            k => match along(k, ctrl, at, n, 0) {
                Some(to) => to,
                None => return false,
            },
        };
        self.choose_emoji(to);
        true
    }
    /// Into the window the user came from, or only copied. What was copied before is not kept: it is no longer what is copied.
    fn put_emoji(&mut self, i: usize, only_copy: bool) {
        let Some(sign) = self.st.emoji.cells.get(i).map(|c| c.sign.clone()) else { return };
        self.st.emoji.used.add(&sign);
        self.unsaved.emoji = true;
        self.after(Tick::Save, 500);
        if let Some(to) = self.takes_keys().filter(|_| !only_copy) {
            self.close(false);
            return self.paste_into(Pasting::emoji(sign, to));
        }
        if self.copy_emoji(&sign) {
            self.close(true);
            self.say(tr("Copied"), &sign);
        }
    }
    pub fn copy_emoji(&self, sign: &str) -> bool {
        self.run.hands_off || clipboard::write_secret(self.link_host(), sign).soon()
    }
}
impl Emojis {
    /// Nothing of them stays but what is written down.
    pub fn leave(&mut self) {
        let used = std::mem::take(&mut self.used);
        *self = Emojis { used, read: self.read, turn: self.turn, ..Default::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::emoji::Used;

    #[test]
    fn every_language_that_is_offered_finds_them() {
        let english = emoji::unpack(PACKED).unwrap();
        let count = english.lines().filter(|l| *l != "#").count();
        for l in smooth_core::i18n::offered().filter(|l| l.code != "en") {
            let own = emoji::unpack(own(l.code).unwrap_or_else(|| panic!("{}: no words for the emojis", l.code))).unwrap();
            assert_eq!(own.lines().count(), count, "{}", l.code);
        }
        for (code, typed) in [("de", "hund"), ("es", "perro"), ("fr", "chien"), ("it", "cane"), ("pl", "pies"), ("pt", "cachorro"), ("ru", "собака"), ("zh-cn", "狗"), ("ja", "dog")] {
            for typed in [typed, "dog"] {
                let found = book(code).unwrap().cells(typed, &Used::default(), 9);
                assert!(found.iter().take(6).any(|c| c.sign == "🐕"), "{code}: {typed}: {:?}", found.iter().take(9).map(|c| &c.sign).collect::<Vec<_>>());
            }
        }
    }
}
