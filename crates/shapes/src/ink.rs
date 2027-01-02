//! What a hand draws: points in, outlines out, and what of it can be grabbed again. Nothing here knows how it gets on a screen.
//!
//! A stroke never lags: its end is exactly the last point, and what is seen while drawing is what stays. So the smoothing looks as far
//! ahead as back, and only the last bit of the line may still move a little. All before that is settled and cut into pieces that never change,
//! so a frame of a long stroke costs as much as one of a short one.
use crate::{rect, Rect};
use std::f32::consts::{PI, SQRT_2, TAU};
use std::sync::{Arc, LazyLock};

pub type Point = (f32, f32);

/// The line is walked in steps this long, in units of the interface.
const STEP: f32 = 2.0;
/// Over this way the speed of the hand is averaged.
const PACE: f32 = 24.0;
/// Points nearer than this to the one before say nothing new.
const NEAR: f32 = 0.4;
/// How many steps to each side the strong smoothing looks, how far around a detail it keeps away, and how gently it comes back.
const REACH: usize = 15;
const WARD: usize = 10;
const SOFT: usize = 6;
/// So many steps before the end nothing changes any more.
const LATE: usize = REACH + WARD + SOFT;
/// Up to here it was the hand that trembled, from twice of it on somebody meant it.
const TREMOR: f32 = 1.2;
/// Steps in a piece.
const PIECE: usize = 48;
/// How far an outline may be beside the true curve, in pixels.
const FINE: f32 = 0.04;

fn apart(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Weights that smooth over n places to each side: twice a bell less a wider one, so that small circles keep their size.
static WEIGHTS: LazyLock<[[f32; REACH + 1]; REACH + 1]> = LazyLock::new(|| {
    std::array::from_fn(|n| {
        let s = n.max(1) as f32 / 3.0;
        let bell = |j: usize, s: f32| (-((j * j) as f32) / (2.0 * s * s)).exp() / s;
        let w: [f32; REACH + 1] = std::array::from_fn(|j| if j <= n { 2.0 * bell(j, s) - bell(j, s * SQRT_2) } else { 0.0 });
        let all = w[0] + 2.0 * w[1..].iter().sum::<f32>();
        w.map(|w| w / all)
    })
});

/// The middle of a line, and how thick it is at each place, where 1 is as thick as was chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace {
    pub at: Vec<Point>,
    pub thick: Vec<f32>,
    /// Once it is larger or smaller than it was drawn.
    first: Option<First>,
}
/// A line as it was drawn. However often its size is changed it is worked out from this, so it neither gets more and more places nor
/// loses its shape.
#[derive(Clone, Debug, PartialEq)]
struct First {
    at: Arc<(Vec<Point>, Vec<f32>)>,
    /// How much larger it is now, and where its corner of the picture has gone.
    by: f32,
    off: Point,
}
/// More places than these no line gets by being made larger.
const PLACES: usize = 20_000;
impl Trace {
    pub fn even(at: Vec<Point>) -> Trace {
        let thick = vec![1.0; at.len()];
        Trace { at, thick, first: None }
    }
    pub fn moved(&self, dx: f32, dy: f32) -> Trace {
        let first = self.first.clone().map(|f| First { off: (f.off.0 + dx, f.off.1 + dy), ..f });
        Trace { at: self.at.iter().map(|p| (p.0 + dx, p.1 + dy)).collect(), thick: self.thick.clone(), first }
    }
    /// The same line with more places on it, so that its pieces are short.
    fn stepped(&self, far: f32) -> Trace {
        let mut out = Trace::default();
        for i in 1..self.at.len() {
            let (a, b) = (self.at[i - 1], self.at[i]);
            let n = (apart(a, b) / far.max(0.5)).ceil().clamp(1.0, 4000.0) as usize;
            for j in 0..n {
                let u = j as f32 / n as f32;
                out.at.push((mix(a.0, b.0, u), mix(a.1, b.1, u)));
                out.thick.push(mix(self.thick[i - 1], self.thick[i], u));
            }
        }
        out.at.extend(self.at.last());
        out.thick.extend(self.thick.last());
        out
    }
    /// Larger or smaller, while `about` stays where it is. The line itself stays as thick, and gets more places if they would be too far apart.
    pub fn scaled(&self, by: f32, about: Point) -> Trace {
        let was = self.first.clone().unwrap_or_else(|| First { at: Arc::new((self.at.clone(), self.thick.clone())), by: 1.0, off: (0.0, 0.0) });
        let all = (was.by * by).clamp(1e-3, 1e3);
        let by = all / was.by;
        let off = (about.0 + (was.off.0 - about.0) * by, about.1 + (was.off.1 - about.1) * by);
        let (places, thick) = &*was.at;
        let at: Vec<Point> = places.iter().map(|p| (off.0 + p.0 * all, off.1 + p.1 * all)).collect();
        let first = Some(First { at: was.at.clone(), by: all, off });
        let last = at.len().saturating_sub(1);
        let n = (all.ceil() as usize).min(PLACES / last.max(1));
        if all <= 1.4 || last < 2 || n < 2 {
            return Trace { at, thick: thick.clone(), first };
        }
        let mut out = Trace { first, ..Trace::default() };
        for i in 0..last {
            let (a, b, c, d) = (at[i.saturating_sub(1)], at[i], at[i + 1], at[(i + 2).min(last)]);
            for j in 0..n {
                let u = j as f32 / n as f32;
                let on = |a: f32, b: f32, c: f32, d: f32| b + u * ((c - a) / 2.0 + u * (a - 2.5 * b + 2.0 * c - d / 2.0 + u * (1.5 * (b - c) + (d - a) / 2.0)));
                out.at.push((on(a.0, b.0, c.0, d.0), on(a.1, b.1, c.1, d.1)));
                out.thick.push(mix(thick[i], thick[i + 1], u));
            }
        }
        out.at.push(at[last]);
        out.thick.push(thick[last]);
        out
    }
    /// How far a point is from the middle of the line.
    pub fn away(&self, p: Point) -> f32 {
        away(p, &self.at)
    }
    /// Around the middle of the line, without its thickness.
    pub fn area(&self) -> Rect {
        around(&self.at)
    }
}
fn away(p: Point, line: &[Point]) -> f32 {
    let Some(first) = line.first() else { return f32::MAX };
    let mut least = apart(p, *first).powi(2);
    for w in line.windows(2) {
        let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let (x, y) = (p.0 - w[0].0, p.1 - w[0].1);
        let t = ((x * dx + y * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
        least = least.min((x - t * dx).powi(2) + (y - t * dy).powi(2));
    }
    least.sqrt()
}
fn around(points: &[Point]) -> Rect {
    let Some(p) = points.first() else { return Rect::default() };
    let (l, t, r, b) = points.iter().fold((p.0, p.1, p.0, p.1), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)));
    rect(l, t, r - l, b - t)
}
/// Around both. Nothing at all does not count.
pub fn both(a: Option<Rect>, b: Rect) -> Rect {
    let Some(a) = a else { return b };
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
}

/// Where the walk along the line is: how far since the last step, how long that took, and the pace, in milliseconds for a unit.
#[derive(Clone, Copy, Debug)]
struct Walk {
    gone: f32,
    took: f32,
    pace: f32,
}
/// A step before it is smoothed.
#[derive(Clone, Copy, Debug)]
struct Step {
    at: Point,
    thick: f32,
    /// How far the gentle smoothing looks here.
    look: usize,
}

/// One stroke while it is made.
#[derive(Clone, Debug)]
pub struct Ink {
    k: f32,
    breathes: bool,
    raw: Vec<Point>,
    /// When the last two of them came.
    when: [f32; 2],
    steps: Vec<Step>,
    /// So many of the steps no later point can move.
    firm: usize,
    kept: Walk,
    walk: Walk,
    trace: Trace,
    done: usize,
    fresh: bool,
    // Kept only so that no frame has to ask for memory.
    near: Vec<Point>,
    much: Vec<Point>,
    differs: Vec<f32>,
    wide: Vec<f32>,
}
impl Ink {
    /// `k`: pixels for a unit of the interface. `breathes`: slower is thicker, as with a pen; a highlighter is even.
    pub fn new(breathes: bool, k: f32) -> Ink {
        let walk = Walk { gone: 0.0, took: 0.0, pace: 1.0 };
        Ink {
            k,
            breathes,
            raw: vec![],
            when: [0.0; 2],
            steps: vec![],
            firm: 0,
            kept: walk,
            walk,
            trace: Trace::default(),
            done: 0,
            fresh: false,
            near: vec![],
            much: vec![],
            differs: vec![],
            wide: vec![],
        }
    }
    pub fn raw(&self) -> &[Point] {
        &self.raw
    }
    /// Another point of the hand, `t` milliseconds after the first. False if it is where the last one was.
    pub fn push(&mut self, p: Point, t: f32) -> bool {
        if self.raw.last().is_some_and(|l| apart(*l, p) < NEAR * self.k) || !(p.0.is_finite() && p.1.is_finite() && t.is_finite()) {
            return false;
        }
        self.raw.push(p);
        self.fresh = true;
        let n = self.raw.len();
        if n == 1 {
            self.when = [t; 2];
            self.put(p);
            self.firm = 1;
            return true;
        }
        self.steps.truncate(self.firm);
        self.walk = self.kept;
        if n > 2 {
            self.lay(n - 3, self.when[1] - self.when[0]);
            self.firm = self.steps.len();
            self.kept = self.walk;
        }
        self.when = [self.when[1], t];
        self.lay(n - 2, self.when[1] - self.when[0]);
        let last = self.steps.len() - 1;
        if last >= self.firm && apart(self.steps[last].at, p) < STEP * self.k * 0.5 {
            self.steps[last].at = p;
        } else {
            self.put(p);
        }
        true
    }
    fn put(&mut self, at: Point) {
        let v = 1.0 / self.walk.pace;
        let (thick, look) = if self.breathes { (1.16 - 0.42 * v / (v + 1.0), (6.0 - 2.0 * v / (v + 0.8)).round() as usize) } else { (1.0, 9) };
        self.steps.push(Step { at, thick, look });
    }
    /// The curve from one point to the next, in even steps.
    fn lay(&mut self, i: usize, took: f32) {
        let raw = &self.raw;
        let past = |a: Point, b: Point| (2.0 * a.0 - b.0, 2.0 * a.1 - b.1);
        let (b, c) = (raw[i], raw[i + 1]);
        let a = if i == 0 { past(b, c) } else { raw[i - 1] };
        let d = raw.get(i + 2).copied().unwrap_or_else(|| past(c, b));
        let far = apart(b, c);
        // Centripetal: it goes through all points, and never in a loop between two of them.
        let root = |p, q| apart(p, q).sqrt().max(1e-3);
        let (e, f, g) = (root(a, b), root(b, c), root(c, d));
        let lean = |a: f32, b: f32, c: f32, d: f32| {
            let m = (c - b) / f;
            (((b - a) / e - (c - a) / (e + f) + m) * f, (m - (d - b) / (f + g) + (d - c) / g) * f)
        };
        let (mx, my) = (lean(a.0, b.0, c.0, d.0), lean(a.1, b.1, c.1, d.1));
        let step = STEP * self.k;
        let parts = (far / step).ceil().clamp(1.0, 200.0) as usize;
        let pace = took.max(0.0) / far;
        let ease = 1.0 - (-STEP / PACE).exp();
        let mut p = b;
        for s in 1..=parts {
            let u = s as f32 / parts as f32;
            let (u2, u3) = (u * u, u * u * u);
            let h = [2.0 * u3 - 3.0 * u2 + 1.0, u3 - 2.0 * u2 + u, 3.0 * u2 - 2.0 * u3, u3 - u2];
            let q = (h[0] * b.0 + h[1] * mx.0 + h[2] * c.0 + h[3] * mx.1, h[0] * b.1 + h[1] * my.0 + h[2] * c.1 + h[3] * my.1);
            let mut left = apart(p, q);
            while self.walk.gone + left >= step {
                let go = step - self.walk.gone;
                let z = if left > 0.0 { go / left } else { 0.0 };
                p = (mix(p.0, q.0, z), mix(p.1, q.1, z));
                left -= go;
                let took = self.walk.took + go * pace;
                self.walk.pace += ((took / STEP).clamp(0.05, 8.0) - self.walk.pace) * ease;
                self.walk.gone = 0.0;
                self.walk.took = 0.0;
                self.put(p);
            }
            self.walk.gone += left;
            self.walk.took += left * pace;
            p = q;
        }
    }
    /// Beyond an end the line goes on as its reflection, so the end stays exactly where the hand is.
    fn mean(&self, i: usize, look: usize) -> Point {
        let last = self.steps.len() - 1;
        let look = look.min(last);
        let w = &WEIGHTS[look];
        let s = &self.steps;
        let mut p = (s[i].at.0 * w[0], s[i].at.1 * w[0]);
        if i >= look && i + look <= last {
            for j in 1..=look {
                let (a, b) = (s[i - j].at, s[i + j].at);
                p.0 += (a.0 + b.0) * w[j];
                p.1 += (a.1 + b.1) * w[j];
            }
            return p;
        }
        let mirror = |e: Point, a: Point| (2.0 * e.0 - a.0, 2.0 * e.1 - a.1);
        for (j, w) in w.iter().enumerate().take(look + 1).skip(1) {
            let a = if j > i { mirror(s[0].at, s[j - i].at) } else { s[i - j].at };
            let b = if i + j > last { mirror(s[last].at, s[2 * last - i - j].at) } else { s[i + j].at };
            p.0 += (a.0 + b.0) * w;
            p.1 += (a.1 + b.1) * w;
        }
        p
    }
    /// The line as it is now. Once for each frame is enough, however many points came since.
    ///
    /// It is smoothed twice, little and much. Where both are nearly the same the hand only trembled, and it is much; where they are not
    /// somebody meant that corner or that small letter, and there and around it it is little.
    pub fn trace(&mut self) -> &Trace {
        if !std::mem::take(&mut self.fresh) {
            return &self.trace;
        }
        let (n, was) = (self.steps.len(), self.done);
        let (a, b) = (was.saturating_sub(WARD + SOFT), was.saturating_sub(SOFT));
        let (mut near, mut much, mut differs, mut wide) = (std::mem::take(&mut self.near), std::mem::take(&mut self.much), std::mem::take(&mut self.differs), std::mem::take(&mut self.wide));
        near.clear();
        much.clear();
        differs.clear();
        wide.clear();
        for i in a..n {
            let (p, q) = (self.mean(i, self.steps[i].look), self.mean(i, REACH));
            near.push(p);
            much.push(q);
            differs.push(apart(p, q) / self.k);
        }
        wide.extend((b..n).map(|i| differs[i.saturating_sub(WARD).max(a) - a..(i + WARD + 1).min(n) - a].iter().copied().fold(0.0, f32::max)));
        self.trace.at.truncate(was);
        self.trace.thick.truncate(was);
        for i in was..n {
            let (mut d, mut all) = (0.0, 0.0);
            for j in i.saturating_sub(SOFT)..=(i + SOFT).min(n - 1) {
                let w = (SOFT + 1 - i.abs_diff(j)) as f32;
                d += wide[j - b] * w;
                all += w;
            }
            let u = ((d / all - TREMOR) / TREMOR).clamp(0.0, 1.0);
            let w = 1.0 - u * u * (3.0 - 2.0 * u);
            let (p, q) = (near[i - a], much[i - a]);
            self.trace.at.push((mix(p.0, q.0, w), mix(p.1, q.1, w)));
            self.trace.thick.push(self.steps[i].thick);
        }
        self.done = was.max(self.firm.saturating_sub(LATE));
        (self.near, self.much, self.differs, self.wide) = (near, much, differs, wide);
        &self.trace
    }
    /// So many places of the line are as they will stay.
    pub fn done(&self) -> usize {
        self.done
    }
}

/// A closed outline to fill, by the winding rule, and the box around it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub outline: Vec<Point>,
    pub area: Rect,
}
impl Piece {
    fn of(t: &Trace, half: f32, (from, to): (usize, usize), round: (bool, bool)) -> Piece {
        let mut outline = vec![];
        self::outline(t, half, (from, to), round, &mut outline);
        Piece { area: around(&outline), outline }
    }
}

/// The outline of a line from one place to another, `half` its thickness to each side. `round`: whether its ends are. Every part of it goes
/// round the same way, so by the winding rule there is never a hole in it, however tight it turns.
pub fn outline(t: &Trace, half: f32, (from, to): (usize, usize), round: (bool, bool), out: &mut Vec<Point>) {
    let arc = |out: &mut Vec<Point>, c: Point, r: f32, begin: f32, turn: f32| {
        let n = (turn.abs() / (2.0 * (1.0 - (FINE / r).min(1.0)).acos())).ceil().max(1.0) as usize;
        out.extend((0..=n).map(|i| (begin + turn * i as f32 / n as f32).sin_cos()).map(|(s, x)| (c.0 + r * x, c.1 + r * s)));
    };
    if t.at.is_empty() || half <= 0.0 {
        return;
    }
    let (mut u, mut long, mut first) = ((0.0f32, 0.0f32), 0.0f32, true);
    let mut back: Vec<Point> = Vec::with_capacity(to + 1 - from);
    for i in from..=to {
        let (c, r) = (t.at[i], (t.thick[i] * half).max(0.01));
        let (mut v, mut l) = (u, long);
        if i < to {
            let d = (t.at[i + 1].0 - c.0, t.at[i + 1].1 - c.1);
            let far = d.0.hypot(d.1);
            if far >= 1e-3 {
                v = (d.0 / far, d.1 / far);
                l = far;
            } else if i + 1 < to || first {
                continue;
            }
        }
        let side = |v: Point, r: f32| (c.0 - v.1 * r, c.1 + v.0 * r);
        if first {
            if i == to {
                return arc(out, c, r, 0.0, TAU);
            }
            first = false;
            if round.0 {
                arc(out, c, r, v.0.atan2(-v.1) + PI, -PI);
            } else {
                out.push(side(v, r));
                back.push(side(v, -r));
            }
        } else if i == to {
            if round.1 {
                arc(out, c, r, u.0.atan2(-u.1), -PI);
            } else {
                out.extend([side(u, r), side(u, -r)]);
            }
        } else {
            let turn = (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1);
            if turn.abs() < 0.15 && turn.abs() * r < 0.9 * l.min(long) {
                let m = (u.0 + v.0, u.1 + v.1);
                let h = r / m.0.hypot(m.1);
                out.push(side(m, h));
                back.push(side(m, -h));
            } else {
                // Inside it goes over the middle, outside around it.
                let (g, s) = (u.0.atan2(-u.1), turn.signum());
                let (inside, outside) = if turn > 0.0 { (&mut *out, &mut back) } else { (&mut back, &mut *out) };
                inside.extend([side(u, s * r), c, side(v, s * r)]);
                arc(outside, c, r, if turn > 0.0 { g + PI } else { g }, turn);
            }
        }
        (u, long) = (v, l);
    }
    out.extend(back.iter().rev());
}
/// All of a line. The pieces overlap by one step, so no light comes through between them.
pub fn pieces(t: &Trace, half: f32) -> Vec<Piece> {
    let last = t.at.len().saturating_sub(1);
    let mut out = vec![];
    let mut from = 0;
    loop {
        let end = from + PIECE + 1 >= last;
        out.push(Piece::of(t, half, (from, if end { last } else { from + PIECE + 1 }), (from == 0, end)));
        if end {
            return out;
        }
        from += PIECE;
    }
}

/// A stroke on its way to the screen: `settled` never changes again, only the `tail` is made anew.
#[derive(Clone, Debug)]
pub struct Live {
    pub ink: Ink,
    pub half: f32,
    pub settled: Vec<Piece>,
    pub tail: Piece,
}
impl Live {
    pub fn new(ink: Ink, half: f32) -> Live {
        Live { ink, half, settled: vec![], tail: Piece::default() }
    }
    /// Once for each frame, after all points that came since the last. Only what lies in the box it gives back looks different now.
    pub fn frame(&mut self) -> Rect {
        self.ink.trace();
        let (t, last) = (&self.ink.trace, self.ink.trace.at.len().saturating_sub(1));
        let mut dirty = (!self.tail.outline.is_empty()).then_some(self.tail.area);
        while self.ink.done > (self.settled.len() + 1) * PIECE + 1 {
            let from = self.settled.len() * PIECE;
            let p = Piece::of(t, self.half, (from, from + PIECE + 1), (from == 0, false));
            dirty = Some(both(dirty, p.area));
            self.settled.push(p);
        }
        let from = self.settled.len() * PIECE;
        self.tail.outline.clear();
        outline(t, self.half, (from, last), (from == 0, true), &mut self.tail.outline);
        self.tail.area = around(&self.tail.outline);
        both(dirty, self.tail.area)
    }
}

/// The straight line a gesture could have meant: from where it began to where it was farthest from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Straight {
    pub from: Point,
    pub way: Point,
    pub far: f32,
    /// It hardly leaves that line.
    pub nearly: bool,
}
/// `was`: it was one a moment ago. Then it stays one a little longer, or it would go to and fro.
pub fn straight(raw: &[Point], was: bool, k: f32) -> Option<Straight> {
    let from = *raw.first()?;
    let far = raw.iter().map(|p| apart(*p, from)).enumerate().fold((0, 0.0), |m, d| if d.1 > m.1 { d } else { m });
    if far.1 < 1.0 {
        return None;
    }
    let (end, far) = (raw[far.0], far.1);
    let way = ((end.0 - from.0) / far, (end.1 - from.1) / far);
    let off = raw.iter().map(|p| ((p.0 - from.0) * way.1 - (p.1 - from.1) * way.0).abs()).fold(0.0, f32::max);
    let may = (0.07 * far).clamp(5.0 * k, 14.0 * k) * if was { 1.25 } else { 1.0 };
    Some(Straight { from, way, far, nearly: off <= may })
}
/// A line laid on the straight one between two points, by so much: 0 as it was drawn, 1 straight and as thick everywhere.
pub fn laid(t: &Trace, a: Point, b: Point, much: f32) -> Trace {
    let d = apart(a, b).max(1e-6);
    let w = ((b.0 - a.0) / d, (b.1 - a.1) / d);
    let at = t.at.iter().map(|p| {
        let on = (p.0 - a.0) * w.0 + (p.1 - a.1) * w.1;
        (mix(p.0, a.0 + w.0 * on, much), mix(p.1, a.1 + w.1 * on, much))
    });
    Trace { at: at.collect(), thick: t.thick.iter().map(|f| mix(*f, 1.0, much)).collect(), first: None }
}

/// How an arrow lies. `bend`: how far its middle is beside the straight way, in lengths of that; to the right of it is below nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrow {
    pub from: Point,
    pub to: Point,
    pub bend: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Arrowed {
    pub shaft: Trace,
    pub head: Trace,
    /// Where it is taken to bend it.
    pub middle: Point,
    pub long: f32,
}
impl Arrow {
    /// Part of a circle with a head that grows with the line, but never beyond half of a short arrow. None if it is only a point.
    pub fn lines(&self, size: f32, k: f32) -> Option<Arrowed> {
        let (a, b) = (self.from, self.to);
        let (dx, dy, d) = (b.0 - a.0, b.1 - a.1, apart(a, b));
        if d < 1e-3 {
            return None;
        }
        let s = self.bend * d;
        let bent = (s.abs() >= 0.3 * k).then(|| {
            let r = (d * d / 4.0 + s * s) / (2.0 * s.abs());
            let turn = 4.0 * (2.0 * s.abs()).atan2(d) * s.signum();
            let n = (-dy / d, dx / d);
            let out = s - s.signum() * r;
            let c = ((a.0 + b.0) / 2.0 + n.0 * out, (a.1 + b.1) / 2.0 + n.1 * out);
            (r, turn, c, (a.1 - c.1).atan2(a.0 - c.0))
        });
        let long = bent.map_or(d, |(r, turn, ..)| r * turn.abs());
        let at = |u: f32| match bent {
            _ if u >= 1.0 => b,
            None => (a.0 + dx * u, a.1 + dy * u),
            Some((r, turn, c, g)) => (c.0 + r * (g - turn * u).cos(), c.1 + r * (g - turn * u).sin()),
        };
        let n = if bent.is_some() { (long / (3.0 * k)).ceil().clamp(1.0, 400.0) as usize } else { 1 };
        let head = (8.0 * k + 2.6 * size).min(long * 0.45);
        // It points the way the line goes just before its end, not the way of the very last bit.
        let before = at((1.0 - head * 0.62 / long).max(0.0));
        let g = (b.1 - before.1).atan2(b.0 - before.0);
        let wing = |turn: f32| (b.0 + head * (g + turn).cos(), b.1 + head * (g + turn).sin());
        const WING: f32 = 2.53;
        Some(Arrowed { shaft: Trace::even((0..=n).map(|i| at(i as f32 / n as f32)).collect()), head: Trace::even(vec![wing(WING), b, wing(-WING)]), middle: at(0.5), long })
    }
}

/// What part of a thing is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// All of it, to move it.
    All,
    From,
    To,
    Middle,
    /// An edge or a corner: -1, 0 or 1 across and down.
    Side(i8, i8),
}
/// Something that lies on the picture. How thick it is, is told to whoever asks, since that can be changed later.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    Free(Trace),
    /// A stroke that was straight.
    Line(Point, Point),
    Arrow(Arrow),
    Box(Rect),
    Ring(Rect),
    /// Everything in it belongs to it, as with a blur.
    Area(Rect),
    /// A few words, in the box around them. They get larger and smaller as a whole.
    Words(Rect),
}
/// Between two points, whichever came first. `even`: as wide as high.
pub fn between(a: Point, b: Point, even: bool) -> Rect {
    let (mut w, mut h) = (b.0 - a.0, b.1 - a.1);
    if even {
        let m = w.abs().max(h.abs());
        (w, h) = (m.copysign(w), m.copysign(h));
    }
    rect(a.0.min(a.0 + w), a.1.min(a.1 + h), w.abs(), h.abs())
}
/// The same way, but only in one of 24 directions.
pub fn turned(a: Point, b: Point) -> Point {
    let (d, part) = (apart(a, b), PI / 12.0);
    let g = ((b.1 - a.1).atan2(b.0 - a.0) / part).round() * part;
    (a.0 + d * g.cos(), a.1 + d * g.sin())
}
impl Form {
    /// What is filled for it. An area and words have nothing: whoever draws has something else for those.
    pub fn pieces(&self, size: f32, k: f32) -> Vec<Piece> {
        match self {
            Form::Free(t) => pieces(t, size / 2.0),
            Form::Line(a, b) => pieces(&Trace::even(vec![*a, *b]).stepped(2.0 * k), size / 2.0),
            Form::Arrow(a) => a.lines(size, k).map_or(vec![], |l| [&l.shaft, &l.head].into_iter().flat_map(|t| pieces(&t.stepped(2.0 * k), size / 2.0)).collect()),
            Form::Box(r) => boxed(*r, CORNER * k, size / 2.0),
            Form::Ring(r) => ringed(*r, size / 2.0, k),
            Form::Area(_) | Form::Words(_) => vec![],
        }
    }
    /// The frame around it while it is held. None for what is held by its ends.
    pub fn frame(&self, size: f32, k: f32) -> Option<Rect> {
        match self {
            Form::Free(t) => Some(t.area().inset(-size / 2.0 - 5.0 * k, -size / 2.0 - 5.0 * k)),
            Form::Box(r) | Form::Ring(r) | Form::Area(r) => Some(*r),
            Form::Words(r) => Some(r.inset(-5.0 * k, -2.0 * k)),
            Form::Line(..) | Form::Arrow(_) => None,
        }
    }
    /// Does a pointer there mean this? `slack`: it need not be on the line itself.
    pub fn touches(&self, p: Point, size: f32, slack: f32, k: f32) -> bool {
        let t = size / 2.0 + slack;
        match self {
            Form::Free(l) => l.area().inset(-t, -t).contains(p.0, p.1) && l.away(p) < t,
            Form::Line(a, b) => away(p, &[*a, *b]) < t,
            Form::Arrow(a) => a.lines(size, k).is_some_and(|l| l.shaft.away(p).min(l.head.away(p)) < t),
            Form::Box(r) => r.inset(-t, -t).contains(p.0, p.1) && !(r.w > 2.0 * t && r.h > 2.0 * t && r.inset(t, t).contains(p.0, p.1)),
            Form::Ring(r) => {
                let (a, b, x, y) = ((r.w / 2.0).max(0.5), (r.h / 2.0).max(0.5), p.0 - r.cx(), p.1 - r.cy());
                let e = (x / a).powi(2) + (y / b).powi(2) - 1.0;
                e.abs() / (2.0 * (x / a / a).hypot(y / b / b)).max(1e-6) < t
            }
            Form::Area(r) => r.contains(p.0, p.1),
            Form::Words(r) => r.inset(-5.0 * k, -2.0 * k).contains(p.0, p.1),
        }
    }
    /// Where it can be taken, with what that does.
    pub fn grips(&self, size: f32, k: f32) -> Vec<(Grip, Point)> {
        match self {
            Form::Line(a, b) => vec![(Grip::From, *a), (Grip::To, *b)],
            Form::Arrow(a) => {
                let mut v = vec![(Grip::From, a.from), (Grip::To, a.to)];
                v.extend(a.lines(size, k).filter(|l| l.long > 34.0 * k).map(|l| (Grip::Middle, l.middle)));
                v
            }
            _ => {
                let r = self.frame(size, k).unwrap_or_default();
                [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(x, y)| (Grip::Side(x, y), (if x < 0 { r.x } else { r.right() }, if y < 0 { r.y } else { r.bottom() }))).to_vec()
            }
        }
    }
    /// What a press there takes hold of, if this is the thing that is selected: the nearest of its ends or corners, then the edges of an
    /// area, then all of it.
    pub fn grab(&self, p: Point, size: f32, k: f32) -> Option<Grip> {
        let near = self.grips(size, k).into_iter().map(|(g, at)| (g, apart(at, p))).filter(|g| g.1 < 13.0 * k).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((g, _)) = near {
            return Some(g);
        }
        if let Form::Area(r) = self {
            let m = 6.0 * k;
            if r.inset(-m, -m).contains(p.0, p.1) {
                let side = |v: f32, a: f32, b: f32| if (v - a).abs() < m { -1 } else { i8::from((v - b).abs() < m) };
                let (x, y) = (side(p.0, r.x, r.right()), side(p.1, r.y, r.bottom()));
                if x != 0 || y != 0 {
                    return Some(Grip::Side(x, y));
                }
            }
        }
        self.touches(p, size, 7.0 * k, k).then_some(Grip::All)
    }
    pub fn moved(&self, dx: f32, dy: f32) -> Form {
        let to = |p: &Point| (p.0 + dx, p.1 + dy);
        match self {
            Form::Free(t) => Form::Free(t.moved(dx, dy)),
            Form::Line(a, b) => Form::Line(to(a), to(b)),
            Form::Arrow(a) => Form::Arrow(Arrow { from: to(&a.from), to: to(&a.to), ..*a }),
            Form::Box(r) => Form::Box(r.offset(dx, dy)),
            Form::Ring(r) => Form::Ring(r.offset(dx, dy)),
            Form::Area(r) => Form::Area(r.offset(dx, dy)),
            Form::Words(r) => Form::Words(r.offset(dx, dy)),
        }
    }
    /// It as it was when it was taken, with what is held brought to `p`; for all of it that is how far it went. `even`: Shift is down.
    pub fn dragged(&self, grip: Grip, p: Point, even: bool, size: f32, k: f32) -> Form {
        let pull = |from: Point| if even { turned(from, p) } else { p };
        match (self, grip) {
            (_, Grip::All) => self.moved(p.0, p.1),
            (Form::Line(_, b), Grip::From) => Form::Line(pull(*b), *b),
            (Form::Line(a, _), Grip::To) => Form::Line(*a, pull(*a)),
            (Form::Arrow(a), Grip::From) => Form::Arrow(Arrow { from: pull(a.to), ..*a }),
            (Form::Arrow(a), Grip::To) => Form::Arrow(Arrow { to: pull(a.from), ..*a }),
            (Form::Arrow(a), Grip::Middle) => {
                let (dx, dy, d) = (a.to.0 - a.from.0, a.to.1 - a.from.1, apart(a.from, a.to).max(1.0));
                let s = ((p.1 - (a.from.1 + a.to.1) / 2.0) * dx - (p.0 - (a.from.0 + a.to.0) / 2.0) * dy) / d;
                // Near the straight way it is straight, and leaves it without a jump.
                let s = (s.abs() - 4.0 * k).max(0.0).copysign(s);
                Form::Arrow(Arrow { bend: (s / d).clamp(-1.1, 1.1), ..*a })
            }
            (Form::Free(t), Grip::Side(x, y)) => {
                let (by, still) = drawn_out(self.frame(size, k).unwrap_or_default(), (x, y), p);
                Form::Free(t.scaled(by, still))
            }
            (Form::Words(r), Grip::Side(x, y)) => {
                let (by, still) = drawn_out(self.frame(size, k).unwrap_or_default(), (x, y), p);
                Form::Words(rect(still.0 + (r.x - still.0) * by, still.1 + (r.y - still.1) * by, r.w * by, r.h * by))
            }
            (Form::Box(r), Grip::Side(x, y)) => Form::Box(resized(*r, (x, y), p, even)),
            (Form::Ring(r), Grip::Side(x, y)) => Form::Ring(resized(*r, (x, y), p, even)),
            (Form::Area(r), Grip::Side(x, y)) => Form::Area(resized(*r, (x, y), p, even)),
            _ => self.clone(),
        }
    }
}
/// How much larger all of it gets when one of its corners is brought to `p`, and the corner that stays.
fn drawn_out(r: Rect, (x, y): (i8, i8), p: Point) -> (f32, Point) {
    let still = (if x < 0 { r.right() } else { r.x }, if y < 0 { r.bottom() } else { r.y });
    let (dx, dy) = (if x < 0 { -r.w } else { r.w }, if y < 0 { -r.h } else { r.h });
    ((((p.0 - still.0) * dx + (p.1 - still.1) * dy) / (dx * dx + dy * dy).max(1e-6)).max(0.12), still)
}
/// How round the corners of a box are, in units of the interface.
const CORNER: f32 = 9.0;
/// The line of a box in small pieces, so that a large one that moves is little to paint. Each reaches a little into the next.
fn boxed(r: Rect, round: f32, half: f32) -> Vec<Piece> {
    let round = round.min(r.w / 2.0).min(r.h / 2.0).max(0.01);
    let n = ((round + half) * 1.2).ceil().clamp(4.0, 60.0) as usize;
    let line = |at: Vec<Point>| Piece::of(&Trace::even(at.clone()), half, (0, at.len() - 1), (false, false));
    let long = |side: f32| (side - 2.0 * round).max(0.0).min(half.max(1.0));
    let mut out = vec![];
    let corners = [(r.x + round, r.y + round), (r.right() - round, r.y + round), (r.right() - round, r.bottom() - round), (r.x + round, r.bottom() - round)];
    for (i, c) in corners.into_iter().enumerate() {
        let begin = PI + i as f32 * PI / 2.0;
        let on = |u: f32| (begin + PI / 2.0 * u).sin_cos();
        let mut at: Vec<Point> = (0..=n).map(|j| on(j as f32 / n as f32)).map(|(s, x)| (c.0 + round * x, c.1 + round * s)).collect();
        // It goes on straight for a bit on both sides, as far as there is a side.
        let (first, last, (s, x)) = (at[0], at[n], on(0.0));
        let (before, after) = if i % 2 == 0 { (long(r.h), long(r.w)) } else { (long(r.w), long(r.h)) };
        at.insert(0, (first.0 + s * before, first.1 - x * before));
        at.push((last.0 - x * after, last.1 - s * after));
        out.push(line(at));
    }
    let (x, y, w, h) = (r.x + round, r.y + round, r.w - 2.0 * round, r.h - 2.0 * round);
    if w > 0.0 {
        out.extend([r.y, r.bottom()].map(|y| line(vec![(x, y), (x + w, y)])));
    }
    if h > 0.0 {
        out.extend([r.x, r.right()].map(|x| line(vec![(x, y), (x, y + h)])));
    }
    out
}
/// The same for a ring.
fn ringed(r: Rect, half: f32, k: f32) -> Vec<Piece> {
    const PARTS: usize = 16;
    let (a, b) = ((r.w / 2.0).max(0.5), (r.h / 2.0).max(0.5));
    let each = ((a.max(b) / k).sqrt() * 0.9).ceil().clamp(4.0, 30.0) as usize;
    let at = |i: usize| {
        let (s, c) = (TAU * i as f32 / (PARTS * each) as f32).sin_cos();
        (r.cx() + a * c, r.cy() + b * s)
    };
    (0..PARTS).map(|p| Trace::even((p * each..=(p + 1) * each + 1).map(at).collect())).map(|t| Piece::of(&t, half, (0, each + 1), (false, false))).collect()
}
fn resized(r: Rect, (x, y): (i8, i8), p: Point, even: bool) -> Rect {
    let still = (if x < 0 { r.right() } else { r.x }, if y < 0 { r.bottom() } else { r.y });
    let new = between(still, p, even && x != 0 && y != 0);
    rect(if x == 0 { r.x } else { new.x }, if y == 0 { r.y } else { new.y }, if x == 0 { r.w } else { new.w }, if y == 0 { r.h } else { new.h })
}

#[cfg(test)]
mod tests;
