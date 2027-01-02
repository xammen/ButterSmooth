//! The controls. A view is a function that draws itself and says what can be clicked;
//! anything that has to move is declared here and carried out by the compositor.
use crate::logo;
use crate::state::*;
use smooth_compose::painter::{mark, mix, Marks};
use smooth_compose::rich::Rich;
use smooth_compose::{Align, Bitmap, Painter, TextStyle};
use smooth_core::centre::{Room, Thing};
use smooth_core::color::{bent, Color, Palette};
use smooth_core::config::{Island, Width};
use smooth_core::flow::{Part, Strip};
use smooth_core::progress::Load;
use smooth_core::{inner, outer, rect, Rect};
use smooth_motion::Stage;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

pub mod g {
    //! Glyphs of Segoe Fluent Icons.
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const REFRESH: char = '\u{E72C}';
    /// An extension, and what a window has at its corner.
    pub const PUZZLE: char = '\u{EA86}';
    pub const LINE: char = '\u{E921}';
    pub const SQUARE: char = '\u{E922}';
    pub const WIFI: [char; 5] = ['\u{EB5E}', '\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'];
    pub const ETHERNET: char = '\u{E839}';
    pub const OFFLINE: char = '\u{F384}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const VPN: char = '\u{E705}';
    pub const AIRPLANE: char = '\u{E709}';
    pub const HOTSPOT: char = '\u{E88A}';
    /// Waves with a line through them.
    pub const SILENT: char = '\u{F384}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const MUTE: char = '\u{E74F}';
    pub const POWER: char = '\u{E7E8}';
    pub const LOCK: char = '\u{E72E}';
    pub const MOON: char = '\u{E708}';
    pub const HIBERNATE: char = '\u{E917}';
    pub const RESTART: char = '\u{E777}';
    pub const SIGN_OUT: char = '\u{F3B1}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const NEXT: char = '\u{F8AD}';
    /// These two are written, see `Key::draw`.
    pub const BACK10: char = '\u{1}';
    pub const AHEAD10: char = '\u{2}';
    pub const PREV: char = '\u{F8AC}';
    pub const SHUFFLE: char = '\u{E8B1}';
    pub const REPEAT: char = '\u{E8EE}';
    pub const REPEAT_ONE: char = '\u{E8ED}';
    pub const BELL: char = '\u{EA8F}';
    pub const CALENDAR: char = '\u{E787}';
    pub const ADD: char = '\u{E710}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DELETE: char = '\u{E74D}';
    pub const PIN: char = '\u{E718}';
    pub const PINNED: char = '\u{E840}';
    pub const UNPIN: char = '\u{E77A}';
    pub const CLOSE: char = '\u{E711}';
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const CHECK: char = '\u{E73E}';
    pub const RIGHT: char = '\u{E76C}';
    pub const LEFT: char = '\u{E76B}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const BACK: char = '\u{E72B}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8A5}';
    pub const GLOBE: char = '\u{E774}';
    pub const CALC: char = '\u{E8EF}';
    pub const COPY: char = '\u{E8C8}';
    pub const PASTE: char = '\u{E77F}';
    pub const CAMERA: char = '\u{E722}';
    pub const MIC: char = '\u{E720}';
    pub const SUN: char = '\u{E706}';
    pub const NIGHT: char = '\u{F08C}';
    pub const TIMER: char = '\u{E916}';
    pub const CLOCK: char = '\u{E823}';
    pub const CPU: char = '\u{E950}';
    pub const MEMORY: char = '\u{EEA0}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const HEADPHONES: char = '\u{E7F6}';
    pub const SPEAKER: char = '\u{E7F5}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const MOUSE: char = '\u{E962}';
    pub const GAMEPAD: char = '\u{E7FC}';
    pub const PHONE: char = '\u{E8EA}';
    pub const HANG_UP: char = '\u{E778}';
    pub const PERSON: char = '\u{E77B}';
    pub const BRUSH: char = '\u{E771}';
    pub const APPS: char = '\u{E71D}';
    pub const SPACES: char = '\u{F246}';
    pub const INFO: char = '\u{E946}';
    pub const LINK: char = '\u{E71B}';
    pub const SHIELD: char = '\u{EA18}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const TEXT: char = '\u{E8D2}';
    pub const MORE: char = '\u{E712}';
    pub const LEAF: char = '\u{EC0A}';
    pub const SPEED: char = '\u{EC4A}';
    pub const CHAT: char = '\u{E8BD}';
    pub const CODE: char = '\u{E943}';
    pub const HIDE: char = '\u{ED1A}';
    pub const EYE: char = '\u{E7B3}';
    pub const WINDOW: char = '\u{E8A7}';
    pub const FOCUS: char = '\u{F272}';
    pub const STASH: char = '\u{F0E3}';
    pub const TOOLBOX: char = '\u{EC7A}';
    pub const LARGER: char = '\u{E740}';
    pub const SMALLER: char = '\u{E73F}';
    pub const BOLT: char = '\u{E945}';
    pub const SCREEN: char = '\u{E7F4}';
    /// A screen on a desk, as the button that shows the desktop.
    pub const DESKTOP: char = '\u{E977}';
    pub const PLACE: char = '\u{E707}';
    pub const VIDEO: char = '\u{E714}';
    pub const CAST: char = '\u{EC15}';
    pub const PICKER: char = '\u{EF3C}';
    pub const ACCESS: char = '\u{E776}';
    pub const EDIT: char = '\u{E70F}';
    /// Whoever drinks coffee stays awake.
    pub const CUP: char = '\u{EC32}';
    pub const KEY: char = '\u{E8D7}';
    pub const STOP: char = '\u{E71A}';
    pub const LIKE: char = '\u{E8E1}';
    pub const MUSIC: char = '\u{E8D6}';
    pub const FLAG: char = '\u{E7C1}';
    pub const MAIL: char = '\u{E715}';
    pub const QUEUE: char = '\u{E90B}';
    pub const BATTERY: [char; 11] = ['\u{E850}', '\u{E851}', '\u{E852}', '\u{E853}', '\u{E854}', '\u{E855}', '\u{E856}', '\u{E857}', '\u{E858}', '\u{E859}', '\u{E83F}'];
    pub const CHARGING: [char; 11] = ['\u{E85A}', '\u{E85B}', '\u{E85C}', '\u{E85D}', '\u{E85E}', '\u{E85F}', '\u{E860}', '\u{E861}', '\u{E862}', '\u{E83E}', '\u{EA93}'];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Toggle(bool),
    Radio(bool),
    Slider,
    Field,
    /// Leads to a page in the browser.
    Link,
    /// Only says something. The keyboard goes past it.
    Text,
    /// Opens something in its place, and closes it again.
    Fold(bool),
}

#[derive(Clone)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Right click.
    pub alt: Act,
    /// For screen readers.
    pub label: String,
    /// What it shows at the moment, also for them; may change while the button is held.
    pub detail: String,
    /// What it has unfolded. Said when it opens, and when somebody asks for more.
    pub help: String,
    /// It has its place, but cannot be used at the moment.
    pub off: bool,
    pub role: Role,
    /// Corner radius of the hover highlight; `None`: no highlight.
    pub glow: Option<f32>,
    /// Where the highlight lies, if not on all of the place.
    pub ground: Option<Rect>,
    /// What is in it answers the pointer itself. The highlight shows only while it is pressed.
    pub bare: bool,
    /// A slider's value.
    pub value: f32,
    /// Where on a slider its value runs, if the place is more than that. There the value goes to the finger; from anywhere else on
    /// the place it is pulled along from where it is.
    pub run: Option<Rect>,
    /// Shown in a bubble while hovering.
    pub tip: Option<String>,
    /// Can be dragged along the bar.
    pub drag: Option<String>,
    /// Something of the stash that can be dragged into other programs.
    pub take: Option<u64>,
    /// The sprite that gives way when this is pressed.
    pub pic: Option<String>,
    /// What the state should know while it is pointed at.
    pub over: Option<Over>,
    /// What opens from here belongs to this part of the page, not to all of the place.
    pub origin: Option<Rect>,
    pub zone: Zone,
    /// What goes on, if this stands for it beside the clock.
    pub chip: Option<Thing>,
}
/// Parts of one widget that have nothing to do with each other. To a screen reader they are groups of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zone {
    #[default]
    Whole,
    /// The song that plays.
    Playing,
    /// What could be played.
    Offers,
    /// Another player that is there too.
    Other,
}
impl Spot {
    pub fn new(r: Rect, label: &str, glow: Option<f32>, act: Act) -> Spot {
        Spot {
            r,
            act,
            alt: Act::None,
            label: label.into(),
            detail: String::new(),
            help: String::new(),
            off: false,
            role: Role::Button,
            glow,
            ground: None,
            bare: false,
            value: 0.0,
            run: None,
            tip: None,
            drag: None,
            take: None,
            pic: None,
            over: None,
            origin: None,
            zone: Zone::Whole,
            chip: None,
        }
    }
    /// The highlight and its corners.
    pub fn lit(&self) -> Option<(Rect, f32)> {
        Some((self.ground.unwrap_or(self.r), self.glow?))
    }
    /// Is this what opens from here? What goes on beside the clock opens its panel, and does not close it again.
    pub fn opens(&self, w: &What) -> bool {
        match &self.act {
            Act::Toggle(What::Quick(_)) => matches!(w, What::Quick(_)),
            Act::Toggle(x) => x == w,
            Act::Open(x) => self.chip.is_some() && x == w,
            _ => false,
        }
    }
    /// Where what opens from here comes from, if the place itself is at `r`.
    pub fn from(&self, r: Rect) -> Rect {
        self.origin.map_or(r, |o| o.offset(r.x - self.r.x, r.y - self.r.y))
    }
}

/// The round picture of somebody in a call.
#[derive(Clone)]
pub struct Face {
    pub id: String,
    /// The picture. The rim and the ring lie around it.
    pub r: Rect,
    /// It lies on the page by itself, on a rim that sets it off from the next one. Otherwise the page has painted it, and there
    /// is only the ring.
    pub loose: bool,
    pub pic: Option<Rc<Bitmap>>,
    pub letter: String,
    /// They cannot be heard: the sign that says why.
    pub quiet: Option<char>,
    /// The icon of an app, which has a shape of its own.
    pub app: bool,
}
/// A ring that fills, for what is being done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gauge {
    pub r: Rect,
    pub line: f32,
    pub value: f32,
    pub track: Color,
    pub fill: Color,
}
impl Face {
    pub fn looks_like(&self, o: &Face) -> bool {
        self.pic.as_ref().map(Rc::as_ptr) == o.pic.as_ref().map(Rc::as_ptr) && self.letter == o.letter && self.quiet == o.quiet && self.r.w == o.r.w
    }
}

/// A picture that keeps its identity between redraws, so it can glide to its new place.
#[derive(Clone)]
pub struct Sprite {
    pub key: String,
    pub r: Rect,
    pub draw: Drawn,
    /// A small picture in its lower right corner.
    pub badge: Option<Rc<Bitmap>>,
    /// Grows when the pointer comes near.
    pub magnify: bool,
}
#[derive(Clone)]
pub enum Drawn {
    Icon(Rc<Bitmap>, f32),
    /// Name to take a letter from while there is no icon.
    Letter(String),
    /// An icon of the notification area, by its number there. Some are another one all the time.
    Small(Rc<Bitmap>, usize),
    /// Whether an app is open, and the line it turns into while the app says how far it is.
    Dot(Color, Option<Load>),
    /// The mark of Start.
    Mark,
    /// What stands for a new version.
    Packet(Sign),
    Cover(Cover),
    /// The places for the covers, so many of them: a faint square where there is none yet.
    Places(usize),
    /// The app of another player.
    Other(Option<Rc<Bitmap>>, String),
    /// The name of the only playlist, and how long it is on its way.
    Name(String, Color),
}
/// The cover of a song or a playlist. Spotify wants them whole and with nothing on them, so around it is room for what
/// there is to say.
#[derive(Clone)]
pub struct Cover {
    pub pic: Option<Rc<Bitmap>>,
    /// Instead of a picture.
    pub letter: String,
    /// Corners; without any it is the icon of an app.
    pub round: f32,
    /// 0 for what plays, then those beside each other.
    pub place: usize,
    /// It was clicked and is on its way.
    pub ring: bool,
    /// It plays.
    pub mark: Option<Color>,
}
impl PartialEq for Cover {
    fn eq(&self, o: &Self) -> bool {
        self.same_picture(o) && (&self.letter, self.round, self.ring, self.mark) == (&o.letter, o.round, o.ring, o.mark)
    }
}
impl Cover {
    pub fn same_picture(&self, o: &Self) -> bool {
        self.pic.as_ref().map(Rc::as_ptr) == o.pic.as_ref().map(Rc::as_ptr)
    }
}
/// How much room.
pub const RING: f32 = 4.0;
impl Drawn {
    /// Part of the page itself: it lies under the edge of the glass, not on top of it.
    pub fn inside(&self) -> bool {
        matches!(self, Drawn::Cover(_) | Drawn::Places(_) | Drawn::Name(..) | Drawn::Other(..) | Drawn::Small(..))
    }
}
impl PartialEq for Drawn {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Drawn::Icon(a, x), Drawn::Icon(b, y)) => Rc::ptr_eq(a, b) && x == y,
            (Drawn::Letter(a), Drawn::Letter(b)) => a == b,
            (Drawn::Small(a, _), Drawn::Small(b, _)) => Rc::ptr_eq(a, b),
            (Drawn::Dot(a, x), Drawn::Dot(b, y)) => (a, x) == (b, y),
            (Drawn::Mark, Drawn::Mark) => true,
            (Drawn::Packet(a), Drawn::Packet(b)) => a == b,
            (Drawn::Cover(a), Drawn::Cover(b)) => a == b,
            (Drawn::Places(a), Drawn::Places(b)) => a == b,
            (Drawn::Other(a, x), Drawn::Other(b, y)) => a.as_ref().map(Rc::as_ptr) == b.as_ref().map(Rc::as_ptr) && x == y,
            (Drawn::Name(a, c), Drawn::Name(b, d)) => (a, c) == (b, d),
            _ => false,
        }
    }
}

/// A widget that turns into its controls and back. The page keeps the parts on layers of their own.
#[derive(Clone)]
pub struct Morph {
    pub on: bool,
    /// What gives way.
    pub words: Vec<Word>,
    /// They are about one of several things beside each other, and not about what plays.
    pub about: Option<usize>,
    pub keys: Vec<Key>,
    /// The timeline that comes with the buttons, if there is none anyway.
    pub line: Option<Line>,
    /// The words stay, and only the wave steps aside, to here.
    pub aside: Option<Rect>,
}
/// A line of text, or a glyph.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub r: Rect,
    pub style: TextStyle,
    /// What is kept free between it and the wave.
    pub clear: f32,
    /// It is sung, and this is the number of the line: the same words sung again are another line.
    pub verse: Option<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub name: &'static str,
    pub r: Rect,
    pub glyph: char,
    pub size: f32,
    pub color: Color,
}
impl Key {
    pub fn draw(&self, p: &Painter, r: Rect, color: Color) {
        let written = match self.glyph {
            g::BACK10 => "−10",
            g::AHEAD10 => "+10",
            _ => return p.icon(self.glyph, r, self.size, color),
        };
        p.words(written, r, Ui::style(self.size, 600, color, Align::Center));
    }
}
/// The time a timer has left, and the ring around its sign. Once a second only these two are painted again
/// (`Page::second`), so nothing else may lie in `dial` and `digits`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    /// Its middle, radius and width, and how large the sign in it is.
    pub ring: (f32, f32, f32, f32),
    pub sign: f32,
    /// Where the digits stand and how large they are, unless something else is there at the moment.
    pub time: Option<(Rect, f32)>,
}
impl Hand {
    pub fn dial(&self) -> Rect {
        let (x, y, radius, width) = self.ring;
        let half = radius + width / 2.0 + 0.5;
        rect(x - half, y - half, 2.0 * half, 2.0 * half)
    }
    pub fn digits(&self) -> Option<Rect> {
        self.time.map(|t| t.0)
    }
    /// Both, each as a thing of its own. Another length or a rest is news, and one turns into the other. A second is not.
    pub fn show(self, ui: &mut Ui) {
        let Some(t) = &ui.st.timer else { return };
        let is = (t.total, t.paused.is_some());
        for (key, r) in [("dial", Some(self.dial())), ("digits", self.digits())] {
            let Some(r) = r else { continue };
            ui.part((key, is), r, |ui| {
                ui.live();
                if key == "dial" {
                    self.draw_dial(ui.p, ui.st);
                } else {
                    self.draw_digits(ui.p, ui.st);
                }
            });
        }
        ui.out.hand = Some(self);
    }
    pub fn draw_dial(&self, p: &Painter, st: &State) {
        let (Some(t), c) = (&st.timer, &st.pal) else { return };
        let (still, (x, y, radius, width)) = (t.paused.is_some(), self.ring);
        p.ring(x, y, radius, width, t.left().as_secs_f32().ceil() / t.total.max(1) as f32, if still { c.dim } else { c.accent }, c.track);
        let sign = match (still, t.focus) {
            (true, _) => g::PAUSE,
            (_, true) => g::FOCUS,
            _ => g::TIMER,
        };
        p.icon(sign, rect(x - radius, y - radius, radius * 2.0, radius * 2.0), self.sign, c.dim);
    }
    pub fn draw_digits(&self, p: &Painter, st: &State) {
        if let (Some(t), Some((r, size)), c) = (&st.timer, self.time, &st.pal) {
            let s = smooth_core::date::countdown(t.left().as_secs_f32().ceil() as i64);
            p.text(&s, r, Ui::style(size, 600, if t.paused.is_some() { c.dim } else { c.text }, Align::Left));
        }
    }
}
/// How far something has got.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub r: Rect,
    /// The middle of the line.
    pub y: f32,
    pub value: f32,
    pub fill: Color,
    pub track: Color,
    /// Paused.
    pub still: bool,
}
impl Line {
    /// For pictures.
    pub fn draw(&self, p: &Painter) {
        for (r, c) in self.parts(LINE.0).into_iter().zip([self.track, self.fill]) {
            p.fill(r, r.h / 2.0, c);
        }
    }
    /// The whole line and the part that is done, `thick` high.
    pub fn parts(&self, thick: f32) -> [Rect; 2] {
        let r = rect(self.r.x, self.y - thick / 2.0, self.r.w, thick);
        let least = if thick > LINE.0 { thick } else { LINE.0 * smooth_compose::parts::BEGIN };
        [r, rect(r.x, r.y, (r.w * self.value).max(least), thick)]
    }
}
/// A picture as wide as the panel that ends in its ground.
#[derive(Clone)]
pub struct Backdrop {
    pub map: std::rc::Rc<Bitmap>,
    pub r: Rect,
    /// How much of it may be seen.
    pub much: f32,
    /// Where it begins to end, and where it has ended, as parts of its height.
    pub end: (f32, f32),
}
impl Backdrop {
    pub fn paint(&self, p: &Painter, r: Rect) {
        p.image_ending(&self.map, r, PANEL, self.much, self.end);
    }
}
impl PartialEq for Backdrop {
    fn eq(&self, o: &Backdrop) -> bool {
        std::rc::Rc::ptr_eq(&self.map, &o.map) && (self.r, self.much, self.end) == (o.r, o.much, o.end)
    }
}
/// How thick it is, and under the pointer.
pub const LINE: (f32, f32) = (3.0, 5.0);
/// Where the words go when they give way, and where the buttons come from.
pub const ASIDE: f32 = -8.0;
pub const FROM: f32 = 10.0;
impl Morph {
    /// When the `i`-th button comes. What the wave leaves first is free first.
    pub fn stage(&self, i: usize) -> Stage {
        Stage::coming(if self.aside.is_some() { self.keys.len().saturating_sub(i + 1) } else { i })
    }
    /// How much light a button has. Where nothing lights up behind it, the sign itself does.
    pub fn light(&self, lit: bool) -> f32 {
        if self.aside.is_some() && !lit {
            0.72
        } else {
            1.0
        }
    }
    /// Where the wave is, and how much of it there is.
    pub fn wave(&self, r: Rect, at: f32) -> (Rect, f32) {
        let (Some(to), e) = (self.aside, Stage::ASIDE.at(at)) else {
            let gone = Stage::GOING.at(at);
            return (r.offset(ASIDE * gone, 0.0), 1.0 - gone);
        };
        let mix = |a: f32, b: f32| a + (b - a) * e;
        (rect(mix(r.x, to.x), mix(r.y, to.y), mix(r.w, to.w), mix(r.h, to.h)), 1.0)
    }
    /// All of it at one moment, for pictures. `wave`: where that is at rest. `lit`: the button that is pointed at.
    pub fn draw(&self, p: &Painter, at: f32, wave: Option<Rect>, lit: Option<&str>) {
        let faint = |c: Color, k: f32| c.alpha(c.a * k);
        let gone = if self.aside.is_some() { 0.0 } else { Stage::GOING.at(at) };
        for w in &self.words {
            let end = wave.filter(|r| self.aside.is_some() && w.r.right() <= r.x).map_or(f32::MAX, |r| self.wave(r, at).0.x);
            let style = TextStyle { color: faint(w.style.color, 1.0 - gone), ..w.style };
            if w.r.right() <= end {
                p.words(&w.text, w.r.offset(ASIDE * gone, 0.0), style);
            } else {
                p.text_fading(&w.text, rect(w.r.x, w.r.y, end - 8.0 - w.r.x, w.r.h), style, 24.0);
            }
        }
        for (i, k) in self.keys.iter().enumerate() {
            let e = self.stage(i).at(at);
            k.draw(p, k.r.offset(FROM * (1.0 - e), 0.0), faint(k.color, e * self.light(lit == Some(k.name))));
        }
        let e = Stage::coming(self.keys.len()).at(at);
        for (r, c) in self.line.iter().flat_map(|l| l.parts(LINE.0).into_iter().zip([l.track, l.fill])) {
            p.fill(rect(r.x, r.y, r.w * e, r.h), r.h / 2.0, faint(c, e));
        }
    }
}

/// A plain box under what is painted. The compositor has it, so it can glide, grow and change its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    pub key: u64,
    pub r: Rect,
    pub radius: f32,
    pub color: Color,
    /// Any box like it may take its place: the cards of one page become those of the next.
    pub loose: bool,
    /// The number of the part it comes along with, or 0.
    pub with: usize,
    /// It is the light behind what is chosen, and this is what it goes about in.
    pub home: Option<Rect>,
    pub pour: Option<Pour>,
    /// However far away it was, it is the same one and goes there.
    pub roams: bool,
    /// How many milliseconds after the others it changes its colour, or comes.
    pub late: u16,
}
/// In how late something changes: that is only meant for when it comes.
const ARRIVING: u16 = 1 << 15;
/// How long something that is so late waits.
pub fn wait(late: u16, comes: bool) -> std::time::Duration {
    std::time::Duration::from_millis(if late & ARRIVING != 0 && !comes { 0 } else { late & !ARRIVING } as u64)
}
/// A plate that says how much there is of something by how wide it is. It fills when it is first seen, and takes its time
/// to say something else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pour {
    /// When it was last filled up, if that is news. It lights up once for it.
    pub full: Option<i64>,
    pub gleam: Color,
}
/// A button that shows only while the pointer or the keyboard is on what it belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
    /// The number of the spot it belongs to, and of its own.
    pub of: usize,
    pub at: usize,
    pub glyph: char,
    pub look: Look,
}
/// What it lies in, how it moves (the `surge`-th time it has set out), whether somebody knows how far it is, whether nothing comes at the
/// moment, and whether it is there and sinks. Another `nr` is another one.
#[derive(Clone, Copy, Debug)]
pub struct Butter {
    pub r: Rect,
    pub nr: u32,
    pub way: smooth_motion::Animated,
    pub surge: u32,
    pub known: bool,
    pub held: bool,
    pub over: bool,
}
/// In `Yield::of`: a word that belongs to no place. It counts, and another word may take its place.
pub const COUNT: usize = usize::MAX;
/// A word at the end of a place, seen while nobody points at that.
#[derive(Clone, Debug, PartialEq)]
pub struct Yield {
    pub of: usize,
    pub r: Rect,
    pub text: String,
    pub style: TextStyle,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Plain,
    /// It does nothing at the moment.
    Faint,
    /// It is on, and stays when the others hide.
    On,
}
impl Look {
    /// The colour of its sign, and how much of it there is.
    pub fn paint(self, c: &Palette) -> (Color, f32) {
        match self {
            Look::Plain => (c.text, 0.7),
            Look::Faint => (c.text, 0.3),
            Look::On => (c.accent, 1.0),
        }
    }
}

/// Everything a view declares besides what it paints.
#[derive(Default, Clone)]
pub struct Out {
    pub spots: Vec<Spot>,
    /// Where the scrolled part goes and how tall it is.
    pub body: Option<(Rect, f32)>,
    /// Which list that is, on pages of one panel that have nothing to do with each other.
    pub list: u32,
    /// How far it is scrolled when it takes the place of another list.
    pub begin: f32,
    /// Where its rows are, by what they are, in a list to which something can be added in the middle. See `Body::stays`.
    pub stands: Vec<(u64, f32)>,
    pub caret: Option<Rect>,
    /// How late the field comes that it stands in.
    pub caret_late: u16,
    /// The selection frame; it glides between places.
    pub ring: Option<(Rect, f32)>,
    /// What lies under the chosen window of Alt+Tab. It glides as well.
    pub mark: Option<(Rect, f32)>,
    /// What was unfolded last. When it opens, the list shows all of it.
    pub opened: Option<Rect>,
    pub sprites: Vec<Sprite>,
    /// The people in a call. Whoever comes first lies on top.
    pub faces: Vec<Face>,
    /// A picture under all of it.
    pub behind: Option<Backdrop>,
    /// What somebody has put over Start, where it moves; see `canvas.rs`.
    pub show: Option<crate::canvas::Show>,
    /// The tiles above the guide for a mailbox.
    pub fan: Option<crate::fan::Fan>,
    /// The small picture in the guide to the extension.
    pub peek: Option<crate::peek::Peek>,
    /// How far something is that is being done.
    pub gauge: Option<Gauge>,
    /// Sound and brightness in the form of the chosen layout.
    pub dials: Vec<crate::dial::Dial>,
    /// What it shows of the sound besides the value of these. As long as that is the same, nothing has to be painted.
    pub steady: Option<u64>,
    /// Letters that press a place.
    pub keys: Vec<(char, usize)>,
    /// How loud both ends of the call are.
    pub swing: Option<crate::swing::Swing>,
    /// How loud each app in the mixer is.
    pub lights: Vec<crate::lights::Light>,
    /// The arrows on the page that turn; see `Ui::arrow`.
    pub arrows: Vec<crate::arrows::Arrow>,
    /// The sign that turns while something is asked for; see `Ui::whirl`.
    pub whirls: Vec<crate::whirl::Whirl>,
    /// The large clock.
    pub clock: Option<crate::clock::Clock>,
    /// A panel of this program with made-up things on it, and the line that says how long it stays; see `showcase.rs`.
    pub scene: Option<crate::showcase::Scene>,
    pub rail: Option<crate::showcase::Rail>,
    /// The number of a version whose dot is a block of butter, and where that is.
    pub perch: Option<crate::showcase::Perch>,
    /// How long the call has lasted, to the second. Nothing else may lie in there.
    pub talk: Option<Rect>,
    pub wave: Option<(Rect, Color)>,
    /// How loud something is.
    pub level: Option<crate::level::Plan>,
    /// The sign of the sound on the bar, and the number beside it.
    pub says: Vec<crate::says::Say>,
    /// The cover that comes towards the pointer.
    pub lift: Option<String>,
    pub morph: Option<Morph>,
    /// How far the song is, where that can always be seen.
    pub timeline: Option<Line>,
    /// The timer that runs here.
    pub hand: Option<Hand>,
    /// Live pictures of windows: whose, where, and their corners.
    pub thumbs: Vec<(isize, Rect, f32)>,
    pub reveals: Vec<Reveal>,
    /// What makes room for them while they are seen.
    pub yields: Vec<Yield>,
    /// Butter that says how far a download is.
    pub butter: Option<Butter>,
    /// Blocks of butter that show what they do.
    pub tiles: Vec<crate::block::Tile>,
    /// Where the row of copied things passes by.
    pub cards: Option<crate::cards::Stage>,
    /// Where the themes pass by.
    pub gallery: Option<crate::gallery::Stage>,
    /// Things on the list that take long to paint, next to each other. There may be a turn for each.
    pub heavy: Vec<Rect>,
    /// Text too long for its place: it scrolls by.
    pub marquee: Option<(Rect, String, TextStyle)>,
    /// Text fields: where the text starts, how wide it is, its size.
    pub edits: Vec<(Field, Rect, f32)>,
    /// What keeps its identity when the page changes. Only known after a rehearsal.
    pub parts: Vec<Part>,
    /// What is turned page by page on it, while the rest stays.
    pub strips: Vec<Strip>,
    pub plates: Vec<Plate>,
    /// Where this page is among its neighbours, to the right and downwards. What is new comes from there.
    pub place: (i32, i32),
    /// Somebody is typing: what is found is there at once.
    pub brisk: bool,
    /// Something was done to what is on it: it moves, even in the middle of typing.
    pub settled: bool,
    /// The scrolled part is the words of the song, and where its lines stand. They have a life of their own (`verses.rs`).
    pub verses: Option<Rc<crate::lyrics::Plan>>,
    /// The scrolled part is a conversation; its words are painted in `speech.rs`.
    pub sheet: Option<Rc<crate::sheet::Sheet>>,
    /// What another page is about, if it is the same list all the same: it keeps its place and shows this.
    pub about: Option<Rect>,
}

pub struct Ui<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub st: &'a State,
    pub c: Palette,
    pub out: Out,
    pub ctx: Ctx,
    /// Painted on glass, where plates have a life of their own. In a picture they are just painted.
    pub staged: bool,
    /// Which of several alike this is; part of every name given from here on.
    scope: u64,
    /// The heading of what is painted from here on.
    with: usize,
    names: HashMap<u64, u32>,
    /// How long what is painted from here on waits before it changes.
    late: u16,
    /// What is turned page by page and all of this lies on.
    strip: u64,
    /// No parts in here.
    whole: bool,
    open: Vec<(usize, Marks)>,
}

/// What depends on the screen the view is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ctx {
    /// The dock has joined the edge of this screen.
    pub docked: bool,
    /// How many app buttons fit in the bar.
    pub apps: usize,
    pub monitor: isize,
    pub w: f32,
    pub h: f32,
    /// The size each widget has here. On a full bar that is less than what was chosen.
    pub widths: [Width; Island::Tools as usize + 1],
    /// How much there is for what goes on beside the clock.
    pub room: Room,
    /// The widgets that begin behind a thin line, one bit for each: the dock has nothing else to tell them apart.
    pub lines: u32,
    /// Those that lie on one ground with others, in the same way.
    pub runs: u32,
    /// The widget of the mail is there to say what has just come. While the bar is away only the clock comes out.
    pub mail: bool,
    /// It lies on a dark plate of its own, whatever the theme is: the tools below a picture.
    pub night: bool,
}
impl Ctx {
    /// Is this widget one with its neighbours to the eye?
    pub fn in_run(&self, i: Island) -> bool {
        self.runs >> i as u32 & 1 == 1
    }
    pub fn line(&self, i: Island) -> bool {
        self.lines >> i as u32 & 1 == 1
    }
    pub fn width(&self, i: Island) -> Width {
        self.widths[i as usize]
    }
    /// The code that has just come stands in the widget of the mail.
    pub fn code_by_mail(&self, st: &State) -> bool {
        self.mail && st.code_by_mail(self.monitor)
    }
}

/// The corners of a panel. All others follow from it: what lies inside something has its radius less the gap (`inner`).
pub const PANEL: f32 = 32.0;
/// Of cards, rows and buttons on the usual margin of a panel.
pub const CARD: f32 = inner(PANEL, 18.0);
/// Of the light behind a sign that has no shape of its own, in a place `side` high or wide, whichever is less. It is a
/// tile like the rows and cards around it, and never a disc.
pub const fn soft(side: f32) -> f32 {
    (side * 0.3).min(CARD)
}
/// A shortcut as it is written on the keyboard: `Del` is `Suppr` on a French one.
pub fn keys(s: &str) -> String {
    let name = |k| match k {
        "Enter" => smooth_core::i18n::tr("Enter"),
        "Shift" => smooth_core::i18n::tr("Shift"),
        "Del" => smooth_core::i18n::tr("Del"),
        "Esc" => smooth_core::i18n::tr("Esc"),
        k => k,
    };
    s.split(" + ").map(name).collect::<Vec<_>>().join(" + ")
}
/// How large the name of a panel or of a page in it is written. The days and the hours that a panel is about are larger.
pub const TITLE: f32 = 16.0;
/// Of a menu, and of the list for quick switching.
pub const MENU: f32 = 18.0;
/// Of covers from Spotify, which wants them no rounder, wherever they are and also on their way.
pub const ART: f32 = 4.0;
/// The cross that closes a window in the previews.
pub const CROSS: f32 = 11.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
    Quiet,
}

impl<'a, 'p> Ui<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx) -> Self {
        let mut out = Out::default();
        let mut open = vec![];
        if p.is_dry() {
            // The page itself is the first part.
            out.parts.push(Part { r: p.area(), ..Default::default() });
            open.push((0, Marks { from: p.origin(), ..Default::default() }));
            p.swap_marks(open[0].1);
        }
        Ui { p, st, c: if ctx.night { st.night() } else { st.pal }, out, ctx, staged: false, scope: 0, with: 0, names: HashMap::new(), late: 0, strip: 0, whole: false, open }
    }
    /// The same on glass.
    pub fn staged(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx) -> Self {
        Ui { staged: true, ..Self::new(p, st, ctx) }
    }
    /// All that was declared.
    pub fn done(mut self) -> Out {
        while !self.open.is_empty() {
            self.end();
        }
        // The light under the pointer and the selection frame lie on boxes that were painted like that.
        let k = self.p.bend;
        for s in &mut self.out.spots {
            s.glow = s.glow.map(|q| bent(q, k, s.r.w, s.r.h));
        }
        self.out.ring = self.out.ring.map(|(r, q)| (r, bent(q, k, r.w, r.h)));
        self.out
    }

    // What makes a page change instead of being replaced; see "Nothing pops" in docs/DESIGN.md.

    fn name(&mut self, key: impl Hash) -> u64 {
        let above = self.open.last().map_or(0, |o| self.out.parts[o.0].key);
        let k = mix(mix(self.scope, above), mark(key)).max(1);
        // Two of the same name are the first and the second.
        let n = self.names.entry(k).or_default();
        *n += 1;
        mix(k, *n as u64).max(1)
    }
    /// What is painted until `end` is one thing, called `key`, and lies in `r`. On the next page it is known by that name:
    /// it glides to its new place, and fades only if it looks different. Parts can have parts. Next to each other they
    /// should not overlap.
    pub fn begin(&mut self, key: impl Hash, r: Rect) {
        if !self.p.is_dry() || self.whole {
            return;
        }
        let part = Part { key: self.name(key), r, up: self.open.last().map_or(0, |o| o.0), with: self.with, late: self.late, strip: self.strip, ..Default::default() };
        self.out.parts.push(part);
        let o = self.p.origin();
        let last = self.p.swap_marks(Marks { from: (r.x + o.0, r.y + o.1), ..Default::default() }).unwrap_or_default();
        if let Some(top) = self.open.last_mut() {
            top.1 = last;
        }
        self.open.push((self.out.parts.len() - 1, Marks::default()));
    }
    pub fn end(&mut self) {
        if self.whole {
            return;
        }
        let Some((i, _)) = self.open.pop() else { return };
        let was = self.p.swap_marks(self.open.last().map_or(Marks::default(), |o| o.1)).unwrap_or_default();
        let p = &mut self.out.parts[i];
        (p.words, p.ink, p.unsure) = (was.words, was.ink, was.unsure);
    }
    pub fn part<R>(&mut self, key: impl Hash, r: Rect, f: impl FnOnce(&mut Self) -> R) -> R {
        self.begin(key, r);
        let out = f(self);
        self.end();
        out
    }
    /// The part being painted changes by itself, or under somebody's fingers: its news are shown at once.
    pub fn live(&mut self) {
        if let Some(o) = self.open.last().filter(|o| o.0 > 0) {
            self.out.parts[o.0].live = true;
        }
    }
    /// The part being painted is filled by a picture, and another one comes over it.
    pub fn solid(&mut self) {
        if let Some(o) = self.open.last().filter(|o| o.0 > 0) {
            self.out.parts[o.0].solid = true;
        }
    }
    /// What is painted in here has no parts of its own, whatever it is made of: it follows the keys, and changes at once.
    pub fn at_once(&mut self, f: impl FnOnce(&mut Self)) {
        let was = std::mem::replace(&mut self.whole, true);
        f(self);
        self.whole = was;
    }
    /// What is painted in here changes so many milliseconds after the rest: things that happen one after the other.
    pub fn after<R>(&mut self, ms: u16, f: impl FnOnce(&mut Self) -> R) -> R {
        let was = std::mem::replace(&mut self.late, ms);
        let out = f(self);
        self.late = was;
        out
    }
    /// The same only for what was not there before. What is there answers at once.
    pub fn arriving<R>(&mut self, ms: u16, f: impl FnOnce(&mut Self) -> R) -> R {
        self.after(ms | ARRIVING, f)
    }
    /// What is painted in here belongs to `key`: the same names on another page are other things.
    pub fn within<R>(&mut self, key: impl Hash, f: impl FnOnce(&mut Self) -> R) -> R {
        let was = self.enter(key);
        let out = f(self);
        self.leave(was);
        out
    }
    /// What is painted in here is one page of several, and number `page` of them is on show. The next one comes from `step`
    /// further on. Its parts belong to that page alone.
    pub fn strip(&mut self, key: impl Hash, page: i64, step: (f32, f32), f: impl FnOnce(&mut Self)) {
        let was = self.strip;
        self.strip = mark(key).max(1);
        self.out.strips.push(Strip { key: self.strip, page, step });
        self.within((self.strip, page), f);
        self.strip = was;
    }
    /// The same without an end; what it returns leads back with `leave`.
    pub fn enter(&mut self, key: impl Hash) -> (u64, usize) {
        let to = mix(self.scope, mark(key));
        (std::mem::replace(&mut self.scope, to), self.with)
    }
    /// The same for what the last part is the heading of: it opens under it, and closes into it.
    pub fn unfold(&mut self, key: impl Hash) -> (u64, usize) {
        let was = self.enter(key);
        self.with = self.out.parts.len().saturating_sub(1);
        was
    }
    pub fn leave(&mut self, (scope, with): (u64, usize)) {
        (self.scope, self.with) = (scope, with);
    }
    /// A box in one colour that keeps its identity: a card, the light behind what is chosen, the knob of a switch.
    pub fn plate(&mut self, key: impl Hash, r: Rect, radius: f32, color: Color) {
        self.sheet(key, r, radius, color, false);
    }
    /// The same for one that grows out of something small, wherever on the page that was, and goes back into it.
    pub fn grown(&mut self, key: impl Hash, r: Rect, radius: f32, color: Color) {
        self.plate(key, r, radius, color);
        if let Some(p) = self.out.plates.last_mut().filter(|_| self.staged) {
            p.roams = true;
        }
    }
    fn sheet(&mut self, key: impl Hash, r: Rect, radius: f32, color: Color, loose: bool) {
        if !self.staged {
            return self.p.fill(r, radius, color);
        }
        let radius = bent(radius, self.p.bend, r.w, r.h);
        // A rehearsal and the painting after it say the same.
        let key = self.name(key);
        self.out.plates.push(Plate { key, r, radius, color, loose, with: self.with, home: None, pour: None, roams: false, late: self.late });
    }
    /// How much there is of something, 0–1, in `r`. What is there but not worth a dot is one all the same. `key` has to be
    /// the same wherever it shows. `full`: see `Pour`.
    pub fn meter(&mut self, key: impl Hash, r: Rect, v: f32, color: Color, track: Color, full: Option<i64>) {
        let (key, q) = (mark(key), r.h / 2.0);
        self.plate(("track", key), r, q, track);
        if v <= 0.0 {
            return;
        }
        self.plate(("meter", key), rect(r.x, r.y, (r.w * v.min(1.0)).max(r.h), r.h), q, color);
        let gleam = if self.c.dark { self.c.text } else { self.c.warn };
        if let Some(p) = self.out.plates.last_mut().filter(|_| self.staged) {
            p.pour = Some(Pour { full, gleam });
        }
    }
    /// A picture that lies under everything on the page. The compositor has it apart from that, so that what changes on top
    /// of it leaves it alone, and can fade out where it can still be seen.
    pub fn backdrop(&mut self, b: Backdrop) {
        if self.staged {
            self.out.behind = Some(b);
        } else {
            b.paint(self.p, b.r);
        }
    }
    /// A picture or a film that is cut, or that plays.
    pub fn show(&mut self, s: crate::canvas::Show) {
        if self.staged {
            self.out.show = Some(s);
        } else {
            s.paint(self.p);
        }
    }
    /// The light behind what is chosen among the things in `home`.
    pub fn light(&mut self, key: impl Hash, home: Rect, r: Rect, radius: f32, color: Color) {
        self.plate(key, r, radius, color);
        if let Some(p) = self.out.plates.last_mut().filter(|_| self.staged) {
            p.home = Some(home);
        }
    }
    pub fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
        TextStyle { size, weight, align, color, wrap: false }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Left));
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Center));
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Right));
    }
    /// Wrapped text. Returns its height.
    pub fn para(&self, s: &str, r: Rect, size: f32, color: Color) -> f32 {
        let h = self.p.shared().measure(s, size, 400, Some(r.w)).1;
        self.p.text(s, rect(r.x, r.y, r.w, h.min(r.h) + 1.0), TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
        h
    }
    pub fn card(&mut self, r: Rect) {
        self.sheet("card", r, CARD, self.c.card, true);
    }
    /// The same with other corners or another colour. `key`: what it is about.
    pub fn row_card(&mut self, key: impl Hash, r: Rect, radius: f32, color: Color) {
        self.sheet(("card", mark(key)), r, radius, color, true);
    }
    /// Make an area clickable.
    pub fn spot(&mut self, r: Rect, label: &str, glow: f32, act: Act) -> &mut Spot {
        self.out.spots.push(Spot::new(r, label, Some(glow), act));
        self.out.spots.last_mut().unwrap()
    }
    pub fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: Act) -> &mut Spot {
        self.part(("icon", label), r, |ui| ui.p.icon(glyph, r, 15.0, ui.c.dim));
        self.spot(r, label, soft(r.w.min(r.h)), act)
    }
    /// What a panel or a page in it is, on the left of its head.
    pub fn title(&mut self, s: &str, r: Rect) {
        self.part(("title", s), r, |ui| ui.text(s, r, TITLE, 600, ui.c.text));
    }
    /// The way back from a page, before its title. The sign begins where the cards under it do.
    pub fn back(&mut self, r: Rect, label: &str, act: Act) -> &mut Spot {
        self.icon_button(rect(r.x - 6.0, r.cy() - 16.0, 32.0, 32.0), g::LEFT, label, act)
    }
    /// The one that is chosen in a list says so with this, and it goes over to the next one. `home`: the whole list.
    pub fn tick(&mut self, key: impl Hash, home: Rect, at: Rect) {
        let (key, q) = (mark(key), at.center(20.0, 20.0));
        self.light(("tick", key), home, q, 10.0, self.c.chosen);
        self.part(("tick", key), q, |ui| ui.p.icon(g::CHECK, q, 10.5, ui.c.on_chosen));
    }
    /// The ring with which something is ticked off. `line` as long as it is to be done, `full` once it is.
    pub fn ring(&self, at: Rect, done: bool, line: Color, full: Color) {
        let (x, y, radius) = (at.cx(), at.cy(), at.w.min(at.h) / 2.0);
        if done {
            self.p.circle(x, y, radius, full);
            self.p.icon(g::CHECK, at, radius * 1.15, self.c.solid);
        } else {
            self.p.ring(x, y, radius - 0.9, 1.8, 0.0, line, line);
        }
    }
    /// The arrow of something that opens in its place, in the middle of `at`. It turns over by itself, so this is for what
    /// stands still and not for what is scrolled.
    pub fn arrow(&mut self, key: &'static str, at: Rect, size: f32, color: Color, open: bool) {
        let a = crate::arrows::Arrow { key, r: at.center(16.0, 16.0), size, color, open };
        if self.staged {
            self.out.arrows.push(a);
        } else {
            a.draw(self.p);
        }
    }
    /// The sign for asking anew, in the middle of `at`. It turns by itself for as long as it is `on`.
    pub fn whirl(&mut self, key: impl Hash, at: Rect, size: f32, color: Color, on: bool) {
        let w = crate::whirl::Whirl { key: mark(key), r: at.center(24.0, 24.0), size, color, on };
        if self.staged {
            self.out.whirls.push(w);
        } else {
            w.draw(self.p);
        }
    }
    /// What the next card is about.
    pub fn heading(&mut self, r: Rect, title: &str) {
        self.part(("heading", title), r, |ui| ui.text(title, r.inset(4.0, 0.0), 12.5, 600, ui.c.dim));
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: Act) -> &mut Spot {
        let (bg, fg) = match kind {
            Kind::Primary => (self.c.primary, self.c.on_primary),
            Kind::Normal => (self.c.track, self.c.text),
            Kind::Quiet => (self.c.track.alpha(0.0), self.c.dim),
        };
        let q = (r.h / 2.0).min(CARD);
        self.begin(("button", label, glyph), r);
        self.p.fill(r, q, bg);
        match glyph {
            Some(gl) if label.is_empty() => self.p.icon(gl, r, 14.0, fg),
            Some(gl) => {
                let w = self.p.measure(label, 13.0, 600) + 22.0;
                let mut row = r.center(w.min(r.w - 12.0), r.h);
                self.p.icon(gl, row.cut_left(16.0), 14.0, fg);
                row.cut_left(6.0);
                self.text(label, row, 13.0, 600, fg);
            }
            None => self.center(label, r.inset(8.0, 0.0), 13.0, 600, fg),
        }
        self.end();
        self.spot(r, label, q, act)
    }
    /// The whole row is interactive. Padding positions only the switch itself.
    pub fn toggle(&mut self, r: Rect, pad: f32, radius: f32, on: bool, label: &str, act: Act) {
        let t = rect(r.right() - pad - 42.0, r.cy() - 12.0, 42.0, 24.0);
        self.plate(("switch", label), t, 12.0, if on { self.c.chosen } else { self.c.track });
        let x = if on { t.right() - 12.0 } else { t.x + 12.0 };
        self.plate(("knob", label), rect(x - 8.5, t.cy() - 8.5, 17.0, 17.0), 8.5, if on { self.c.on_chosen } else { self.c.dim });
        self.spot(r, label, radius, act).role = Role::Toggle(on);
    }
    /// A thick slider with an icon inside.
    pub fn slider(&mut self, r: Rect, value: f32, glyph: Option<char>, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        let q = r.h / 2.0;
        self.begin(("slider", label), r);
        self.live();
        self.p.fill(r, q, self.c.track);
        let fill = rect(r.x, r.y, (r.h + (r.w - r.h) * v).max(r.h), r.h);
        self.p.fill(fill, q, self.c.level);
        if let Some(gl) = glyph {
            self.p.icon(gl, rect(r.x, r.y, r.h, r.h), (r.h * 0.44).min(17.0), self.c.on_level);
        }
        self.end();
        let s = self.spot(r, label, q, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    pub fn segments(&mut self, r: Rect, items: &[(String, bool, Act)]) {
        let q = inner(CARD, 3.0);
        let cells = r.inset(3.0, 3.0).columns(items.len(), 3.0);
        self.plate("well", r, CARD, self.c.well);
        if let Some(i) = items.iter().position(|i| i.1) {
            self.light("chosen", r, cells[i], q, self.c.raised);
        }
        for (n, ((label, on, act), cell)) in items.iter().zip(cells).enumerate() {
            // By its number: the one that counts unread things is the same with one more.
            self.part(("choice", n), cell, |ui| ui.center(label, cell.inset(4.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { ui.c.text } else { ui.c.dim }));
            let s = self.spot(cell, label, q, act.clone());
            s.role = Role::Radio(*on);
        }
    }
    /// The same on a card: no ground of its own, only a quiet light behind what is chosen.
    pub fn choices(&mut self, r: Rect, cells: &[Rect], items: &[(String, bool, Act)]) {
        let q = 9.0;
        if let Some(i) = items.iter().position(|i| i.1) {
            self.light("chosen", r, cells[i], q, self.c.track);
        }
        for (n, ((label, on, act), cell)) in items.iter().zip(cells).enumerate() {
            self.part(("choice", n), *cell, |ui| ui.center(label, cell.inset(4.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { ui.c.text } else { ui.c.dim }));
            self.spot(*cell, label, q, act.clone()).role = Role::Radio(*on);
        }
    }
    /// A thin line with a knob, for a row among others. It is taken hold of anywhere in `r`.
    pub fn line_slider(&mut self, r: Rect, value: f32, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        self.begin(("slider", label), r);
        self.live();
        let (line, x) = (rect(r.x, r.cy() - 2.0, r.w, 4.0), r.x + r.h / 2.0 + (r.w - r.h) * v);
        self.p.fill(line, 2.0, self.c.track);
        self.p.fill(rect(line.x, line.y, x - line.x, line.h), 2.0, self.c.level);
        self.p.circle(x, r.cy(), 8.0, self.c.level);
        self.end();
        let s = self.spot(r, label, r.h / 2.0, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    pub fn field(&mut self, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32) {
        let on = self.st.field == Some(f);
        self.plate(("field", f), r, (r.h / 2.0).min(CARD), if on { self.c.raised } else { self.c.well });
        self.begin(("field", f), r);
        self.live();
        let mut a = r.inset(14.0, 0.0);
        if let Some(gl) = glyph {
            self.p.icon(gl, a.cut_left(18.0), 15.0, self.c.dim);
            a.cut_left(8.0);
        }
        let s = self.spot(r, placeholder, CARD, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        // A plus adds what was typed, like Enter. An input method has to finish its word first.
        if glyph == Some(g::ADD) && self.st.drafts.get(&f).is_some_and(|t| !t.text.trim().is_empty() && !t.composing()) {
            let side = r.h - 8.0;
            self.spot(rect(r.x + 23.0, r.cy(), 0.0, 0.0).center(side, side), placeholder, side / 2.0, Act::Submit(f));
        }
        self.edit(a, f, placeholder, size);
        self.end();
    }
    /// The text of a field, its selection, inline IME composition and caret.
    pub fn edit(&mut self, a: Rect, f: Field, placeholder: &str, size: f32) {
        let empty = Default::default();
        let t = self.st.drafts.get(&f).unwrap_or(&empty);
        let on = self.st.field == Some(f);
        let mask = |s: String| if f.secret() { "•".repeat(s.chars().count()) } else { s };
        let shown = mask(if on { t.display_text() } else { t.text.clone() });
        if shown.is_empty() {
            // The caret stands before the first letter and not on it.
            self.text(placeholder, rect(a.x + 3.0, a.y, a.w - 3.0, a.h), size, 400, self.c.faint);
        }
        let x = |at: usize| {
            let prefix: String = shown.chars().take(at).collect();
            self.p.measure(&prefix, size, 400)
        };
        let caret = x(if on { t.display_caret() } else { t.caret });
        let preedit = on.then(|| t.preedit_range()).flatten().map(|(l, r)| (x(l), x(r)));
        let marked = if preedit.is_some() {
            None
        } else {
            let m = t.selection();
            (m.0 != m.1).then(|| (x(m.0), x(m.1)))
        };
        // Keep the caret in view.
        let shift = (caret - a.w + 4.0).max(0.0);
        self.out.edits.push((f, rect(a.x - shift, a.y, a.w + shift, a.h), size));
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked.filter(|_| on) {
            self.p.fill(rect(a.x + l - shift, a.cy() - size * 0.75, r - l, size * 1.5), 4.0, self.c.accent.alpha(0.35));
        }
        if !shown.is_empty() {
            self.text(&shown, rect(a.x - shift, a.y, a.w + shift + 1000.0, a.h), size, 400, self.c.text);
        }
        if let Some((l, r)) = preedit {
            let y = a.cy() + size * 0.65;
            self.p.fill(rect(a.x + l - shift, y, (r - l).max(2.0), 1.5), 0.75, self.c.accent.alpha(0.85));
        }
        self.p.unclip();
        if on {
            self.out.caret = Some(rect(a.x + caret - shift, a.cy() - size * 0.7, 1.6, size * 1.4));
            self.out.caret_late = self.late;
        }
    }
    /// The words of a field with several lines, broken as they are in `r`. Beyond the height of the field the caret stays in view.
    pub fn written(&mut self, a: Rect, f: Field, shown: &str, r: &Rich, size: f32) {
        let (st, c) = (self.st, self.c);
        let on = st.field == Some(f);
        let empty = f.blank();
        let t = st.drafts.get(&f).unwrap_or(&empty);
        let at = |n: usize| crate::chat::units(shown, n);
        let (x, y, h) = r.caret(at(if on { t.display_caret() } else { t.caret }));
        let shift = (y + h - a.h).max(0.0).min((r.h - a.h).max(0.0));
        self.out.edits.push((f, rect(a.x, a.y - shift, a.w, r.h.max(a.h)), size));
        self.p.clip(a.inset(-2.0, 0.0));
        let preedit = t.preedit_range().filter(|_| on);
        let (from, to) = t.selection();
        if on && preedit.is_none() && from != to {
            for q in r.rects(at(from)..at(to)) {
                self.p.fill(rect(a.x + q.x, a.y - shift + q.y, q.w.max(3.0), q.h), 3.0, c.accent.alpha(0.35));
            }
        }
        self.p.rich(r, (a.x, a.y - shift), &[c.text], None);
        if let Some((from, to)) = preedit {
            for q in r.rects(at(from)..at(to)) {
                self.p.fill(rect(a.x + q.x, a.y - shift + q.bottom() - 2.0, q.w, 1.5), 0.75, c.accent.alpha(0.85));
            }
        }
        self.p.unclip();
        if on {
            let tall = size + 5.0;
            self.out.caret = Some(rect(a.x + x, a.y - shift + y + (h - tall) / 2.0, 1.6, tall));
        }
    }
    /// Draw an app or file picture, or its first letter until it arrives.
    pub fn picture(&self, i: &IconRef, r: Rect) {
        self.faint(i, r, 1.0);
    }
    /// The same, only so far to be seen.
    pub fn faint(&self, i: &IconRef, r: Rect, opacity: f32) {
        // Out of sight there is no need to load anything either.
        if !self.p.sees(r) {
            return;
        }
        match i {
            IconRef::Glyph(gl) => self.p.icon(*gl, r, r.h * 0.56, self.c.text),
            IconRef::App(k) | IconRef::File(k) => match self.st.icon(k) {
                Some(b) => self.p.image_fit(&b, r, opacity),
                None => letter(self.p, &self.c, &self.st.app_name(k), r),
            },
        }
    }
    /// Who a notification is from: their picture with the app in the corner, or just the app.
    pub fn sender(&self, n: &smooth_platform::notify::Note, r: Rect) {
        let app = if n.aumid.is_empty() { IconRef::Glyph(g::BELL) } else { IconRef::App(self.st.sender(n)) };
        match n.face.as_ref().filter(|_| self.p.sees(r)).and_then(|f| Some((self.st.icon(&format!("{}{}", crate::icons::FACE, f.path))?, f.round))) {
            Some((b, round)) => {
                self.p.image(&b, r, if round { r.h / 2.0 } else { r.h * 0.26 }, 1.0);
                if !n.aumid.is_empty() {
                    let s = (r.h * 0.5).round();
                    self.picture(&app, rect(r.right() - s + 3.0, r.bottom() - s + 3.0, s, s));
                }
            }
            None => self.picture(&app, r),
        }
    }
    /// Nothing here, and nothing wrong with that: a picture instead of a sign.
    pub fn rest(&mut self, r: Rect, still: logo::Still, title: &str, sub: &str) {
        // Where there is much room, so has the picture.
        let k = if r.h >= 300.0 { 2.0 } else { 1.0 };
        let (w, h) = (logo::STILL_SIZE.0 * k, logo::STILL_SIZE.1 * k);
        let mut a = r.center(r.w - 40.0, h + 50.0);
        self.begin(("rest", title), a);
        logo::still(self.p, still, a.cut_top(h).center(w, h));
        a.cut_top(10.0);
        self.center(title, a.cut_top(20.0), 13.0, 600, self.c.text);
        self.center(sub, a.cut_top(18.0), 12.0, 400, self.c.dim);
        self.end();
    }
    pub fn empty(&mut self, r: Rect, glyph: char, title: &str, sub: &str) {
        let a = r.center(r.w - 40.0, 78.0);
        self.begin(("empty", title), a);
        self.p.icon(glyph, rect(a.x, a.y, a.w, 26.0), 22.0, self.c.dim);
        self.center(title, rect(a.x, a.y + 32.0, a.w, 20.0), 13.0, 600, self.c.text);
        self.center(sub, rect(a.x, a.y + 52.0, a.w, 18.0), 12.0, 400, self.c.dim);
        self.end();
    }
}

pub fn letter(p: &Painter, c: &Palette, name: &str, r: Rect) {
    p.fill(r, r.h * 0.26, c.track);
    let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
    p.text(&l, r, Ui::style(r.h * 0.5, 600, c.dim, Align::Center));
}

impl Sprite {
    pub fn looks_like(&self, o: &Sprite) -> bool {
        self.draw == o.draw && self.badge.as_ref().map(Rc::as_ptr) == o.badge.as_ref().map(Rc::as_ptr)
    }
}

/// The cover itself, at `a`.
pub fn cover_face(p: &Painter, c: &Palette, k: &Cover, a: Rect) {
    match &k.pic {
        Some(b) if k.round > 0.0 => p.image(b, a, k.round, 1.0),
        Some(b) => p.image_fit(b, a, 1.0),
        None => {
            p.fill(a, k.round, c.solid);
            p.fill(a, k.round, c.track);
            p.words(&k.letter, a, Ui::style(13.0, 600, c.dim, Align::Center));
        }
    }
}
/// What there is to say about it: around it, not on it.
pub fn cover_mark(p: &Painter, c: &Palette, k: &Cover, a: Rect) {
    if k.ring {
        p.stroke(a.inset(-2.75, -2.75), outer(k.round, 2.75), 1.5, c.accent);
    } else if let Some(col) = k.mark {
        p.fill(rect(a.cx() - 5.0, a.bottom() + 1.5, 10.0, 2.0), 1.0, col);
    }
}
pub fn draw_sprite(p: &Painter, c: &Palette, s: &Sprite, r: Rect) {
    match &s.draw {
        Drawn::Icon(b, o) => p.image_fit(b, r, *o),
        Drawn::Small(b, _) => p.image_fit(b, r, 1.0),
        Drawn::Letter(n) => letter(p, c, n, r),
        Drawn::Dot(col, None) => p.fill(r, r.h / 2.0, *col),
        Drawn::Dot(_, Some(l)) => crate::progress::paint(p, c, *l, r),
        Drawn::Mark => logo::mark(p, c, r),
        Drawn::Packet(s) => crate::packet::portrait(p, c, r, *s),
        Drawn::Cover(k) => {
            let a = r.inset(RING, RING);
            cover_face(p, c, k, a);
            cover_mark(p, c, k, a);
        }
        Drawn::Places(n) => {
            use smooth_core::controls::{PITCH, SLOT};
            for i in 0..*n {
                p.fill(rect(r.x + 1.0 + i as f32 * PITCH, r.y + 1.0, SLOT, SLOT), ART, c.track.alpha(c.track.a * 0.45));
            }
        }
        Drawn::Other(Some(b), _) => p.image_fit(b, r, 0.8),
        Drawn::Other(None, n) => letter(p, c, n, r),
        Drawn::Name(s, col) => p.text(s, r, Ui::style(12.5, 600, *col, Align::Left)),
    }
    if let Some(b) = &s.badge {
        // Large enough to read a number, small enough to leave the icon recognisable.
        let n = (r.w * 0.6).round();
        p.image_fit(b, rect(r.right() - n, r.bottom() - n, n, n), 1.0);
    }
}

/// `1,5 GB` / `1,5 Go` style, short.
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = match n {
        n if n >= 1e12 => (n / 1099511627776.0, "TB"),
        n if n >= 1e9 => (n / 1073741824.0, "GB"),
        n if n >= 1e6 => (n / 1048576.0, "MB"),
        _ => (n / 1024.0, "KB"),
    };
    let s = if v >= 100.0 || u == "KB" { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {}", if smooth_core::i18n::decimal_comma() { s.replace('.', ",") } else { s }, smooth_core::i18n::tr(u))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use smooth_core::edit::{Preedit, TextBox};
    use windows::System::DispatcherQueueController;
    use windows::Win32::System::WinRT::*;

    /// Draws views out of sight, to see what they record.
    pub struct Easel {
        gfx: Rc<smooth_compose::Gfx>,
        _queue: DispatcherQueueController,
    }
    impl Easel {
        pub fn new() -> Self {
            // The compositor wants a queue on its thread.
            let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
            let _queue = unsafe { CreateDispatcherQueueController(queue) }.unwrap();
            Self { gfx: smooth_compose::Gfx::new().unwrap(), _queue }
        }
        pub fn draw(&self, st: &State, ctx: Ctx, (w, h): (f32, f32), view: impl FnOnce(&mut Ui)) -> Out {
            let mut out = Out::default();
            let paint = |p: &mut Painter| {
                p.inner(rect(0.0, 0.0, w, h), |p| {
                    let mut ui = Ui::new(p, st, ctx);
                    view(&mut ui);
                    out = ui.out;
                })
            };
            self.gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, paint).unwrap();
            out
        }
    }
    pub fn state() -> State {
        State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 })
    }
    pub fn screen(h: f32) -> Ctx {
        Ctx { docked: false, apps: 0, monitor: 0, w: 1920.0, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false }
    }

    #[test]
    fn the_plus_adds_what_was_typed() {
        let easel = Easel::new();
        let mut st = state();
        // Whether a click on the sign adds, and one on the text beside it.
        let adds = |st: &State, glyph| {
            let out = easel.draw(st, screen(1080.0), (300.0, 40.0), |ui| ui.field(rect(0.0, 0.0, 300.0, 40.0), Field::Calendar, "Add", Some(glyph), 13.0));
            [23.0, 60.0].map(|x| out.spots.iter().rfind(|s| s.r.contains(x, 20.0)).is_some_and(|s| matches!(s.act, Act::Submit(Field::Calendar))))
        };
        assert_eq!(adds(&st, g::ADD), [false, false], "nothing to add yet");
        st.drafts.insert(Field::Calendar, TextBox::new("  "));
        assert_eq!(adds(&st, g::ADD), [false, false]);
        st.drafts.insert(Field::Calendar, TextBox::new("lunch 13:00"));
        assert_eq!(adds(&st, g::ADD), [true, false]);
        assert_eq!(adds(&st, g::SEARCH), [false, false], "only a plus adds");
        // An input method is not done with the word.
        st.drafts.get_mut(&Field::Calendar).unwrap().preedit = Some(Preedit { text: "に".into(), cursor: 1 });
        assert_eq!(adds(&st, g::ADD), [false, false]);
    }
}
