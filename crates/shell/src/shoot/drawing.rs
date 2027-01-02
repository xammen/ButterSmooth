// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Somebody draws on a picture. What the hand does and what comes of it is in `smooth_core::sketch`. Here it hears of the pointer and the
//! keys, what is new goes to the screen, and the words get their letters.
use super::*;
use crate::state::Field;
use smooth_compose::curtain::Writes;
use smooth_compose::{Align, Gfx, Mosaic, Rich, Source, Voice};
use smooth_core::capture::Squares;
use smooth_core::edit::TextBox;
use smooth_core::sketch::{fits, Desk, Did, Hint, Look, Pen, Stamp, LINE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Somebody draws on a picture.
pub struct Drawn {
    pub of: Taken,
    pub under: Arc<Pixels>,
    pub desk: Desk,
    /// Where all of the picture lies on its screen, and how large a pixel of it is there.
    pub view: Rect,
    pub zoom: f32,
    /// The lines of text on it, for the highlighter.
    pub lines: Vec<Rect>,
    /// They are known by now, and count from the next stroke on: what is under the hand stays as it is seen.
    pub read: Option<Vec<Rect>>,
    pub since: Instant,
    /// When the last picture of it was made, and whether it was on its way to something else then.
    painted: Instant,
    moved: bool,
    /// The hand goes over the words that are being written.
    marks: bool,
    seen: Seen,
    /// What was left of it when it was painted last.
    kept: Area,
    /// Since when the screen does not show what is on it, because something could not be painted.
    behind: Option<Instant>,
}
/// So long it is tried again.
const PATIENCE: Duration = Duration::from_secs(2);
/// For a test: there are no letters to be had.
#[cfg(test)]
pub static MUTE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// For whoever measures, in milliseconds: how old the first place was that went into each picture, how long the picture took, and how much
/// of that it was painted here and then handed over.
#[cfg(test)]
pub static PACE: std::sync::Mutex<Vec<(f32, f32, f32, f32)>> = std::sync::Mutex::new(vec![]);
#[cfg(test)]
static LAST: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((0.0, 0.0));

/// What the compositor was told last, so that it hears only of what is new.
#[derive(Default, PartialEq)]
struct Seen {
    /// What is bright, and what is to be left of it if somebody chooses that now.
    hole: Option<Rect>,
    left: Option<Rect>,
    frame: Option<Rect>,
    points: Vec<((f32, f32), bool)>,
    writes: bool,
}
/// The words as they were set last.
pub struct Set {
    text: String,
    caret: usize,
    marks: (usize, usize),
    open: Option<(usize, usize)>,
    look: Look,
    rich: Rich,
}

impl Drawn {
    pub fn new(of: Taken, under: Arc<Pixels>, view: Rect, zoom: f32) -> Drawn {
        let all = of.aside.clone().unwrap_or_else(|| of.edits.clone());
        let desk = Desk::new(&under.bgra, (under.w as i32, under.h as i32), of.k / zoom, Look::default(), all);
        let (now, kept) = (Instant::now(), desk.crop());
        Drawn { of, under, desk, view, zoom, lines: vec![], read: None, since: now, painted: now, moved: false, marks: false, seen: Seen::default(), kept, behind: None }
    }
    pub fn size(&self) -> (i32, i32) {
        (self.under.w as i32, self.under.h as i32)
    }
    pub fn on_screen(&self, r: Rect) -> Rect {
        let (x, y) = self.there((r.x, r.y));
        rect(x, y, r.w * self.zoom, r.h * self.zoom)
    }
    fn there(&self, p: (f32, f32)) -> (f32, f32) {
        (self.view.x + p.0 * self.zoom, self.view.y + p.1 * self.zoom)
    }
    pub fn crop(&self) -> Area {
        self.desk.crop()
    }
    /// All that is left of it, with what was drawn. It is made anew, so nothing is in it that only the screen has shown.
    pub fn picture(&self) -> Arc<Pixels> {
        left_of(Pixels { w: self.under.w, h: self.under.h, bgra: self.desk.kept(&self.under.bgra) }, self.desk.history.now.keep(self.size()))
    }
    /// The same as it was before anybody drew on it this time.
    pub fn before(&self) -> (Arc<Pixels>, Area) {
        let (s, keep) = (&self.of.edits.now, self.of.edits.now.keep(self.size()));
        let bgra = smooth_core::sketch::render(&self.under.bgra, self.size(), s, self.of.k / self.zoom);
        (left_of(Pixels { w: self.under.w, h: self.under.h, bgra }, keep), keep)
    }
    pub fn is_behind(&self) -> bool {
        self.behind.is_some()
    }
    fn ms(&self, t: Instant) -> f32 {
        t.saturating_duration_since(self.since).as_secs_f32() * 1000.0
    }
}
fn left_of(p: Pixels, keep: Area) -> Arc<Pixels> {
    Arc::new(if keep == Area::new(0, 0, p.w as i32, p.h as i32) { p } else { cut(&p, keep) })
}

/// The edge that makes letters of this colour readable wherever they lie.
fn rim(ink: usize) -> Color {
    // Yellow and white are light themselves.
    if matches!(ink, 1 | 3) {
        Color { r: 0.07, g: 0.07, b: 0.08, a: 0.6 }
    } else {
        Color::WHITE
    }
}
fn set(gfx: &Gfx, text: &str, em: f32, wide: f32) -> Option<Rich> {
    gfx.shared.rich(text, Voice { size: em, weight: 600, line: (em * LINE).round(), align: Align::Left, mono: false }, &[], wide).ok()
}
/// The letters as they are laid on the picture, on the screen and in what is kept alike.
fn letters(gfx: &Gfx, text: &str, em: f32, wide: f32, ink: usize) -> (Stamp, (f32, f32)) {
    #[cfg(test)]
    if MUTE.load(Relaxed) {
        return Default::default();
    }
    let Some(r) = set(gfx, text, em, wide) else { return Default::default() };
    if !fits((r.w, r.h)) {
        return (Stamp::default(), (r.w, r.h));
    }
    let edge = (em * 0.075).clamp(1.25, 6.0);
    // Some letters reach out of their line, above all with something on top of them.
    let pad = (em * 0.3 + edge).ceil();
    let (w, h) = ((r.w + 2.0 * pad).ceil(), (r.h + 2.0 * pad).ceil());
    let px = gfx.offscreen(w as u32, h as u32, 1.0, |p| p.rich(&r, (pad, pad), &[INKS[ink.min(INKS.len() - 1)]], None));
    (px.map_or_else(|_| Stamp::default(), |px| Stamp::of(&px, (w as i32, h as i32), pad as i32, rim(ink), edge)), (r.w.max(1.0), r.h))
}

/// What somebody draws on, for the graphics card. It gets the squares of the covers by themselves.
struct Shown<'a>(&'a mut Desk);
impl Source for Shown<'_> {
    fn parts(&self) -> &[u8] {
        self.0.parts()
    }
    fn whole(&mut self) -> &[u8] {
        self.0.pixels()
    }
}
impl App {
    /// The hand makes a stroke, and every place it is at counts.
    pub fn strokes(&self) -> bool {
        self.work.drawn.as_ref().is_some_and(|d| d.desk.wants_all())
    }
    /// Somebody writes on the picture.
    pub fn writes(&self) -> bool {
        self.work.drawn.as_ref().is_some_and(|d| d.desk.writing().is_some())
    }
    /// Which pixel of the picture lies there. It may be beyond its edges.
    fn pixel_at(&self, at: (i32, i32)) -> Option<(f32, f32)> {
        let d = self.work.drawn.as_ref()?;
        let (x, y) = self.work.sheets.iter().find(|s| s.m.id == d.of.screen && s.leaves.is_none())?.point(at);
        Some(((x as f32 - d.view.x) / d.zoom, (y as f32 - d.view.y) / d.zoom))
    }
    pub(super) fn draw_from(&mut self, at: (i32, i32)) {
        let Some(p) = self.pixel_at(at).filter(|_| !self.work.opening) else { return };
        if self.writes() {
            let d = self.work.drawn.as_mut().unwrap();
            if d.desk.hint(p) == Hint::Text {
                d.marks = true;
                return self.caret_at(p, win::held(VK_SHIFT));
            }
            // A click beside them only ends the words.
            self.lift_pen();
            self.work.drawn.as_mut().unwrap().desk.deselect();
            return self.show_drawn();
        }
        let d = self.work.drawn.as_mut().unwrap();
        d.desk.press(p, d.ms(Instant::now()), win::held(VK_SHIFT));
        // What was still becoming straight is there for good by now, along the lines it began with.
        if let Some(l) = d.read.take() {
            d.lines = l;
        }
        win::steps(d.desk.wants_all());
        self.show_drawn();
    }
    pub(super) fn draw_to(&mut self, at: (i32, i32)) {
        let steps = win::steps_so_far();
        let Some(p) = self.pixel_at(at).filter(|_| !self.work.opening) else { return win::cursor(win::Cursor::Arrow) };
        if self.work.drawn.as_ref().unwrap().marks {
            return self.caret_at(p, true);
        }
        let way: Vec<_> = steps.into_iter().filter_map(|(x, y, t)| Some((self.pixel_at((x, y))?, t))).collect();
        #[cfg(test)]
        let (begun, first) = (Instant::now(), way.first().map(|w| w.1));
        let (gfx, even) = (self.gfx.clone(), win::held(VK_SHIFT));
        let d = self.work.drawn.as_mut().unwrap();
        if !d.desk.held() {
            return win::cursor(match d.desk.hint(p) {
                Hint::Arrow => win::Cursor::Arrow,
                Hint::Cross => win::Cursor::Cross,
                Hint::Move => win::Cursor::Move,
                Hint::Take => win::Cursor::Hand,
                Hint::Text => win::Cursor::Text,
                Hint::Pull(_, 0) => win::Cursor::Side,
                Hint::Pull(0, _) => win::Cursor::Tall,
                Hint::Pull(x, y) if x == y => win::Cursor::Fall,
                Hint::Pull(..) => win::Cursor::Rise,
            });
        }
        let set = |t: &str, em, wide, ink| letters(&gfx, t, em, wide, ink);
        for (p, t) in way {
            d.desk.go(p, d.ms(t), even, &set);
        }
        d.desk.go(p, d.ms(Instant::now()), even, &set);
        self.show_drawn();
        #[cfg(test)]
        {
            let last = *LAST.lock().unwrap();
            PACE.lock().unwrap().push((first.unwrap_or(begun).elapsed().as_secs_f32() * 1000.0, begun.elapsed().as_secs_f32() * 1000.0, last.0, last.1));
        }
    }
    pub(super) fn drawn(&mut self, at: (i32, i32)) {
        self.draw_to(at);
        win::steps(false);
        let Some(p) = self.pixel_at(at) else { return };
        let gfx = self.gfx.clone();
        let d = self.work.drawn.as_mut().unwrap();
        if std::mem::take(&mut d.marks) || !d.desk.held() {
            return;
        }
        let did = d.desk.release(p, d.ms(Instant::now()), win::held(VK_SHIFT), &|t, em, wide, ink| letters(&gfx, t, em, wide, ink));
        if let Did::Write(t) = did {
            return self.begin_words(t, p);
        }
        self.show_drawn();
    }
    /// The mouse has been taken away from us. Whatever it held down is let go of; what goes on by itself does so.
    pub(super) fn hand_lost(&mut self) {
        if let Some(d) = &mut self.work.drawn {
            d.marks = false;
            if d.desk.held() {
                self.lift_pen();
            }
        }
    }
    /// Nothing is left in the hand: what can be seen on the picture is on it.
    pub(super) fn lift_pen(&mut self) {
        win::steps(false);
        self.set_words();
        if let Some(d) = self.work.drawn.as_mut().filter(|d| d.desk.busy()) {
            d.desk.finish();
            self.show_drawn();
        }
    }
    /// The next picture of what goes on by itself, or of what could not be shown before.
    pub fn show_moving(&mut self) {
        let Some(d) = &self.work.drawn else { return };
        if d.behind.is_none() {
            if d.desk.moves() {
                self.show_drawn();
            }
            return;
        }
        if self.gfx.recover() {
            return self.begin_on_new_device();
        }
        self.set_words();
        self.show_drawn();
        if self.work.drawn.as_ref().and_then(|d| d.behind).is_some_and(|t| t.elapsed() > PATIENCE) {
            self.give_up_shots();
        }
    }
    /// The screen shows what is on the picture, if need be after one more try. Nothing is kept or copied before that: somebody may still see
    /// a cover that is not on the picture any more.
    pub(super) fn is_shown(&mut self) -> bool {
        let behind = |a: &App| a.work.drawn.as_ref().is_some_and(|d| d.is_behind());
        if behind(self) {
            self.show_drawn();
        }
        !behind(self)
    }
    /// Another pen, colour or size, for the next thing and for what is selected.
    pub(super) fn draw_with(&mut self, look: Look) {
        (self.st.shoot.pen, self.st.shoot.ink, self.st.shoot.size) = (look.pen, look.ink, look.size);
        let gfx = self.gfx.clone();
        let Some(d) = &mut self.work.drawn else { return };
        if look.pen != d.desk.look.pen {
            d.desk.take_up(look.pen);
        }
        d.desk.change(look, &|t, em, wide, ink| letters(&gfx, t, em, wide, ink));
        self.set_words();
        self.show_drawn();
    }
    pub(super) fn redo_mark(&mut self, f: impl FnOnce(&mut Desk)) {
        win::steps(false);
        if let Some(d) = &mut self.work.drawn {
            f(&mut d.desk);
            self.show_drawn();
        }
    }
    /// Escape: one step back. False if there is nothing left but to leave.
    pub fn step_out(&mut self) -> bool {
        if self.writes() {
            self.lift_pen();
            return true;
        }
        win::steps(false);
        let left = self.work.drawn.as_mut().is_some_and(|d| d.desk.leave());
        if left {
            self.show_drawn();
        }
        left
    }

    /// Whatever is new goes to the screen, and nothing else.
    pub(super) fn show_drawn(&mut self) {
        let (m, now) = (self.motion, Instant::now());
        let gfx = self.gfx.clone();
        let Some(d) = &mut self.work.drawn else { return };
        if d.desk.lacks() {
            d.desk.mend(&|t, em, wide, ink| letters(&gfx, t, em, wide, ink));
        }
        // After a rest the first step is as long as any other.
        let dt = (now.saturating_duration_since(d.painted).as_secs_f32() * 1000.0).min(if d.moved { 40.0 } else { 8.0 });
        d.painted = now;
        #[cfg(test)]
        let begun = Instant::now();
        let news = d.desk.paint(&d.under.bgra, dt, &d.lines, m.reduced);
        #[cfg(test)]
        let painting = begun.elapsed();
        d.moved = d.desk.moves();
        if !news.is_empty() || d.crop() != d.kept {
            d.kept = d.crop();
            // It is another picture now, whatever was done to it.
            self.drop_text();
        }
        let Some(d) = &mut self.work.drawn else { return };
        let writes = d.desk.writing().is_some();
        let Some(s) = self.work.sheets.iter_mut().find(|s| s.m.id == d.of.screen && s.leaves.is_none()) else {
            d.behind.get_or_insert(now);
            return self.ask_beat();
        };
        let size = (d.under.w, d.under.h);
        fn ends(a: &Area) -> (i32, i32, i32, i32) {
            (a.x, a.y, a.right(), a.bottom())
        }
        let parts: Vec<_> = news.parts.iter().map(ends).collect();
        fn mosaic(c: &Squares) -> Mosaic<'_> {
            let t = &c.tile;
            Mosaic { bgra: &t.bgra, across: t.nx, at: (t.x0, t.y0), cell: t.cell, parts: c.parts.iter().map(ends).collect() }
        }
        let squares: Vec<_> = news.covers.iter().map(|c| mosaic(c)).collect();
        let painted = s.curtain.redo(&mut Shown(&mut d.desk), size, &squares, &parts).is_ok() && !d.desk.lacks();
        #[cfg(test)]
        {
            *LAST.lock().unwrap() = (painting.as_secs_f32() * 1000.0, (begun.elapsed() - painting).as_secs_f32() * 1000.0);
        }
        let mut done = true;
        if !self.work.opening {
            let left = d.on_screen(d.crop().rect());
            let crops = d.desk.look.pen == Pen::Crop;
            let held = d.desk.handles().unwrap_or_default();
            let to = Seen {
                hole: Some(if crops { d.view } else { left }),
                left: crops.then_some(left),
                frame: held.frame.map(|r| d.on_screen(r)),
                points: held.points.into_iter().map(|(p, round)| (d.there(p), round)).collect(),
                writes,
            };
            if to.hole != d.seen.hole || to.left.is_some() != d.seen.left.is_some() {
                done &= s.curtain.show(to.hole.map(|r| (r, if crops { Frame::Bare } else { Frame::Area })), true, &m).is_ok();
            }
            if to.left != d.seen.left {
                done &= s.curtain.crop(to.left.map(|r| (d.view, r)), &m).is_ok();
            }
            if (&to.frame, &to.points) != (&d.seen.frame, &d.seen.points) {
                let there = to.frame.is_some() || !to.points.is_empty();
                done &= s.curtain.held(there.then_some((to.frame, &to.points[..]))).is_ok();
            }
            if d.seen.writes && !writes {
                done &= s.curtain.writes(None).is_ok();
            }
            // What did not work is told once more the next time.
            if done {
                d.seen = to;
            } else {
                d.seen.writes |= writes;
            }
        }
        let hole = d.seen.hole.filter(|_| !self.work.opening);
        if painted && done {
            d.behind = None;
        } else {
            d.behind.get_or_insert(now);
        }
        let look = d.desk.look;
        let paints = d.desk.selected().map_or(look.pen, |t| t.look.pen).is_ink();
        let new = (look.pen, look.ink, look.size, d.desk.history.has_past() || d.desk.busy() && !d.desk.held(), d.desk.history.has_next() && !writes, d.desk.selected().is_some() && !writes, paints);
        let goes_on = d.moved || d.behind.is_some();
        let t = &mut self.st.shoot;
        if new != (t.pen, t.ink, t.size, t.undo, t.redo, t.held, t.paints) {
            (t.pen, t.ink, t.size, t.undo, t.redo, t.held, t.paints) = new;
            self.dirty |= topic::VIEW;
        }
        if !writes && self.work.set.take().is_some() {
            // Nobody else has to know what was written there.
            if self.st.field == Some(Field::Caption) {
                self.set_field(None);
            }
            self.st.drafts.remove(&Field::Caption);
        }
        if let Some(r) = hole {
            self.picture_lies(r);
        }
        if goes_on {
            self.ask_beat();
        }
    }

    // Words.

    pub fn caption(&self) -> u64 {
        self.work.caption
    }
    fn begin_words(&mut self, text: String, at: (f32, f32)) {
        self.work.caption += 1;
        let there = !text.is_empty();
        self.set_field(None);
        self.st.drafts.insert(Field::Caption, TextBox::tall(&text));
        self.set_field(Some(Field::Caption));
        self.work.set = None;
        self.set_words();
        if there {
            self.caret_at(at, false);
        }
        crate::uia::announce(self, tr("Write on the picture. Escape ends the text."));
    }
    fn caret_at(&mut self, p: (f32, f32), select: bool) {
        let Some(at) = self.work.drawn.as_ref().and_then(|d| d.desk.sheet()) else { return };
        let Some(s) = &self.work.set else { return };
        let to = crate::chat::letters(&s.text, s.rich.at(p.0 - at.x, p.1 - at.y));
        if let Some(t) = self.st.drafts.get_mut(&Field::Caption).filter(|t| !t.composing()) {
            t.place(to, select);
        }
        self.set_words();
    }
    /// After every turn: the words on the picture are those in the field, with the caret where it is there.
    pub fn set_words(&mut self) {
        if !self.writes() {
            return;
        }
        let gfx = self.gfx.clone();
        let d = self.work.drawn.as_mut().unwrap();
        let t = self.st.drafts.entry(Field::Caption).or_insert_with(|| TextBox::tall(""));
        let (text, caret, marks, open) = (t.display_text(), t.display_caret(), t.selection(), t.preedit_range());
        let was = self.work.set.as_ref();
        if was.is_some_and(|s| s.text == text && (s.caret, s.marks, s.open, s.look) == (caret, marks, open, d.desk.look)) {
            return;
        }
        if was.is_none_or(|s| s.text != text) && !d.desk.write(&text, &|t, em, wide, ink| letters(&gfx, t, em, wide, ink)) {
            // Far more than there is room for, like a whole log that was pasted.
            *t = TextBox::tall(was.map_or("", |s| &s.text));
            return;
        }
        let w = d.desk.writing().unwrap();
        let Some(rich) = set(&gfx, &text, w.em, w.wide) else { return self.show_drawn() };
        self.work.set = Some(Set { text, caret, marks, open, look: d.desk.look, rich });
        self.show_drawn();
        self.show_caret();
    }
    fn show_caret(&mut self) {
        let (Some(d), Some(w)) = (&self.work.drawn, &self.work.set) else { return };
        let (Some(at), Some(s)) = (d.desk.sheet(), self.work.sheets.iter().find(|s| s.m.id == d.of.screen && s.leaves.is_none())) else { return };
        let (at, on) = ((at.x.round(), at.y.round()), |n: usize| crate::chat::units(&w.text, n));
        let place = |r: Rect| d.on_screen(r.offset(at.0, at.1));
        let all = |r: (usize, usize)| w.rich.rects(on(r.0)..on(r.1)).into_iter().map(place).collect::<Vec<_>>();
        let (x, y, h) = w.rich.caret(on(w.caret));
        let k = d.of.k;
        let r = place(rect(x, y, 0.0, h));
        let caret = rect(r.x - k, r.y + 2.0 * k, (2.0 * k).round(), r.h - 4.0 * k);
        let marks = if w.open.is_none() && w.marks.0 != w.marks.1 { all(w.marks) } else { vec![] };
        let lines: Vec<Rect> = w.open.map_or(vec![], all).into_iter().map(|r| rect(r.x, r.bottom() - 2.0 * k, r.w, 1.5 * k)).collect();
        let _ = s.curtain.writes(Some(Writes { caret, ink: INKS[w.look.ink.min(INKS.len() - 1)], rim: rim(w.look.ink), marks: &marks, lines: &lines }));
        // What an input method shows belongs beside it.
        let (corner, home) = ((s.m.x, s.m.y), d.of.home);
        if let Some(b) = self.screen(home) {
            let on = |v: f32, a: i32, b: i32, c: i32| v as i32 + a - b - c;
            win::caret(b.input, on(caret.x, corner.0, b.m.x, b.input_bounds.0), on(caret.y, corner.1, b.m.y, b.input_bounds.1), caret.h as i32);
        }
    }
    /// A key while somebody writes on the picture. What only makes a letter comes by itself.
    pub fn caption_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        // Many letters need the right Alt key, and that is Ctrl and Alt.
        let ctrl = ctrl && !win::held(VK_MENU);
        // It may have been left for a colour in the bar.
        self.set_field(Some(Field::Caption));
        match k {
            VK_ESCAPE => {
                self.step_out();
                return;
            }
            VK_RETURN => {
                if let Some(t) = self.st.drafts.get_mut(&Field::Caption) {
                    t.insert("\n");
                }
            }
            VK_UP | VK_DOWN => self.caret_by(k, shift),
            VK_HOME | VK_END if !ctrl => self.caret_by(k, shift),
            _ => _ = self.edit_key(Field::Caption, k, ctrl, shift),
        }
        self.set_words();
    }
    fn caret_by(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let (Some(s), Some(t)) = (&self.work.set, self.st.drafts.get_mut(&Field::Caption)) else { return };
        let to = crate::chat::moved(&t.text, &s.rich, t.caret, k);
        t.place(to, shift);
    }
}
