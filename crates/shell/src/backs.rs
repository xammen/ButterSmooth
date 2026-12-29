// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What somebody has put over Start: bringing it along, cutting it by hand, and what is shown of it.
//!
//! Reading a file and making our copy of it happen in a process of their own (`platform/projector.rs`), and so does a film
//! while it is seen. Nothing of that is there while Start is closed.
use crate::app::{App, Tick};
use crate::canvas::{Canvas, Reel};
use crate::input::Grab;
use crate::jobs::{Link, Msg};
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::Cx;
use crate::views::topic;
use crate::win;
use smooth_compose::Bitmap;
use smooth_core::backdrop::{self as plan, Cut, End, Own, Part, Seen, Veil};
use smooth_core::color::Color;
use smooth_core::config::{Band, Start};
use smooth_core::writer::DISK;
use smooth_core::{store, Rect};
use smooth_platform::clipboard::{self, Clip};
use smooth_platform::footage::{fit, Info, Why};
use smooth_platform::image::{self, Pixels};
use smooth_platform::projector::{ask, Ask, Say, Showing, Tell};
use smooth_platform::util;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How large a picture is while it is cut: sharp enough when it is close.
const BENCH: u32 = 2800;
/// A film, there: it is decoded and drawn anew thirty times a second and more.
const FILM: f32 = 1920.0;
/// So many pictures of a film lie in a row, this high.
pub const STRIP: usize = 14;
const HIGH: u32 = 96;

/// What can be done about it.
#[derive(Clone, Debug, PartialEq)]
pub enum Back {
    /// Look for a file.
    Add,
    /// Take what was copied.
    Paste,
    Wear(String),
    Recut(String),
    Remove(String),
    /// While it is cut.
    Keep,
    Leave,
    Closer(f32),
    /// Nothing but what is said.
    Read,
}
/// What the threads have found.
pub enum Word {
    Files(Vec<String>),
    /// What is being cut, by its number.
    Look(u64, Say, Option<Pixels>),
    /// The copy of this one, in this turn.
    Make(String, u32, Say),
    /// The film with this number.
    Show(u64, Say),
    /// The picture for Start.
    Still(String, u32, Option<Pixels>),
}
/// One that is being cut.
pub struct Crop {
    n: u64,
    /// As it will be kept.
    pub own: Own,
    /// It is not in the list yet.
    fresh: bool,
    /// The file it is cut from. That may be our copy, if the one it was made of is gone.
    path: String,
    /// What it is played from, once that is there.
    play: Option<String>,
    pub info: Option<Info>,
    pub still: Option<Rc<Bitmap>>,
    /// The same, only as large as it has to be to see what can be read on it.
    small: Vec<Pixels>,
    tiny: Vec<Pixels>,
    pub strip: Vec<Option<Rc<Bitmap>>>,
    pub reel: Option<Rc<Reel>>,
    pub veil: Veil,
    pub why: Option<Why>,
    stop: Arc<AtomicBool>,
    /// The place of the film a hand is looking at.
    pub at: Option<f32>,
}
impl Drop for Crop {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}
impl Crop {
    pub fn n(&self) -> u64 {
        self.n
    }
    pub fn size(&self) -> (f32, f32) {
        self.info.map_or((plan::W, plan::H), |i| (i.w as f32, i.h as f32))
    }
    pub fn secs(&self) -> f32 {
        self.info.map_or(0.0, |i| i.secs)
    }
    /// What can be read on it, as it is cut now.
    fn look(&mut self) {
        let cut = self.own.cut.kept(self.size());
        self.veil = veil_of(&self.small, &cut, (144, 46));
    }
    /// The same while a hand moves it, as good as it has to be until it rests: this comes between two pictures of the screen.
    fn glance(&mut self) -> Veil {
        // They only ever become more.
        for p in &self.small[self.tiny.len().min(self.small.len())..] {
            self.tiny.push(fit(p, (0, 0, p.w, p.h), 160, (160 * p.h / p.w.max(1)).clamp(1, 400)));
        }
        let cut = self.own.cut.kept(self.size());
        self.veil = veil_of(&self.tiny, &cut, (60, 20));
        self.veil
    }
}
fn veil_of(pictures: &[Pixels], cut: &Cut, (w, h): (u32, u32)) -> Veil {
    let mut seen = Seen::default();
    for p in pictures {
        let q = fit(p, cut.pixels(p.w, p.h), w, h);
        seen.add(&q.bgra, w as usize, h as usize);
    }
    seen.veil()
}
/// All there is of them.
#[derive(Default)]
pub struct Backs {
    pub all: Vec<Own>,
    /// The copies that are being made, and how much of each is done.
    pub making: HashMap<String, f32>,
    /// Those that wait for theirs show this.
    pub fresh: HashMap<String, Rc<Bitmap>>,
    pub crop: Option<Crop>,
    /// More files were brought at once: one after the other.
    queue: Vec<String>,
    /// What went wrong, and with what.
    pub said: Option<(Why, String)>,
    /// A file hangs over the settings.
    pub over: bool,
    /// The film in Start.
    pub reel: Option<Rc<Reel>>,
}

pub fn folder() -> PathBuf {
    util::data_dir().join("backdrops")
}
pub fn list() -> PathBuf {
    folder().join("list.json")
}
/// A film of the pictures of a GIF, for as long as it is cut.
fn played(n: u64) -> PathBuf {
    folder().join(format!("played-{n}.mp4"))
}
fn number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(1);
    LAST.fetch_add(1, Relaxed)
}
/// A picture that was only ever in the clipboard has its file with us.
fn pasted(o: &Own) -> Option<PathBuf> {
    let p = PathBuf::from(&o.source);
    (p.parent() == Some(&folder()) && p.extension().is_some_and(|e| e == "png")).then_some(p)
}

impl State {
    /// What Start wears, if that is something somebody has brought along.
    pub fn wearing(&self) -> Option<&Own> {
        let Band::Own(id) = &self.cfg.search.band else { return None };
        let all = &self.backs.all;
        if self.cfg.search.band_daily && all.len() > 1 {
            return all.get(plan::of_the_day(self.today().days(), all.len()));
        }
        all.iter().find(|o| o.id == *id)
    }
    /// The wallpaper: also while what was chosen is not there.
    pub fn band_wallpaper(&self) -> bool {
        self.cfg.search.band != Band::None && self.wearing().is_none()
    }
}

fn look(link: &Link, n: u64, path: String, film: PathBuf, stop: Arc<AtomicBool>) {
    let link = link.clone();
    util::thread("look", move || {
        let a = Ask::Look { path, max: BENCH, strip: STRIP, high: HIGH, film };
        ask(a, &mut |s, p| {
            if !stop.load(Relaxed) {
                link.send(Msg::Back(Word::Look(n, s, p)));
            }
            !stop.load(Relaxed)
        });
    });
}
fn make(link: &Link, path: String, o: &Own, wide: u32) {
    let (link, dir) = (link.clone(), folder());
    let (id, turn) = (o.id.clone(), o.turn);
    let a = Ask::Make { path, cut: o.cut, part: o.part, wide, still: o.still(&dir), film: o.film(&dir) };
    util::thread("make", move || {
        ask(a, &mut |s, _| {
            link.send(Msg::Back(Word::Make(id.clone(), turn, s)));
            true
        });
    });
}
/// The picture with what is behind the words, as Start shows it.
fn veiled(mut p: Pixels, v: &Veil) -> Pixels {
    if v.is_none() {
        return p;
    }
    let tone = [v.tone[2], v.tone[1], v.tone[0]].map(|t| t * 255.0);
    for (i, q) in p.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % p.w, i as u32 / p.w);
        let a = v.at((x as f32 + 0.5) / p.w as f32 * plan::W, (y as f32 + 0.5) / p.h as f32 * plan::H);
        for (c, t) in q.iter_mut().zip(tone) {
            *c = (*c as f32 + (t - *c as f32) * a + 0.5) as u8;
        }
    }
    p
}
fn bitmap(p: Pixels) -> Rc<Bitmap> {
    Bitmap::new(p.w, p.h, p.bgra)
}
fn reel(link: &Link, path: &str, size: (u32, u32), part: Part) -> Option<Rc<Reel>> {
    let (n, link) = (number(), link.clone());
    let showing = Showing::new(path, size, part, move |s| link.send(Msg::Back(Word::Show(n, s)))).ok()?;
    Some(Rc::new(Reel { showing, id: n, seen: Cell::new(false) }))
}

impl App {
    /// Files that belong to nobody any more, once nobody can be showing them. Which ones is found out now: what comes into
    /// being meanwhile belongs to somebody.
    fn sweep(&self, also: Vec<PathBuf>) {
        let dir = folder();
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|f| f.path()).collect();
        if let Some(c) = &self.st.backs.crop {
            files.retain(|f| *f != played(c.n) && *f != Path::new(&c.path));
        }
        let files: Vec<PathBuf> = plan::stray(&self.st.backs.all, &dir, files).into_iter().chain(also).collect();
        if !files.is_empty() {
            util::thread("sweep", move || {
                std::thread::sleep(Duration::from_millis(1500));
                files.iter().for_each(|f| _ = std::fs::remove_file(f));
            });
        }
    }
    /// What was left behind the last time.
    pub fn sweep_backs(&self) {
        if folder().is_dir() {
            self.sweep(vec![]);
        }
    }
    fn save_backs(&self) {
        // One without its copy is not there yet.
        let b = &self.st.backs;
        let all: Vec<Own> = b.all.iter().filter(|o| !b.fresh.contains_key(&o.id)).cloned().collect();
        DISK.keep(list(), all);
    }

    // In Start.

    /// The still picture of what is worn, read once and kept: it is small, and has to be there at once.
    pub fn own_scene(&mut self) {
        let Some(o) = self.st.wearing().cloned() else { return };
        if self.st.scene.as_ref().is_some_and(|s| s.own.as_ref().is_some_and(|w| (w.id.as_str(), w.turn) == (o.id.as_str(), o.turn))) {
            return;
        }
        if let Some(b) = self.st.backs.fresh.get(&o.id).cloned() {
            let p = veiled(Pixels { w: b.w, h: b.h, bgra: b.bgra.clone() }, &o.veil);
            return self.wear_scene(&o, p);
        }
        let (link, path) = (self.link.clone(), folder());
        util::urgent_thread("still", move || {
            let p = image::load(&o.still(&path).to_string_lossy(), 0).ok().map(|p| veiled(p, &o.veil));
            link.send(Msg::Back(Word::Still(o.id, o.turn, p)));
        });
    }
    fn wear_scene(&mut self, o: &Own, p: Pixels) {
        self.st.backs.reel = None;
        self.st.scene = Some(Scene { map: bitmap(p), ends: [Color::BLACK; 4], monitor: 0, sharp: true, own: Some(o.clone()) });
        self.dirty |= topic::WALL;
        if self.panel() == Some(&What::Start) {
            self.after(Tick::Roll, 60);
        }
    }
    /// A film plays while Start is open, and nothing speaks against it.
    pub fn roll(&mut self) {
        let open = self.shown.panel.as_ref().is_some_and(|p| p.what == What::Start && !self.covered.contains(&p.monitor));
        let still = self.motion.reduced || self.st.battery.is_some_and(|b| b.saver) || self.game;
        let own = self.st.scene.as_ref().and_then(|s| s.own.clone()).filter(|o| o.film && self.st.cfg.look.start == Start::Band && !self.st.backs.fresh.contains_key(&o.id));
        let Some(o) = own.filter(|_| open && !still) else {
            if self.st.backs.reel.take().is_some() {
                self.dirty |= topic::WALL;
            }
            return;
        };
        if self.st.backs.reel.is_none() {
            let size = self.st.scene.as_ref().map_or((0, 0), |s| (s.map.w, s.map.h));
            // All of it: the copy goes round by itself.
            self.st.backs.reel = reel(&self.link, &o.film(&folder()).to_string_lossy(), size, Part { from: 0.0, to: f32::MAX });
        }
    }

    // In the settings.

    pub fn back(&mut self, b: Back) {
        match b {
            Back::Read => {}
            Back::Add => {
                let link = self.link.clone();
                util::thread("backdrop", move || {
                    let kinds = windows::core::w!("*.jpg;*.jpeg;*.jpe;*.png;*.webp;*.bmp;*.gif;*.heic;*.heif;*.avif;*.jxl;*.tif;*.tiff;*.mp4;*.m4v;*.mov;*.webm;*.mkv;*.avi;*.wmv");
                    link.send(Msg::Back(Word::Files(crate::pick::files(smooth_core::i18n::tr("Pictures and videos"), kinds))));
                });
            }
            Back::Paste => {
                self.paste_back();
            }
            Back::Wear(id) => self.set(|c| (c.search.band, c.search.band_daily) = (Band::Own(id), false)),
            Back::Recut(id) => self.recut(&id),
            Back::Remove(id) => self.remove_back(&id),
            Back::Keep => self.keep_crop(),
            Back::Leave => self.leave_crop(true),
            Back::Closer(by) => {
                let Some(c) = &self.st.backs.crop else { return };
                self.zoom(c.own.cut.zoom * by, (0.5, 0.5));
            }
        }
    }
    /// What is copied is a file or a picture: it is brought along.
    pub fn paste_back(&mut self) {
        let png = |p: &dyn Fn(&Path) -> bool| {
            let _ = std::fs::create_dir_all(folder());
            let path = folder().join(format!("pasted{:x}.png", util::now() as u64 * 1000 + number()));
            p(&path).then(|| path.to_string_lossy().into_owned())
        };
        let read = move |host| match clipboard::read(host) {
            Some(Clip::Files(v)) => v,
            Some(Clip::Image(p)) => png(&|at| image::save_png(at, &p).is_ok()).into_iter().collect(),
            Some(Clip::Png(b)) => png(&|at| std::fs::write(at, &b).is_ok()).into_iter().collect(),
            _ => vec![],
        };
        self.ask_clipboard(read, |a, files| a.bring_backs(files));
    }
    /// Files were chosen, dropped or pasted: the first is cut now, the others after it.
    pub fn bring_backs(&mut self, files: Vec<String>) {
        if files.is_empty() {
            return;
        }
        let room = plan::MOST.saturating_sub(self.st.backs.all.len());
        if room == 0 {
            return;
        }
        self.st.backs.said = None;
        self.st.backs.queue = files.into_iter().take(room).collect();
        self.next_back();
    }
    fn next_back(&mut self) {
        if self.st.backs.queue.is_empty() {
            return;
        }
        let path = self.st.backs.queue.remove(0);
        let name = Path::new(&path).file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let own = Own { id: format!("{:08x}{:x}", util::now(), number()), source: path.clone(), name, ..Default::default() };
        self.begin_crop(own, path, true);
    }
    fn recut(&mut self, id: &str) {
        let Some(mut o) = self.st.backs.all.iter().find(|o| o.id == *id).cloned() else { return };
        if self.st.backs.making.contains_key(id) {
            return;
        }
        let mut path = o.source.clone();
        if !Path::new(&path).is_file() {
            // Then from what there is of it, all of which is what was cut the last time.
            path = if o.film { o.film(&folder()) } else { o.still(&folder()) }.to_string_lossy().into_owned();
            (o.source, o.cut, o.part) = (String::new(), Cut::default(), Part::default());
        }
        self.st.backs.said = None;
        self.begin_crop(o, path, false);
    }
    fn begin_crop(&mut self, own: Own, path: String, fresh: bool) {
        let (n, stop) = (number(), Arc::new(AtomicBool::new(false)));
        let _ = std::fs::create_dir_all(folder());
        // Swept away with the others that belong to nobody.
        look(&self.link, n, path.clone(), played(n), stop.clone());
        self.st.backs.crop = Some(Crop {
            n,
            own,
            fresh,
            path,
            play: None,
            info: None,
            still: None,
            small: vec![],
            tiny: vec![],
            strip: vec![None; STRIP],
            reel: None,
            veil: Veil::default(),
            why: None,
            stop,
            at: None,
        });
        self.open(What::Settings(Page::Crop), None, None);
        self.dirty |= topic::VIEW;
    }
    pub fn leave_crop(&mut self, back: bool) {
        self.grab = match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::Crop(_) | Grab::Part(..) => Grab::None,
            g => g,
        };
        let Some(c) = self.st.backs.crop.take() else { return };
        let gone = pasted(&c.own).filter(|_| c.fresh);
        self.sweep(gone.into_iter().collect());
        drop(c);
        if !back {
            self.st.backs.queue.clear();
        } else if !self.st.backs.queue.is_empty() {
            self.next_back();
        } else if self.settings_page() == Some(Page::Crop) {
            self.open(What::Settings(Page::Search), None, None);
        }
        self.dirty |= topic::VIEW;
    }
    fn keep_crop(&mut self) {
        let Some(c) = self.st.backs.crop.as_mut().filter(|c| c.still.is_some()) else { return };
        c.own.cut = c.own.cut.kept(c.size());
        c.look();
        let (path, veil, size) = (c.path.clone(), c.veil, c.info.unwrap_or_default());
        c.own.film = size.film;
        c.own.turn += !c.fresh as u32;
        let mut o = c.own.clone();
        o.veil = veil;
        // What is seen until the copy is there.
        let b = c.still.clone().unwrap();
        let scale = self.screens.iter().map(|s| s.scale).fold(1.0f32, f32::max);
        let wide = (plan::W * scale).round() as u32;
        let first = Pixels { w: b.w, h: b.h, bgra: b.bgra.clone() };
        let (w, h) = (wide.min(1440) & !1, (wide.min(1440) as f32 * plan::H / plan::W).round() as u32);
        let first = bitmap(fit(&first, o.cut.pixels(b.w, b.h), w, h));
        // From here on it is ours, and nothing is thrown away.
        c.fresh = false;
        let id = o.id.clone();
        let b = &mut self.st.backs;
        b.fresh.insert(id.clone(), first);
        b.making.insert(id.clone(), 0.0);
        match b.all.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = o.clone(),
            None => b.all.push(o.clone()),
        }
        make(&self.link, path, &o, wide);
        let worn = self.st.wearing().is_some_and(|w| w.id == id);
        self.st.scene = self.st.scene.take().filter(|_| !worn);
        self.set(|c| (c.search.band, c.search.band_daily) = (Band::Own(id), c.search.band_daily));
        self.leave_crop(true);
    }
    fn remove_back(&mut self, id: &str) {
        let b = &mut self.st.backs;
        let Some(i) = b.all.iter().position(|o| o.id == *id) else { return };
        let o = b.all.remove(i);
        b.making.remove(id);
        b.fresh.remove(id);
        self.save_backs();
        if self.st.cfg.search.band == Band::Own(id.into()) {
            // The one beside it takes its place, and after the last one the wallpaper does.
            let next = self.st.backs.all.get(i.min(self.st.backs.all.len().saturating_sub(1))).filter(|_| self.st.cfg.search.band_daily);
            let band = next.map_or(Band::Wallpaper, |o| Band::Own(o.id.clone()));
            self.set(|c| c.search.band = band);
        }
        self.sweep(pasted(&o).into_iter().collect());
        self.dirty |= topic::VIEW;
    }

    // What the threads say.

    pub fn back_word(&mut self, w: Word) {
        match w {
            Word::Files(v) => self.bring_backs(v),
            Word::Still(id, turn, p) => {
                let Some(o) = self.st.wearing().filter(|o| (o.id.as_str(), o.turn) == (id.as_str(), turn)).cloned() else { return };
                match p {
                    Some(p) => self.wear_scene(&o, p),
                    // Somebody has taken it away: rather the wallpaper than nothing.
                    None => {
                        self.st.scene = None;
                        self.wall_scene();
                    }
                }
            }
            Word::Show(n, s) => self.shown_film(n, s),
            Word::Look(n, s, p) => self.looked_at(n, s, p),
            Word::Make(id, turn, s) => self.made(&id, turn, s),
        }
    }
    fn shown_film(&mut self, n: u64, s: Say) {
        let bench = self.st.backs.crop.as_ref().and_then(|c| c.reel.clone()).filter(|r| r.id == n);
        let start = self.st.backs.reel.clone().filter(|r| r.id == n);
        let Some(r) = bench.clone().or(start) else { return };
        match s {
            Say::At { .. } => {
                if !r.seen.replace(true) {
                    self.dirty |= topic::WALL | topic::VIEW;
                } else if bench.is_some() && !matches!(self.grab, Grab::Part(..)) {
                    let _ = self.canvas(|c, cx| c.again(cx));
                }
            }
            Say::Not { .. } => {
                // It stays a picture.
                self.st.backs.reel = self.st.backs.reel.take().filter(|x| x.id != n);
                if let Some(c) = self.st.backs.crop.as_mut().filter(|_| bench.is_some()) {
                    c.reel = None;
                }
                self.dirty |= topic::WALL | topic::VIEW;
            }
            _ => {}
        }
    }
    fn looked_at(&mut self, n: u64, s: Say, p: Option<Pixels>) {
        let still = self.motion.reduced;
        let Some(c) = self.st.backs.crop.as_mut().filter(|c| c.n == n) else { return };
        match (s, p) {
            (Say::Is { info, .. }, Some(p)) => {
                c.info = Some(info);
                c.own.film = info.film;
                c.own.cut = c.own.cut.kept(c.size());
                c.own.part = if info.round && c.own.part == Part::default() { Part { from: 0.0, to: info.secs.min(plan::LONGEST) } } else { c.own.part.kept(info.secs) };
                let k = 640.0 / p.w.max(p.h).max(640) as f32;
                let (w, h) = (((p.w as f32 * k) as u32).max(1), ((p.h as f32 * k) as u32).max(1));
                c.small = vec![fit(&p, (0, 0, p.w, p.h), w, h)];
                c.still = Some(bitmap(p));
                c.look();
            }
            (Say::Small { n, .. }, Some(p)) if n < STRIP => {
                c.strip[n] = Some(bitmap(p.clone()));
                c.small.push(p);
                c.look();
            }
            (Say::Playable, _) => {
                let i = c.info.unwrap_or_default();
                let path = if i.round { played(n).to_string_lossy().into_owned() } else { c.path.clone() };
                let k = (FILM / i.w.max(i.h) as f32).min(1.0);
                let even = |v: u32| (((v as f32 * k) as u32).max(16) + 1) & !1;
                if !still {
                    c.reel = reel(&self.link, &path, (even(i.w), even(i.h)), c.own.part);
                }
                c.play = Some(path);
            }
            (Say::Not { why }, _) if c.still.is_none() => c.why = Some(why),
            _ => return,
        }
        self.dirty |= topic::VIEW;
    }
    fn made(&mut self, id: &str, turn: u32, s: Say) {
        let b = &mut self.st.backs;
        let Some(o) = b.all.iter_mut().find(|o| o.id == *id && o.turn == turn) else { return };
        match s {
            Say::Done { part } => {
                b.making.insert(id.into(), part);
            }
            Say::Made { veil, .. } => {
                o.veil = veil;
                b.making.remove(id);
                b.fresh.remove(id);
                self.save_backs();
                self.sweep(vec![]);
                if self.st.wearing().is_some_and(|w| w.id == *id) {
                    // The same picture, only as sharp as it gets.
                    self.st.scene = None;
                    self.own_scene();
                }
            }
            Say::Not { why } => {
                let name = o.name.clone();
                b.making.remove(id);
                b.fresh.remove(id);
                // What there was of it before is still in the list on the disk.
                DISK.settle(&list(), Duration::from_secs(1));
                let was = plan::sound(store::load(&list())).into_iter().find(|w| w.id == *id);
                b.said = Some((why, name));
                match was {
                    Some(w) => {
                        b.all.iter_mut().filter(|o| o.id == *id).for_each(|o| *o = w.clone());
                        self.st.scene = None;
                        self.scenery();
                    }
                    None => self.remove_back(id),
                }
            }
            _ => return,
        }
        self.dirty |= topic::VIEW;
    }

    // The hand on it.

    /// Do something with the picture that is being cut.
    fn canvas<R>(&mut self, f: impl FnOnce(&mut Canvas, &Cx) -> R) -> Option<R> {
        let mut f = Some(f);
        let s = self.screens.own.as_mut()?;
        s.with(&self.st, self.motion, Slot::Sheet, |cx, s| s.page.canvas().and_then(|c| f.take().map(|f| f(c, cx))))?
    }
    pub fn crop_moves(&mut self, hold: &mut Hold, x: f32, y: f32) {
        let Some(c) = &mut self.st.backs.crop else { return };
        let r = hold.r;
        c.own.cut = hold.was.moved(c.size(), ((x - hold.from.0) / r.w, (y - hold.from.1) / r.h));
        let shown = c.own.cut.stretched(c.size());
        let mut veil = None;
        if hold.looked.elapsed() > Duration::from_millis(90) {
            let ink = c.veil.ink;
            veil = Some(c.glance());
            hold.looked = Instant::now();
            // Only then are the words others.
            if c.veil.ink != ink {
                self.dirty |= topic::VIEW;
            }
        }
        let _ = self.canvas(|v, cx| {
            veil.map_or(Ok(()), |veil| v.veil(cx, veil))?;
            v.go(cx, &shown, None)
        });
    }
    pub fn crop_held(&mut self, x: f32, y: f32, r: Rect) -> Grab {
        let twice = self.st.backs.crop.as_ref().is_some_and(|_| second(x, y));
        let Some(c) = self.st.backs.crop.as_mut().filter(|c| c.still.is_some()) else { return Grab::None };
        if twice {
            // As much of it as there can be, from wherever it is.
            c.own.cut = Cut::default();
            c.look();
            self.dirty |= topic::VIEW;
            return Grab::None;
        }
        let was = c.own.cut;
        let _ = self.canvas(|v, cx| v.hold(cx, true));
        Grab::Crop(Hold { from: (x, y), was, r, looked: Instant::now() })
    }
    /// It comes to rest where it may be.
    pub fn crop_rests(&mut self) {
        let Some(c) = &mut self.st.backs.crop else { return };
        c.own.cut = c.own.cut.kept(c.size());
        c.look();
        let to = c.own.cut;
        let _ = self.canvas(|v, cx| {
            v.hold(cx, false)?;
            v.go(cx, &to, cx.motion.room())
        });
        self.dirty |= topic::VIEW;
    }
    /// `at`: what stays where it is, as parts of the band.
    pub fn zoom(&mut self, zoom: f32, at: (f32, f32)) {
        let Some(c) = self.st.backs.crop.as_mut().filter(|c| c.still.is_some()) else { return };
        c.own.cut = c.own.cut.closer(c.size(), zoom.clamp(1.0, plan::CLOSEST), at).kept(c.size());
        c.look();
        let to = c.own.cut;
        let _ = self.canvas(|v, cx| v.go(cx, &to, cx.motion.room()));
        self.dirty |= topic::VIEW;
    }
    /// The wheel, or two fingers. `at` on the page of the window.
    pub fn crop_wheel(&mut self, delta: i32, x: f32, y: f32) {
        let Some(r) = self.crop_frame() else { return };
        let Some(c) = &self.st.backs.crop else { return };
        let at = (((x - r.x) / r.w).clamp(0.0, 1.0), ((y - r.y) / r.h).clamp(0.0, 1.0));
        self.zoom(c.own.cut.zoom * (delta as f32 * 0.0016).exp(), at);
    }
    /// Where the band is, on the page.
    pub fn crop_frame(&self) -> Option<Rect> {
        self.screens.own.as_ref()?.surface(Slot::Sheet)?.page.out.show.as_ref().map(|s| s.r)
    }
    /// One end of the part that goes round, or all of it, is pulled to this second.
    pub fn pull_part(&mut self, end: End, from: Part, to: f32) {
        let Some(c) = &mut self.st.backs.crop else { return };
        let was = c.own.part;
        c.own.part = from.pulled(end, to, c.secs());
        if c.own.part == was {
            return;
        }
        let at = if end == End::To { c.own.part.to } else { c.own.part.from };
        c.at = Some(at);
        if let Some(r) = &c.reel {
            r.showing.tell(Tell::Still(at));
        }
        self.dirty |= topic::VIEW;
        self.later(Tick::Round, 600);
    }
    /// It goes round there now.
    pub fn round(&mut self) {
        if matches!(self.grab, Grab::Part(..)) {
            return;
        }
        self.cancel(Tick::Round);
        let Some(c) = &mut self.st.backs.crop else { return };
        if c.at.take().is_some() {
            if let Some(r) = &c.reel {
                r.showing.tell(Tell::Round(c.own.part));
            }
            self.dirty |= topic::VIEW;
        }
    }
    /// The keys while a picture is cut, unless a button has the keyboard. Returns whether that was one of them.
    pub fn crop_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        if ctrl && k == VK_V && self.st.field.is_none() && matches!(self.settings_page(), Some(Page::Search | Page::Crop)) {
            self.paste_back();
            return true;
        }
        if self.settings_page() != Some(Page::Crop) {
            return false;
        }
        let Some(c) = &mut self.st.backs.crop else { return false };
        let step = if shift { 0.05 } else { 0.01 };
        let by = match k {
            VK_ESCAPE => {
                self.leave_crop(true);
                return true;
            }
            _ if self.focus.is_some() => return false,
            VK_RETURN if c.why.is_some() => {
                self.back(Back::Add);
                return true;
            }
            VK_RETURN => {
                self.keep_crop();
                return true;
            }
            // The picture goes where the arrow points.
            VK_LEFT => (-step, 0.0),
            VK_RIGHT => (step, 0.0),
            VK_UP => (0.0, -step * plan::W / plan::H),
            VK_DOWN => (0.0, step * plan::W / plan::H),
            VK_ADD | VK_OEM_PLUS => {
                self.back(Back::Closer(1.1));
                return true;
            }
            VK_SUBTRACT | VK_OEM_MINUS => {
                self.back(Back::Closer(1.0 / 1.1));
                return true;
            }
            _ => return false,
        };
        c.own.cut = c.own.cut.moved(c.size(), by);
        self.crop_rests();
        true
    }
    /// Files that are let go over the settings.
    pub fn takes_backs(&self, h: isize) -> bool {
        self.screens.is_own(h) && matches!(self.settings_page(), Some(Page::Search | Page::Crop))
    }
}
/// A second click in the same place.
fn second(x: f32, y: f32) -> bool {
    thread_local!(static LAST: Cell<Option<(f32, f32, Instant)>> = const { Cell::new(None) });
    let was = LAST.replace(Some((x, y, Instant::now())));
    let twice = was.is_some_and(|(a, b, t)| (a - x).abs().max((b - y).abs()) < 5.0 && t.elapsed() < smooth_platform::tray::double_click_time());
    if twice {
        LAST.set(None);
    }
    twice && !win::held(VK_SHIFT)
}
/// A hand on the picture: where it took hold, and how the picture was cut then.
pub struct Hold {
    from: (f32, f32),
    was: Cut,
    r: Rect,
    looked: Instant,
}
/// What went wrong, in words.
pub fn says(why: Why) -> &'static str {
    use smooth_core::i18n::tr;
    match why {
        Why::Gone => tr("This file is no longer there."),
        Why::Unmade | Why::Stopped => tr("The copy for Start could not be made."),
        Why::Unreadable => tr("Windows cannot read this file."),
    }
}

/// All of it in the whole program, on a pretended screen far off the desktop, with files somebody has to bring:
/// `SMOOTH_HOME=<new folder> SMOOTH_SHOTS=<folder> SMOOTH_MEDIA=<folder> SMOOTH_PROGRAM=<ButterSmooth.exe>
/// cargo test -p smooth-shell a_picture_of_ones_own -- --ignored`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{file, Run};
    use crate::film::shot;
    use smooth_core::config::{Config, Glass, Theme};
    use smooth_platform::image::save_png;
    use smooth_platform::util::hwnd;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::WinRT::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn start_wears_what_was_chosen_or_the_wallpaper() {
        let look = util::SystemLook { dark: true, transparency: true, animations: false, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Config::default(), look);
        assert!(st.wearing().is_none() && st.band_wallpaper());
        st.backs.all = ["a", "b", "c"].map(|id| Own { id: id.into(), ..Default::default() }).to_vec();
        st.cfg.search.band = Band::Own("b".into());
        assert!(st.wearing().unwrap().id == "b" && !st.band_wallpaper());
        // One that is gone leaves the wallpaper, and nobody an empty band.
        st.cfg.search.band = Band::Own("gone".into());
        assert!(st.wearing().is_none() && st.band_wallpaper());
        // Another one each day, and each of them in its turn.
        st.cfg.search.band_daily = true;
        let mut worn: Vec<String> = (0..3)
            .map(|i| {
                st.now = smooth_core::date::Date::new(2026, 12, 10 + i).at(600);
                st.wearing().unwrap().id.clone()
            })
            .collect();
        worn.sort();
        assert_eq!(worn, ["a", "b", "c"]);
        st.cfg.search.band = Band::None;
        assert!(st.wearing().is_none() && !st.band_wallpaper());
    }

    struct Try {
        a: App,
        shots: PathBuf,
        media: PathBuf,
        name: String,
    }
    impl Try {
        fn own(&self) -> isize {
            self.a.screens.own.as_ref().unwrap().input
        }
        fn picture(&self, win: isize) -> Pixels {
            let r = win::client(win);
            Pixels { w: r.w as u32, h: r.h as u32, bgra: shot(win, r.w as i32, r.h as i32) }
        }
        fn shoot(&mut self, name: &str) {
            let p = self.picture(self.own());
            save_png(&self.shots.join(format!("{}-{name}.png", self.name)), &p).unwrap();
        }
        /// Only the panel, with a little of what is around it.
        fn start(&mut self, name: &str) {
            let s = &self.a.screens[0];
            let f = s.surface(Slot::Sheet).filter(|f| f.what == What::Start).or(s.surface(Slot::Pop)).or(s.surface(Slot::Bar(smooth_core::config::Island::Apps))).unwrap();
            let r = crate::surface::px(f.rect.inset(-8.0, -8.0), s.scale);
            let p = self.picture(s.show);
            let (x, y) = (r.x.max(0.0) as u32, r.y.max(0.0) as u32);
            let p = p.crop((x, y, (r.w as u32).min(p.w - x), (r.h as u32).min(p.h - y)));
            save_png(&self.shots.join(format!("{}-{name}.png", self.name)), &p).unwrap();
        }
        fn send(&mut self, m: u32, w: usize, x: f32, y: f32) {
            let at = (y as isize) << 16 | (x as isize & 0xffff);
            unsafe { SendMessageW(hwnd(self.own()), m, Some(WPARAM(w)), Some(LPARAM(at))) };
        }
        /// From here to there with the button down, in units of the page.
        fn pull(&mut self, from: (f32, f32), to: (f32, f32), go: bool) {
            let k = self.a.screens.own.as_ref().unwrap().scale;
            self.send(WM_MOUSEMOVE, 0, from.0 * k, from.1 * k);
            self.send(WM_LBUTTONDOWN, 1, from.0 * k, from.1 * k);
            for i in 1..=20 {
                let t = i as f32 / 20.0;
                self.send(WM_MOUSEMOVE, 1, (from.0 + (to.0 - from.0) * t) * k, (from.1 + (to.1 - from.1) * t) * k);
                self.a.run_for(12);
            }
            if go {
                self.send(WM_LBUTTONUP, 0, to.0 * k, to.1 * k);
            }
        }
        fn until(&mut self, what: &str, f: impl Fn(&State) -> bool) -> Duration {
            let t = Instant::now();
            while !f(&self.a.st) {
                assert!(t.elapsed().as_secs() < 30, "{what}");
                self.a.run_for(10);
            }
            t.elapsed()
        }
        fn bring(&mut self, file: &str) {
            let path = self.media.join(file).to_string_lossy().into_owned();
            self.a.bring_backs(vec![path]);
        }
    }

    /// The program with a home of its own, far away from the real screens; without the folders for it nothing.
    fn begin() -> Option<(Try, windows::System::DispatcherQueueController)> {
        let var = |n: &str| std::env::var_os(n).map(PathBuf::from);
        let (Some(_), Some(shots), Some(media), Some(program)) = (var("SMOOTH_HOME"), var("SMOOTH_SHOTS"), var("SMOOTH_MEDIA"), var("SMOOTH_PROGRAM")) else { return None };
        smooth_platform::projector::PROGRAM.set(program).unwrap();
        let queue = unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let light = std::env::var("SMOOTH_LOOK").is_ok_and(|v| v == "light");
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates) = ("fr".into(), true, false);
        (cfg.general.name, cfg.search.recent) = ("Ada".into(), false);
        (cfg.look.glass, cfg.look.theme, cfg.feeds.clipboard, cfg.look.start) = (Glass::Solid, if light { Theme::Light } else { Theme::Dark }, false, Start::Band);
        cfg.save(&file("config.toml")).unwrap();
        let k: f32 = std::env::var("SMOOTH_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let (w, h) = ((1600.0 * k) as i32, (1000.0 * k) as i32);
        crate::bench::SCREENS.set(vec![util::Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w, h, scale: k, primary: true }]);
        let a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let name = format!("{}-{}", if light { "light" } else { "dark" }, a.screens[0].scale);
        let mut t = Try { a, shots, media, name };
        t.a.run_for(500);
        Some((t, queue))
    }
    /// `target/fast/ButterSmooth.exe` as SMOOTH_PROGRAM, and a folder for each of the others.
    #[test]
    #[ignore = "needs a desktop, and pictures to try it with"]
    fn a_picture_of_ones_own() {
        let Some((mut t, _queue)) = begin() else { return };
        t.a.open(What::Settings(Page::Search), None, None);
        t.a.run_for(900);
        t.shoot("gallery-empty");

        // A picture, cut by hand.
        t.bring("portrait.jpg");
        t.a.run_for(60);
        t.shoot("crop-reading");
        eprintln!("picture seen after {:?}", t.until("no picture", |s| s.backs.crop.as_ref().is_some_and(|c| c.still.is_some())));
        t.a.run_for(700);
        t.shoot("crop-picture");
        let r = t.a.crop_frame().unwrap();
        let was = t.a.st.backs.crop.as_ref().unwrap().own.cut;
        t.pull(r.center_point(), (r.cx(), r.cy() - 500.0), false);
        t.shoot("crop-edge");
        t.send(WM_LBUTTONUP, 0, 0.0, 0.0);
        t.a.run_for(600);
        t.pull(r.center_point(), (r.cx(), r.cy() + 520.0), true);
        t.a.crop_wheel(240, r.cx() + 100.0, r.cy());
        t.a.run_for(700);
        t.shoot("crop-closer");
        let now = t.a.st.backs.crop.as_ref().unwrap().own.cut;
        assert!(now != was && now.zoom > 1.3, "{now:?}");
        assert_eq!(now, now.kept((3000.0, 4000.0)));
        t.a.back(Back::Keep);
        assert_eq!(t.a.settings_page(), Some(Page::Search));
        eprintln!("made after {:?}", t.until("not made", |s| s.backs.making.is_empty() && s.backs.all.len() == 1));
        assert!(t.a.st.backs.said.is_none());
        let o = t.a.st.backs.all[0].clone();
        assert!(o.still(&folder()).is_file() && !o.film(&folder()).exists() && store::load::<Vec<Own>>(&list()) == vec![o]);

        // A film, and the part of it that goes round.
        t.bring("uhd60.mp4");
        eprintln!("film: first picture after {:?}", t.until("no picture", |s| s.backs.crop.as_ref().is_some_and(|c| c.still.is_some())));
        eprintln!("film: moves after {:?} more", t.until("no film", |s| s.backs.crop.as_ref().is_some_and(|c| c.reel.as_ref().is_some_and(|r| r.seen.get()))));
        t.until("no strip", |s| s.backs.crop.as_ref().is_some_and(|c| c.strip.iter().all(|p| p.is_some())));
        t.a.run_for(900);
        t.shoot("crop-film");
        t.a.run_for(200);
        t.shoot("crop-film-later");
        let row = t.a.screens.own.as_ref().unwrap().surface(Slot::Sheet).unwrap().page.out.show.as_ref().unwrap().round.unwrap().0;
        t.pull((row.right() + 8.0, row.cy()), (row.right() - 212.0, row.cy()), false);
        t.a.run_for(300);
        t.shoot("crop-film-pulled");
        t.send(WM_LBUTTONUP, 0, 0.0, 0.0);
        let part = t.a.st.backs.crop.as_ref().unwrap().own.part;
        assert!((part.from, part.to) != (0.0, 10.0) && part.secs() > 3.0 && part.secs() < 7.0, "{part:?}");
        t.a.run_for(500);
        t.a.back(Back::Keep);
        t.a.run_for(700);
        t.shoot("gallery-making");
        eprintln!("film made after {:?}", t.until("not made", |s| s.backs.making.is_empty()));
        assert!(t.a.st.backs.said.is_none() && t.a.st.backs.all.len() == 2);
        for f in ["photo12.jpg", "big.gif"] {
            t.bring(f);
            t.until("no picture", |s| s.backs.crop.as_ref().is_some_and(|c| c.still.is_some()));
            t.a.run_for(200);
            t.a.back(Back::Keep);
            t.until("not made", |s| s.backs.making.is_empty());
        }
        t.a.run_for(900);
        t.shoot("gallery");

        // What cannot be read says so, and changes nothing.
        t.bring("broken.mp4");
        t.until("nothing is said", |s| s.backs.crop.as_ref().is_some_and(|c| c.why == Some(Why::Unreadable)));
        t.a.run_for(500);
        t.shoot("crop-unreadable");
        t.a.back(Back::Leave);
        assert_eq!(t.a.st.backs.all.len(), 4);
        // Without its source it is cut from what there is of it.
        t.a.st.backs.all[0].source = "Q:/gone.jpg".into();
        let id = t.a.st.backs.all[0].id.clone();
        t.a.back(Back::Recut(id.clone()));
        t.until("not cut from the copy", |s| s.backs.crop.as_ref().is_some_and(|c| c.still.is_some()));
        assert_eq!(t.a.st.backs.crop.as_ref().unwrap().own.cut, Cut::default());
        t.a.back(Back::Leave);
        t.a.close_window();

        // Start wears each of them.
        for (i, n) in ["portrait", "film", "photo", "gif"].into_iter().enumerate() {
            let id = t.a.st.backs.all[i].id.clone();
            t.a.back(Back::Wear(id));
            t.a.run_for(300);
            t.a.open(What::Start, None, None);
            t.a.run_for(16);
            let there = t.a.st.scene.as_ref().is_some_and(|s| s.own.is_some());
            assert!(there, "not in the first picture");
            t.a.run_for(600);
            t.start(&format!("start-{n}"));
            if t.a.st.backs.all[i].film {
                eprintln!("{n}: moves {:?} later", t.until("no film in Start", |s| s.backs.reel.as_ref().is_some_and(|r| r.seen.get())));
                t.a.run_for(900);
                t.start(&format!("start-{n}-moves"));
                t.a.run_for(700);
                t.start(&format!("start-{n}-moves-on"));
                // Longer than the film: it goes round, and is still the same one.
                let pid = t.a.st.backs.reel.as_ref().unwrap().showing.pid();
                t.a.run_for(8000);
                assert!(pid.is_some() && t.a.st.backs.reel.as_ref().and_then(|r| r.showing.pid()) == pid, "the film has ended");
                t.start(&format!("start-{n}-round"));
            }
            t.a.close(false);
            t.a.run_for(500);
            assert!(t.a.st.backs.reel.is_none());
        }
        // One that goes takes its files along.
        let o = t.a.st.backs.all[1].clone();
        t.a.back(Back::Remove(o.id.clone()));
        t.a.run_for(2200);
        assert!(!o.film(&folder()).exists() && !o.still(&folder()).exists() && t.a.st.backs.all.len() == 3);
    }

    #[test]
    #[ignore = "needs a desktop, and pictures to try it with"]
    fn the_keys_and_the_mouse_cut_it_too() {
        let Some((mut t, _queue)) = begin() else { return };
        t.a.open(What::Settings(Page::Search), None, None);
        t.a.run_for(900);
        let cut = |t: &Try| t.a.st.backs.crop.as_ref().unwrap().own.cut;
        let seen = |s: &State| s.backs.crop.as_ref().is_some_and(|c| c.still.is_some());
        // Several at once are cut one after another.
        let files = ["portrait.jpg", "photo12.jpg", "pic.webp"].map(|f| t.media.join(f).to_string_lossy().into_owned());
        t.a.bring_backs(files.to_vec());
        t.until("no picture", seen);
        t.a.run_for(500);
        let was = cut(&t);
        t.send(WM_KEYDOWN, VK_DOWN.0 as usize, 0.0, 0.0);
        t.a.run_for(300);
        let down = cut(&t);
        assert!(down != was && down.x == was.x, "{was:?} {down:?}");
        t.send(WM_KEYDOWN, VK_UP.0 as usize, 0.0, 0.0);
        t.send(WM_KEYDOWN, VK_OEM_PLUS.0 as usize, 0.0, 0.0);
        t.a.run_for(500);
        assert!((cut(&t).zoom - 1.1).abs() < 0.001);
        // Twice in the same place, and it fits again.
        let r = t.a.crop_frame().unwrap();
        for _ in 0..2 {
            t.pull((r.cx() + 150.0, r.cy()), (r.cx() + 150.0, r.cy()), true);
            t.a.run_for(20);
        }
        t.a.run_for(500);
        assert_eq!(cut(&t).zoom, 1.0);
        // As small as the window can be.
        let k = t.a.screens.own.as_ref().unwrap().scale;
        let own = t.own();
        let size = |w: f32, h: f32| unsafe { SetWindowPos(hwnd(own), None, 0, 0, (w * k) as i32, (h * k) as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap() };
        size(800.0, 460.0);
        t.a.run_for(900);
        t.shoot("low-crop-picture");
        t.send(WM_KEYDOWN, VK_RETURN.0 as usize, 0.0, 0.0);
        t.a.run_for(100);
        assert_eq!((t.a.st.backs.all.len(), t.a.st.backs.crop.as_ref().unwrap().own.name.as_str()), (1, "photo12"));
        t.until("no second picture", seen);
        // Esc is for this one only.
        t.send(WM_KEYDOWN, VK_ESCAPE.0 as usize, 0.0, 0.0);
        t.a.run_for(100);
        t.until("no third picture", seen);
        t.send(WM_KEYDOWN, VK_RETURN.0 as usize, 0.0, 0.0);
        t.until("not made", |s| s.backs.making.is_empty() && s.backs.all.len() == 2);
        assert_eq!(t.a.settings_page(), Some(Page::Search));
        let names: Vec<_> = t.a.st.backs.all.iter().map(|o| o.name.clone()).collect();
        assert_eq!(names, ["portrait", "pic"]);
        t.bring("uhd60.mp4");
        t.until("no strip", |s| s.backs.crop.as_ref().is_some_and(|c| c.strip.iter().all(|p| p.is_some())));
        t.a.run_for(700);
        t.shoot("low-crop-film");
        t.send(WM_KEYDOWN, VK_ESCAPE.0 as usize, 0.0, 0.0);
        size(880.0, 680.0);
        t.a.run_for(1200);
        assert!(t.a.st.backs.crop.is_none() && t.a.st.backs.all.len() == 2);
        // The buttons on a picture come with the pointer.
        let page = &t.a.screens.own.as_ref().unwrap().surface(Slot::Sheet).unwrap().page;
        let of = page.order().into_iter().find(|p| page.spot(*p).unwrap().label == "portrait").expect("not on the page");
        let r = page.place(of).unwrap();
        let to = (r.cx() * k, (r.y + 30.0) * k);
        t.send(WM_MOUSEMOVE, 0, to.0, to.1);
        t.a.run_for(700);
        t.shoot("gallery-pointed");
        t.a.open(What::Menu(Menu::Back(t.a.st.backs.all[0].id.clone())), None, None);
        t.a.run_for(700);
        t.shoot("gallery-menu");
    }

    #[test]
    #[ignore = "needs a desktop, and pictures to try it with"]
    fn what_is_left_out_lies_around_the_frame() {
        let Some((mut t, _queue)) = begin() else { return };
        t.a.open(What::Settings(Page::Search), None, None);
        t.a.run_for(900);
        // One that is wider than the band, and one with a long name.
        let own = file("");
        let long = own.join("Vacances d’été au bord du lac avec toute la famille.jpg");
        std::fs::copy(t.media.join("portrait.jpg"), &long).unwrap();
        let p = image::load(&t.media.join("photo12.jpg").to_string_lossy(), 0).unwrap();
        let wide = own.join("wide.png");
        save_png(&wide, &p.crop((0, p.h / 3, p.w, p.w / 6))).unwrap();
        let media = t.media.clone();
        for (name, path) in [("portrait", long), ("landscape", media.join("photo12.jpg")), ("wide", wide), ("film", media.join("uhd60.mp4"))] {
            t.a.bring_backs(vec![path.to_string_lossy().into_owned()]);
            t.until("no picture", |s| s.backs.crop.as_ref().is_some_and(|c| c.still.is_some()));
            if name == "film" {
                t.until("no film", |s| s.backs.crop.as_ref().is_some_and(|c| c.reel.as_ref().is_some_and(|r| r.seen.get()) && c.strip.iter().all(|p| p.is_some())));
            }
            t.a.run_for(900);
            t.shoot(&format!("cut-{name}"));
            let r = t.a.crop_frame().unwrap();
            let by = if name == "wide" { (120.0, 0.0) } else { (0.0, 70.0) };
            t.pull(r.center_point(), (r.cx() + by.0, r.cy() + by.1), false);
            t.a.run_for(400);
            t.shoot(&format!("cut-{name}-held"));
            t.send(WM_LBUTTONUP, 0, 0.0, 0.0);
            t.a.run_for(400);
            t.a.back(Back::Keep);
            t.until("not made", |s| s.backs.making.is_empty());
        }
        t.a.run_for(700);
        t.shoot("cut-gallery");
    }
}
