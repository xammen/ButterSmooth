// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What somebody has chosen to stand over Start: their own pictures and films, cut to the shape of the band by hand. How the
//! cut is worked out is here, which part of a film goes round, what makes the words on it readable, and what is kept of all that.
use crate::color::Color;
use crate::cover::{BESIDE, READ};
use crate::theme::over;
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The band, in units of the interface.
pub const W: f32 = 720.0;
pub const H: f32 = 232.0;
/// Where the picture begins to end in the ground of the panel, and where it has ended. Below all of the words.
pub const END: (f32, f32) = (0.47, 1.0);

/// The words and the buttons on it: where they are, what the first of them needs, and what those beside it need.
pub const WORDS: [(Rect, f32, f32); 3] = [(rect(18.0, 8.0, 250.0, 70.0), READ, BESIDE), (rect(18.0, 76.0, 370.0, 28.0), READ, BESIDE), (rect(592.0, 8.0, 116.0, 46.0), BESIDE, BESIDE)];
/// How strong the quieter words are.
pub const QUIET: f32 = 0.82;

// The cut.

/// So much closer than what just fills the band, at most.
pub const CLOSEST: f32 = 6.0;
/// Which part of a picture is shown: its middle, as parts of the picture, and how much closer than what just fills the band.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cut {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}
impl Default for Cut {
    fn default() -> Self {
        Cut { x: 0.5, y: 0.5, zoom: 1.0 }
    }
}
impl Cut {
    /// How much of the picture is seen, as parts of its width and its height. `size`: that of the picture, in any unit.
    fn part(&self, size: (f32, f32)) -> (f32, f32) {
        let (shape, want) = (size.0 / size.1.max(1e-3), W / H);
        let (w, h) = if shape > want { (want / shape, 1.0) } else { (1.0, shape / want) };
        (w / self.zoom, h / self.zoom)
    }
    /// Left, top, width and height, as parts of the picture.
    pub fn rect(&self, size: (f32, f32)) -> Rect {
        let (w, h) = self.part(size);
        rect(self.x - w / 2.0, self.y - h / 2.0, w, h)
    }
    /// The nearest one that leaves no edge free. Numbers that are none become the middle.
    pub fn kept(self, size: (f32, f32)) -> Cut {
        let sane = |v: f32, or: f32| if v.is_finite() { v } else { or };
        let c = Cut { zoom: sane(self.zoom, 1.0).clamp(1.0, CLOSEST), ..self };
        let (w, h) = c.part(size);
        let within = |v: f32, part: f32| sane(v, 0.5).clamp((part / 2.0).min(0.5), (1.0 - part / 2.0).max(0.5));
        Cut { x: within(c.x, w), y: within(c.y, h), ..c }
    }
    /// Moved by a hand, in parts of the band. What was under it stays under it.
    pub fn moved(self, size: (f32, f32), by: (f32, f32)) -> Cut {
        let (w, h) = self.part(size);
        Cut { x: self.x - by.0 * w, y: self.y - by.1 * h, ..self }
    }
    /// Closer or further away. The point `at` of the band, from 0 to 1, stays where it is.
    pub fn closer(self, size: (f32, f32), zoom: f32, at: (f32, f32)) -> Cut {
        let (was, c) = (self.part(size), Cut { zoom, ..self });
        let now = c.part(size);
        Cut { x: self.x + (at.0 - 0.5) * (was.0 - now.0), y: self.y + (at.1 - 0.5) * (was.1 - now.1), zoom }
    }
    /// As it is shown while a hand pulls further than there is anything: it gives way, less and less.
    pub fn stretched(self, size: (f32, f32)) -> Cut {
        let give = |over: f32| over / (1.0 + 3.0 * over.abs());
        // Further away than all of it, and closer than the closest.
        let end = self.zoom.clamp(1.0, CLOSEST);
        let zoom = end * (1.0 + give(self.zoom / end - 1.0) * 0.6);
        let c = Cut { zoom, ..self };
        let (w, h) = c.part(size);
        let k = Cut { zoom, ..self }.kept(size);
        let axis = |v: f32, kept: f32, part: f32| kept + give((v - kept) / part) * part * 0.7;
        Cut { x: axis(self.x, k.x, w), y: axis(self.y, k.y, h), zoom }
    }
    /// Pixels of the picture, whole ones inside of it.
    pub fn pixels(&self, w: u32, h: u32) -> (u32, u32, u32, u32) {
        let r = self.kept((w as f32, h as f32)).rect((w as f32, h as f32));
        let (cw, ch) = (((r.w * w as f32).round() as u32).clamp(1, w), ((r.h * h as f32).round() as u32).clamp(1, h));
        ((((r.x * w as f32).round()).max(0.0) as u32).min(w - cw), (((r.y * h as f32).round()).max(0.0) as u32).min(h - ch), cw, ch)
    }
}

// The part of a film that goes round.

pub const LONGEST: f32 = 30.0;
pub const SHORTEST: f32 = 1.0;
/// What is taken as long as nobody says anything else.
pub const FIRST: f32 = 10.0;
/// How often a second it shows another picture, at most.
pub const RATE: f32 = 30.0;
/// The end goes over into the beginning for so long, in seconds.
pub const FADE: f32 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub from: f32,
    pub to: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    From,
    To,
    /// All of it at once, as long as it is.
    Both,
}
impl Part {
    pub fn first(secs: f32) -> Part {
        Part { from: 0.0, to: secs.min(FIRST) }
    }
    pub fn secs(&self) -> f32 {
        self.to - self.from
    }
    /// One of its ends, or all of it, goes to `t`. The other one stays unless it would get too long: then it comes along.
    pub fn pulled(self, end: End, t: f32, secs: f32) -> Part {
        let least = SHORTEST.min(secs);
        match end {
            End::From => {
                let from = t.clamp(0.0, (self.to - least).max(0.0));
                Part { from, to: self.to.min(from + LONGEST) }
            }
            End::To => {
                let to = t.clamp((self.from + least).min(secs), secs);
                Part { from: self.from.max(to - LONGEST), to }
            }
            End::Both => {
                let from = t.clamp(0.0, (secs - self.secs()).max(0.0));
                Part { from, to: from + self.secs() }
            }
        }
    }
    pub fn kept(self, secs: f32) -> Part {
        if !(self.from.is_finite() && self.to.is_finite() && self.to > self.from) {
            return Part::first(secs);
        }
        let from = self.from.clamp(0.0, (secs - SHORTEST.min(secs)).max(0.0));
        Part { from, to: self.to.clamp((from + SHORTEST).min(secs), secs.min(from + LONGEST)) }
    }
}
/// Which pictures the loop is made of. It begins `fade` pictures into the part, and at its end these lie over it more and
/// more, so that the last one is followed by the first as any other by its next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub rate: f32,
    pub fade: usize,
    pub count: usize,
}
impl Round {
    /// `whole`: all of something that goes round by itself, as nearly every GIF does. Nothing is laid over it.
    pub fn new(part: Part, rate: f32, whole: bool) -> Round {
        let rate = if rate.is_finite() && rate >= 1.0 { rate.min(RATE) } else { RATE };
        let all = ((part.secs() * rate).round() as usize).max(1);
        let fade = if whole { 0 } else { ((FADE * rate).round() as usize).min(all / 4) };
        Round { rate, fade, count: all - fade }
    }
    /// The picture of the part that comes `i`-th, and one of the first to lie over it with how much of it.
    pub fn at(&self, i: usize) -> (usize, Option<(usize, f32)>) {
        let from = i + self.fade;
        let over = (i + self.fade).checked_sub(self.count).map(|j| {
            let t = (j as f32 + 1.0) / (self.fade as f32 + 1.0);
            (j, t * t * (3.0 - 2.0 * t))
        });
        (from, over)
    }
}
/// `b` over `a`, so much of it.
pub fn blend(a: &mut [u8], b: &[u8], much: f32) {
    let k = (much.clamp(0.0, 1.0) * 256.0) as u32;
    a.iter_mut().zip(b).for_each(|(x, y)| *x = ((*x as u32 * (256 - k) + *y as u32 * k + 128) >> 8) as u8);
}

// What can be read on it.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ink {
    #[default]
    Light,
    Dark,
}
impl Ink {
    pub fn color(self) -> Color {
        if self == Ink::Dark {
            Color { r: 0.07, g: 0.06, b: 0.05, a: 1.0 }
        } else {
            Color::WHITE
        }
    }
}
/// Something soft behind the words and behind the buttons: as much as it takes, each for itself. The rest of the picture
/// keeps its light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Veil {
    pub ink: Ink,
    pub tone: [f32; 3],
    pub words: f32,
    pub keys: f32,
}
/// The parts that are looked at one by one: a letter is seen against what is around it, not against one pixel.
const CELL: f32 = 12.0;
const COLS: usize = 60;
const ROWS: usize = 20;
/// The darkest and the lightest each part has ever been, in all the pictures that were looked at.
#[derive(Clone, Debug)]
pub struct Seen {
    cells: Vec<[[f32; 3]; 2]>,
    any: bool,
}
impl Default for Seen {
    fn default() -> Self {
        Seen { cells: vec![[[1.0; 3], [0.0; 3]]; COLS * ROWS], any: false }
    }
}
impl Seen {
    /// Look at a picture in the shape of the band, in BGRA.
    pub fn add(&mut self, px: &[u8], w: usize, h: usize) {
        if w == 0 || h == 0 {
            return;
        }
        let (mut sum, mut n) = (vec![[0.0f32; 3]; COLS * ROWS], vec![0.0f32; COLS * ROWS]);
        // Every pixel of a small picture, and enough of a large one.
        let step = (w / 480).max(1);
        for y in (0..h).step_by(step) {
            for x in (0..w).step_by(step) {
                let cell = ((y as f32 + 0.5) / h as f32 * H / CELL) as usize * COLS + (x * COLS / w);
                let p = &px[(y * w + x) * 4..][..3];
                (0..3).for_each(|c| sum[cell][c] += p[2 - c] as f32 / 255.0);
                n[cell] += 1.0;
            }
        }
        for ((c, s), n) in self.cells.iter_mut().zip(&sum).zip(&n).filter(|x| *x.1 > 0.0) {
            for i in 0..3 {
                let v = s[i] / n;
                (c[0][i], c[1][i]) = (c[0][i].min(v), c[1][i].max(v));
            }
        }
        self.any = true;
    }
    /// All colours that count for this place: those of its parts and of the ones around them, since a picture may go to and fro a little.
    fn under(&self, r: Rect) -> Vec<Color> {
        let span = |a: f32, b: f32, n: usize| ((a / CELL).floor() as usize).saturating_sub(1)..((b / CELL).ceil() as usize + 1).min(n);
        let color = |c: [f32; 3]| Color { r: c[0], g: c[1], b: c[2], a: 1.0 };
        let cells = span(r.y, r.bottom(), ROWS).flat_map(|y| span(r.x, r.right(), COLS).map(move |x| y * COLS + x));
        cells.map(|i| self.cells[i]).filter(|c| c[0][0] <= c[1][0]).flat_map(|c| c.map(color)).collect()
    }
    pub fn veil(&self) -> Veil {
        if !self.any {
            return Veil::default();
        }
        let under = WORDS.map(|(r, a, b)| (self.under(r), a, b));
        let words: Vec<Color> = under[..2].iter().flat_map(|u| u.0.iter().copied()).collect();
        let mean = |f: fn(&Color) -> f32| words.iter().map(f).sum::<f32>() / words.len().max(1) as f32;
        let mean = Color { r: mean(|c| c.r), g: mean(|c| c.g), b: mean(|c| c.b), a: 1.0 };
        let of = |ink: Ink| {
            // The colour that is there already, only much deeper, or much paler.
            let tone = mean.mix(if ink == Ink::Dark { Color::WHITE } else { Color::BLACK }, 0.86);
            let needs = |u: &(Vec<Color>, f32, f32)| (0..50).map(|i| i as f32 / 50.0).find(|a| u.0.iter().all(|c| reads(ink, c.mix(tone, *a), u.1, u.2))).unwrap_or(1.0);
            Veil { ink, tone: [tone.r, tone.g, tone.b], words: needs(&under[0]).max(needs(&under[1])), keys: needs(&under[2]) }
        };
        let (light, dark) = (of(Ink::Light), of(Ink::Dark));
        // Light words look better on nearly everything.
        if dark.words + 0.3 < light.words {
            dark
        } else {
            light
        }
    }
}
fn reads(ink: Ink, ground: Color, first: f32, beside: f32) -> bool {
    ink.color().contrast(ground) >= first && over(ink.color().alpha(QUIET), ground).contrast(ground) >= beside
}
impl Veil {
    pub fn is_none(&self) -> bool {
        self.words <= 0.0 && self.keys <= 0.0
    }
    fn tone(&self) -> Color {
        Color { r: self.tone[0], g: self.tone[1], b: self.tone[2], a: 1.0 }
    }
    /// How much of it there is at a point of the band.
    pub fn at(&self, x: f32, y: f32) -> f32 {
        // Whole where the words are, and then less by and by, further than anybody would look for an end.
        let far = |r: Rect, soft: (f32, f32)| {
            let d = ((r.x - x).max(x - r.right()).max(0.0) / soft.0).hypot((r.y - y).max(y - r.bottom()).max(0.0) / soft.1);
            let t = 1.0 - d.min(1.0);
            t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
        };
        let [a, b, k] = WORDS.map(|w| w.0);
        let left = far(a, (210.0, 120.0)).max(far(b, (190.0, 74.0)));
        1.0 - (1.0 - self.words * left) * (1.0 - self.keys * far(k, (150.0, 84.0)))
    }
    /// As a picture, premultiplied BGRA. It is so soft that a small one will do.
    pub fn picture(&self) -> (u32, u32, Vec<u8>) {
        let (w, h) = ((W / 2.0) as u32, (H / 2.0) as u32);
        let t = self.tone();
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let a = self.at((x as f32 + 0.5) * 2.0, (y as f32 + 0.5) * 2.0);
                // Without it something this soft is made of stripes.
                let n = if a > 0.004 { chance(x as i32, y as i32) } else { 0.0 };
                let of = |v: f32| (v * a * 255.0 + n) as u8;
                px.extend([of(t.b), of(t.g), of(t.r), of(1.0)]);
            }
        }
        (w, h, px)
    }
}
/// From 0 to 1, the same every time.
fn chance(x: i32, y: i32) -> f32 {
    let h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263)) as u32;
    let h = (h ^ h >> 13).wrapping_mul(1_274_126_177);
    (h ^ h >> 16) as f32 / u32::MAX as f32
}

// What is kept.

/// One picture or film. What Start shows is a small copy of its own, cut to the band; the file it came from is never touched.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub id: String,
    /// Another number with every cut, so that a file which may still be shown is never written over.
    pub turn: u32,
    /// What it is called: the name of the file it was.
    pub name: String,
    /// Where it came from.
    pub source: String,
    pub film: bool,
    pub cut: Cut,
    pub part: Part,
    pub veil: Veil,
}
impl Own {
    /// The picture, and the first one of a film.
    pub fn still(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}-{}.jpg", self.id, self.turn))
    }
    pub fn film(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}-{}.mp4", self.id, self.turn))
    }
    /// It is made of these letters only, so that no list can name a file somewhere else.
    pub fn sound(&self) -> bool {
        (4..=40).contains(&self.id.len()) && self.id.bytes().all(|b| b.is_ascii_alphanumeric())
    }
}
/// How many are kept at most.
pub const MOST: usize = 24;
pub fn sound(mut all: Vec<Own>) -> Vec<Own> {
    let mut seen = std::collections::HashSet::new();
    all.retain(|o| o.sound() && seen.insert(o.id.clone()));
    all.truncate(MOST);
    all
}
/// Which files in the folder belong to none of these any more.
pub fn stray(all: &[Own], dir: &Path, files: Vec<PathBuf>) -> Vec<PathBuf> {
    // The list was broken once and lies there as `.bad`: whatever it named looks as if it were nobody's, and there is no other copy.
    if dir.join("list.bad").exists() {
        return vec![];
    }
    let mine: std::collections::HashSet<PathBuf> = all.iter().flat_map(|o| [o.still(dir), o.film(dir)]).collect();
    let ours = |p: &PathBuf| p.extension().is_some_and(|e| e == "jpg" || e == "mp4") && p.file_name().is_some_and(|n| n.to_string_lossy().contains('-'));
    files.into_iter().filter(|f| ours(f) && !mine.contains(f)).collect()
}
/// Which of `n` it is on this day: another one than the day before, and each of them once before any comes again.
pub fn of_the_day(day: i64, n: usize) -> usize {
    if n < 3 {
        return day.rem_euclid(n.max(1) as i64) as usize;
    }
    let order = |round: i64| {
        let mut v: Vec<usize> = (0..n).collect();
        v.sort_by_key(|i| (chance(*i as i32 + 1, round as i32) * 1e6) as u32);
        v
    };
    let round = day.div_euclid(n as i64);
    let mut now = order(round);
    if now[0] == order(round - 1)[n - 1] {
        // This never touches the last one, so the next round can rely on it.
        now.swap(0, 1);
    }
    now[day.rem_euclid(n as i64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    const SHAPES: [(f32, f32); 5] = [(4000.0, 3000.0), (3000.0, 4000.0), (3840.0, 2160.0), (5000.0, 400.0), (720.0, 232.0)];
    #[test]
    fn a_cut_has_the_shape_of_the_band_and_leaves_no_edge_free() {
        for size in SHAPES {
            for cut in [Cut::default(), Cut { x: -3.0, y: 9.0, zoom: 0.2 }, Cut { x: 0.9, y: 0.1, zoom: 3.0 }, Cut { x: f32::NAN, y: 0.2, zoom: f32::INFINITY }, Cut { x: 0.0, y: 1.0, zoom: 99.0 }] {
                let c = cut.kept(size);
                let r = c.rect(size);
                assert!(r.x >= -1e-4 && r.y >= -1e-4 && r.right() <= 1.0001 && r.bottom() <= 1.0001, "{size:?} {cut:?} {r:?}");
                assert!((r.w * size.0 / (r.h * size.1) - W / H).abs() < 1e-2);
                assert!((1.0..=CLOSEST).contains(&c.zoom));
                assert_eq!(c.kept(size), c);
                let (x, y, w, h) = c.pixels(size.0 as u32, size.1 as u32);
                assert!(w > 0 && h > 0 && x + w <= size.0 as u32 && y + h <= size.1 as u32);
            }
        }
        assert_eq!(Cut::default().pixels(1, 1), (0, 0, 1, 1));
    }
    #[test]
    fn what_is_under_the_hand_stays_under_it() {
        for size in SHAPES {
            let c = Cut { x: 0.5, y: 0.5, zoom: 2.0 };
            // The point of the picture that is at this place of the band.
            let under = |c: Cut, at: (f32, f32)| {
                let r = c.rect(size);
                (r.x + at.0 * r.w, r.y + at.1 * r.h)
            };
            let m = c.moved(size, (0.2, -0.1));
            let (a, b) = (under(c, (0.3, 0.6)), under(m, (0.5, 0.5)));
            assert!((a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4);
            for at in [(0.0, 0.0), (0.8, 0.3), (0.5, 0.5)] {
                let (a, b) = (under(c, at), under(c.closer(size, 3.3, at), at));
                assert!((a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4, "{at:?}");
            }
        }
    }
    #[test]
    fn it_gives_way_beyond_the_edge_but_never_much() {
        let size = SHAPES[1];
        let inside = Cut { x: 0.5, y: 0.4, zoom: 1.0 };
        let same = inside.stretched(size);
        assert!((same.x - inside.x).abs() < 1e-5 && (same.y - inside.y).abs() < 1e-5 && same.zoom == 1.0);
        let mut last = 0.0;
        for by in [0.05, 0.2, 0.6, 2.0, 20.0] {
            let c = Cut { y: 0.0, ..inside }.kept(size).moved(size, (0.0, by));
            let r = c.stretched(size).rect(size);
            let free = -r.y / r.h;
            assert!(free > last && free < 0.24, "{by}: {free}");
            last = free;
        }
        let far = Cut { zoom: 0.1, ..inside }.stretched(size).zoom;
        assert!(far > 0.7 && far < 1.0, "{far}");
        assert!(Cut { zoom: 60.0, ..inside }.stretched(size).zoom < CLOSEST * 1.25);
    }
    #[test]
    fn the_part_of_a_film_stays_in_it_and_is_neither_long_nor_nothing() {
        assert_eq!(Part::first(4.0), Part { from: 0.0, to: 4.0 });
        assert_eq!(Part::first(400.0).to, FIRST);
        let p = Part::first(100.0);
        assert_eq!(p.pulled(End::To, 60.0, 100.0), Part { from: 30.0, to: 60.0 }, "the other end comes along");
        assert_eq!(p.pulled(End::From, 50.0, 100.0), Part { from: 9.0, to: 10.0 });
        assert_eq!(p.pulled(End::Both, 95.0, 100.0), Part { from: 90.0, to: 100.0 });
        for secs in [0.2, 0.9, 5.0, 31.0, 4000.0] {
            for t in [-5.0, 0.0, 0.5, 3.0, 1e5] {
                for e in [End::From, End::To, End::Both] {
                    let q = Part::first(secs).pulled(e, t, secs);
                    assert!(q.from >= 0.0 && q.to <= secs + 1e-3 && q.secs() >= SHORTEST.min(secs) - 1e-3 && q.secs() <= LONGEST + 1e-3, "{secs} {t} {e:?} {q:?}");
                }
            }
            for odd in [Part { from: f32::NAN, to: 1.0 }, Part { from: 9.0, to: 2.0 }, Part { from: -1.0, to: 1e9 }] {
                let q = odd.kept(secs);
                assert!(q.from >= 0.0 && q.to <= secs + 1e-3 && q.to > q.from, "{odd:?} {q:?}");
            }
        }
    }
    #[test]
    fn the_last_picture_is_followed_by_the_first() {
        let r = Round::new(Part { from: 2.0, to: 12.0 }, 60.0, false);
        assert_eq!((r.rate, r.fade, r.count), (30.0, 15, 285));
        assert_eq!(r.at(0), (15, None));
        assert_eq!(r.at(r.count - r.fade - 1).1, None);
        // From the first one of the end on, more and more of the beginning, and it ends where the loop begins.
        let over: Vec<_> = (r.count - r.fade..r.count).map(|i| r.at(i)).collect();
        assert!(over.windows(2).all(|w| w[1].1.unwrap().1 > w[0].1.unwrap().1 && w[1].1.unwrap().0 == w[0].1.unwrap().0 + 1));
        assert!(over[0].1.unwrap().1 < 0.05 && over.last().unwrap().1.unwrap().1 > 0.95);
        assert_eq!(over.last().unwrap().1.unwrap().0 + 1, r.at(0).0);
        assert_eq!(over.last().unwrap().0, 299, "all of the part is used");
        let gif = Round::new(Part { from: 0.0, to: 3.0 }, 20.0, true);
        assert_eq!((gif.fade, gif.count, gif.at(59)), (0, 60, (59, None)));
        assert!(Round::new(Part { from: 0.0, to: 0.0 }, f32::NAN, false).count >= 1);
        let mut a = [0, 100, 200, 255];
        blend(&mut a, &[255, 100, 0, 255], 0.5);
        assert_eq!(a, [128, 100, 100, 255]);
    }
    fn plain(c: [u8; 3]) -> Vec<u8> {
        [c[2], c[1], c[0], 255].repeat(144 * 46)
    }
    #[test]
    fn words_can_be_read_on_everything_that_was_seen_in_every_theme() {
        // Pictures of one colour, of two halves, and films that go from one to the other.
        let colours = [[0, 0, 0], [255, 255, 255], [128, 128, 128], [245, 196, 84], [20, 60, 220], [220, 20, 30], [130, 200, 240], [90, 140, 60]];
        let mut tried = 0;
        for a in colours {
            for b in colours {
                let mut half = plain(a);
                half.chunks_mut(4).enumerate().filter(|(i, _)| i / 7 % 2 == 0).for_each(|(_, p)| p[..3].copy_from_slice(&[b[2], b[1], b[0]]));
                for film in [vec![plain(a), plain(b)], vec![half]] {
                    let mut seen = Seen::default();
                    film.iter().for_each(|f| seen.add(f, 144, 46));
                    let v = seen.veil();
                    for (r, first, beside) in WORDS {
                        for c in seen.under(r) {
                            for (x, y) in [(r.x, r.y), (r.right(), r.bottom()), r.center_point()] {
                                // Where the words are nothing of the ground shines through yet, so the theme does not matter.
                                assert!(y / H < END.0);
                                let g = c.mix(v.tone(), v.at(x, y));
                                assert!(reads(v.ink, g, first - 0.15, beside - 0.15), "{a:?} {b:?} {v:?} {}", g.hex());
                                tried += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(tried > 10000);
        // A dark picture needs none, and what is far from the words stays as it is.
        let mut seen = Seen::default();
        seen.add(&plain([8, 10, 20]), 144, 46);
        assert!(seen.veil().is_none() && seen.veil().ink == Ink::Light);
        let mut seen = Seen::default();
        seen.add(&plain([255, 255, 255]), 144, 46);
        assert!(seen.veil().ink == Ink::Dark && seen.veil().is_none());
        assert_eq!(Veil { words: 1.0, keys: 1.0, ..Default::default() }.at(420.0, 215.0), 0.0);
        assert!(theme::ALL.len() > 1);
    }
    #[test]
    fn a_list_names_only_files_of_its_own() {
        let own = |id: &str| Own { id: id.into(), ..Default::default() };
        let all = sound(vec![own("abcd12"), own("abcd12"), own("../../x"), own(""), own("ef01")]);
        assert_eq!(all.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["abcd12", "ef01"]);
        let dir = Path::new("d");
        let files = ["d/abcd12-0.jpg", "d/abcd12-1.jpg", "d/ef01-0.mp4", "d/list.json", "d/notes.jpg"].map(|f| dir.join(&f[2..])).to_vec();
        assert_eq!(stray(&all, dir, files), [dir.join("abcd12-1.jpg")]);
    }
    #[test]
    fn a_broken_list_does_not_cost_anybody_their_pictures() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-stray-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("list.json"), "[{\"id\": \"abcd12").unwrap();
        let all: Vec<Own> = crate::store::load(&dir.join("list.json"));
        let left = stray(&all, &dir, vec![dir.join("abcd12-1.jpg")]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(all.is_empty() && left.is_empty(), "{left:?}");
    }
    #[test]
    fn every_day_another_one() {
        for n in 2..9 {
            let days: Vec<usize> = (-40..400).map(|d| of_the_day(d, n)).collect();
            assert!(days.windows(2).all(|w| w[0] != w[1]), "{n}");
            assert!((0..n).all(|i| days.contains(&i)));
        }
        assert_eq!((of_the_day(5, 1), of_the_day(5, 0)), (0, 0));
    }
}
