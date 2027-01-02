//! Whatever somebody does: two pictures that differ only under covers, or beyond what is left, give the same bytes in all that is shown and
//! kept. What is done is made up from a number, and so are the pictures. And what is shown at rest is what is kept.
//!
//! The screen is put together as the graphics card does it: the squares of new covers, then the parts that `paint` names, taken from
//! `parts()`. All of it now and then, as after a lost device (`pixels()`).
//!
//! A few numbers run every time. The long run is for whoever changes something here, and hears this from outside:
//! SECS: how long (20). THREADS (2). SEED: the first one (1). ONLY: one seed, with all that is known of where it fails.
//! NOMARK=1: no highlighter. NOCROP=1, NOCOVER=1: only the other kind of difference.
use super::tests::blocks;
use super::*;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }
    fn below(&mut self, n: u32) -> u32 {
        (self.next() >> 33) as u32 % n.max(1)
    }
    /// Both ends are in it.
    fn range(&mut self, a: i32, b: i32) -> i32 {
        a + self.below((b - a + 1).max(1) as u32) as i32
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
}
fn hash32(n: i32) -> i32 {
    ((n as u32).wrapping_mul(2_654_435_761) >> 16) as i32 % 256
}

/// Pages of text, light and dark, noise, scenes, and mixtures of them with panels and thin lines.
fn picture(r: &mut Rng, (w, h): (i32, i32), k: f32) -> Vec<u8> {
    let kind = r.below(7);
    let (pitch, wide, salt) = (r.range(14, 26), r.range(5, 8), r.range(0, 9999));
    let split = r.range(w / 4, 3 * w / 4);
    let rule_y = r.range(0, h - 1);
    let rule_x = r.range(0, w - 1);
    let rules = r.chance(0.4);
    let panel = Area::new(r.range(0, w - 1), r.range(0, h - 1), r.range(20, w), r.range(12, h));
    let has_panel = r.chance(0.35);
    let mut noise = Rng(r.next());
    let u = |v: i32| (v as f32 / k) as i32;
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let text = |dark: bool| -> [u8; 3] {
                let (line, row, letter) = (u(y) / pitch, u(y) % pitch, u(x) / wide);
                let word = hash32(line * 97 + letter + salt) > 44;
                let tall = hash32(letter * 31 + line + salt) > 200;
                let inked = word && u(x) % wide < wide - 2 && ((pitch / 2 - 3..pitch / 2 + 4).contains(&row) || tall && (pitch / 2 - 7..pitch / 2 - 3).contains(&row) && u(x) % wide < 2);
                match (dark, inked) {
                    (false, false) => [250, 249, 247],
                    (false, true) => [40, 38, 44],
                    (true, false) => [26, 24, 30],
                    (true, true) => [226, 228, 232],
                }
            };
            let scene = [(x * 200 / w) as u8, (y * 220 / h) as u8, ((x + y) % 97) as u8 + 60];
            let grain = |n: &mut Rng| {
                let v = n.next();
                [(v >> 8) as u8, (v >> 16) as u8, (v >> 24) as u8]
            };
            let g = grain(&mut noise);
            let mut c = match kind {
                0 => text(false),
                1 => text(true),
                2 => g,
                3 => scene,
                4 => {
                    if x < split {
                        text(false)
                    } else {
                        scene
                    }
                }
                5 => {
                    if x < split {
                        text(true)
                    } else {
                        text(false)
                    }
                }
                _ => {
                    // In between light and dark, where the highlighter is neither.
                    let t = text(false);
                    [t[0] / 2, t[1] / 2, t[2] / 2]
                }
            };
            if has_panel && panel.contains(x, y) {
                c = [c[0] / 2 + 40, c[1] / 2 + 30, c[2] / 2 + 70];
            }
            if rules && (y == rule_y || x == rule_x) {
                c = [120, 130, 140];
            }
            px.extend([c[0], c[1], c[2], 255]);
        }
    }
    px
}

#[derive(Clone, Debug)]
enum Op {
    /// A pen, where the hand goes down and then goes, and whether it lets go.
    Hand(Pen, Vec<Point>, bool, bool),
    Undo,
    Redo,
    Delete,
    Leave,
    Deselect,
    Look(usize, usize),
    Words(Point, &'static str),
    /// The graphics card has lost all of it.
    Lost,
    /// Put aside and opened again, at this scale.
    Reopen(f32),
    Finish,
    Export,
}

struct Plan {
    ops: Vec<Op>,
    /// From here on the covers are there, and here the end begins.
    from: usize,
    end: usize,
}
fn plan(r: &mut Rng, (w, h): (i32, i32), k: f32, crops: bool, calm: bool, marks: bool) -> Plan {
    let mut ops: Vec<Op> = vec![];
    let mut rects: Vec<Rect> = vec![];
    let mut keep = rect(0.0, 0.0, w as f32, h as f32);
    let half = |r: &mut Rng| if r.chance(0.25) { 0.5 } else { 0.0 };
    let any = |r: &mut Rng| (r.range(-8, w + 8) as f32 + half(r), r.range(-8, h + 8) as f32 + half(r));
    let line = |r: &mut Rng, a: Point, b: Point, n: i32, wobble: f32| -> Vec<Point> {
        (0..=n).map(|i| (a.0 + (b.0 - a.0) * i as f32 / n as f32 + (r.f() - 0.5) * wobble, a.1 + (b.1 - a.1) * i as f32 / n as f32 + (r.f() - 0.5) * wobble)).collect()
    };
    let cover = |r: &mut Rng, rects: &[Rect]| -> Vec<Point> {
        let u = |v: i32| v as f32 * k;
        let prev = (!rects.is_empty()).then(|| rects[r.below(rects.len() as u32) as usize]);
        let (a, b): (Point, Point) = match (r.below(9), prev) {
            (0, _) => {
                let a = any(r);
                (a, (a.0 + r.range(30, 220) as f32, a.1 + u(r.range(10, 26))))
            }
            (1, _) => {
                let a = any(r);
                (a, (a.0 + u(r.range(6, 14)), a.1 + u(r.range(6, 14))))
            }
            (2, _) => ((r.range(0, w / 3) as f32, r.range(0, h / 3) as f32), (r.range(w / 2, w) as f32, r.range(h / 2, h) as f32)),
            (3, _) => {
                // From beyond an edge.
                let a = match r.below(4) {
                    0 => (-7.0, r.range(0, h) as f32),
                    1 => (w as f32 + 7.0, r.range(0, h) as f32),
                    2 => (r.range(0, w) as f32, -7.0),
                    _ => (r.range(0, w) as f32, h as f32 + 7.0),
                };
                (a, (r.range(0, w) as f32, r.range(0, h) as f32))
            }
            (4, Some(p)) => {
                // It touches one that is there.
                if r.chance(0.5) {
                    ((p.right(), p.y), (p.right() + r.range(12, 90) as f32, p.bottom()))
                } else {
                    ((p.x, p.bottom()), (p.right(), p.bottom() + r.range(12, 40) as f32))
                }
            }
            (5, Some(p)) => ((p.x + p.w * r.f(), p.y + p.h * r.f()), any(r)),
            (6, _) => {
                let y = r.range(0, h - 12) as f32;
                ((-3.0, y), (w as f32 + 3.0, y + u(r.range(8, 30))))
            }
            (7, _) => {
                let a = any(r);
                (a, (a.0 + [7, 11, 13, 17, 23, 37, 53, 101][r.below(8) as usize] as f32, a.1 + [7, 9, 11, 13, 19, 29][r.below(6) as usize] as f32))
            }
            _ => (any(r), any(r)),
        };
        let n = r.range(1, 4);
        let mut way = line(r, a, b, n, 0.0);
        if r.chance(0.3) {
            // The hand goes further and comes back.
            way.insert(way.len() - 1, any(r));
        }
        way
    };
    let near = |r: &mut Rng, q: Rect, inside: bool| -> Vec<Point> {
        // Along one of its sides, a little off it.
        let d = if inside { r.range(1, (22.0 * k) as i32) as f32 } else { r.range((-8.0 * k) as i32, (26.0 * k) as i32) as f32 };
        let jitter = if r.chance(0.5) { 0.0 } else { 3.0 };
        let n = r.range(5, 12);
        let s = if inside { 1.0 } else { -1.0 };
        match r.below(4) {
            0 => line(r, (q.x - 20.0 * s, q.y - d * s), (q.right() + 20.0 * s, q.y - d * s), n, jitter),
            1 => line(r, (q.x - 20.0 * s, q.bottom() + d * s), (q.right() + 20.0 * s, q.bottom() + d * s), n, jitter),
            2 => line(r, (q.x - d * s, q.y - 10.0), (q.x - d * s, q.bottom() + 10.0), n, jitter),
            _ => line(r, (q.right() + d * s, q.y - 10.0), (q.right() + d * s, q.bottom() + 10.0), n, jitter),
        }
    };
    let stroke = |r: &mut Rng, rects: &[Rect], keep: Rect| -> Vec<Point> {
        match r.below(4) {
            0 if !rects.is_empty() => {
                let q = rects[r.below(rects.len() as u32) as usize];
                near(r, q, false)
            }
            1 => near(r, keep, true),
            2 => {
                let (a, b) = (any(r), any(r));
                line(r, a, b, 8, 4.0)
            }
            _ => {
                let a = any(r);
                let b = (a.0 + r.range(30, 200) as f32, a.1 + r.range(-3, 3) as f32);
                line(r, a, b, 8, 1.0)
            }
        }
    };
    let rect_of = |way: &[Point]| {
        let (a, b) = (way[0], way[way.len() - 1]);
        rect(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
    };

    // First something is there already, and then the covers and what is cut off.
    if marks && r.chance(0.5) {
        for _ in 0..r.range(1, 3) {
            let way = stroke(r, &rects, keep);
            ops.push(Op::Hand(Pen::Marker, way, false, true));
        }
    }
    let crop_first = r.chance(0.5);
    let cut = |r: &mut Rng, ops: &mut Vec<Op>, keep: &mut Rect| {
        let (cw, ch) = (r.range((30.0 * k) as i32, w.max((30.0 * k) as i32 + 1)), r.range((22.0 * k) as i32, h.max((22.0 * k) as i32 + 1)));
        let (x, y) = (r.range(0, (w - cw).max(0)), r.range(0, (h - ch).max(0)));
        let (a, b) = ((x as f32, y as f32), ((x + cw).min(w) as f32, (y + ch).min(h) as f32));
        *keep = rect(a.0, a.1, b.0 - a.0, b.1 - a.1);
        ops.push(Op::Hand(Pen::Crop, vec![a, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), b], false, true));
    };
    if crops && crop_first {
        cut(r, &mut ops, &mut keep);
    }
    for _ in 0..r.range(1, 12) {
        let way = cover(r, &rects);
        rects.push(rect_of(&way));
        ops.push(Op::Hand(Pen::Blur, way, r.chance(0.1), true));
    }
    if crops && !crop_first {
        cut(r, &mut ops, &mut keep);
    }
    ops.push(Op::Finish);
    let from = ops.len();

    let mut last_draws = false;
    for _ in 0..r.range(8, 30) {
        let n = r.below(1000);
        let hold = !r.chance(0.94);
        let mut draws = false;
        match n {
            0..=239 if marks => {
                let way = stroke(r, &rects, keep);
                ops.push(Op::Hand(Pen::Marker, way, r.chance(0.2), !hold));
                draws = !hold;
            }
            0..=329 => {
                let way = stroke(r, &rects, keep);
                ops.push(Op::Hand(Pen::Free, way, false, !hold));
                draws = !hold;
            }
            330..=409 => {
                let (a, b) = (any(r), any(r));
                ops.push(Op::Hand([Pen::Arrow, Pen::Box, Pen::Ring][r.below(3) as usize], vec![a, b], r.chance(0.2), !hold));
                draws = !hold;
            }
            410..=519 => {
                let way = cover(r, &rects);
                rects.push(rect_of(&way));
                ops.push(Op::Hand(Pen::Blur, way, false, !hold));
                draws = !hold;
            }
            520..=639 if !calm => {
                // Something is taken and moved.
                let at = if rects.is_empty() || r.chance(0.3) { any(r) } else { mid(rects[r.below(rects.len() as u32) as usize]) };
                let to = (at.0 + r.range(-90, 90) as f32, at.1 + r.range(-60, 60) as f32);
                let way = line(r, at, to, 3, 0.0);
                ops.push(Op::Hand(Pen::Take, way, false, !hold));
            }
            640..=719 if !calm && !rects.is_empty() => {
                // It is taken, and then pulled at a corner or a side.
                let q = rects[r.below(rects.len() as u32) as usize];
                ops.push(Op::Hand(Pen::Take, vec![mid(q)], false, true));
                let at = match r.below(6) {
                    0 => (q.x, q.y),
                    1 => (q.right(), q.bottom()),
                    2 => (q.right(), q.y),
                    3 => (q.x, q.bottom()),
                    4 => (q.right(), q.cy()),
                    _ => (q.cx(), q.y),
                };
                let to = (at.0 + r.range(-70, 70) as f32, at.1 + r.range(-50, 50) as f32);
                let way = line(r, at, to, 3, 0.0);
                ops.push(Op::Hand(Pen::Take, way, r.chance(0.1), !hold));
            }
            720..=769 if crops || !calm => {
                // One edge of what is left is pulled, or it is chosen anew.
                if r.chance(0.6) {
                    let at = match r.below(4) {
                        0 => (keep.x, keep.cy()),
                        1 => (keep.right(), keep.cy()),
                        2 => (keep.cx(), keep.y),
                        _ => (keep.cx(), keep.bottom()),
                    };
                    let by = if calm { r.range(2, 30) as f32 } else { r.range(-40, 40) as f32 };
                    // Calm: only ever smaller.
                    let s = (
                        if at.0 == keep.x {
                            1.0
                        } else if at.0 == keep.right() {
                            -1.0
                        } else {
                            0.0
                        },
                        if at.1 == keep.y {
                            1.0
                        } else if at.1 == keep.bottom() {
                            -1.0
                        } else {
                            0.0
                        },
                    );
                    let to = (at.0 + s.0 * by, at.1 + s.1 * by);
                    ops.push(Op::Hand(Pen::Crop, vec![at, ((at.0 + to.0) / 2.0, (at.1 + to.1) / 2.0), to], false, !hold));
                } else if !calm {
                    cut(r, &mut ops, &mut keep);
                }
            }
            770..=839 if !calm || last_draws => ops.push(Op::Undo),
            840..=889 => ops.push(Op::Redo),
            890..=909 if !calm || last_draws => ops.push(Op::Delete),
            910..=924 => ops.push(Op::Leave),
            925..=934 => ops.push(Op::Deselect),
            935..=949 => ops.push(Op::Look(r.below(4) as usize, r.below(3) as usize)),
            950..=964 => ops.push(Op::Words(any(r), ["abc", "pass word", "x"][r.below(3) as usize])),
            965..=979 => ops.push(Op::Lost),
            980..=989 => ops.push(Op::Reopen([1.0, 1.25, 1.5, 2.0][r.below(4) as usize])),
            _ => ops.push(Op::Export),
        }
        last_draws = draws;
    }
    let end = ops.len();
    ops.extend([Op::Finish, Op::Export, Op::Reopen([1.0, 1.25, 1.5, 2.0][r.below(4) as usize]), Op::Export]);
    Plan { ops, from, end }
}

#[derive(Clone, PartialEq, Debug)]
struct Frame {
    op: usize,
    /// What the screen shows where it counts, what was sent there, and what is kept.
    screen: u64,
    news: u64,
    kept: Option<u64>,
    covers: Vec<Area>,
    keep: Area,
}
fn sum(px: &[u8], w: i32, a: Area) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    each_row(a, w, |r| px[r].hash(&mut h));
    h.finish()
}
struct Run<'a> {
    desk: Desk,
    pic: &'a [u8],
    size: (i32, i32),
    screen: Vec<u8>,
    lines: &'a [Rect],
    t: f32,
    /// Only what is left counts on the screen: beyond it the picture is seen as it is.
    inside: bool,
    frames: Vec<Frame>,
    /// The screen was not what is kept.
    strays: bool,
    op: usize,
    /// The screens themselves, from this op on, for whoever wants to see where they differ.
    keeps: Option<(usize, Vec<Vec<u8>>)>,
}
impl<'a> Run<'a> {
    fn new(pic: &'a [u8], size: (i32, i32), k: f32, lines: &'a [Rect], inside: bool) -> Run<'a> {
        let mut desk = Desk::new(pic, size, k, Look { pen: Pen::Free, ink: 0, size: 1 }, History::default());
        let screen = desk.pixels().to_vec();
        Run { desk, pic, size, screen, lines, t: 0.0, inside, frames: vec![], strays: false, op: 0, keeps: None }
    }
    fn all(&self) -> Area {
        Area::new(0, 0, self.size.0, self.size.1)
    }
    fn note(&mut self, news: u64, kept: Option<u64>) {
        let keep = self.desk.board.keep.meet(self.desk.crop());
        let covers: Vec<Area> = self.desk.board.covers.iter().map(|c| c.at.meet(self.all())).collect();
        let screen = sum(&self.screen, self.size.0, if self.inside { keep } else { self.all() });
        self.frames.push(Frame { op: self.op, screen, news, kept, covers, keep });
        if let Some((from, all)) = &mut self.keeps {
            if self.op >= *from {
                all.push(self.screen.clone());
            }
        }
    }
    /// One picture, as the graphics card gets it.
    fn frame(&mut self) {
        let news = self.desk.paint(self.pic, 8.0, self.lines, false);
        let mut h = std::hash::DefaultHasher::new();
        for c in &news.covers {
            (&c.parts, c.tile.x0, c.tile.y0, c.tile.cell, c.tile.nx, c.tile.ny, &c.tile.bgra).hash(&mut h);
            c.parts.iter().for_each(|p| c.tile.lay(&mut self.screen, self.size.0, *p));
        }
        news.parts.hash(&mut h);
        let from = self.desk.parts();
        for p in &news.parts {
            each_row(*p, self.size.0, |r| self.screen[r.clone()].copy_from_slice(&from[r]));
        }
        self.note(h.finish(), None);
    }
    fn rest(&mut self) {
        for _ in 0..80 {
            if !self.desk.moves() {
                return;
            }
            self.frame();
        }
    }
    fn whole(&mut self) {
        self.screen = self.desk.pixels().to_vec();
        self.note(0, None);
    }
    fn act(&mut self, n: usize, op: &Op) {
        self.op = n;
        match op {
            Op::Hand(pen, way, even, lets_go) => {
                self.desk.take_up(*pen);
                self.frame();
                self.desk.press(way[0], self.t, *even);
                self.frame();
                for p in &way[1..] {
                    self.t += 8.0;
                    self.desk.go(*p, self.t, *even, &blocks);
                    self.frame();
                }
                if *lets_go {
                    self.desk.release(way[way.len() - 1], self.t, *even, &blocks);
                    self.frame();
                    self.rest();
                }
            }
            Op::Undo => self.desk.undo(),
            Op::Redo => self.desk.redo(),
            Op::Delete => self.desk.delete(),
            Op::Leave => _ = self.desk.leave(),
            Op::Deselect => self.desk.deselect(),
            Op::Look(ink, size) => self.desk.change(Look { ink: *ink, size: *size, ..self.desk.look }, &blocks),
            Op::Words(at, text) => {
                self.desk.take_up(Pen::Text);
                self.desk.press(*at, self.t, false);
                if let Did::Write(_) = self.desk.release(*at, self.t, false, &blocks) {
                    self.desk.write(text, &blocks);
                    self.frame();
                }
                self.desk.finish();
            }
            Op::Lost => self.whole(),
            Op::Reopen(k) => {
                self.desk.finish();
                self.frame();
                self.rest();
                self.desk = Desk::new(self.pic, self.size, *k, self.desk.look, self.desk.history.clone());
                self.whole();
            }
            Op::Finish => self.desk.finish(),
            Op::Export => {
                if !self.desk.busy() {
                    let keep = self.desk.history.now.keep(self.size);
                    let kept = self.desk.kept(self.pic);
                    if !self.desk.moves() {
                        // Rounding is all that may be between them.
                        each_row(keep, self.size.0, |r| self.strays |= self.screen[r.clone()].iter().zip(&kept[r]).any(|(a, b)| a.abs_diff(*b) > 1));
                    }
                    self.note(0, Some(sum(&kept, self.size.0, keep)));
                }
            }
        }
        self.frame();
        self.rest();
    }
}

/// What only differs for some runs.
#[derive(Clone, Copy, Default)]
struct Only {
    covers: bool,
    crops: bool,
    unmarked: bool,
}
/// Something else in all of these pixels.
fn other(pic: &[u8], mask: &[bool], r: &mut Rng) -> Vec<u8> {
    let (kind, alpha) = (r.below(4), r.chance(0.1));
    let mut px = pic.to_vec();
    for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate().filter(|(i, _)| mask[*i]) {
        let v = r.next();
        let c = match kind {
            0 => [(v >> 8) as u8, (v >> 16) as u8, (v >> 24) as u8],
            1 => [255, 0, 255],
            2 => [255 - p[0], 255 - p[1], 255 - p[2]],
            _ => [if i / 3 % 2 == 0 { 0 } else { 255 }; 3],
        };
        *p = [c[0], c[1], c[2], if alpha { (v >> 32) as u8 } else { p[3] }];
    }
    px
}

#[derive(Debug)]
#[allow(dead_code)]
struct Fail {
    seed: u64,
    /// Every step counts, or only what there is in the end.
    all_along: bool,
    what: &'static str,
    op: usize,
    doing: String,
    size: (i32, i32),
    k: f32,
    differ: (bool, bool),
    marks: bool,
    at: Option<(i32, i32, usize)>,
}
#[derive(Default)]
struct Tally {
    ran: u64,
    along: u64,
    end: u64,
    empty: u64,
    frames: u64,
}

fn one(seed: u64, only: Only, tell: bool) -> (Tally, Vec<Fail>) {
    let mut r = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ 0xabcd);
    let size = (r.range(150, 380), r.range(100, 250));
    let k = [1.0, 1.25, 1.5, 2.0][r.below(4) as usize];
    let pic = picture(&mut r, size, k);
    let differ = match r.below(3) {
        _ if only.covers => (true, false),
        _ if only.crops => (false, true),
        0 => (true, false),
        1 => (false, true),
        _ => (true, true),
    };
    let (calm, marks) = (r.chance(0.5), !only.unmarked && r.chance(0.8));
    let p = plan(&mut r, size, k, differ.1, calm, marks);
    // Lines of text as they would have been read before anything was covered.
    let lines: Vec<Rect> = (0..r.range(0, 8)).map(|_| rect(r.range(0, size.0) as f32, r.range(0, size.1) as f32, r.range(20, 200) as f32, r.range(8, 22) as f32 * k)).collect();
    let run = |pic: &[u8], keeps: Option<usize>| {
        let mut run = Run::new(pic, size, k, &lines, differ.1);
        run.keeps = keeps.map(|from| (from, vec![]));
        for (n, op) in p.ops.iter().enumerate() {
            run.act(n, op);
        }
        assert!(!run.strays, "seed {seed}: what is kept is not what was seen");
        (run.frames, run.keeps.map(|k| k.1).unwrap_or_default())
    };
    let (a, _) = run(&pic, None);
    let n = (size.0 * size.1) as usize;
    let at = |i: usize| ((i % size.0 as usize) as i32, (i / size.0 as usize) as i32);
    // Covered, or cut off, in every picture from there on.
    let hidden = |from: usize| -> Vec<bool> {
        let mut mask = vec![true; n];
        let mut last: Option<(&Vec<Area>, Area)> = None;
        for f in a.iter().filter(|f| f.op >= from) {
            if last == Some((&f.covers, f.keep)) {
                continue;
            }
            last = Some((&f.covers, f.keep));
            for (i, m) in mask.iter_mut().enumerate().filter(|m| *m.1) {
                let (x, y) = at(i);
                *m = differ.0 && f.covers.iter().any(|c| c.contains(x, y)) || differ.1 && !f.keep.contains(x, y);
            }
        }
        mask
    };
    let mut tally = Tally { ran: 1, frames: a.len() as u64, ..Default::default() };
    let mut fails = vec![];
    let (along, end) = (hidden(p.from), hidden(p.end));
    for (all_along, mask, from) in [(true, &along, p.from), (false, &end, p.end)] {
        if !mask.contains(&true) || !all_along && *mask == along {
            tally.empty += all_along as u64;
            continue;
        }
        *if all_along { &mut tally.along } else { &mut tally.end } += 1;
        let b_pic = other(&pic, mask, &mut Rng(seed ^ 77));
        let (b, _) = run(&b_pic, None);
        assert_eq!(a.len(), b.len(), "seed {seed}: the same was done to both");
        let bad = a.iter().zip(&b).enumerate().filter(|(_, (a, _))| a.op >= from).find(|(_, (a, b))| a != b);
        if let Some((i, (fa, fb))) = bad {
            assert_eq!((&fa.covers, fa.keep), (&fb.covers, fb.keep), "seed {seed}");
            let what = if fa.news != fb.news {
                "what is sent to the screen"
            } else if fa.kept != fb.kept {
                "what is kept"
            } else {
                "the screen"
            };
            let mut found = None;
            if tell || what == "the screen" {
                let ((_, sa), (_, sb)) = (run(&pic, Some(fa.op)), run(&b_pic, Some(fa.op)));
                let first = a.iter().position(|f| f.op >= fa.op).unwrap();
                let (sa, sb) = (&sa[i - first], &sb[i - first]);
                let wrong: Vec<usize> = (0..n).filter(|j| sa[j * 4..j * 4 + 4] != sb[j * 4..j * 4 + 4] && (!differ.1 || fa.keep.contains(at(*j).0, at(*j).1))).collect();
                found = wrong.first().map(|j| (at(*j).0, at(*j).1, wrong.len()));
                if tell {
                    println!("seed {seed}: {what} at frame {i}, op {} {:?}", fa.op, p.ops[fa.op]);
                    println!("  size {size:?} k {k} differ {differ:?} keep {:?} covers {:?}", fa.keep, fa.covers);
                    println!("  {} pixels differ, the first at {found:?}; hidden pixels {}", wrong.len(), mask.iter().filter(|m| **m).count());
                    for j in wrong.iter().take(6) {
                        println!("    {:?}: {:?} / {:?}", at(*j), &sa[j * 4..j * 4 + 4], &sb[j * 4..j * 4 + 4]);
                    }
                    for (n, op) in p.ops.iter().enumerate() {
                        println!(
                            "  {}{n}: {op:?}",
                            if n == p.from {
                                "covers are there > "
                            } else if n == p.end {
                                "the end > "
                            } else {
                                ""
                            }
                        );
                    }
                }
            }
            fails.push(Fail { seed, all_along, what, op: fa.op, doing: format!("{:?}", p.ops[fa.op]).chars().take(60).collect(), size, k, differ, marks, at: found });
        }
    }
    (tally, fails)
}

/// The first four once let something through: a highlighter took its brightness from what was cut off, or was covered beside it. After 301328 the
/// rest of a letter stayed on the screen as it was, because another cover had the same, and in 301666 a pixel was rounded another way
/// because another part of the picture was painted.
#[test]
fn what_is_hidden_is_told_by_nobody() {
    let (all, covers, crops) = (Only::default(), Only { covers: true, ..Default::default() }, Only { crops: true, ..Default::default() });
    let known = [(10, covers), (6, crops), (10, crops), (68, covers), (103, all), (110, all), (113, all), (116, all), (301328, crops), (301666, crops)];
    let next = AtomicU64::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((seed, only)) = known.get(next.fetch_add(1, Relaxed) as usize) {
                    let (_, fails) = one(*seed, *only, false);
                    assert!(fails.is_empty(), "{fails:#?}");
                }
            });
        }
    });
}
#[test]
#[ignore = "takes as long as it is given: SECS"]
fn what_is_hidden_is_in_no_byte_for_long() {
    let num = |n: &str, or: u64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let has = |n: &str| std::env::var_os(n).is_some();
    let only = Only { covers: has("NOCROP"), crops: has("NOCOVER"), unmarked: has("NOMARK") };
    if let Ok(seed) = std::env::var("ONLY") {
        let (_, fails) = one(seed.parse().unwrap(), only, true);
        assert!(fails.is_empty(), "{fails:#?}");
        return;
    }
    let (secs, threads, first) = (num("SECS", 20), num("THREADS", 2), num("SEED", 1));
    let (next, until) = (AtomicU64::new(first), std::time::Instant::now() + std::time::Duration::from_secs(secs));
    let all = Mutex::new((Tally::default(), Vec::<Fail>::new(), Vec::<(u64, String)>::new()));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while std::time::Instant::now() < until {
                    let seed = next.fetch_add(1, Relaxed);
                    let done = std::panic::catch_unwind(|| one(seed, only, false));
                    let mut all = all.lock().unwrap();
                    match done {
                        Ok((t, f)) => {
                            let to = &mut all.0;
                            (to.ran, to.along, to.end, to.empty, to.frames) = (to.ran + t.ran, to.along + t.along, to.end + t.end, to.empty + t.empty, to.frames + t.frames);
                            all.1.extend(f);
                        }
                        Err(e) => all.2.push((seed, e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())),
                    }
                }
            });
        }
    });
    let (t, fails, panics) = all.into_inner().unwrap();
    println!(
        "seeds {first}..{}: {} sequences, {} pictures of them; compared at every step {}, at the end only {}, nothing hidden all along {}",
        next.load(Relaxed),
        t.ran,
        t.frames,
        t.along,
        t.end,
        t.empty
    );
    for f in &fails {
        println!("{f:?}");
    }
    for p in &panics {
        println!("panic, seed {}: {}", p.0, p.1);
    }
    assert!(fails.is_empty() && panics.is_empty(), "{} failures, {} panics", fails.len(), panics.len());
}
fn mid(r: Rect) -> Point {
    (r.cx(), r.cy())
}
