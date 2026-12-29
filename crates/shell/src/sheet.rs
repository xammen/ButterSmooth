// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Where everything of a conversation stands: what was asked, the answers with their headings, lists, tables and code. It
//! is laid out again with every few words that arrive, so whatever has not changed is the very same thing as before, and
//! `speech.rs` can tell it by that. Letters count in UTF-16, from the beginning of the thing they are in.
use smooth_compose::painter::{mark, Shared};
use smooth_compose::{Align, Painter, Rich, Run, Voice};
use smooth_core::chat::Message;
use smooth_core::color::{Color, Palette};
use smooth_core::markdown::{colours, parse, Block, Carry, Ink, Kind, Line, Look, Mark, Side};
use smooth_core::{rect, Rect};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// How large an answer is written, and how far its lines are from each other.
pub const SIZE: f32 = 15.0;
pub const LINE: f32 = 23.0;
/// Between two paragraphs, two lines of a list, and in front of a heading.
const GAP: f32 = 12.0;
const NEAR: f32 = 6.0;
const ABOVE: f32 = 22.0;
/// How far a list is moved in.
const STEP: f32 = 24.0;
/// What is around the words of a question.
pub const ASK: (f32, f32) = (15.0, 9.5);
/// Around code, and what stands above it: its language, and the button to copy it.
const CODE: f32 = 14.0;
pub const HEAD: f32 = 36.0;
/// So many lines of code are laid out together: of a long one that is being written only the end is new.
const LINES: usize = 24;
/// Pictures that were asked about.
pub const PICTURE: f32 = 120.0;
/// Who answers, and the row of buttons under an answer.
const NAME: f32 = 26.0;
pub const ACTS: f32 = 32.0;

/// The colours, by their numbers in `Run::ink`.
const LINK: u8 = 1;
fn number(i: Ink) -> u8 {
    match i {
        Ink::Plain => 0,
        Ink::Word => 3,
        Ink::Text => 4,
        Ink::Number => 5,
        Ink::Note => 6,
        Ink::Name => 7,
    }
}
pub fn inks(c: &Palette) -> [Color; 8] {
    // Quiet ones that go with every accent: each is a role that is there already, a little closer to the words.
    let near = |a: Color, k: f32| a.mix(c.text, k);
    [c.text, near(c.accent, 0.1), c.dim, near(c.accent, 0.25), near(c.good, 0.35), near(c.warn, 0.35), c.faint.alpha((c.faint.a * 1.25).min(1.0)), near(c.text, 0.0)]
}

/// Words somewhere in it. `at`: the number of the first letter.
pub struct Bit {
    pub x: f32,
    pub y: f32,
    pub at: u32,
    pub rich: Rc<Rich>,
}
/// A sign that is no word. It comes with the letter of its number.
enum Deco {
    Dot(f32, f32),
    Said(f32, f32, Rc<Rich>),
    Box(Rect, bool),
    Bar(Rect),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Ask,
    Code,
}
/// One paragraph, list item, table, piece of code or question.
pub struct Item {
    pub h: f32,
    /// What it says, as it is copied.
    pub text: String,
    pub len: u32,
    pub bits: Vec<Bit>,
    decos: Vec<(u32, Deco)>,
    /// The box it lies in.
    pub card: Option<(Rect, f32, Ground)>,
    /// Which letters lead where.
    pub links: Vec<(Range<u32>, String)>,
    /// Small boxes behind words that are code.
    chips: Vec<Range<u32>>,
    /// Whatever says that what was there still stands where it stood, besides the words.
    shape: Vec<u64>,
    /// The language, if it is code.
    pub code: Option<String>,
}

impl Item {
    fn new(h: f32) -> Item {
        Item { h, text: String::new(), len: 0, bits: vec![], decos: vec![], card: None, links: vec![], chips: vec![], shape: vec![], code: None }
    }
    fn say(&mut self, x: f32, y: f32, rich: Rc<Rich>, text: &str, after: &str) {
        let at = self.len;
        self.text += text;
        self.text += after;
        self.len += rich.len + after.encode_utf16().count() as u32;
        self.bits.push(Bit { x, y, at, rich });
    }
    /// The places of some of its letters.
    pub fn rects(&self, r: Range<u32>) -> Vec<Rect> {
        let part = |b: &Bit| r.start.max(b.at) - b.at..r.end.min(b.at + b.rich.len).max(b.at) - b.at;
        self.bits.iter().filter(|b| b.at < r.end && b.at + b.rich.len > r.start).flat_map(|b| b.rich.rects(part(b)).into_iter().map(|q| q.offset(b.x, b.y))).collect()
    }
    /// The letter nearest to a point.
    pub fn at(&self, x: f32, y: f32) -> u32 {
        let far = |b: &&Bit| {
            let (dx, dy) = ((b.x - x).max(x - b.x - b.rich.w).max(0.0), (b.y - y).max(y - b.y - b.rich.h).max(0.0));
            dy * 1000.0 + dx
        };
        self.bits.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map_or(0, |b| b.at + b.rich.at(x - b.x, y - b.y))
    }
    /// The words from one letter to another.
    pub fn part(&self, r: Range<u32>) -> String {
        let all: Vec<u16> = self.text.encode_utf16().collect();
        let to = (r.end as usize).min(all.len());
        String::from_utf16_lossy(&all[(r.start as usize).min(to)..to])
    }
    /// All that `was` is still where it was, and this only goes on.
    pub fn goes_on(&self, was: &Item) -> bool {
        let last = was.len.saturating_sub(1)..was.len;
        self.text.starts_with(&was.text)
            && self.shape == was.shape
            && self.card.map(|c| (c.0.x, c.0.w)) == was.card.map(|c| (c.0.x, c.0.w))
            && was.len <= self.len
            && self.rects(last.clone()) == was.rects(last)
            && {
                let styles = |i: &Item| (i.chips.iter().filter(|c| c.end < was.len).cloned().collect::<Vec<_>>(), i.links.iter().filter(|l| l.0.end < was.len).cloned().collect::<Vec<_>>());
                styles(self) == styles(was)
            }
    }
    /// As much room as some of it takes.
    pub fn bounds(&self, r: Range<u32>) -> Rect {
        let decos = self.decos.iter().filter(|d| r.contains(&d.0)).map(|d| match &d.1 {
            Deco::Dot(x, y) => rect(x - 3.0, y - 3.0, 6.0, 6.0),
            Deco::Said(x, y, t) => rect(*x, *y, t.w, t.h),
            Deco::Box(r, _) | Deco::Bar(r) => *r,
        });
        let all = self.rects(r.clone()).into_iter().chain(decos);
        // Slanted letters lean over their place.
        all.reduce(both).map_or(Rect::default(), |r| r.inset(-6.0, -3.0))
    }
    pub fn paint(&self, p: &Painter, r: Range<u32>, c: &Palette) {
        let inks = inks(c);
        for (_, d) in self.decos.iter().filter(|d| r.contains(&d.0) || (r.start == 0 && d.0 == 0)) {
            match d {
                Deco::Dot(x, y) => p.circle(*x, *y, 2.25, c.dim),
                Deco::Said(x, y, t) => p.rich(t, (*x, *y), &[c.dim], None),
                Deco::Bar(r) => p.fill(*r, 1.5, c.track),
                Deco::Box(r, on) => {
                    p.stroke(*r, 5.0, 1.5, if *on { c.accent } else { c.faint });
                    if *on {
                        p.icon(crate::ui::g::CHECK, *r, 10.0, c.accent);
                    }
                }
            }
        }
        for q in self.chips.iter().filter(|q| q.start < r.end && q.end > r.start) {
            let q = q.start.max(r.start)..q.end.min(r.end);
            self.rects(q).into_iter().for_each(|b| p.fill(b.inset(0.0, 1.5), 5.5, c.card.alpha(c.card.a * 1.5)));
        }
        for b in self.bits.iter().filter(|b| b.at < r.end && b.at + b.rich.len > r.start) {
            let whole = r.start <= b.at && r.end >= b.at + b.rich.len;
            p.rich(&b.rich, (b.x, b.y), &inks, (!whole).then(|| r.start.saturating_sub(b.at)..(r.end - b.at).min(b.rich.len)));
        }
    }
}

/// Something that the page paints itself, between the words.
#[derive(Clone, Debug, PartialEq)]
pub enum Stand {
    /// The pictures of a question, by its number.
    Pictures(usize),
    /// Above code: the number of the item.
    Code(usize, String),
    /// Under a question, and under an answer.
    Acts(usize),
    /// What went wrong with an answer.
    Trouble(usize),
}
/// A conversation, from top to bottom.
#[derive(Default)]
pub struct Sheet {
    pub w: f32,
    pub items: Vec<(Id, f32, Rc<Item>)>,
    pub stands: Vec<(Rect, Stand)>,
    /// From where to where each message goes.
    pub messages: Vec<(f32, f32)>,
    pub total: f32,
    /// Where the next words will be, as long as there are none.
    pub waits: Option<(f32, f32)>,
}
/// Which message it belongs to, and the how manieth thing in it this is.
pub type Id = (usize, usize);

/// How an answer that is on its way is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Coming {
    /// More of it will come.
    pub open: bool,
}

/// What has been laid out, kept as long as it is in use.
#[derive(Default)]
pub struct Shelf {
    riches: RefCell<Old<Rc<Rich>>>,
    items: RefCell<Old<Rc<Item>>>,
    blocks: RefCell<Old<Rc<Vec<Block>>>>,
}
/// Things by their mark, and when each was wanted last.
struct Old<T> {
    all: HashMap<u64, (T, u32)>,
    turn: u32,
}
impl<T> Default for Old<T> {
    fn default() -> Self {
        Old { all: HashMap::new(), turn: 0 }
    }
}
impl<T: Clone> Old<T> {
    fn get(&mut self, key: u64) -> Option<T> {
        let turn = self.turn;
        self.all.get_mut(&key).map(|v| {
            v.1 = turn;
            v.0.clone()
        })
    }
    fn put(&mut self, key: u64, v: T) -> T {
        self.all.insert(key, (v.clone(), self.turn));
        v
    }
    fn next(&mut self) {
        // What was not wanted for a few turns: an answer that is being written leaves a lot behind.
        self.turn += 1;
        if self.turn.is_multiple_of(16) {
            let turn = self.turn;
            self.all.retain(|_, v| v.1 + 16 > turn);
        }
    }
}

struct Maker<'a> {
    sh: &'a Shared,
    shelf: &'a Shelf,
    w: f32,
}
const VOICE: Voice = Voice { size: SIZE, weight: 400, line: LINE, align: Align::Left, mono: false };

impl Maker<'_> {
    fn rich(&self, text: &str, voice: Voice, runs: &[Run], w: f32) -> Rc<Rich> {
        let key = mark((text, voice.size.to_bits(), voice.weight, voice.line.to_bits(), voice.align, voice.mono, runs, w.to_bits()));
        if let Some(r) = self.shelf.riches.borrow_mut().get(key) {
            return r;
        }
        // Nothing can be wrong with it but the device of the letters, and without that there is no program.
        let r = Rc::new(self.sh.rich(text, voice, runs, w.max(1.0)).or_else(|_| self.sh.rich("", voice, &[], 1.0)).expect("letters"));
        self.shelf.riches.borrow_mut().put(key, r)
    }
    fn line(&self, i: &mut Item, l: &Line, at: (f32, f32), voice: Voice, w: f32, after: &str) -> Rc<Rich> {
        let runs = runs(l);
        let r = self.rich(&l.text, voice, &runs, w);
        let from = i.len;
        let mut n = from;
        for s in &l.spans {
            let q = n..n + s.len;
            n = q.end;
            if let Some(to) = s.look.link.and_then(|k| l.links.get(k as usize)) {
                match i.links.last_mut().filter(|x| x.0.end == q.start && x.1 == *to) {
                    Some(x) => x.0.end = q.end,
                    None => i.links.push((q.clone(), to.clone())),
                }
            }
            if s.look.code {
                i.chips.push(q);
            }
        }
        i.say(at.0, at.1, r.clone(), &l.text, after);
        r
    }
    fn ask(&self, m: &Message) -> Rc<Item> {
        let mut i = Item::new(0.0);
        let most = (self.w * 0.8).round() - 2.0 * ASK.0;
        let r = self.rich(&m.text, VOICE, &[], most);
        let w = (r.w.ceil() + 2.0 * ASK.0).min(most + 2.0 * ASK.0);
        let x = self.w - w;
        i.h = r.h + 2.0 * ASK.1;
        i.card = Some((rect(x, 0.0, w, i.h), 19.0, Ground::Ask));
        i.say(x + ASK.0, ASK.1, r, &m.text, "");
        Rc::new(i)
    }
    fn name(&self, m: &Message) -> Rc<Item> {
        let mut i = Item::new(NAME);
        let says = if m.model.is_empty() { m.maker.name().to_string() } else { format!("{}  {}", m.maker.name(), m.model) };
        let n = m.maker.name().encode_utf16().count() as u32;
        let runs = [Run { from: 0, to: n, weight: Some(600), ..Default::default() }];
        i.decos.push((0, Deco::Said(0.0, 0.0, self.rich(&says, Voice { size: 12.5, line: 18.0, ..VOICE }, &runs, self.w))));
        Rc::new(i)
    }
    fn block(&self, b: &Block) -> Rc<Item> {
        let key = mark((b, self.w.to_bits()));
        if let Some(i) = self.shelf.items.borrow_mut().get(key) {
            return i;
        }
        let quoted = b.quote as f32 * 16.0;
        let list = if matches!(b.kind, Kind::Item(_)) { b.depth.max(1) } else { b.depth };
        let x = quoted + list as f32 * STEP;
        let w = (self.w - x).max(80.0);
        let mut i = Item::new(0.0);
        match &b.kind {
            Kind::Text | Kind::Item(_) => {
                i.h = self.line(&mut i, &b.line, (x, 0.0), VOICE, w, "").h;
                match &b.kind {
                    Kind::Item(Mark::Dot) => i.decos.push((0, Deco::Dot(x - 13.0, LINE / 2.0 + 0.5))),
                    Kind::Item(Mark::Number(n)) => {
                        let r = self.rich(&format!("{n}."), VOICE, &[], 60.0);
                        i.decos.push((0, Deco::Said(x - 7.0 - r.w, 0.0, r)));
                    }
                    Kind::Item(Mark::Box(on)) => i.decos.push((0, Deco::Box(rect(x - 21.0, (LINE - 15.0) / 2.0, 15.0, 15.0), *on))),
                    _ => {}
                }
            }
            Kind::Head(n) => {
                let (size, line) = [(21.0, 28.0), (18.0, 25.0), (16.0, 23.0)][(*n as usize).clamp(1, 3) - 1];
                i.h = self.line(&mut i, &b.line, (x, 0.0), Voice { size, line, weight: 650, ..VOICE }, w, "").h;
            }
            Kind::Rule => {
                i.h = 1.0;
                i.decos.push((0, Deco::Bar(rect(x, 0.0, w, 1.0))));
            }
            Kind::Code(lang) => self.code(&mut i, lang, &b.line.text, x, w),
            Kind::Table(sides, rows) => self.table(&mut i, sides, rows, x, w),
        }
        if b.quote > 0 {
            i.shape.push(i.h.to_bits() as u64);
        }
        for q in 0..b.quote {
            i.decos.push((0, Deco::Bar(rect(q as f32 * 16.0, 1.0, 3.0, i.h - 2.0))));
        }
        self.shelf.items.borrow_mut().put(key, Rc::new(i))
    }
    fn code(&self, i: &mut Item, lang: &str, text: &str, x: f32, w: f32) {
        let voice = Voice { size: 13.5, line: 20.0, mono: true, ..VOICE };
        let (mut y, mut carry) = (HEAD, Carry::default());
        let all: Vec<&str> = text.split('\n').collect();
        let parts = all.chunks(LINES).count();
        for (n, part) in all.chunks(LINES).enumerate() {
            let said = part.join("\n");
            let mut at = 0;
            let mut runs = vec![];
            for (len, ink) in colours(lang, &said, &mut carry) {
                if ink != Ink::Plain {
                    runs.push(Run { from: at, to: at + len, italic: ink == Ink::Note, ink: number(ink), ..Default::default() });
                }
                at += len;
            }
            let r = self.rich(&said, voice, &runs, w - 2.0 * CODE);
            y += r.h;
            i.say(x + CODE, y - r.h, r, &said, if n + 1 < parts { "\n" } else { "" });
        }
        i.h = y + CODE - 2.0;
        i.card = Some((rect(x, 0.0, w, i.h), 14.0, Ground::Code));
        i.code = Some(lang.into());
    }
    fn table(&self, i: &mut Item, sides: &[Side], rows: &[Vec<Line>], x: f32, w: f32) {
        let voice = |row: usize, side: usize| Voice {
            size: 14.0,
            line: 20.0,
            weight: if row == 0 { 600 } else { 400 },
            align: match sides.get(side) {
                Some(Side::Right) => Align::Right,
                Some(Side::Center) => Align::Center,
                _ => Align::Left,
            },
            mono: false,
        };
        const PAD: (f32, f32) = (22.0, 8.0);
        let n = rows.iter().map(Vec::len).max().unwrap_or(0);
        // What each column would like, and what it needs so that no word is broken.
        let mut wide = vec![(0.0f32, 0.0f32); n];
        for (y, row) in rows.iter().enumerate() {
            for (l, w) in row.iter().zip(&mut wide) {
                let r = self.rich(&l.text, Voice { align: Align::Left, ..voice(y, 0) }, &runs(l), 1e4);
                *w = (w.0.max(r.w.ceil() + 1.0), w.1.max(r.least().ceil() + 1.0));
            }
        }
        let room = w - PAD.0 * n.saturating_sub(1) as f32;
        let (likes, needs) = wide.iter().fold((0.0, 0.0), |a, w| (a.0 + w.0, a.1 + w.1));
        let cols: Vec<f32> = wide
            .iter()
            .map(|w| {
                if likes <= room {
                    w.0
                } else if needs >= room {
                    (w.1 * room / needs).floor()
                } else {
                    (w.1 + (w.0 - w.1) * (room - needs) / (likes - needs)).floor()
                }
            })
            .collect();
        i.shape = cols.iter().map(|c| c.to_bits() as u64).collect();
        let full = cols.iter().sum::<f32>() + w - room;
        let mut y = 0.0;
        for (ry, row) in rows.iter().enumerate() {
            if ry > 0 {
                i.decos.push((i.len, Deco::Bar(rect(x, y, full, 1.0))));
                y += 1.0;
            }
            let (mut cx, mut h) = (x, 20.0f32);
            for (n, (l, w)) in row.iter().zip(&cols).enumerate() {
                let end = if n + 1 < row.len() {
                    "\t"
                } else if ry + 1 < rows.len() {
                    "\n"
                } else {
                    ""
                };
                let r = self.line(i, l, (cx, y + PAD.1), voice(ry, n), *w, end);
                h = h.max(r.h);
                cx += w + PAD.0;
            }
            y += h + 2.0 * PAD.1;
        }
        i.h = y;
    }
}
/// The box around two others.
pub fn both(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
}
fn runs(l: &Line) -> Vec<Run> {
    let mut at = 0;
    let mut v = vec![];
    for s in &l.spans {
        let Look { bold, italic, code, strike, link } = s.look;
        if s.look != Look::default() {
            v.push(Run { from: at, to: at + s.len, weight: bold.then_some(650), italic, mono: code, strike, under: false, ink: if link.is_some() { LINK } else { 0 } });
        }
        at += s.len;
    }
    v
}
/// How far something is from what stands above it.
fn gap(above: &Block, b: &Block) -> f32 {
    match (&above.kind, &b.kind) {
        (Kind::Head(_), _) => 8.0,
        (_, Kind::Head(_)) => ABOVE,
        (_, Kind::Rule) | (Kind::Rule, _) => 20.0,
        (Kind::Item(_), Kind::Item(_)) => NEAR,
        (_, Kind::Code(_) | Kind::Table(..)) | (Kind::Code(_) | Kind::Table(..), _) => 14.0,
        _ => GAP,
    }
}

impl Sheet {
    /// `coming`: the last message is an answer that is being written.
    pub fn new(sh: &Shared, shelf: &Shelf, w: f32, all: &[&Message], coming: Option<Coming>) -> Sheet {
        let m = Maker { sh, shelf, w };
        let mut s = Sheet { w, ..Default::default() };
        let mut y = 6.0;
        for (n, msg) in all.iter().enumerate() {
            let top = y;
            let last = n + 1 == all.len();
            let put = |s: &mut Sheet, k: usize, y: f32, i: Rc<Item>| s.items.push(((n, k), y, i));
            if msg.mine {
                if !msg.pictures.is_empty() {
                    s.stands.push((rect(0.0, y, w, PICTURE), Stand::Pictures(n)));
                    y += PICTURE + 8.0;
                }
                if !msg.text.is_empty() {
                    let i = shelf.item(mark(("ask", &msg.text, w.to_bits())), || m.ask(msg));
                    let h = i.h;
                    put(&mut s, 0, y, i);
                    y += h;
                }
                s.stands.push((rect(0.0, y + 2.0, w, ACTS), Stand::Acts(n)));
                y += ACTS + 8.0;
            } else {
                put(&mut s, 0, y, shelf.item(mark(("name", msg.maker, &msg.model, w.to_bits())), || m.name(msg)));
                y += NAME;
                let open = last && coming.is_some_and(|c| c.open);
                let blocks = shelf.blocks(&msg.text, open);
                for (k, b) in blocks.iter().enumerate() {
                    if k > 0 {
                        y += gap(&blocks[k - 1], b);
                    }
                    let i = m.block(b);
                    if let Some(lang) = &i.code {
                        let c = i.card.map_or(Rect::default(), |c| c.0);
                        s.stands.push((rect(c.x, y, c.w, HEAD), Stand::Code(s.items.len(), lang.clone())));
                    }
                    let h = i.h;
                    put(&mut s, k + 1, y, i);
                    y += h;
                }
                if last && coming.is_some() {
                    if blocks.is_empty() {
                        s.waits = Some((0.0, y));
                        y += LINE;
                    }
                } else {
                    if trouble(msg) {
                        y += if blocks.is_empty() { 0.0 } else { GAP };
                        let h = if two(msg) { 104.0 } else { 64.0 };
                        s.stands.push((rect(0.0, y, w, h), Stand::Trouble(n)));
                        y += h;
                    }
                    s.stands.push((rect(0.0, y + 6.0, w, ACTS), Stand::Acts(n)));
                    y += ACTS + 6.0;
                }
                y += 18.0;
            }
            s.messages.push((top, y - top));
        }
        s.total = y;
        shelf.riches.borrow_mut().next();
        shelf.items.borrow_mut().next();
        shelf.blocks.borrow_mut().next();
        s
    }
    /// The thing at a point, or the nearest one, and the letter in it.
    pub fn at(&self, x: f32, y: f32) -> Option<(usize, u32)> {
        let said = || self.items.iter().enumerate().filter(|i| i.1 .2.len > 0);
        let (n, (_, top, i)) = said().find(|(_, (_, top, i))| y < top + i.h).or_else(|| said().next_back())?;
        // Above it, or below the last one: all before, or all of it.
        Some((n, if y < *top { 0 } else { i.at(x, y - top) }))
    }
    /// What is said between two such places.
    pub fn part(&self, from: (usize, u32), to: (usize, u32)) -> String {
        let mut out = String::new();
        let mut last: Option<(Id, bool)> = None;
        for (n, (id, _, i)) in self.items.iter().enumerate().take(to.0 + 1).skip(from.0).filter(|i| i.1 .2.len > 0) {
            let r = if n == from.0 { from.1 } else { 0 }..if n == to.0 { to.1 } else { i.len };
            let list = i.decos.iter().any(|d| matches!(d.1, Deco::Dot(..) | Deco::Said(..) | Deco::Box(..)));
            if let Some((_, l)) = last {
                out += if l && list { "\n" } else { "\n\n" };
            }
            if r.start == 0 && i.len > 0 && r.end > 0 && from != to {
                // The sign of a list belongs to its line.
                for d in &i.decos {
                    match &d.1 {
                        Deco::Dot(..) => out += "• ",
                        Deco::Box(_, on) => out += if *on { "☑ " } else { "☐ " },
                        _ => {}
                    }
                }
            }
            out += &i.part(r);
            last = Some((*id, list));
        }
        out
    }
    /// Where one could go with the pointer: letters and address.
    pub fn links(&self) -> impl Iterator<Item = (Rect, &str)> {
        self.items.iter().flat_map(|(_, y, i)| i.links.iter().flat_map(move |(r, to)| i.rects(r.clone()).into_iter().map(move |q| (q.offset(0.0, *y), to.as_str()))))
    }
}
/// Something is to be said about how it ended.
pub fn trouble(m: &Message) -> bool {
    use smooth_core::chat::End;
    matches!(m.end, End::Trouble(_) | End::Long)
}

/// There is more than one thing to do about it.
pub fn two(m: &Message) -> bool {
    use smooth_core::chat::{End, Maker, Trouble};
    m.maker == Maker::ChatGpt && matches!(m.end, End::Trouble(Trouble::Used(_)))
}

impl Shelf {
    fn item(&self, key: u64, make: impl FnOnce() -> Rc<Item>) -> Rc<Item> {
        if let Some(i) = self.items.borrow_mut().get(key) {
            return i;
        }
        let i = make();
        self.items.borrow_mut().put(key, i)
    }
    fn blocks(&self, text: &str, open: bool) -> Rc<Vec<Block>> {
        let key = mark((text, open));
        if let Some(b) = self.blocks.borrow_mut().get(key) {
            return b;
        }
        self.blocks.borrow_mut().put(key, Rc::new(parse(text, open)))
    }
    /// Other letters or another screen: nothing of it is right any more.
    pub fn clear(&self) {
        *self.riches.borrow_mut() = Default::default();
        *self.items.borrow_mut() = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn says(mine: bool, text: &str) -> Message {
        Message { mine, text: text.into(), ..Default::default() }
    }
    const ANSWER: &str = "## Un titre\n\nDu texte **gras** avec `du code` et [un lien](https://example.com).\n\n- un\n- deux\n\n| Nom | Prix |\n|---|--:|\n| Thé | 3 € |\n| Café | 2 € |\n\n```rust\nfn main() {\n    println!(\"oui\"); // non\n}\n```\n\nFin.";
    #[test]
    fn everything_has_its_place() {
        let (sh, shelf) = (Gfx::fonts().unwrap(), Shelf::default());
        let all = [says(true, "Bonjour"), says(false, ANSWER)];
        let s = Sheet::new(&sh, &shelf, 640.0, &all.iter().collect::<Vec<_>>(), None);
        assert_eq!(s.items.len(), 2 + 7);
        assert!(s.items.windows(2).all(|i| i[0].1 + i[0].2.h <= i[1].1 + 0.1), "nothing lies on anything else");
        assert!(s.total > s.items.last().unwrap().1);
        let all: String = s.part((0, 0), (s.items.len() - 1, 4));
        assert_eq!(all, "Bonjour\n\nUn titre\n\nDu texte gras avec du code et un lien.\n\n• un\n• deux\n\nNom\tPrix\nThé\t3 €\nCafé\t2 €\n\nfn main() {\n    println!(\"oui\"); // non\n}\n\nFin.");
        let link = s.links().next().unwrap();
        assert_eq!(link.1, "https://example.com");
        let (n, at) = s.at(link.0.x + 1.0, link.0.cy()).unwrap();
        assert_eq!(s.items[n].2.part(at..at + 7), "un lien");
        // The end of the page is the end of what is said.
        assert_eq!(s.at(600.0, s.total + 50.0).unwrap(), (s.items.len() - 1, 4));
        let kinds: Vec<_> = s.stands.iter().map(|s| std::mem::discriminant(&s.1)).collect();
        assert_eq!(kinds.len(), 3);
    }
    #[test]
    fn what_has_not_changed_is_the_same() {
        let (sh, shelf) = (Gfx::fonts().unwrap(), Shelf::default());
        let ask = says(true, "Bonjour");
        let step = |s: &str| {
            let a = says(false, s);
            Sheet::new(&sh, &shelf, 640.0, &[&ask, &a], Some(Coming { open: true }))
        };
        // Cut where words end, as the flow does it.
        let mut was = step("");
        assert!(was.waits.is_some());
        let mut jumps = 0;
        for (n, _) in ANSWER.match_indices([' ', '\n']) {
            let now = step(&ANSWER[..n + 1]);
            for (id, y, i) in &now.items {
                let Some((_, old, j)) = was.items.iter().find(|x| x.0 == *id) else { continue };
                assert_eq!(y, old, "what is above the end does not move");
                if !Rc::ptr_eq(i, j) {
                    assert_eq!(id.0, 1);
                    jumps += !i.goes_on(j) as u32;
                }
            }
            was = now;
        }
        // The columns of the table.
        assert!(jumps <= 3, "{jumps}");
    }
    #[test]
    fn a_very_long_answer_costs_little_to_go_on_with() {
        let (sh, shelf) = (Gfx::fonts().unwrap(), Shelf::default());
        let long = format!("{ANSWER}\n\n").repeat(120);
        let ask = says(true, "Bonjour");
        let step = |s: &str| {
            let a = says(false, s);
            Sheet::new(&sh, &shelf, 640.0, &[&ask, &a], Some(Coming { open: true })).total
        };
        step(&long);
        let begun = std::time::Instant::now();
        for i in 0..20 {
            step(&format!("{long}{}", "encore ".repeat(i)));
        }
        let each = begun.elapsed().as_secs_f32() * 1000.0 / 20.0;
        println!("{} letters: {each:.2} ms a step", long.len());
        assert!(each < 60.0, "{each}");
    }
}
