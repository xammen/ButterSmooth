//! What somebody draws on a picture: things that can be taken again, moved, recoloured and thrown away, and how all of it looks.
//!
//! The picture on the screen and the one that is kept are painted by the same few lines, `Board::paint`, in this order: the picture with
//! everything gone that is covered, the highlighter, and all else. Whatever lies over a cover is therefore mixed with the cover and never
//! with what was there: nothing here has a way to look at that.
use crate::capture::{beside, cover_some, reach, rests_of, Area, Cover, Squares, CROP, INKS};
use crate::color::Color;
use crate::{rect, Rect};
use smooth_shapes::fill::Mask;
use smooth_shapes::ink::{between, both, laid, straight, turned, Arrow, Form, Grip, Ink, Live, Piece, Point, Straight, Trace};
use std::collections::HashSet;
use std::sync::Arc;

/// What the hand has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pen {
    /// Only a hand, to take what is there.
    Take,
    #[default]
    Free,
    Marker,
    Arrow,
    Box,
    Ring,
    Text,
    Blur,
    Crop,
}
impl Pen {
    /// It has a colour and a thickness.
    pub fn is_ink(self) -> bool {
        !matches!(self, Pen::Blur | Pen::Crop)
    }
    /// How thick a line is, or how tall letters are, in units of the interface.
    pub fn thick(self, size: usize) -> f32 {
        let of: [f32; SIZES] = match self {
            Pen::Marker => [13.0, 20.0, 30.0],
            Pen::Text => [16.0, 23.0, 34.0],
            _ => [3.0, 4.5, 7.5],
        };
        of[size.min(SIZES - 1)]
    }
}
pub const SIZES: usize = 3;
/// The highlighter is lighter than a pen of the same colour, and yellow where that is white: white does not show on paper.
const GLOW: [[f32; 3]; 4] = [[255.0, 154.0, 138.0], [255.0, 216.0, 79.0], [134.0, 208.0, 250.0], [255.0, 216.0, 79.0]];

/// How something is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub pen: Pen,
    pub ink: usize,
    pub size: usize,
}
impl Look {
    fn thick(&self, k: f32) -> f32 {
        self.pen.thick(self.size) * k
    }
}

/// Letters as they are laid on the picture, with their edge. BGRA, and what is see-through has as little colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stamp {
    pub w: i32,
    pub h: i32,
    pub bgra: Vec<u8>,
    /// So much of it lies around the words on each side.
    pub pad: i32,
}
impl Stamp {
    /// `bgra`: the letters alone, with room for `pad` around them. They get an edge of `rim`, so wide, or they could not be read everywhere.
    pub fn of(bgra: &[u8], (w, h): (i32, i32), pad: i32, rim: Color, wide: f32) -> Stamp {
        let at = |x: i32, y: i32| bgra[((y * w + x) * 4 + 3) as usize];
        let n = wide.ceil() as i32;
        let round: Vec<(i32, i32, f32)> = (-n..=n).flat_map(|y| (-n..=n).map(move |x| (x, y, (wide + 0.5 - (x as f32).hypot(y as f32)).clamp(0.0, 1.0)))).filter(|r| r.2 > 0.0).collect();
        let mut edge = vec![0.0f32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let a = at(x, y);
                // What lies inside of a letter adds nothing to its edge.
                let inside = a == 255 && x > 0 && y > 0 && x + 1 < w && y + 1 < h && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].iter().all(|p| at(p.0, p.1) == 255);
                if a == 0 || inside {
                    if inside {
                        edge[(y * w + x) as usize] = 1.0;
                    }
                    continue;
                }
                let a = a as f32 / 255.0;
                for (dx, dy, m) in &round {
                    let (u, v) = (x + dx, y + dy);
                    if (0..w).contains(&u) && (0..h).contains(&v) {
                        let e = &mut edge[(v * w + u) as usize];
                        *e = e.max(m * a);
                    }
                }
            }
        }
        let ink = [rim.b, rim.g, rim.r, 1.0];
        let mut out = bgra.to_vec();
        for (p, e) in out.as_chunks_mut::<4>().0.iter_mut().zip(&edge) {
            let left = (1.0 - p[3] as f32 / 255.0) * e * rim.a * 255.0;
            p.iter_mut().zip(ink).for_each(|(c, i)| *c = (*c as f32 + i * left).round().min(255.0) as u8);
        }
        Stamp { w, h, bgra: out, pad }
    }
}
/// What is written, how tall its letters are and where a line ends at the latest, in pixels of the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub text: String,
    pub em: f32,
    pub wide: f32,
    pub stamp: Arc<Stamp>,
}
/// Whoever knows about typefaces sets the words: the text, how tall, how wide at most, and the colour. Back come the letters and how much
/// room they take.
pub type Letters<'a> = &'a dyn Fn(&str, f32, f32, usize) -> (Stamp, (f32, f32));

/// Words that take more room than this are not set at all. No picture is that large, and no graphics card paints them.
pub fn fits((w, h): (f32, f32)) -> bool {
    w <= 16_000.0 && h <= 16_000.0 && w * h <= 40e6
}

/// Something that lies on the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub id: u64,
    pub look: Look,
    pub form: Form,
    pub words: Option<Words>,
    shown: Vec<Piece>,
    /// Under the thin line of a box or a ring that is light itself.
    rim: Vec<Piece>,
}
const RIM_MORE: f32 = 1.3;
const RIM_DARK: f32 = 0.18;
impl Thing {
    fn new(id: u64, look: Look, form: Form, k: f32) -> Thing {
        let thick = look.thick(k);
        let pale = matches!(form, Form::Box(_) | Form::Ring(_)) && matches!(look.ink, 1 | 3);
        let rim = if pale { form.pieces(thick + RIM_MORE * k, k) } else { vec![] };
        Thing { id, look, shown: form.pieces(thick, k), rim, form, words: None }
    }
    fn with(&self, form: Form, k: f32) -> Thing {
        Thing { words: self.words.clone(), ..Thing::new(self.id, self.look, form, k) }
    }
    fn written(id: u64, look: Look, at: Point, words: Words, size: (f32, f32), k: f32) -> Thing {
        Thing { words: Some(words), ..Thing::new(id, look, Form::Words(rect(at.0, at.1, size.0, size.1)), k) }
    }
    /// Lower ones are taken last, as they lie below.
    fn rank(&self) -> u8 {
        match self.look.pen {
            Pen::Blur => 0,
            Pen::Marker => 1,
            _ => 2,
        }
    }
    /// It has words, and there were no letters to be had for them.
    fn lacks(&self) -> bool {
        self.words.as_ref().is_some_and(|w| w.stamp.w == 0 && !w.text.trim().is_empty())
    }
    /// How many bytes it takes, without its letters.
    fn room(&self) -> usize {
        let line = if let Form::Free(t) = &self.form { 2 * t.at.len() * size_of::<(Point, f32)>() } else { 0 };
        size_of::<Thing>() + line + self.shown.iter().chain(&self.rim).map(|p| size_of::<Piece>() + p.outline.len() * size_of::<Point>()).sum::<usize>()
    }
    fn covers(&self) -> Option<Area> {
        match &self.form {
            Form::Area(r) => Some(Area::around(*r)),
            _ => None,
        }
    }
    fn stamped(&self) -> Option<(Area, &Stamp)> {
        let (Form::Words(r), Some(w)) = (&self.form, &self.words) else { return None };
        let s = &w.stamp;
        Some((Area::new(r.x.round() as i32 - s.pad, r.y.round() as i32 - s.pad, s.w, s.h), s))
    }
    /// Where it can be seen.
    fn areas(&self) -> Vec<Area> {
        match self.stamped() {
            Some((a, _)) => vec![a],
            None => self.shown.iter().chain(&self.rim).map(|p| on(p.area)).collect(),
        }
    }
    fn touches(&self, p: Point, k: f32) -> bool {
        self.form.touches(p, self.look.thick(k), 7.0 * k, k)
    }
}
/// The pixels an outline touches.
fn on(r: Rect) -> Area {
    Area::around(r).grown(1)
}

/// All that lies on a picture, from the bottom up, and what is left of it.
#[derive(Clone, Debug, Default)]
pub struct Sketch {
    pub things: Vec<Arc<Thing>>,
    pub crop: Option<Area>,
}
impl PartialEq for Sketch {
    fn eq(&self, o: &Sketch) -> bool {
        // Most of them are the very same, and a long stroke has thousands of places.
        self.crop == o.crop && self.things.len() == o.things.len() && self.things.iter().zip(&o.things).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}
impl Sketch {
    pub fn is_empty(&self) -> bool {
        self.things.is_empty() && self.crop.is_none()
    }
    /// What is left of a picture of that size.
    pub fn keep(&self, (w, h): (i32, i32)) -> Area {
        let all = Area::new(0, 0, w, h);
        self.crop.map(|c| c.meet(all)).filter(|c| !c.is_empty()).unwrap_or(all)
    }
    pub fn covers(&self) -> Vec<Cover> {
        self.things.iter().filter_map(|t| t.covers().map(|at| Cover { at, seed: t.id })).collect()
    }
    /// Something of the picture has to be gone afterwards, and not only have something on it.
    pub fn hides(&self) -> bool {
        self.crop.is_some() || self.things.iter().any(|t| t.covers().is_some())
    }
    fn get(&self, id: u64) -> Option<&Arc<Thing>> {
        self.things.iter().find(|t| t.id == id)
    }
}
/// It as it is, as it was before each thing somebody did, and what they have taken back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub now: Sketch,
    past: Vec<Sketch>,
    next: Vec<Sketch>,
}
/// So many steps can be taken back, and fewer if they hold more than so many bytes that the picture as it is does without. The last one
/// always can.
const STEPS: usize = 200;
const ROOM: usize = 64 << 20;
impl History {
    fn commit(&mut self, s: Sketch) {
        if s != self.now {
            self.past.push(std::mem::replace(&mut self.now, s));
            self.next.clear();
            let over = self.past.len() - self.steps_kept();
            self.past.drain(..over);
        }
    }
    /// From the last one back. What several of them have is there only once.
    fn steps_kept(&self) -> usize {
        let (mut seen, mut sum) = (HashSet::new(), 0);
        let mut more = |s: &Sketch| {
            for t in &s.things {
                if seen.insert(Arc::as_ptr(t) as usize) {
                    sum += t.room();
                    sum += t.words.as_ref().filter(|w| seen.insert(Arc::as_ptr(&w.stamp) as usize)).map_or(0, |w| w.stamp.bgra.len());
                }
            }
            sum
        };
        let now = more(&self.now);
        self.past.iter().rev().take(STEPS).enumerate().take_while(|(n, s)| more(s) - now <= ROOM || *n == 0).count()
    }
    fn step(&mut self, back: bool) -> bool {
        let (from, to) = if back { (&mut self.past, &mut self.next) } else { (&mut self.next, &mut self.past) };
        let Some(s) = from.pop() else { return false };
        to.push(std::mem::replace(&mut self.now, s));
        true
    }
    pub fn has_past(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn has_next(&self) -> bool {
        !self.next.is_empty()
    }
}

/// How bright the picture is around each place. There the highlighter is a pen, or light itself. Only what is left of the picture counts:
/// what is cut off would shine into the rest.
struct Light {
    cell: i32,
    size: (i32, i32),
    sum: Vec<(f32, f32)>,
    mean: Vec<f32>,
}
impl Light {
    /// So many cells to each side go into the brightness of one.
    const AROUND: i32 = 2;
    /// No pixel further away than this makes a difference to `night`: that is between the middles of two cells, and each of them has looked
    /// at those around it.
    fn reach(&self) -> i32 {
        Light::AROUND * self.cell + self.cell + (self.cell + 1) / 2
    }
    fn new(size: (i32, i32), k: f32) -> Light {
        let cell = ((4.0 * k).round() as i32).max(3);
        let size = (size.0 / cell + 2, size.1 / cell + 2);
        let n = (size.0 * size.1) as usize;
        Light { cell, size, sum: vec![(0.0, 0.0); n], mean: vec![255.0; n] }
    }
    fn look(&mut self, bgra: &[u8], (w, h): (i32, i32), keep: Area, part: Area) {
        let part = part.meet(Area::new(0, 0, w, h));
        if part.is_empty() {
            return;
        }
        let (c, (gw, gh)) = (self.cell, self.size);
        let (l, t, r, b) = (part.x / c, part.y / c, (part.right() - 1) / c, (part.bottom() - 1) / c);
        for j in t..=b {
            for i in l..=r {
                let (mut sum, mut n) = (0u32, 0u32);
                for y in (((j * c).max(keep.y) + 1) / 2 * 2..((j + 1) * c).min(keep.bottom())).step_by(2) {
                    let off = y % 4 / 2;
                    for x in (((i * c).max(keep.x) - off + 1).div_euclid(2) * 2 + off..((i + 1) * c).min(keep.right())).step_by(2) {
                        let p = &bgra[((y * w + x) * 4) as usize..][..4];
                        if p[3] > 0 {
                            sum += p[2] as u32 * 77 + p[1] as u32 * 151 + p[0] as u32 * 28;
                            n += 1;
                        }
                    }
                }
                self.sum[(j * gw + i) as usize] = (sum as f32 / 256.0, n as f32);
            }
        }
        const N: i32 = Light::AROUND;
        for j in (t - N).max(0)..=(b + N).min(gh - 1) {
            for i in (l - N).max(0)..=(r + N).min(gw - 1) {
                let (mut s, mut n) = (0.0, 0.0);
                for v in (j - N).max(0)..=(j + N).min(gh - 1) {
                    for u in (i - N).max(0)..=(i + N).min(gw - 1) {
                        let c = self.sum[(v * gw + u) as usize];
                        (s, n) = (s + c.0, n + c.1);
                    }
                }
                self.mean[(j * gw + i) as usize] = if n > 0.0 { s / n } else { 255.0 };
            }
        }
    }
    /// How far the highlighter is light there, from 0 on paper to 1 in the dark.
    fn night(&self, x: i32, y: i32) -> f32 {
        let c = self.cell as f32;
        let (u, v) = ((x as f32 / c - 0.5).max(0.0), (y as f32 / c - 0.5).max(0.0));
        let (i, j) = (u as i32, v as i32);
        let (f, g) = (u - i as f32, v - j as f32);
        let at = |i: i32, j: i32| self.mean[(j.min(self.size.1 - 1) * self.size.0 + i.min(self.size.0 - 1)) as usize];
        let z = (at(i, j) * (1.0 - f) + at(i + 1, j) * f) * (1.0 - g) + (at(i, j + 1) * (1.0 - f) + at(i + 1, j + 1) * f) * g;
        let n = ((150.0 - z) / 55.0).clamp(0.0, 1.0);
        n * n * (3.0 - 2.0 * n)
    }
}

/// The picture with everything that is on it.
pub struct Board {
    size: (i32, i32),
    /// Pixels for a unit of the interface.
    k: f32,
    /// What is covered is gone from this one, and all else is painted on it.
    covered: Vec<u8>,
    covers: Vec<Cover>,
    /// What each of them looks like, unless it is cut off.
    squares: Vec<Option<Arc<Squares>>>,
    /// What goes beside each of them, see `capture::rests_of`.
    rests: Vec<Vec<Area>>,
    keep: Area,
    light: Light,
    /// Here the picture is another one since `light` has looked. It looks again when a highlighter comes near.
    unlit: Vec<Area>,
    /// Here the covers have changed and nobody has needed their pixels so far: neither `covered` nor `out` has them. Nothing is drawn there.
    owed: Vec<Area>,
    out: Vec<u8>,
    mask: Mask,
}
impl Board {
    pub fn new(picture: &[u8], size: (i32, i32), k: f32, s: &Sketch) -> Board {
        let all = Area::new(0, 0, size.0, size.1);
        let mut b = Board {
            size,
            k,
            covered: picture.to_vec(),
            covers: vec![],
            squares: vec![],
            rests: vec![],
            keep: all,
            light: Light::new(size, k),
            unlit: vec![all],
            owed: vec![],
            out: vec![],
            mask: Mask::default(),
        };
        b.cover(picture, s);
        b.settle(all);
        b.out = b.covered.clone();
        for a in merged(s.things.iter().flat_map(|t| t.areas()).map(|a| a.meet(all)).collect()) {
            b.paint(s, None, a);
        }
        b
    }
    /// The covers are where they are to be now. Says what else is new of the picture under all that is drawn, and which of the covers are.
    /// The third are places that look the same, and are cut off or not any more: a highlighter beside them may be another one.
    fn cover(&mut self, picture: &[u8], s: &Sketch) -> (Vec<Area>, Vec<usize>, Vec<Area>) {
        let all = Area::new(0, 0, self.size.0, self.size.1);
        let (covers, keep) = (s.covers(), s.keep(self.size));
        let anew = keep != self.keep;
        let cut = if anew { self.keep.without(keep).chain(keep.without(self.keep)).collect() } else { vec![] };
        if covers == self.covers && (!anew || covers.is_empty()) {
            self.keep = keep;
            self.unlit.extend(&cut);
            return (vec![], vec![], cut);
        }
        let differs = |a: &[Cover], b: &[Cover]| a.iter().filter(|c| anew || !b.contains(c)).map(|c| c.at).collect::<Vec<_>>();
        let mut changed = [differs(&self.covers, &covers), differs(&covers, &self.covers)].concat();
        // First what goes beside them. If that is another one now, it changes something for the covers around it as well.
        let moved = |a: Area| changed.iter().any(|o| !o.meet(a).is_empty());
        let known = |i: usize| self.covers.iter().position(|o| *o == covers[i]).filter(|_| !moved(beside(covers[i].at, self.k))).map(|n| self.rests[n].clone());
        let rests = rests_of(picture, self.size, &covers, keep, self.k, known);
        let others = |a: &[Vec<Area>], b: &[Vec<Area>]| a.iter().flatten().filter(|r| !b.iter().flatten().any(|o| o == *r)).copied().collect::<Vec<_>>();
        changed.extend([others(&self.rests, &rests), others(&rests, &self.rests)].concat());
        // Nobody looks under any cover, so one makes a difference to another that is near.
        let near = |c: &Cover| changed.iter().any(|o| !o.meet(reach(c.at, self.k)).is_empty());
        // What only lies above another one by now, or under it, is what it was. Two of them may share a rest, and only one lose it.
        let was = |(i, c): (usize, &Cover)| self.covers.iter().position(|o| o == c).filter(|n| !near(c) && self.rests[*n] == rests[i]);
        let kept: Vec<Option<usize>> = covers.iter().enumerate().map(was).collect();
        let mut squares = cover_some(picture, self.size, (&covers, &rests), keep, self.k, |i| kept[i].is_none()).into_iter().map(|s| s.map(Arc::new)).collect::<Vec<_>>();
        for (s, n) in squares.iter_mut().zip(&kept) {
            if let Some(n) = n {
                *s = self.squares[*n].clone();
            }
        }
        // All of what a cover takes away: beyond the crop nothing is covered, but it is seen while the crop is made. There it is grey.
        let takes = |c: &Cover, s: &Option<Arc<Squares>>| [vec![c.at.meet(all)], s.as_ref().map_or(vec![], |s| s.parts.clone())].concat();
        let mut bare: Vec<Area> = vec![];
        let gone = self.covers.iter().zip(&self.squares).enumerate().filter(|(i, _)| !kept.contains(&Some(*i)));
        for a in gone.flat_map(|(_, (c, s))| takes(c, s)) {
            bare.push(a);
        }
        let mut new: Vec<usize> = vec![];
        let mut touched = bare.clone();
        for (i, (c, s)) in covers.iter().zip(&squares).enumerate() {
            let mine = takes(c, s);
            // Whatever is painted under it is painted before it.
            if kept[i].is_none() || mine.iter().any(|a| touched.iter().any(|t| !t.meet(*a).is_empty())) {
                touched.extend(mine);
                new.push(i);
            }
        }
        for i in &new {
            for a in takes(&covers[*i], &squares[*i]) {
                bare = bare.iter().flat_map(|b| b.without(a)).collect();
            }
        }
        for a in &bare {
            each_row(*a, self.size.0, |r| self.covered[r.clone()].copy_from_slice(&picture[r]));
        }
        for i in &new {
            for a in covers[*i].at.meet(all).without(keep) {
                each_row(a, self.size.0, |r| self.covered[r].as_chunks_mut::<4>().0.fill([128, 128, 128, 255]));
                bare.push(a);
            }
        }
        self.owed = bare.iter().fold(std::mem::take(&mut self.owed), |o, a| less(o, *a));
        for a in new.iter().filter_map(|i| squares[*i].as_ref()).flat_map(|s| &s.parts) {
            self.owed = less(std::mem::take(&mut self.owed), *a);
            self.owed.push(*a);
        }
        self.unlit = merged([std::mem::take(&mut self.unlit), touched, cut.clone()].concat());
        (self.covers, self.squares, self.rests, self.keep) = (covers, squares, rests, keep);
        (bare, new, cut)
    }
    /// The squares that are owed in this part, one cover after the other as they lie.
    fn settle(&mut self, part: Area) {
        // Many small pieces cost more than what they save.
        let part = if self.owed.len() > 64 { Area::new(0, 0, self.size.0, self.size.1) } else { part };
        let mine: Vec<Area> = self.owed.iter().map(|a| a.meet(part)).filter(|a| !a.is_empty()).collect();
        if mine.is_empty() {
            return;
        }
        for a in &mine {
            for s in self.squares.iter().flatten() {
                s.parts.iter().map(|p| p.meet(*a)).filter(|p| !p.is_empty()).for_each(|p| s.tile.lay(&mut self.covered, self.size.0, p));
            }
            if !self.out.is_empty() {
                each_row(*a, self.size.0, |r| self.out[r.clone()].copy_from_slice(&self.covered[r]));
            }
        }
        self.owed = less(std::mem::take(&mut self.owed), part);
    }
    /// How bright it is around this part, before a highlighter is painted there.
    fn light_up(&mut self, part: Area) {
        let near = part.grown(self.light.reach());
        let (now, later): (Vec<Area>, Vec<Area>) = std::mem::take(&mut self.unlit).into_iter().partition(|a| !a.meet(near).is_empty());
        self.unlit = later;
        for a in now {
            // The rest of it can wait until a highlighter comes there.
            self.unlit.extend(a.without(near));
            let a = a.meet(near);
            // It looks at whole squares of its own.
            self.settle(a.grown(self.light.cell));
            self.light.look(&self.covered, self.size, self.keep, a);
        }
        if self.unlit.len() > 32 {
            self.unlit = merged(std::mem::take(&mut self.unlit));
        }
    }
    /// All that lies in this part of it. `live`: a stroke that is still being made.
    fn paint(&mut self, s: &Sketch, live: Option<&Stroke>, part: Area) {
        let part = part.meet(Area::new(0, 0, self.size.0, self.size.1));
        if part.is_empty() {
            return;
        }
        self.settle(part);
        each_row(part, self.size.0, |r| self.out[r.clone()].copy_from_slice(&self.covered[r]));
        for marker in [true, false] {
            for t in s.things.iter().filter(|t| (t.look.pen == Pen::Marker) == marker) {
                if let Some((a, stamp)) = t.stamped() {
                    self.lay(a, stamp, part);
                }
                self.fill(&mut t.rim.iter(), part, Paint::Shade);
                self.fill(&mut t.shown.iter(), part, Paint::of(t.look));
            }
            if let Some(l) = live.filter(|l| (l.look.pen == Pen::Marker) == marker) {
                self.fill(&mut l.pieces(), part, Paint::of(l.look));
            }
        }
    }
    fn lay(&mut self, a: Area, s: &Stamp, part: Area) {
        let m = a.meet(part);
        for y in m.y..m.bottom() {
            for x in m.x..m.right() {
                let p = &s.bgra[(((y - a.y) * s.w + x - a.x) * 4) as usize..][..4];
                if p[3] > 0 {
                    let left = 255 - p[3] as u32;
                    let o = &mut self.out[((y * self.size.0 + x) * 4) as usize..][..4];
                    o.iter_mut().zip(p).for_each(|(o, p)| *o = (*p as u32 + (*o as u32 * left + 127) / 255).min(255) as u8);
                }
            }
        }
    }
    fn fill(&mut self, pieces: &mut dyn Iterator<Item = &Piece>, part: Area, paint: Paint) {
        let mine: Vec<&Piece> = pieces.filter(|p| !on(p.area).meet(part).is_empty()).collect();
        let Some(all) = mine.iter().map(|p| p.area).fold(None, |a, r| Some(both(a, r))) else { return };
        let a = on(all).meet(part);
        if let Paint::Glow(_) = paint {
            self.light_up(a);
        }
        // All of them first, and only then the colour: where two lie over each other it is not there twice.
        self.mask.begin((a.x, a.y), (a.w, a.h));
        mine.iter().for_each(|p| self.mask.add(&p.outline));
        for y in a.y..a.bottom() {
            let much = &self.mask.much[((y - a.y) * a.w) as usize..][..a.w as usize];
            let row = ((y * self.size.0 + a.x) * 4) as usize..((y * self.size.0 + a.right()) * 4) as usize;
            for (i, ((o, c), m)) in self.out[row.clone()].as_chunks_mut::<4>().0.iter_mut().zip(self.covered[row].as_chunks::<4>().0).zip(much).enumerate() {
                if *m < 0.002 {
                    continue;
                }
                match paint {
                    Paint::Flat(ink) => {
                        o.iter_mut().zip(ink).for_each(|(o, i)| *o = (*o as f32 + (i - *o as f32) * m).round() as u8);
                    }
                    Paint::Shade => (0..3).for_each(|n| o[n] = (o[n] as f32 * (1.0 - RIM_DARK * m)).round() as u8),
                    Paint::Glow(ink) => {
                        let night = self.light.night(a.x + i as i32, y);
                        for n in 0..3 {
                            let w = c[n] as f32;
                            let (day, dark) = (w + (w * ink[n] / 255.0 - w) * 0.88, w + (ink[n] * c[3] as f32 / 255.0 - w) * 0.4);
                            let to = day + (dark - day) * night;
                            o[n] = (o[n] as f32 + (to - o[n] as f32) * m).round() as u8;
                        }
                    }
                }
            }
        }
    }
}
#[derive(Clone, Copy)]
enum Paint {
    Flat([f32; 4]),
    Glow([f32; 3]),
    Shade,
}
impl Paint {
    fn of(l: Look) -> Paint {
        let n = l.ink.min(INKS.len() - 1);
        let c = INKS[n];
        match l.pen {
            Pen::Marker => Paint::Glow([GLOW[n][2], GLOW[n][1], GLOW[n][0]]),
            _ => Paint::Flat([c.b, c.g, c.r, 1.0].map(|v| v * 255.0)),
        }
    }
}
fn less(from: Vec<Area>, a: Area) -> Vec<Area> {
    from.into_iter().flat_map(|b| b.without(a)).collect()
}
fn each_row(a: Area, w: i32, mut f: impl FnMut(std::ops::Range<usize>)) {
    for y in a.y..a.bottom() {
        f(((y * w + a.x) * 4) as usize..((y * w + a.right()) * 4) as usize);
    }
}
/// A few areas instead of many, without painting much more than they have.
fn merged(mut all: Vec<Area>) -> Vec<Area> {
    const MOST: usize = 24;
    let size = |a: Area| a.w as i64 * a.h as i64;
    let one = |a: Area, b: Area| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Area::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
    };
    all.retain(|a| !a.is_empty());
    // So many are compared with each other in a moment, and more only with their neighbours.
    while all.len() > 64 {
        all = all.chunks(2).map(|c| c.iter().copied().reduce(one).unwrap()).collect();
    }
    loop {
        let mut best = (i64::MAX, 0, 0);
        for i in 0..all.len() {
            for j in 0..i {
                let more = size(one(all[i], all[j])) - size(all[i]) - size(all[j]);
                if more < best.0 {
                    best = (more, i, j);
                }
            }
        }
        // One more part costs about as much as so many pixels.
        if best.0 > 6000 && all.len() <= MOST || all.len() < 2 {
            return all;
        }
        let a = all.remove(best.1);
        all[best.2] = one(all[best.2], a);
    }
}
/// The picture with all that is on it, in its whole size, made anew from the picture and from nothing that was painted before.
pub fn render(picture: &[u8], size: (i32, i32), s: &Sketch, k: f32) -> Vec<u8> {
    Board::new(picture, size, k, s).out
}

/// A stroke while the hand makes it. One that is nearly straight becomes straight, and that takes a moment. One of the highlighter lies on
/// the middle of the words it goes over.
pub struct Stroke {
    look: Look,
    live: Live,
    from: Point,
    k: f32,
    /// How straight it is, from 0 to 1, and how far its ends have moved to where they belong.
    much: f32,
    ends: (f32, f32),
    aim: Option<Aimed>,
    /// The last one there was. On its way back it still comes from there.
    held: Option<Aimed>,
    was: bool,
    even: bool,
    /// All of it while it is not as the hand drew it, and its two ends once it is straight.
    bent: Vec<Piece>,
    laid: Trace,
    line: Option<(Point, Point)>,
    fresh: bool,
    moves: bool,
    /// The hand has let go.
    done: bool,
    /// It may only have been a click.
    quiet: bool,
    under: Option<u64>,
}
#[derive(Clone, Copy)]
struct Aimed {
    s: Straight,
    ends: (f32, f32),
}
/// How long it takes to become straight, in milliseconds.
const STRAIGHTENS: f32 = 42.0;
impl Stroke {
    fn new(look: Look, p: Point, k: f32) -> Stroke {
        let live = Live::new(Ink::new(look.pen == Pen::Free, k), look.thick(k) / 2.0);
        Stroke {
            look,
            live,
            from: p,
            k,
            much: 0.0,
            ends: (0.0, 0.0),
            aim: None,
            held: None,
            was: false,
            even: false,
            bent: vec![],
            laid: Trace::default(),
            line: None,
            fresh: false,
            moves: false,
            done: false,
            quiet: false,
            under: None,
        }
    }
    fn pieces(&self) -> impl Iterator<Item = &Piece> {
        let (bent, live) = if self.bent.is_empty() { (&[][..], Some(&self.live)) } else { (&self.bent[..], None) };
        bent.iter().chain(live.into_iter().flat_map(|l| l.settled.iter().chain((!l.tail.outline.is_empty()).then_some(&l.tail))))
    }
    /// The straight line it is meant to be, if it is one.
    fn look(&mut self, lines: &[Rect]) -> Option<Aimed> {
        let (marker, raw) = (self.look.pen == Pen::Marker, self.live.ink.raw());
        let s = straight(raw, self.was, self.k)?;
        self.was = marker && s.nearly && s.far > 6.0 * self.k;
        if !self.was && !self.even {
            return None;
        }
        let mut ends = (0.0, 0.0);
        if s.way.1.abs() < if self.even { 0.14 } else { 0.09 } && s.far > 24.0 * self.k {
            let mean = raw.iter().map(|p| p.1).sum::<f32>() / raw.len() as f32;
            let (a, b) = (s.from.0, s.from.0 + s.way.0 * s.far);
            let (a, b) = (a.min(b), a.max(b));
            let near = lines.iter().filter(|l| marker && l.x < b && l.right() > a).map(|l| (l.cy(), (l.cy() - mean).abs(), l.h)).filter(|l| l.1 < l.2 * 0.6).min_by(|a, b| a.1.total_cmp(&b.1));
            let y = near.map_or(mean, |l| l.0);
            // To the side of the way it goes, which is up or down here.
            ends = ((y - s.from.1) / s.way.0, (y - s.from.1 - s.way.1 * s.far) / s.way.0);
        }
        if self.aim.is_none() {
            self.ends = (0.0, 0.0);
        }
        Some(Aimed { s, ends })
    }
    /// The next picture of it. Says what looks different.
    fn tick(&mut self, dt: f32, lines: &[Rect], still: bool) -> Vec<Area> {
        if !self.fresh && !self.moves {
            return vec![];
        }
        // Where it goes is only looked for while the hand goes on.
        if std::mem::take(&mut self.fresh) {
            self.aim = self.look(lines);
            self.held = self.aim.or(self.held);
        }
        let ease = if still { 1.0 } else { 1.0 - (-dt / STRAIGHTENS).exp() };
        let to = self.aim.is_some() as u32 as f32;
        self.much += (to - self.much) * ease;
        if (to - self.much).abs() < 0.004 {
            self.much = to;
        }
        if let Some(a) = &self.aim {
            let off = (a.ends.0 - self.ends.0, a.ends.1 - self.ends.1);
            self.ends = if off.0.abs() + off.1.abs() < 0.05 * self.k || still { a.ends } else { (self.ends.0 + off.0 * ease, self.ends.1 + off.1 * ease) };
        }
        self.moves = self.much != to || self.aim.is_some_and(|a| a.ends != self.ends);
        let mut dirty: Vec<Area> = self.bent.drain(..).map(|p| on(p.area)).collect();
        let had = !dirty.is_empty();
        self.line = None;
        // This goes on in any case, so that it is there when the line is not straight any more.
        let part = self.live.frame();
        let Some(a) = self.held.filter(|_| self.much > 0.0) else {
            if had {
                dirty.extend(self.pieces().map(|p| on(p.area)));
            } else {
                dirty.push(on(part));
            }
            return dirty;
        };
        if !had {
            dirty.extend(self.live.settled.iter().chain([&self.live.tail]).map(|p| on(p.area)));
            dirty.push(on(part));
        }
        let s = a.s;
        let side = (-s.way.1, s.way.0);
        let p = (s.from.0 + side.0 * self.ends.0, s.from.1 + side.1 * self.ends.0);
        let q = (s.from.0 + s.way.0 * s.far + side.0 * self.ends.1, s.from.1 + s.way.1 * s.far + side.1 * self.ends.1);
        let half = self.live.half;
        if self.much == 1.0 {
            let d = (q.0 - p.0).hypot(q.1 - p.1).max(1e-6);
            let w = ((q.0 - p.0) / d, (q.1 - p.1) / d);
            let along = |r: &Point| (r.0 - p.0) * w.0 + (r.1 - p.1) * w.1;
            let raw = self.live.ink.raw();
            let (from, to) = match self.look.pen {
                Pen::Marker => raw.iter().map(along).fold((f32::MAX, f32::MIN), |a, t| (a.0.min(t), a.1.max(t))),
                _ => (0.0, raw.last().map_or(0.0, along)),
            };
            let (a, b) = ((p.0 + w.0 * from, p.1 + w.1 * from), (p.0 + w.0 * to, p.1 + w.1 * to));
            self.line = Some((a, b));
            self.bent = Form::Line(a, b).pieces(half * 2.0, self.k);
        } else {
            self.laid = laid(self.live.ink.trace(), p, q, self.much);
            self.bent = smooth_shapes::ink::pieces(&self.laid, half);
        }
        dirty.extend(self.bent.iter().map(|p| on(p.area)));
        dirty
    }
    /// It as it is seen, and not as it might have become.
    fn form(&mut self) -> Form {
        match self.line {
            Some((a, b)) => Form::Line(a, b),
            None if !self.bent.is_empty() => Form::Free(self.laid.clone()),
            None => Form::Free(self.live.ink.trace().clone()),
        }
    }
}

/// What the hand is at.
#[derive(Default)]
enum Hand {
    #[default]
    Empty,
    Stroke(Box<Stroke>),
    /// Something that is as large as the hand goes far. `under`: what lay there, if it only was a click.
    New {
        id: u64,
        from: Point,
        goes: bool,
        under: Option<u64>,
    },
    /// What is there already. `off`: how far beside the grip the hand is; `again`: it was selected before.
    Held {
        was: Arc<Thing>,
        grip: Grip,
        off: Point,
        from: Point,
        goes: bool,
        again: bool,
    },
    Crop {
        side: (i8, i8),
        was: Area,
        from: Point,
        goes: bool,
    },
    /// Here somebody is going to write.
    Spot(Point),
    Words(Writing),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Writing {
    pub id: u64,
    /// Where the words begin, if there is room for them.
    pub at: Point,
    pub em: f32,
    pub wide: f32,
}
/// What a click has led to, that others have to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Nothing,
    /// Somebody writes from now on, and this is there already.
    Write(String),
}
/// What the pointer says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    Arrow,
    Cross,
    Move,
    Take,
    Text,
    /// Something can be pulled that way: -1, 0 or 1 across and down.
    Pull(i8, i8),
}
/// How what is selected can be taken: the frame around it, and the points, each with whether it is round.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Handles {
    pub frame: Option<Rect>,
    pub points: Vec<(Point, bool)>,
}

/// A hand that goes no further than this has clicked, in units of the interface.
const CLICK: f32 = 3.0;
/// Smaller than that nobody meant.
const LEAST: f32 = 5.0;
/// From the edge of the picture words stay so far away.
const EDGE: f32 = 6.0;
/// So near to an edge of the crop it is taken.
const GRAB: f32 = 11.0;
/// A line of words is so much higher than its letters.
pub const LINE: f32 = 1.3;

/// Somebody draws on a picture: where their hand is, and what comes of it. All places are in pixels of the picture.
pub struct Desk {
    pub look: Look,
    pub history: History,
    /// As it is on the screen just now, with what is in the hand.
    shown: Sketch,
    sel: Option<u64>,
    hand: Hand,
    last: u64,
    board: Board,
    dirty: Vec<Area>,
}
impl Desk {
    pub fn new(picture: &[u8], size: (i32, i32), k: f32, look: Look, history: History) -> Desk {
        let all = [&history.now].into_iter().chain(&history.past).chain(&history.next).flat_map(|s| &s.things);
        let last = all.map(|t| t.id).max().unwrap_or(0);
        Desk { look, shown: history.now.clone(), sel: None, hand: Hand::Empty, last, board: Board::new(picture, size, k, &history.now), dirty: vec![], history }
    }
    fn k(&self) -> f32 {
        self.board.k
    }
    fn all(&self) -> Area {
        Area::new(0, 0, self.board.size.0, self.board.size.1)
    }
    /// What can be seen of the picture, in all of its pixels.
    pub fn pixels(&mut self) -> &[u8] {
        let all = self.all();
        self.board.settle(all);
        &self.board.out
    }
    /// The same, but only what `paint` has named in `parts` is sure to be there. Of a cover that has not been painted here it may have what
    /// was there before.
    pub fn parts(&self) -> &[u8] {
        &self.board.out
    }
    pub fn crop(&self) -> Area {
        self.shown.keep(self.board.size)
    }
    /// All of the picture as it is to be kept. The hand must be empty.
    pub fn kept(&self, picture: &[u8]) -> Vec<u8> {
        render(picture, self.board.size, &self.history.now, self.board.k)
    }
    pub fn selected(&self) -> Option<&Thing> {
        self.shown.get(self.sel?).map(|t| &**t)
    }
    /// It makes a difference to it where the hand was between two pictures.
    pub fn wants_all(&self) -> bool {
        matches!(&self.hand, Hand::Stroke(s) if !s.done)
    }
    /// Something ends when the hand lets go.
    pub fn held(&self) -> bool {
        match &self.hand {
            Hand::Stroke(s) => !s.done,
            Hand::Empty | Hand::Words(_) => false,
            _ => true,
        }
    }
    pub fn busy(&self) -> bool {
        !matches!(self.hand, Hand::Empty)
    }
    pub fn writing(&self) -> Option<Writing> {
        if let Hand::Words(w) = &self.hand {
            Some(*w)
        } else {
            None
        }
    }
    /// Where the words that are being written lie.
    pub fn sheet(&self) -> Option<Rect> {
        let w = self.writing()?;
        match self.shown.get(w.id).map(|t| &t.form) {
            Some(Form::Words(r)) => Some(*r),
            _ => Some(rect(w.at.0, w.at.1, 0.0, w.em * LINE)),
        }
    }
    /// It goes on by itself for a moment.
    pub fn moves(&self) -> bool {
        matches!(&self.hand, Hand::Stroke(s) if s.moves || s.fresh || s.done)
    }
    pub fn handles(&self) -> Option<Handles> {
        if self.writing().is_some() {
            return None;
        }
        let (t, k) = (self.selected()?, self.k());
        let thick = t.look.thick(k);
        Some(Handles { frame: t.form.frame(thick, k), points: t.form.grips(thick, k).into_iter().map(|(g, p)| (p, !matches!(g, Grip::Side(..)))).collect() })
    }

    /// Some words are not to be seen yet, because there were no letters to be had for them.
    pub fn lacks(&self) -> bool {
        self.shown.things.iter().any(|t| t.lacks())
    }
    /// Try once more to get them. They are the same words in every step that has them.
    pub fn mend(&mut self, letters: Letters) {
        let poor: Vec<_> = self.shown.things.iter().filter(|t| t.lacks()).cloned().collect();
        for old in poor {
            let (Form::Words(r), Some(w)) = (&old.form, &old.words) else { continue };
            let (stamp, size) = letters(&w.text, w.em, w.wide, old.look.ink);
            if stamp.w == 0 {
                continue;
            }
            let at = if r.w > 0.0 { (r.x, r.y) } else { self.inside((r.x, r.y), size) };
            let new = Arc::new(Thing::written(old.id, old.look, at, Words { stamp: Arc::new(stamp), ..w.clone() }, size, self.k()));
            self.dirty.extend(new.areas());
            let h = &mut self.history;
            for s in [&mut self.shown, &mut h.now].into_iter().chain(&mut h.past).chain(&mut h.next) {
                s.things.iter_mut().filter(|t| Arc::ptr_eq(t, &old)).for_each(|t| *t = new.clone());
            }
        }
    }
    /// Where words of that size begin so that they are on what is left of the picture, if they have room there.
    fn inside(&self, at: Point, size: (f32, f32)) -> Point {
        let (keep, m) = (self.crop().rect(), EDGE * self.k());
        let into = |at: f32, long: f32, from: f32, to: f32| at.min(to - m - long).max(from + m);
        (into(at.0, size.0, keep.x, keep.right()), into(at.1, size.1, keep.y, keep.bottom()))
    }

    /// What was there and what is there now both have to be painted.
    fn put(&mut self, id: u64, t: Option<Thing>) {
        let n = self.shown.things.iter().position(|t| t.id == id);
        if let Some(n) = n {
            self.dirty.extend(self.shown.things[n].areas());
        }
        match (n, t) {
            (n, Some(t)) => {
                self.dirty.extend(t.areas());
                match n {
                    Some(n) => self.shown.things[n] = Arc::new(t),
                    None => self.shown.things.push(Arc::new(t)),
                }
            }
            (Some(n), None) => _ = self.shown.things.remove(n),
            (None, None) => {}
        }
    }
    fn commit(&mut self) {
        self.history.commit(self.shown.clone());
    }
    fn show(&mut self, s: Sketch) {
        let differs = |a: &Sketch, b: &Sketch| a.things.iter().filter(|t| !b.things.iter().any(|o| Arc::ptr_eq(t, o))).flat_map(|t| t.areas()).collect::<Vec<_>>();
        self.dirty.extend(differs(&self.shown, &s));
        self.dirty.extend(differs(&s, &self.shown));
        self.shown = s;
        self.sel = self.sel.filter(|id| self.shown.get(*id).is_some());
    }
    fn pick(&mut self, id: Option<u64>) {
        self.sel = id;
        if let Some(l) = self.selected().map(|t| t.look).filter(|l| l.pen.is_ink()) {
            (self.look.ink, self.look.size) = (l.ink, l.size);
        }
    }
    fn under(&self, p: Point) -> Option<&Arc<Thing>> {
        (0..3).rev().find_map(|rank| self.shown.things.iter().rev().find(|t| t.rank() == rank && t.touches(p, self.k())))
    }
    fn grab(&self, p: Point) -> Option<Grip> {
        let (t, k) = (self.selected()?, self.k());
        let g = t.form.grab(p, t.look.thick(k), k);
        // With nothing but a hand it is enough to be inside of its frame.
        g.or_else(|| t.form.frame(t.look.thick(k), k).filter(|r| self.look.pen == Pen::Take && r.contains(p.0, p.1)).map(|_| Grip::All))
    }
    /// The edge or the corner of what is left that the hand is at.
    fn crop_side(&self, p: Point) -> (i8, i8) {
        let (r, m) = (self.crop().rect(), GRAB * self.k());
        if !r.inset(-m, -m).contains(p.0, p.1) {
            return (0, 0);
        }
        let side = |v: f32, a: f32, b: f32| if (v - a).abs() < m { -1 } else { i8::from((v - b).abs() < m) };
        (side(p.0, r.x, r.right()), side(p.1, r.y, r.bottom()))
    }
    pub fn hint(&self, p: Point) -> Hint {
        if self.writing().is_some() {
            return if self.sheet().is_some_and(|r| r.inset(-EDGE * self.k(), -EDGE * self.k()).contains(p.0, p.1)) { Hint::Text } else { Hint::Arrow };
        }
        if self.look.pen == Pen::Crop {
            let s = self.crop_side(p);
            return if s == (0, 0) { Hint::Cross } else { Hint::Pull(s.0, s.1) };
        }
        match self.grab(p) {
            Some(Grip::All) => Hint::Move,
            Some(Grip::Side(x, y)) => Hint::Pull(x, y),
            Some(_) => Hint::Take,
            None => match self.look.pen {
                Pen::Take => {
                    if self.under(p).is_some() {
                        Hint::Take
                    } else {
                        Hint::Arrow
                    }
                }
                Pen::Text => Hint::Text,
                _ => Hint::Cross,
            },
        }
    }

    /// The hand goes down. Whatever it was at before is over by then.
    pub fn press(&mut self, p: Point, t: f32, even: bool) {
        if let Hand::Stroke(s) = &mut self.hand {
            // Whoever is quicker than a line becomes straight still gets a straight one.
            if s.done && s.moves && !s.fresh {
                let d = s.tick(0.0, &[], true);
                self.dirty.extend(d);
            }
        }
        self.finish();
        let (k, look) = (self.k(), self.look);
        if look.pen == Pen::Crop {
            self.hand = Hand::Crop { side: self.crop_side(p), was: self.crop(), from: p, goes: false };
            return;
        }
        if let Some(grip) = self.grab(p) {
            let was = self.shown.get(self.sel.unwrap()).unwrap().clone();
            let thick = was.look.thick(k);
            let at = was.form.grips(thick, k).into_iter().find(|g| g.0 == grip).map_or(p, |g| g.1);
            // An edge has no grip of its own, and is where it is.
            let at = match (&was.form, grip) {
                (Form::Area(r), Grip::Side(x, y)) => (
                    if x < 0 {
                        r.x
                    } else if x > 0 {
                        r.right()
                    } else {
                        p.0
                    },
                    if y < 0 {
                        r.y
                    } else if y > 0 {
                        r.bottom()
                    } else {
                        p.1
                    },
                ),
                _ => at,
            };
            self.hand = Hand::Held { was, grip, off: if grip == Grip::All { (0.0, 0.0) } else { (at.0 - p.0, at.1 - p.1) }, from: p, goes: false, again: true };
            return;
        }
        let under = self.under(p).cloned();
        if look.pen == Pen::Take || look.pen == Pen::Text && under.as_ref().is_some_and(|u| u.look.pen == Pen::Text) {
            self.pick(under.as_ref().map(|u| u.id));
            if let Some(was) = under {
                self.hand = Hand::Held { was, grip: Grip::All, off: (0.0, 0.0), from: p, goes: false, again: look.pen == Pen::Text };
            }
            return;
        }
        let had = self.sel.take().is_some();
        let under = under.map(|u| u.id);
        self.last += 1;
        self.hand = match look.pen {
            Pen::Text => Hand::Spot(p),
            Pen::Free | Pen::Marker => {
                let mut s = Stroke::new(look, p, k);
                s.live.ink.push(p, t);
                (s.even, s.under, s.quiet) = (even, under, had || under.is_some());
                s.fresh = !s.quiet;
                Hand::Stroke(Box::new(s))
            }
            _ => Hand::New { id: self.last, from: p, goes: false, under },
        };
    }
    /// The hand is there now. A stroke wants to hear of every place it was at, with the time in milliseconds.
    pub fn go(&mut self, p: Point, t: f32, even: bool, letters: Letters) {
        let k = self.k();
        let far = |from: Point| (p.0 - from.0).hypot(p.1 - from.1) >= CLICK * k;
        let (all, look) = (self.all(), self.look);
        match &mut self.hand {
            Hand::Stroke(s) if !s.done => {
                s.fresh |= s.live.ink.push(p, t) || s.even != even;
                s.even = even;
                s.quiet &= !far(s.from);
                s.fresh &= !s.quiet;
            }
            Hand::New { id, from, goes, .. } => {
                if !*goes && !far(*from) {
                    return;
                }
                *goes = true;
                let form = match look.pen {
                    Pen::Arrow => Form::Arrow(Arrow { from: *from, to: if even { turned(*from, p) } else { p }, bend: 0.0 }),
                    Pen::Ring => Form::Ring(between(*from, p, even)),
                    Pen::Blur => Form::Area(between(*from, p, even).meet(all.rect())),
                    _ => Form::Box(between(*from, p, even)),
                };
                let t = Thing::new(*id, look, form, k);
                self.put(t.id, Some(t));
            }
            Hand::Held { was, grip, off, from, goes, .. } => {
                if !*goes && !far(*from) {
                    return;
                }
                *goes = true;
                let to = if *grip == Grip::All { (p.0 - from.0, p.1 - from.1) } else { (p.0 + off.0, p.1 + off.1) };
                let form = was.form.dragged(*grip, to, even, was.look.thick(k), k);
                let t = match (&form, &was.words, *grip) {
                    (Form::Words(r), Some(w), Grip::Side(x, y)) => {
                        let Form::Words(old) = was.form else { return };
                        let em = tall(w.em * r.w / old.w.max(1.0), k);
                        let (stamp, size) = letters(&w.text, em, w.wide * em / w.em, was.look.ink);
                        if !fits(size) {
                            return;
                        }
                        // The corner that is not held stays where it is.
                        let at = (if x < 0 { old.right() - size.0 } else { old.x }, if y < 0 { old.bottom() - size.1 } else { old.y });
                        Thing::written(was.id, was.look, at, Words { em, wide: w.wide * em / w.em, stamp: Arc::new(stamp), ..w.clone() }, size, k)
                    }
                    _ => was.with(form, k),
                };
                self.put(t.id, Some(t));
            }
            Hand::Crop { side, was, from, goes } => {
                if !*goes && !far(*from) {
                    return;
                }
                *goes = true;
                let r = if *side == (0, 0) {
                    between(*from, p, even)
                } else {
                    let (mut l, mut t, mut r, mut b) = (was.x as f32, was.y as f32, was.right() as f32, was.bottom() as f32);
                    let (w, h) = (CROP.0 as f32 * k + 1.0, CROP.1 as f32 * k + 1.0);
                    match side.0 {
                        -1 => l = p.0.min(r - w),
                        1 => r = p.0.max(l + w),
                        _ => {}
                    }
                    match side.1 {
                        -1 => t = p.1.min(b - h),
                        1 => b = p.1.max(t + h),
                        _ => {}
                    }
                    rect(l, t, r - l, b - t)
                };
                let near = |v: f32| v.round() as i32;
                let a = Area::between((near(r.x), near(r.y)), (near(r.right()), near(r.bottom()))).meet(all);
                self.trial(a);
            }
            _ => {}
        }
    }
    /// The covers are only looked at again when the crop is there for good, so this changes nothing but what is told of it.
    fn trial(&mut self, a: Area) {
        self.shown.crop = Some(a);
    }
    /// The hand lets go.
    pub fn release(&mut self, p: Point, t: f32, even: bool, letters: Letters) -> Did {
        self.go(p, t, even, letters);
        let k = self.k();
        match &mut self.hand {
            Hand::Stroke(s) if s.quiet => {
                let under = s.under;
                self.hand = Hand::Empty;
                self.pick(under);
            }
            // It may still be on its way to being straight.
            Hand::Stroke(s) => s.done = true,
            Hand::New { id, goes, under, .. } => {
                let (id, goes, under) = (*id, *goes, *under);
                let large = match self.shown.get(id).map(|t| &t.form) {
                    Some(Form::Arrow(a)) => (a.to.0 - a.from.0).hypot(a.to.1 - a.from.1) > 9.0 * k,
                    Some(Form::Box(r) | Form::Ring(r) | Form::Area(r)) => r.w > LEAST * k && r.h > LEAST * k,
                    _ => false,
                };
                if large {
                    self.finish();
                    self.pick(Some(id));
                } else {
                    self.drop_it();
                    if !goes {
                        self.pick(under);
                    }
                }
            }
            Hand::Held { was, goes, again, .. } => {
                let again = (!*goes && *again && was.look.pen == Pen::Text).then_some(was.id);
                if let Some(id) = again {
                    return self.write_on(id);
                }
                self.finish();
            }
            Hand::Spot(p) => {
                let p = *p;
                let em = tall(Pen::Text.thick(self.look.size) * k, k);
                let keep = self.crop();
                let at = (p.0, p.1 - em * LINE / 2.0);
                self.hand = Hand::Words(Writing { id: self.last, at, em, wide: (keep.w as f32 - 2.0 * EDGE * k).max(em) });
                self.look.pen = Pen::Text;
                self.sel = Some(self.last);
                return Did::Write(String::new());
            }
            _ => self.finish(),
        }
        Did::Nothing
    }
    fn write_on(&mut self, id: u64) -> Did {
        let Some((Form::Words(r), Some(w))) = self.shown.get(id).map(|t| (&t.form, &t.words)) else { return Did::Nothing };
        let text = w.text.clone();
        self.hand = Hand::Words(Writing { id, at: (r.x, r.y), em: w.em, wide: w.wide });
        self.pick(Some(id));
        Did::Write(text)
    }
    /// This is written now. Words that would leave what is left of the picture go to the side, and are broken where there is no room at all.
    /// False if they are far too many: then those from before stay.
    pub fn write(&mut self, text: &str, letters: Letters) -> bool {
        let Hand::Words(w) = &self.hand else { return true };
        let w = *w;
        if text.is_empty() {
            self.put(w.id, None);
            return true;
        }
        let look = Look { pen: Pen::Text, ..self.look };
        let (stamp, size) = letters(text, w.em, w.wide, look.ink);
        if !fits(size) {
            return false;
        }
        let at = self.inside(w.at, size);
        let t = Thing::written(w.id, look, at, Words { text: text.into(), em: w.em, wide: w.wide, stamp: Arc::new(stamp) }, size, self.k());
        self.put(w.id, Some(t));
        true
    }
    /// Another colour or thickness, also for what is selected.
    pub fn change(&mut self, look: Look, letters: Letters) {
        let was = std::mem::replace(&mut self.look, look);
        if (was.ink, was.size) == (look.ink, look.size) {
            return;
        }
        let k = self.k();
        if let Hand::Words(w) = &mut self.hand {
            let before = w.em;
            if was.size != look.size {
                (w.wide, w.em) = (w.wide, tall(Pen::Text.thick(look.size) * k, k));
            }
            let text = self.shown.get(w.id).and_then(|t| t.words.as_ref()).map(|w| w.text.clone());
            if !self.write(&text.unwrap_or_default(), letters) {
                if let Hand::Words(w) = &mut self.hand {
                    w.em = before;
                }
                self.look.size = was.size;
            }
            return;
        }
        self.finish();
        let Some(t) = self.selected().filter(|t| t.look.pen.is_ink()) else { return };
        let to = Look { pen: t.look.pen, ..look };
        let new = match (&t.words, &t.form) {
            (Some(w), Form::Words(r)) => {
                let em = if t.look.size == to.size { w.em } else { tall(to.thick(k), k) };
                let (stamp, size) = letters(&w.text, em, w.wide.max(em), to.ink);
                if !fits(size) {
                    self.look.size = was.size;
                    return;
                }
                Thing::written(t.id, to, (r.x, r.y), Words { em, stamp: Arc::new(stamp), ..w.clone() }, size, k)
            }
            _ => Thing::new(t.id, to, t.form.clone(), k),
        };
        self.put(new.id, Some(new));
        self.commit();
    }
    /// Another pen. Only a hand keeps what is selected.
    pub fn take_up(&mut self, pen: Pen) {
        self.finish();
        self.look.pen = pen;
        if pen != Pen::Take {
            self.sel = None;
        }
    }
    pub fn delete(&mut self) {
        self.finish();
        if let Some(id) = self.sel.take() {
            self.put(id, None);
            self.commit();
        }
    }
    /// Nothing is left in the hand: what can be seen on the picture is on it, exactly so.
    pub fn finish(&mut self) {
        let k = self.k();
        match std::mem::take(&mut self.hand) {
            Hand::Empty | Hand::Spot(_) => {}
            Hand::Stroke(mut s) => {
                if s.quiet {
                    return;
                }
                self.dirty.extend(s.pieces().map(|p| on(p.area)));
                self.last += 1;
                let t = Thing::new(self.last, s.look, s.form(), k);
                self.put(t.id, Some(t));
                self.commit();
            }
            Hand::New { id, .. } => {
                let gone = self.shown.get(id).is_some_and(|t| matches!(t.form, Form::Area(r) if r.w <= 0.0 || r.h <= 0.0));
                if gone {
                    self.put(id, None);
                }
                self.commit();
            }
            Hand::Held { .. } => self.commit(),
            Hand::Crop { .. } => {
                let (all, a) = (self.all(), self.crop());
                if a.w as f32 <= CROP.0 as f32 * k || a.h as f32 <= CROP.1 as f32 * k {
                    self.shown.crop = self.history.now.crop;
                } else if a == all {
                    self.shown.crop = None;
                }
                self.commit();
            }
            Hand::Words(w) => {
                if self.shown.get(w.id).and_then(|t| t.words.as_ref()).is_some_and(|w| w.text.trim().is_empty()) {
                    self.put(w.id, None);
                }
                self.sel = self.shown.get(w.id).map(|t| t.id);
                self.commit();
            }
        }
    }
    /// What is in the hand comes to nothing, and all is as it was before.
    pub fn drop_it(&mut self) {
        if let Hand::Stroke(s) = std::mem::take(&mut self.hand) {
            self.dirty.extend(s.pieces().map(|p| on(p.area)));
        }
        self.show(self.history.now.clone());
    }
    /// The last thing somebody did, or what they are at.
    pub fn undo(&mut self) {
        if matches!(&self.hand, Hand::Stroke(s) if s.done) {
            self.finish();
        }
        if self.busy() {
            return self.drop_it();
        }
        self.history.step(true);
        self.show(self.history.now.clone());
    }
    pub fn redo(&mut self) {
        if self.busy() {
            return;
        }
        self.history.step(false);
        self.show(self.history.now.clone());
    }
    /// One step back out of whatever it is. False if there is nothing left to leave.
    pub fn leave(&mut self) -> bool {
        if self.busy() {
            self.drop_it();
            return true;
        }
        self.sel.take().is_some()
    }
    pub fn deselect(&mut self) {
        self.sel = None;
    }
    /// Paint what has changed since the last picture. `dt`: milliseconds since then; `lines`: where text was found, for the highlighter.
    pub fn paint(&mut self, picture: &[u8], dt: f32, lines: &[Rect], still: bool) -> News {
        // The text was found in the picture as it was taken. Going along a line that is covered by now would tell where it is.
        let (all, keep, covers) = (self.all(), self.crop(), self.shown.covers());
        let seen = |r: &&Rect| {
            let a = on(**r).meet(all);
            a.meet(keep) == a && covers.iter().all(|c| c.at.meet(a).is_empty())
        };
        if let Hand::Stroke(s) = &mut self.hand {
            let lines: Vec<Rect> = if s.look.pen == Pen::Marker { lines.iter().filter(seen).copied().collect() } else { vec![] };
            let d = s.tick(dt, &lines, still);
            let over = s.done && !s.moves;
            self.dirty.extend(d);
            if over {
                self.finish();
            }
        }
        let (bare, new, cut) = if matches!(self.hand, Hand::Crop { .. }) { Default::default() } else { self.board.cover(picture, &self.shown) };
        let live = if let Hand::Stroke(s) = &self.hand { Some(&**s).filter(|s| !s.quiet) } else { None };
        let covers: Vec<Arc<Squares>> = new.iter().filter_map(|i| self.board.squares[*i].clone()).collect();
        let under: Vec<Area> = covers.iter().flat_map(|s| s.parts.iter().copied()).collect();
        // What lies on a cover that is new has to be painted again, and a highlighter that only lies beside it may be another one now.
        let ring = self.board.light.reach();
        let drawn = |marker: bool| -> Vec<Area> {
            let things = self.shown.things.iter().filter(|t| (t.look.pen == Pen::Marker) == marker).flat_map(|t| t.areas());
            things.chain(live.iter().filter(|l| (l.look.pen == Pen::Marker) == marker).flat_map(|l| l.pieces()).map(|p| on(p.area))).collect()
        };
        let mut parts = std::mem::take(&mut self.dirty);
        if !(under.is_empty() && bare.is_empty() && cut.is_empty()) {
            let near: Vec<Area> = under.iter().chain(&bare).chain(&cut).map(|a| a.grown(ring)).collect();
            for (marker, on) in [(true, &near), (false, &under)] {
                for a in drawn(marker) {
                    parts.extend(on.iter().map(|o| o.meet(a)).filter(|m| !m.is_empty()));
                }
            }
        }
        parts.extend(bare);
        let parts = merged(parts.into_iter().map(|a| a.meet(all)).collect());
        // Whoever shows it has the squares, so their pixels are only painted here where something is drawn on them.
        for a in &parts {
            self.board.paint(&self.shown, live, *a);
        }
        News { covers, parts }
    }
}
/// What is new on the picture since the last time: covers, one after the other, and then these parts over them.
#[derive(Default)]
pub struct News {
    pub covers: Vec<Arc<Squares>>,
    pub parts: Vec<Area>,
}
impl News {
    pub fn is_empty(&self) -> bool {
        self.covers.is_empty() && self.parts.is_empty()
    }
}
/// In half pixels, so that not every size there is has to be kept, and never so small or so large that it is no text any more.
fn tall(em: f32, k: f32) -> f32 {
    (em.clamp(8.0 * k, 260.0 * k) * 2.0).round() / 2.0
}

#[cfg(test)]
mod hidden;
#[cfg(test)]
mod tests;
