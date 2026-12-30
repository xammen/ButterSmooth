//! The words of the song that plays: finding them, away from the interface, and knowing which line is sung. What a line is
//! and where it comes from is in `core/lyrics.rs`, how they look in `views/lyrics.rs`, how they move in `verses.rs`.
use crate::app::{App, Tick};
use crate::jobs::{Link, Msg};
use crate::overlay::{Overlay, Side, Slot};
use crate::state::*;
use crate::ui::Ctx;
use crate::views::topic;
use smooth_compose::painter::Shared;
use smooth_core::config::{Island, Width};
use smooth_core::lyrics::ask::{self, Rest, Song};
use smooth_core::lyrics::clock::{BACK, LEAD, SHIFT};
use smooth_core::lyrics::keep::{self, Kept};
use smooth_core::lyrics::{self, Verse, Words};
use smooth_core::music::is_spotify;
use smooth_platform::util::{data_dir, now, thread};
use smooth_platform::{media, web};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How long a song has to stay before anybody is asked about it. What is on this computer already comes sooner.
const STAYS: Duration = Duration::from_millis(700);
const SOON: u64 = 200;
/// Until it is said that they are being looked for, and until the words go back to the song after somebody has scrolled.
const LONG: u64 = 1200;
/// After this time a song that could not be asked for is asked for once more. `ask::Rest` still has the last word.
const AGAIN: u64 = 45_000;
const RETURN: u64 = 4000;
/// For everything there is to ask about one song.
const TIME: Duration = Duration::from_secs(12);

/// What came of looking.
pub enum Found {
    Here(Words, i32),
    /// LRCLIB cannot be reached, or wants to be left alone.
    Failed,
}
enum Job {
    Find(u64, Song),
    Shift(Song, i32),
    /// Nobody wants them any more: what was kept goes.
    Forget,
}
/// Looks for words on a thread of its own, for one song after the other.
pub struct Finder {
    jobs: Sender<Job>,
    turn: Arc<AtomicU64>,
}
impl Finder {
    pub fn start(link: &Link) -> Finder {
        let (jobs, rx) = channel::<Job>();
        let turn = Arc::new(AtomicU64::new(0));
        let (link, now_wanted) = (link.clone(), turn.clone());
        thread("lyrics", move || {
            let mut rest = Rest::default();
            while let Ok(job) = rx.recv() {
                match job {
                    Job::Find(n, song) => {
                        if let Some(found) = find(&song, &mut rest, &|| now_wanted.load(SeqCst) == n) {
                            link.send(Msg::Lyrics(n, found));
                        }
                    }
                    Job::Shift(song, shift) => {
                        if let Some(mut k) = kept(&song) {
                            k.shift = shift;
                            write(&song, &k);
                        }
                    }
                    Job::Forget => {
                        let _ = std::fs::remove_dir_all(dir());
                    }
                }
            }
        });
        Finder { jobs, turn }
    }
    /// Whatever was looked for before is not wanted any more.
    fn stop(&self, turn: u64) {
        self.turn.store(turn, SeqCst);
    }
}

fn dir() -> PathBuf {
    data_dir().join("lyrics")
}
fn path(s: &Song) -> PathBuf {
    dir().join(keep::name(&s.title, &s.artist, s.duration))
}
fn kept(s: &Song) -> Option<Kept> {
    let p = path(s);
    if p.metadata().ok()?.len() > keep::LARGEST {
        return None;
    }
    let k = Kept::read(&std::fs::read_to_string(&p).ok()?)?;
    // Those that are heard again stay longest.
    let _ = std::fs::File::options().write(true).open(&p).and_then(|f| f.set_modified(SystemTime::now()));
    Some(k)
}
fn write(s: &Song, k: &Kept) {
    let _ = std::fs::create_dir_all(dir());
    if smooth_core::store::write_atomic(&path(s), k.write().as_bytes()).is_err() {
        return;
    }
    let all = std::fs::read_dir(dir()).into_iter().flatten().flatten().filter_map(|e| {
        let m = e.metadata().ok()?;
        let used = m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
        Some((e.file_name().into_string().ok()?, m.len(), used))
    });
    for name in keep::too_many(all.collect()) {
        let _ = std::fs::remove_file(dir().join(name));
    }
}
/// Wait, but no longer than somebody wants to know. `false`: nobody does.
fn wait(time: Duration, wanted: &dyn Fn() -> bool) -> bool {
    let end = Instant::now() + time;
    while wanted() {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        std::thread::sleep(left.min(Duration::from_millis(100)));
    }
    false
}
/// The words of a song: those that are here, or those LRCLIB has. `None`: nobody wants to know any more.
fn find(song: &Song, rest: &mut Rest, wanted: &dyn Fn() -> bool) -> Option<Found> {
    if !wanted() {
        return None;
    }
    let old = kept(song);
    let shift = old.as_ref().map_or(0, |k| k.shift);
    if let Some(k) = old.as_ref().filter(|k| k.fresh(now())) {
        return Some(Found::Here(k.words.clone(), k.shift));
    }
    if !wait(STAYS, wanted) {
        return None;
    }
    let found = match look(song, rest, wanted) {
        Ok(words) => {
            write(song, &Kept { at: now(), words: words.clone(), shift });
            Found::Here(words, shift)
        }
        // What was found long ago is better than nothing.
        Err(()) => old.filter(|k| k.words != Words::None).map_or(Found::Failed, |k| Found::Here(k.words, shift)),
    };
    wanted().then_some(found)
}
fn look(song: &Song, rest: &mut Rest, wanted: &dyn Fn() -> bool) -> Result<Words, ()> {
    let begun = Instant::now();
    if rest.left(begun).is_some() {
        return Err(());
    }
    let names = ask::names(song);
    let mut asks: Vec<_> = names.first().map(|n| (ask::exact(n, song), n)).into_iter().collect();
    asks.extend(names.iter().map(|n| (ask::alike(n), n)));
    let mut best = Words::None;
    for (i, (url, n)) in asks.into_iter().enumerate() {
        if i > 0 && !wait(ask::PAUSE, wanted) {
            return Err(());
        }
        let answer = web::ask(&url, ask::LARGEST, TIME.saturating_sub(begun.elapsed()), wanted);
        let list = match answer {
            Ok(r) if r.status == 200 => ask::records(&r.body),
            // It knows no such song, or cannot make anything of its name.
            Ok(r) if matches!(r.status, 400 | 404) => Some(vec![]),
            Ok(r) => {
                rest.failed(Instant::now(), r.wait, chance());
                return if best == Words::None { Err(()) } else { Ok(best) };
            }
            Err(_) => None,
        };
        let Some(list) = list else {
            // Somebody has gone on to the next song: that is not the fault of LRCLIB.
            if wanted() {
                rest.failed(Instant::now(), None, chance());
            }
            return if best == Words::None { Err(()) } else { Ok(best) };
        };
        rest.well();
        match ask::choose(&list, n, song.duration) {
            Words::None => {}
            w @ (Words::Timed(_) | Words::Instrumental) => return Ok(w),
            w if best == Words::None => best = w,
            _ => {}
        }
    }
    Ok(best)
}
fn chance() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.5, |d| (d.subsec_nanos() / 100 % 1000) as f64 / 1000.0)
}

/// How far looking has got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Nobody has looked yet.
    #[default]
    Before,
    Looking,
    /// For a while already.
    Long,
    Known,
    Failed,
}

/// Where the lines of the words stand on their page, in units of the interface.
pub struct Plan {
    pub w: f32,
    pub view: f32,
    /// What each line says and how wide it may be, so that its rows are about as long as each other.
    pub texts: Vec<(String, f32)>,
    /// From where to where each goes, with the air around it.
    pub rows: Vec<(f32, f32)>,
    pub total: f32,
}
/// How large they are written, how much smaller those are that are not sung, and the air above and below.
pub const LARGE: f32 = 25.0;
pub const WEIGHT: u16 = 700;
pub const SMALL: f32 = 0.84;
pub const AIR: f32 = 9.0;
/// How far down the view the line stands that is sung.
const EYE: f32 = 0.36;
impl Plan {
    fn new(verses: &[Verse], sh: &Shared, w: f32, view: f32) -> Plan {
        let mut rows: Vec<(f32, f32)> = vec![];
        let mut y = 0.0;
        let wide = |s: &str| sh.measure(s, LARGE, WEIGHT, None).0;
        let high = |s: &str, w: f32| sh.measure(s, LARGE, WEIGHT, Some(w)).1.ceil();
        let text = |v: &Verse| {
            if v.is_break() || v.text.contains('\n') || wide(&v.text) <= w {
                return (v.text.clone(), w);
            }
            if let Some(r) = lyrics::rows(&v.text, w - 1.0, &wide) {
                return (r.join("\n"), w);
            }
            // As narrow as it can be without another row: no word is left alone in the last one.
            let (all, mut least, mut most) = (high(&v.text, w), w / 2.0, w);
            for _ in 0..6 {
                let m = (least + most) / 2.0;
                *(if high(&v.text, m) > all { &mut least } else { &mut most }) = m;
            }
            (v.text.clone(), most.ceil().min(w))
        };
        let texts: Vec<(String, f32)> = verses.iter().map(text).collect();
        for (v, (text, room)) in verses.iter().zip(&texts) {
            let h = if v.is_break() { 26.0 } else { high(text, *room) } + 2.0 * AIR;
            rows.push((y, h));
            y += h;
        }
        // The first and the last can stand where the others do.
        let (first, last) = (rows.first().map_or(0.0, |r| r.1), rows.last().map_or(0.0, |r| r.1));
        let top = (view * EYE - first / 2.0).max(0.0).round();
        rows.iter_mut().for_each(|r| r.0 += top);
        Plan { w, view, total: y + top + (view * (1.0 - EYE) - last / 2.0).max(0.0).round(), rows, texts }
    }
    /// How far to scroll for this line to be where one looks.
    pub fn scroll(&self, i: usize) -> f32 {
        let Some((y, h)) = self.rows.get(i) else { return 0.0 };
        (y + h / 2.0 - self.view * EYE).clamp(0.0, (self.total - self.view).max(0.0)).round()
    }
}

/// A line as it stands in the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// All of it, or as much as there is room for.
    pub text: String,
    /// Which line this is, and which piece of it.
    pub id: usize,
    /// When there is something else to say.
    pub until: Option<f64>,
}

#[derive(Default)]
pub struct Lyrics {
    pub song: Option<Song>,
    /// Another number with each song, and whenever other words have come.
    pub turn: u64,
    pub stage: Stage,
    pub words: Words,
    pub verses: Vec<Verse>,
    /// How much later than written they come, in milliseconds.
    pub shift: i32,
    /// The line that is sung, and how far the song was when that was looked at.
    pub at: Option<usize>,
    pub heard: f64,
    /// The panel of the music shows them.
    pub open: bool,
    /// Somebody has scrolled away from the song.
    pub by_hand: bool,
    /// The buttons to have them sooner or later are out.
    pub tuning: bool,
    plan: RefCell<Option<(u64, Rc<Plan>)>>,
}
impl Lyrics {
    fn clear(&mut self) {
        *self = Lyrics { turn: self.turn + 1, song: self.song.take(), open: self.open, ..Default::default() };
    }
    pub fn know(&mut self, words: Words, shift: i32) {
        self.verses = match &words {
            Words::Timed(l) => lyrics::verses(l),
            _ => vec![],
        };
        (self.words, self.shift, self.stage, self.at, self.heard) = (words, shift, Stage::Known, None, 0.0);
        self.turn += 1;
    }
    pub fn plan(&self, sh: &Shared, w: f32, view: f32) -> Rc<Plan> {
        let mut plan = self.plan.borrow_mut();
        if let Some((_, p)) = plan.as_ref().filter(|(n, p)| *n == self.turn && (p.w, p.view) == (w, view)) {
            return p.clone();
        }
        let p = Rc::new(Plan::new(&self.verses, sh, w, view));
        *plan = Some((self.turn, p.clone()));
        p
    }
    /// How far the song is in the time of its words, and a moment ahead: a line takes a while to come.
    pub fn now(&self, t: &media::Track) -> f64 {
        t.now() + if t.playing { LEAD * t.rate } else { 0.0 } - self.shift as f64 / 1000.0
    }
    /// The plan that was made last, if it is of these words.
    pub fn planned(&self) -> Option<Rc<Plan>> {
        self.plan.borrow().as_ref().filter(|p| p.0 == self.turn).map(|p| p.1.clone())
    }
    /// The song is this far. Returns whether another line is sung.
    pub fn hear(&mut self, now: f64) -> bool {
        let mut t = now;
        // What a player says can be a little behind what it said before. A line that has come does not go again for that.
        if let Some(v) = self.at.and_then(|i| self.verses.get(i)).filter(|v| t < v.at && t > v.at - BACK) {
            t = v.at;
        }
        let i = lyrics::at(&self.verses, t);
        self.heard = t;
        std::mem::replace(&mut self.at, i) != i
    }
    /// The line to look at: the one that is sung, or the one that was before it.
    pub fn near(&self) -> usize {
        self.at.unwrap_or_else(|| self.verses.partition_point(|v| v.at <= self.heard).saturating_sub(1))
    }
    /// How bright a line is. On a light ground the same grey would be harder to read.
    pub fn light(&self, i: usize, pointed: bool, dark: bool) -> f32 {
        let far = i as i32 - self.near() as i32;
        let light = match far {
            _ if self.at == Some(i) => return 1.0,
            _ if pointed => return 0.86,
            // Somebody reads them.
            _ if self.by_hand => 0.62,
            1 => 0.56,
            2 => 0.48,
            f if f < 0 => 0.36,
            _ => 0.42,
        };
        if dark {
            light
        } else {
            light + 0.1
        }
    }
    /// What the bar says in a place so wide, if somebody sings. `wide`: how wide something is there.
    pub fn said(&self, room: f32, wide: &dyn Fn(&str) -> f32) -> Option<Said> {
        let at = self.at?;
        let v = self.verses.get(at).filter(|v| !v.is_break())?;
        // What it means in another language has no room here.
        let text = v.text.split('\n').next().unwrap_or_default();
        let all = lyrics::pieces(text, &|s| wide(s) <= room);
        let (i, until) = lyrics::piece(v, &all, self.heard);
        Some(Said { text: all[i].into(), id: at * 8 + i.min(7), until })
    }
}

/// What plays, as something to look for.
fn song_of(t: &media::Track) -> Song {
    Song { title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), duration: if t.live { 0.0 } else { t.duration }, video: false }
}
fn same(a: &Song, b: &Song) -> bool {
    // Some players say how long it is a moment later.
    (&a.title, &a.artist) == (&b.title, &b.artist) && ((a.duration - b.duration).abs() < 2.0 || b.duration == 0.0)
}

impl App {
    fn finder(&mut self) -> Option<&Finder> {
        // Tests ask nobody, whatever they pretend to play.
        if self.run.hands_off {
            return None;
        }
        Some(self.to.lyrics.get_or_insert_with(|| Finder::start(&self.link)))
    }
    fn words_in_bar(&self, s: &Overlay) -> bool {
        let there = s.surface(Slot::Bar(Island::Music)).is_some_and(|f| matches!(f.what, What::Island(_)));
        there && s.side == Side::Here && s.shows(Island::Music) && self.st.sings_in_bar() && s.ctx.width(Island::Music) != Width::Compact
    }
    fn words_in_panel(&self) -> bool {
        self.st.lyrics.open && self.panel() == Some(&What::Player)
    }
    /// Whether anybody can see them.
    fn words_on_show(&self) -> bool {
        self.st.cfg.music.lyrics && self.awake() && (self.words_in_panel() || self.screens.iter().any(|s| self.words_in_bar(s)))
    }
    /// Something plays, or something else than before.
    pub fn words_follow(&mut self) {
        let song = self.st.track.as_ref().map(song_of);
        if self.words_in_panel() {
            // The panel is about what is sung, whoever plays it.
            if let Some(t) = &self.st.track {
                (self.st.mini, self.st.at_web) = (is_spotify(&t.app) || self.st.web_plays(), self.st.web_plays());
                self.st.large = !self.st.at_web && (self.st.large || self.st.tube());
            }
        }
        let l = &mut self.st.lyrics;
        if match (&l.song, &song) {
            (Some(a), Some(b)) => same(a, b),
            (a, b) => a.is_none() && b.is_none(),
        } {
            // Its cover came later than its name, and says that this is a song after all.
            if l.stage == Stage::Known && l.words == Words::None && l.song.as_ref().is_some_and(|s| s.video) && !self.st.video() {
                self.st.lyrics.stage = Stage::Before;
            }
            return;
        }
        l.song = song;
        l.clear();
        let turn = l.turn;
        if let Some(f) = &self.to.lyrics {
            f.stop(turn);
        }
        for t in [Tick::Words, Tick::Patience, Tick::Verse, Tick::Return] {
            self.cancel(t);
        }
    }
    /// After painting: look for them if somebody can see them, and be there when the next line begins.
    pub fn words_wanted(&mut self) {
        let soon = match self.st.lyrics.stage {
            Stage::Before => Some(SOON),
            // The bar has no button to try again, so it does that by itself, as long as this song plays.
            Stage::Failed => Some(AGAIN),
            _ => None,
        };
        if let Some(ms) = soon.filter(|_| self.st.lyrics.song.is_some() && !self.waiting(Tick::Words) && self.words_on_show()) {
            self.after(Tick::Words, ms);
        }
        self.sing();
    }
    pub fn look_for_words(&mut self) {
        let again = self.st.lyrics.stage == Stage::Failed;
        if again && self.words_in_panel() {
            // It says so, and has a button for it.
            return self.after(Tick::Words, AGAIN);
        }
        let Some(mut song) = self.st.lyrics.song.clone().filter(|_| (again || self.st.lyrics.stage == Stage::Before) && self.words_on_show()) else { return };
        let Some(t) = &self.st.track else { return };
        song.album.clone_from(&t.album);
        song.video = self.st.video();
        self.st.lyrics.song = Some(song.clone());
        if !ask::asks(&song) {
            self.st.lyrics.know(Words::None, 0);
            self.dirty |= topic::MEDIA;
            return;
        }
        let turn = self.st.lyrics.turn;
        self.st.lyrics.stage = Stage::Looking;
        self.later(Tick::Patience, LONG);
        if let Some(f) = self.finder() {
            f.stop(turn);
            let _ = f.jobs.send(Job::Find(turn, song));
        }
    }
    pub fn words_take_long(&mut self) {
        if self.st.lyrics.stage == Stage::Looking {
            self.st.lyrics.stage = Stage::Long;
            if self.words_in_panel() {
                self.dirty |= topic::MEDIA;
            }
        }
    }
    pub fn words_came(&mut self, turn: u64, found: Found) {
        if turn != self.st.lyrics.turn || !self.st.cfg.music.lyrics {
            return;
        }
        self.cancel(Tick::Patience);
        match found {
            Found::Here(words, shift) => self.st.lyrics.know(words, shift),
            Found::Failed => self.st.lyrics.stage = Stage::Failed,
        }
        self.dirty |= topic::MEDIA;
    }
    /// Before painting: which line that is.
    pub fn words_now(&mut self) -> bool {
        let Some(t) = &self.st.track else { return false };
        let now = self.st.lyrics.now(t);
        !self.st.lyrics.verses.is_empty() && self.st.lyrics.hear(now)
    }
    /// Show the line that is sung, and come back when there is another one. Nothing is painted but its letters.
    pub fn sing(&mut self) {
        self.cancel(Tick::Verse);
        if self.st.lyrics.verses.is_empty() || !self.words_on_show() {
            return;
        }
        self.words_now();
        let bars: Vec<usize> = (0..self.screens.len()).filter(|n| self.words_in_bar(&self.screens[*n])).collect();
        let mut next = lyrics::next(&self.st.lyrics.verses, self.st.lyrics.heard);
        for n in bars {
            // What counts is what the bar says, and not which line was sung before: something else may have been painted since.
            let said = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Music), |cx, s| {
                let (words, until) = crate::views::bar::sung(cx.st, &cx.gfx.shared, cx.ctx, s.rect.w, s.rect.h)?;
                Some((s.page.say(cx, words).unwrap_or(true), until))
            });
            let Some((right, until)) = said.flatten() else { continue };
            if !right {
                self.dirty |= topic::MEDIA;
            }
            next = [next, until].into_iter().flatten().reduce(f64::min);
        }
        if self.words_in_panel() {
            let go = !self.st.lyrics.by_hand;
            self.show_verse(go);
        }
        let Some(t) = self.st.track.as_ref().filter(|t| t.playing) else { return };
        if let Some(next) = next {
            // Never quite on it, or a rounding would make this go round once more.
            let left = ((next - self.st.lyrics.heard) / t.rate).max(0.0) + 0.004;
            self.at(Tick::Verse, Instant::now() + Duration::from_secs_f64(left.min(3600.0)));
        }
        if self.st.lyrics.by_hand && self.words_in_panel() && !self.waiting(Tick::Return) {
            self.after(Tick::Return, RETURN);
        }
    }
    /// The words in the panel say which line is sung. `go`: they go there too.
    fn show_verse(&mut self, go: bool) {
        for n in 0..self.screens.len() {
            for slot in [Slot::Sheet, Slot::Pop, Slot::Bar(Island::Music)] {
                if self.screens[n].surface(slot).is_some_and(|s| s.what == What::Player) {
                    let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.sing(cx, go));
                }
            }
        }
    }
    /// Somebody looks at another part of the song.
    pub fn words_by_hand(&mut self) {
        if self.st.lyrics.verses.is_empty() || !self.words_in_panel() {
            return;
        }
        self.later(Tick::Return, RETURN);
        if !std::mem::replace(&mut self.st.lyrics.by_hand, true) {
            self.show_verse(false);
        }
    }
    pub fn back_to_the_song(&mut self) {
        if !self.st.lyrics.by_hand || !self.st.track.as_ref().is_some_and(|t| t.playing) {
            return;
        }
        // The keyboard is on one of the lines: whoever put it there is about to use it.
        if matches!(self.focus, Some((_, _, crate::surface::Place::Body(_)))) {
            return self.later(Tick::Return, RETURN);
        }
        self.st.lyrics.by_hand = false;
        self.show_verse(true);
    }
    /// They were switched on or off in the settings.
    pub fn words_switched(&mut self, was: bool) {
        let on = self.st.cfg.music.lyrics;
        if on != was {
            self.st.lyrics.clear();
            let turn = self.st.lyrics.turn;
            for t in [Tick::Words, Tick::Patience, Tick::Verse, Tick::Return] {
                self.cancel(t);
            }
            if let Some(f) = self.finder().filter(|_| !on) {
                // What somebody has listened to is nobody's business after that.
                f.stop(turn);
                let _ = f.jobs.send(Job::Forget);
            }
        }
        self.dirty |= topic::MEDIA | topic::VIEW;
    }
    /// Another place in the song. The player is not waited for.
    pub fn seek_to(&mut self, to: f64) {
        if let Some(t) = &mut self.st.track {
            (t.position, t.at) = (to.clamp(0.0, t.duration.max(0.0)), Instant::now());
            let at = t.position;
            self.press_player(media::Cmd::Seek(at));
            self.dirty |= topic::MEDIA;
        }
    }
    pub fn lyric(&mut self, l: Lyric, monitor: isize) {
        match l {
            Lyric::Open(on) => {
                self.st.lyrics.open = on;
                (self.st.lyrics.by_hand, self.st.lyrics.tuning) = (false, false);
                if on && self.panel() != Some(&What::Player) {
                    self.open(What::Player, Some(monitor), None);
                }
                self.show_focus(None);
                self.set_field(self.song_field());
                self.dirty |= topic::VIEW;
                if on {
                    self.words_follow();
                }
            }
            Lyric::Allow => {
                self.set(|c| c.music.lyrics = true);
                self.words_follow();
            }
            Lyric::Go(i) => {
                let l = &mut self.st.lyrics;
                let Some(v) = l.verses.get(i) else { return };
                // A little into it, whatever the player makes of the number.
                let to = v.at + 0.02 + l.shift as f64 / 1000.0;
                (l.by_hand, l.at) = (false, None);
                self.cancel(Tick::Return);
                self.seek_to(to);
                self.words_now();
                self.show_verse(true);
            }
            Lyric::Shift(by) => {
                let l = &mut self.st.lyrics;
                l.shift = (l.shift + by).clamp(-SHIFT, SHIFT);
                // Sooner or later, the line is another one at once.
                l.at = None;
                let (song, shift) = (l.song.clone(), l.shift);
                if let (Some(song), Some(f)) = (song, self.finder()) {
                    let _ = f.jobs.send(Job::Shift(song, shift));
                }
                self.sing();
                self.dirty |= topic::MEDIA;
            }
            Lyric::Tune => {
                self.st.lyrics.tuning ^= true;
                self.dirty |= topic::VIEW;
            }
            Lyric::Again => {
                self.st.lyrics.stage = Stage::Before;
                self.later(Tick::Words, 0);
                self.dirty |= topic::MEDIA;
            }
        }
    }
    /// Keys while the panel shows the words and none of its controls has the keyboard. `false`: it is for somebody else.
    pub fn words_key(&mut self, k: VIRTUAL_KEY) -> bool {
        if !self.words_in_panel() || self.shown.menu.is_some() || self.focus.is_some() {
            return false;
        }
        let by = match k {
            VK_UP => -90.0,
            VK_DOWN => 90.0,
            VK_PRIOR => -320.0,
            VK_NEXT => 320.0,
            VK_HOME => -1e6,
            VK_END => 1e6,
            VK_SPACE => {
                self.act(Act::Media(media::Cmd::Toggle), self.keyboard());
                return true;
            }
            _ => return false,
        };
        for n in 0..self.screens.len() {
            for slot in [Slot::Sheet, Slot::Pop, Slot::Bar(Island::Music)] {
                if self.screens[n].surface(slot).is_some_and(|s| s.what == What::Player) {
                    let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll(cx, &What::Player, by));
                }
            }
        }
        self.words_by_hand();
        true
    }
}

impl State {
    /// What plays is more likely a video than a song, as far as anybody can tell.
    fn video(&self) -> bool {
        let Some(t) = &self.track else { return false };
        match self.sites.get(&(t.app.clone(), t.title.clone())) {
            Some(s) if ["YouTube Music", "SoundCloud", "Deezer", "Bandcamp"].contains(s) => false,
            Some(_) => true,
            None => self.film() || ask::browser(&t.app) && self.cover.is_none(),
        }
    }
    /// The bar has a place for the line that is sung, whether somebody sings or not, so nothing beside it ever moves.
    pub fn sings_in_bar(&self) -> bool {
        self.cfg.music.lyrics && self.cfg.music.lyrics_bar
    }
    /// The bar says the words at the moment.
    pub fn sings(&self, ctx: Ctx) -> bool {
        self.sings_in_bar() && self.track.as_ref().is_some_and(|t| t.playing) && ctx.width(Island::Music) != Width::Compact
    }
}

#[cfg(test)]
mod bar;
#[cfg(test)]
mod film;
#[cfg(test)]
mod tests;
