// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The block of butter while Start opens and closes: five ways, drawn pixel by pixel on the grid of its own size. A pose
//! is a few numbers, and every picture is painted anew from them; nothing is ever turned or stretched as a picture.
//! `docs/identity/start-motion` has the study these come from. At rest it is the very drawing of `res/pixel/block-*.txt`.
use crate::config::StartMotion as Way;

/// Letters of the palette in `shell/logo.rs`; `.` is nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}
impl Grid {
    fn new(w: i32, h: i32) -> Grid {
        Grid { w, h, px: vec![b'.'; (w * h) as usize] }
    }
    pub fn at(&self, x: i32, y: i32) -> u8 {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            self.px[(y * self.w + x) as usize]
        } else {
            b'.'
        }
    }
    fn set(&mut self, x: i32, y: i32, c: u8) {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            self.px[(y * self.w + x) as usize] = c;
        }
    }
    /// How far what is painted leaves the square in the middle: left, up, right, down.
    pub fn over(&self, room: i32) -> [i32; 4] {
        let mut o = [i32::MIN; 4];
        for (i, _) in self.px.iter().enumerate().filter(|p| *p.1 != b'.') {
            let (x, y) = (i as i32 % self.w, i as i32 / self.w);
            for (o, v) in o.iter_mut().zip([room - x, room - y, x + 1 + room - self.w, y + 1 + room - self.h]) {
                *o = v.max(*o);
            }
        }
        o
    }
}

/// How far it may leave its square, in its own pixels: over its top, under its foot, and to its sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    pub up: i32,
    pub down: i32,
    pub side: i32,
}
impl Reach {
    /// As far as it goes if nothing is in the way.
    pub fn free(n: i32) -> Reach {
        Reach { up: (n * 5 + 11) / 22, down: (n * 3 + 21) / 22, side: (n * 4 + 11) / 22 }
    }
    pub fn within(self, o: Reach) -> Reach {
        Reach { up: self.up.min(o.up).max(0), down: self.down.min(o.down).max(0), side: self.side.min(o.side).max(0) }
    }
}
/// What is left empty around the block for that.
pub fn room(n: i32) -> i32 {
    (n * 6 + 21) / 22 + 1
}

/// In pixels and steps of the block of 22.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    /// Pixels more on each side, and in height.
    wide: f32,
    tall: f32,
    /// Off the ground, and pushed aside.
    up: f32,
    left: f32,
    /// How many steps further on the paper ends.
    tear: f32,
    /// The paper as a flap: how long, and its angle. 0 is straight up, 90 laid back; below 0 it leans over the butter.
    flap: Option<(f32, f32)>,
    /// How many steps thick, and how far out.
    slice: Option<(f32, f32)>,
    /// Where the roll lies, and its radius.
    curl: Option<(f32, f32)>,
    /// How far the top has run down the faces, 0 to 1, and how much lies on the ground.
    drip: f32,
    pool: f32,
    /// Where a light passes over the top.
    glint: Option<f32>,
    /// Wrapped in all of its paper, and how much of that is gone, 0 to 1, from the butter's end on.
    peel: Option<f32>,
    /// The paper is torn at its upper right corner, and butter comes out there.
    nick: bool,
}
const P: Pose = Pose { wide: 0.0, tall: 0.0, up: 0.0, left: 0.0, tear: 0.0, flap: None, slice: None, curl: None, drip: 0.0, pool: 0.0, glint: None, peel: None, nick: false };

/// Milliseconds and what is seen for so long. After the last of `open` it stays `held`, after the last of `close` it rests.
struct Way5 {
    hover: Pose,
    held: Pose,
    open: &'static [(u16, Pose)],
    close: &'static [(u16, Pose)],
}
const MELT: Way5 = Way5 {
    hover: Pose { drip: 0.12, glint: Some(5.0), ..P },
    held: Pose { tall: -2.0, drip: 1.0, pool: 2.0, ..P },
    open: &[
        (40, Pose { drip: 0.12, glint: Some(5.0), ..P }),
        (40, Pose { drip: 0.35, ..P }),
        (40, Pose { drip: 0.65, tall: -1.0, ..P }),
        (50, Pose { drip: 0.95, tall: -1.0, pool: 0.8, ..P }),
        (60, Pose { drip: 1.0, tall: -2.0, pool: 1.7, ..P }),
        (60, Pose { drip: 1.0, tall: -3.0, pool: 2.5, ..P }),
    ],
    close: &[
        (40, Pose { drip: 0.6, tall: -1.0, pool: 0.8, ..P }),
        (40, Pose { drip: 0.2, tall: 1.0, wide: -1.0, ..P }),
        (40, Pose { tall: 1.0, glint: Some(5.0), ..P }),
        (40, Pose { glint: Some(7.0), ..P }),
    ],
};
const PAPER: Way5 = Way5 {
    hover: Pose { tear: -0.5, flap: Some((2.0, 5.0)), ..P },
    held: Pose { tear: -0.5, flap: Some((3.0, 45.0)), ..P },
    open: &[
        (40, Pose { tear: 0.5, tall: -1.0, ..P }),
        (30, Pose { flap: Some((2.0, -20.0)), ..P }),
        (30, Pose { tear: -0.5, flap: Some((4.0, 0.0)), ..P }),
        (40, Pose { tear: -1.0, flap: Some((5.0, 25.0)), tall: 1.0, ..P }),
        (40, Pose { tear: -1.5, flap: Some((5.0, 55.0)), ..P }),
        (50, Pose { tear: -1.0, flap: Some((5.0, 85.0)), ..P }),
        (50, Pose { tear: -0.5, flap: Some((3.0, 65.0)), ..P }),
    ],
    close: &[
        (30, Pose { tear: -0.5, flap: Some((4.0, 10.0)), ..P }),
        (30, Pose { tear: -0.5, flap: Some((5.0, -20.0)), ..P }),
        (30, Pose { flap: Some((4.0, -60.0)), ..P }),
        (50, Pose { tear: 1.0, tall: -1.0, ..P }),
        (40, Pose { tear: 0.5, ..P }),
    ],
};
/// The rest of the block gives way to the other side, so the two stay in the middle and off the neighbour.
const SLICE: Way5 = Way5 {
    hover: Pose { slice: Some((2.0, 0.5)), ..P },
    held: Pose { slice: Some((2.0, 2.0)), left: 1.0, ..P },
    open: &[
        (40, Pose { tall: -1.0, wide: 1.0, ..P }),
        (30, Pose { slice: Some((2.0, 0.5)), tall: -1.0, ..P }),
        (30, Pose { slice: Some((2.0, 1.5)), left: 1.0, ..P }),
        (40, Pose { slice: Some((2.0, 2.5)), left: 1.0, ..P }),
        (50, Pose { slice: Some((2.0, 3.0)), left: 2.0, ..P }),
        (40, Pose { slice: Some((2.0, 2.5)), left: 1.0, ..P }),
        (40, Pose { slice: Some((2.0, 1.5)), left: 1.0, ..P }),
    ],
    close: &[
        (30, Pose { slice: Some((2.0, 2.5)), left: 1.0, ..P }),
        (30, Pose { slice: Some((2.0, 1.0)), ..P }),
        (40, Pose { left: 2.0, wide: -1.0, ..P }),
        (40, Pose { left: 1.0, ..P }),
        (40, Pose { glint: Some(5.0), ..P }),
    ],
};
const SOFT: Way5 = Way5 {
    hover: Pose { tall: -1.0, wide: 1.0, ..P },
    held: Pose { tear: -1.0, ..P },
    open: &[
        (40, Pose { tall: -2.0, wide: 1.0, ..P }),
        (40, Pose { tall: -4.0, wide: 3.0, ..P }),
        (30, Pose { tall: 2.0, wide: -1.0, up: 1.0, tear: -0.5, ..P }),
        (40, Pose { tall: 2.0, wide: -2.0, up: 3.0, tear: -1.0, ..P }),
        (40, Pose { tall: 1.0, wide: -1.0, up: 4.0, tear: -1.0, ..P }),
        (30, Pose { tall: 1.0, wide: -1.0, up: 2.0, tear: -1.0, ..P }),
        (50, Pose { tall: -3.0, wide: 2.0, tear: -1.0, ..P }),
        (40, Pose { tall: 1.0, wide: -1.0, tear: -1.0, ..P }),
        (40, Pose { tall: -1.0, wide: 1.0, tear: -1.0, ..P }),
    ],
    close: &[(40, Pose { tall: 1.0, wide: -1.0, tear: -1.0, ..P }), (50, Pose { tall: -3.0, wide: 2.0, ..P }), (40, Pose { tall: -1.0, wide: 1.0, ..P }), (40, Pose { tall: 1.0, ..P })],
};
/// How it lands when the bar comes, whatever it does otherwise.
const LAND: &[(u16, Pose)] = &[(50, Pose { tall: -3.0, wide: 2.0, ..P }), (50, Pose { tall: -2.0, wide: 1.0, ..P }), (40, Pose { tall: 1.0, wide: -1.0, ..P }), (40, Pose { tall: 1.0, ..P })];
const CURL: Way5 = Way5 {
    hover: Pose { curl: Some((5.0, 1.2)), ..P },
    held: Pose { curl: Some((4.0, 3.2)), ..P },
    open: &[
        (40, Pose { tall: -1.0, ..P }),
        (30, Pose { curl: Some((6.0, 1.2)), ..P }),
        (30, Pose { curl: Some((5.0, 1.8)), ..P }),
        (30, Pose { curl: Some((5.0, 2.4)), ..P }),
        (40, Pose { curl: Some((4.0, 2.8)), ..P }),
        (40, Pose { curl: Some((3.0, 3.6)), ..P }),
        (50, Pose { curl: Some((3.0, 3.2)), ..P }),
    ],
    close: &[
        (30, Pose { curl: Some((4.0, 2.6)), ..P }),
        (30, Pose { curl: Some((5.0, 2.0)), ..P }),
        (30, Pose { curl: Some((6.0, 1.2)), ..P }),
        (40, Pose { tall: -1.0, wide: 1.0, ..P }),
        (40, Pose { glint: Some(4.0), ..P }),
        (40, Pose { glint: Some(7.0), ..P }),
    ],
};

/// The measures of a size: long, deep and high, where the paper ends, how high its checks are, the foot, and its torn edge.
struct Size {
    n: i32,
    k: f32,
    long: i32,
    deep: i32,
    high: i32,
    cut: f32,
    square: f32,
    check: i32,
    foot: i32,
    torn: &'static [f32],
}
impl Size {
    fn of(n: i32) -> Size {
        let long = (n / 2 + 1) / 2;
        Size {
            n,
            k: n as f32 / 22.0,
            long,
            deep: n / 2 - long,
            high: n / 2,
            cut: (n as f32 / 26.0 * 7.0).round() / 2.0,
            square: if n < 34 {
                2.0
            } else if n < 46 {
                3.0
            } else {
                4.0
            },
            check: if n < 20 { 3 } else { (n as f32 / 8.0).round() as i32 },
            foot: if n < 32 { 1 } else { 2 },
            torn: match n {
                ..20 => &[0.0],
                20..32 => &[0.0, 0.0, 0.5, 0.5],
                32..46 => &[0.0, 0.5, 1.0, 0.5],
                _ => &[0.0, 0.5, 1.0, 1.0, 0.5, 0.5],
            },
        }
    }
    /// So many pixels here.
    fn px(&self, v: f32) -> i32 {
        (v * self.k).round() as i32
    }
    fn half(&self, v: f32) -> f32 {
        (v * self.k * 2.0).round() / 2.0
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Face {
    /// The paper's side to the left, the butter's end to the right.
    Side,
    End,
    Top,
}
/// One box with its paint. `from`: where along the block it begins.
struct Piece<'a> {
    s: &'a Size,
    whole: i32,
    long: i32,
    deep: i32,
    high: i32,
    from: f32,
    tear: f32,
    torn: &'a [f32],
    drip: f32,
    glint: Option<f32>,
    peel: Option<f32>,
    nick: bool,
    /// The knife has been here.
    shaved: bool,
}
impl Piece<'_> {
    /// How far melted butter has come down in this column; `at`: 0 to 1 across the face.
    fn run(&self, f: Face, col: i32, across: i32) -> i32 {
        if self.drip <= 0.0 {
            return 0;
        }
        let n = self.s.n;
        let wide = ((n as f32 * 0.1).round() as i32).max(2);
        let all: &[(f32, f32)] = if f == Face::End { &[(0.14, 0.5), (0.6, 0.78)] } else { &[(0.6, 0.66)] };
        let far = |(at, len): &(f32, f32)| {
            let x = (at * across as f32).round() as i32;
            (x..x + wide).contains(&col).then_some((len * self.high as f32 * self.drip).round() as i32)
        };
        all.iter().find_map(far).unwrap_or(0).max((n as f32 * 0.07 * self.drip.min(0.6) / 0.6).round().max(1.0) as i32)
    }
    /// Where the paper ends if all of the block was in it: along its length, and from there around the corner over its end.
    /// The edge is torn, but not where it begins and where it is gone.
    fn hem(&self, gone: f32, row: i32) -> f32 {
        let ragged = (ragged(row) - 0.5) * 1.6 * (6.0 * gone).min(6.0 * (1.0 - gone)).clamp(0.0, 1.0);
        (self.whole as f32 + self.deep as f32 + 0.6) * (1.0 - gone) - 0.5 * gone + ragged * self.s.k.max(1.0)
    }
    /// How far inside the torn corner this is, in pixels: less than nothing is paper. And whether a drop has run down here.
    fn torn_open(&self, f: Face, p: f32, q: f32) -> (f32, bool) {
        let (deep, high, k) = (self.deep as f32, self.high as f32, self.s.k);
        let (from_edge, other, far) = match f {
            Face::End => (deep - p, q, 0.42 * high),
            Face::Top => (deep - q, self.long as f32 - p, 0.42 * self.long as f32),
            Face::Side => return (-9.0, false),
        };
        let row = (from_edge / k.max(1.0)) as i32 + if f == Face::Top { 40 } else { 0 };
        let inside = (1.0 - from_edge / (0.66 * deep) - other / far) * far * 0.7 + (ragged(row) - 0.5) * 1.2 * k.max(1.0);
        // One long drop and a short one beside it.
        let drop = |at: f32, wide: f32, long: f32| (from_edge - at * deep).abs() < wide * deep && q < long * high;
        (inside, f == Face::End && (drop(0.3, 0.09, 0.7) || drop(0.3, 0.05, 0.74) || drop(0.5, 0.06, 0.34)))
    }
    fn paint(&self, f: Face, p: f32, q: f32, rear: bool, front: bool) -> u8 {
        let open = if self.nick { self.torn_open(f, p, q) } else { (-9.0, false) };
        let hem = 0.5 * self.s.k.max(1.0);
        if open.1 && open.0 < hem {
            return if self.torn_open(f, p, q + 1.0).1 { b'd' } else { b'e' };
        }
        self.wears(f, p, q, (rear, front), (open.0 > 0.0, open.0 > hem))
    }
    /// `open`: it is torn here, and not only its edge.
    fn wears(&self, f: Face, p: f32, q: f32, (rear, front): (bool, bool), open: (bool, bool)) -> u8 {
        let (s, at) = (self.s, p + self.from);
        let high = self.high as f32;
        let foot = q >= high - s.foot as f32;
        if let (Face::End, Some(gone)) = (f, self.peel) {
            let (at, hem) = (self.whole as f32 + p, self.hem(gone, q as i32 / 2));
            if open.0 && !open.1 && at < hem {
                return b'p';
            }
            if at < hem - 0.5 && !open.0 {
                return if ((at / s.square).floor() as i32 + q as i32 / s.check) & 1 == 1 { b'm' } else { b'n' };
            }
            if at < hem && !open.0 {
                return b'p';
            }
        }
        if f == Face::End {
            let run = self.run(f, (p * 2.0) as i32, self.deep * 2) as f32;
            return match () {
                _ if q < run => {
                    if q < 1.0 {
                        b'a'
                    } else {
                        b'b'
                    }
                }
                _ if run > 1.0 && q < run + 1.0 && !foot => b'g',
                _ if foot => b'f',
                _ if q < 1.0 => b'c',
                _ if p < 0.5 => b'd',
                _ => b'e',
            };
        }
        let slow = s.n >= 32;
        let i = match (f, slow) {
            (Face::Side, false) => q as usize,
            (Face::Side, true) => q as usize / 2,
            (_, false) => (q * 2.0) as usize,
            (_, true) => q as usize,
        };
        let edge = match self.peel {
            Some(gone) => self.hem(gone, if f == Face::Side { q as i32 / 2 } else { q as i32 + 40 }),
            None => s.cut + self.tear + self.torn[i % self.torn.len()],
        };
        // Where the butter begins that may run or shine.
        let bare = if self.peel.is_some() { 0.0 } else { s.cut + self.tear };
        if at >= edge + 0.5 || open.1 {
            if f == Face::Side {
                let from = (bare * 2.0) as i32;
                let run = self.run(f, (at * 2.0) as i32 - from, self.whole * 2 - from) as f32;
                return match () {
                    _ if q < run => {
                        if q < 1.0 {
                            b'a'
                        } else {
                            b'b'
                        }
                    }
                    _ if run > 1.0 && q < run + 1.0 && !foot => b'e',
                    _ if foot => b'e',
                    _ if q < 1.0 => b'c',
                    _ => b'd',
                };
            }
            if self.glint.is_some_and(|g| at >= bare + 1.0 && (at + q * 0.5 - g).abs() < 0.6) {
                return b'a';
            }
            return match (rear || front, self.shaved) {
                (true, false) => b'a',
                (false, false) => b'b',
                (_, true) if front || p >= self.long as f32 - 0.5 => b'c',
                _ => b'd',
            };
        }
        if at >= edge - if s.n < 20 { 0.0 } else { 0.5 } || open.0 {
            return if f == Face::Top { b'w' } else { b'p' };
        }
        let (across, down) = (((at - self.tear) / s.square).floor() as i32, if f == Face::Top { (q / s.square).floor() as i32 } else { q as i32 / s.check });
        match (f, (across + down) & 1) {
            (Face::Top, 1) => b'n',
            (Face::Top, _) => b'o',
            (_, 1) => b'm',
            _ => b'l',
        }
    }
    /// (x, y) is the left corner of its top.
    fn draw(&self, g: &mut Grid, x: i32, y: i32) {
        let (long, deep) = (self.long, self.deep);
        for z in (0..self.high).rev() {
            for i in 0..2 * deep {
                g.set(x + 2 * long + i, y + long - i / 2 + z, self.paint(Face::End, i as f32 / 2.0, z as f32, false, false));
            }
            for i in 0..2 * long {
                g.set(x + i, y + i / 2 + 1 + z, self.paint(Face::Side, i as f32 / 2.0, z as f32, false, false));
            }
        }
        for i in 0..2 * (long + deep) {
            let s = i / 2;
            let (lo, hi) = (if s < deep { -s } else { s - 2 * deep }, if s < long { s } else { 2 * long - s - 1 });
            for v in lo..=hi {
                g.set(x + i, y + v, self.paint(Face::Top, (s + v) as f32 / 2.0, (s - v) as f32 / 2.0, v == lo, v == hi));
            }
        }
    }
}
/// A flat sheet: from a corner so many pixels one way and the other.
fn sheet(g: &mut Grid, (x, y): (f32, f32), a: (f32, f32), b: (f32, f32), col: impl Fn(f32, f32) -> u8) {
    let n = (g.w * 3).max(48);
    for i in 0..n {
        for j in 0..n {
            let (s, t) = ((i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / n as f32);
            g.set((x + a.0 * s + b.0 * t).floor() as i32, (y + a.1 * s + b.1 * t).floor() as i32, col(s, t));
        }
    }
}

/// `much`: how much of what leaves the square is kept. `reach`: how far a slice may go, however little is kept.
fn draw(s: &Size, p: &Pose, much: f32, reach: Reach) -> Grid {
    let m = room(s.n);
    let mut g = Grid::new(s.n + 2 * m, s.n + 2 * m);
    let less = |v: f32| if v > 0.0 { v * much } else { v };
    let add = s.px(less(p.wide));
    // Not less than nothing: it halves towards the side that is longer.
    let (long, deep, high) = (s.long + add - add.div_euclid(2), s.deep + add.div_euclid(2), s.high + s.px(less(p.tall)));
    let tear = s.half(p.tear) + (long - s.long) as f32 * 0.5;
    let (left, up) = (if p.slice.is_some() { s.px(p.left).min(reach.side) } else { s.px(p.left * much) }, s.px(p.up * much));
    // The corner nearest to us stays on the ground.
    let (x, y) = (m - add - left, m + s.deep + s.long + s.high - long - high + add.div_euclid(2) - up - left / 2);
    let ends = s.cut + tear;
    if p.pool > 0.0 {
        // Round and flat under the butter half. It runs towards us, and one row of its own shade lies below.
        let pool = p.pool * s.k * much;
        let mid = (long as f32 + s.cut) / 2.0;
        let (cx, cy) = (x as f32 + 2.0 * mid + deep as f32 + pool * 0.4, y as f32 + mid - deep as f32 / 2.0 + high as f32 + pool * 0.15);
        let rx = long as f32 - s.cut + deep as f32 + pool * 1.5;
        let lies = |x: i32, y: i32| ((x as f32 + 0.5 - cx) / rx).powi(2) + ((y as f32 + 0.5 - cy) / (rx / 2.0)).powi(2) < 1.0;
        for y in 0..g.h {
            // No lone pixels at its lower end.
            if (0..g.w).filter(|x| lies(*x, y)).count() < 5 {
                continue;
            }
            for x in 0..g.w {
                if lies(x, y) {
                    g.set(
                        x,
                        y,
                        if !lies(x, y + 1) {
                            b'f'
                        } else if !lies(x, y + 2) || !lies(x + 1, y) {
                            b'e'
                        } else {
                            b'c'
                        },
                    );
                }
            }
        }
        if pool > 1.4 {
            let (gx, gy) = ((cx + rx * 0.58).round() as i32, (cy + rx * 0.1).round() as i32);
            (0..s.px(2.0).max(2)).for_each(|i| g.set(gx + i, gy, b'a'));
        }
    }
    let torn = if p.flap.is_some() { &[0.0] } else { s.torn };
    let all = Piece { s, whole: long, long, deep, high, from: 0.0, tear, torn, drip: p.drip, glint: p.glint.map(|v| v * s.k), peel: p.peel, nick: p.nick, shaved: false };
    if let Some((thick, out)) = p.slice {
        let thick = ((thick * s.k) as i32).max(1);
        let (out, rest) = (s.half(out).min((reach.side + left) as f32 / 2.0).min((reach.down + left / 2) as f32), long - thick);
        Piece { long: rest, ..all }.draw(&mut g, x, y);
        Piece { long: thick, from: rest as f32, ..all }.draw(&mut g, x + 2 * rest + (2.0 * out) as i32, y + rest + out as i32);
    } else if let Some((at, radius)) = p.curl {
        let (at, r, deeper) = (s.px(at).clamp(1, long), radius * s.k * (0.5 + 0.5 * much), s.px(1.0).max(1));
        if at < long {
            // What the knife has passed lies lower, and is fresh.
            Piece { long: at, ..all }.draw(&mut g, x, y);
            Piece { long: long - at, high: high - deeper, from: at as f32, shaved: true, ..all }.draw(&mut g, x + 2 * at, y + at + deeper);
        } else {
            all.draw(&mut g, x, y);
        }
        let from = |q: i32| ((x + 2 * at + q + 1) as f32, (y + at + deeper) as f32 - q as f32 / 2.0 + 0.5 - r);
        // From the back to the front. `low`: the lowest of it in each column.
        let mut low = vec![-1; g.w as usize];
        let reach = r.ceil() as i32;
        for q in (0..deep * 2).rev() {
            let (cx, cy) = from(q);
            for v in -reach..=reach {
                for u in -reach..=reach {
                    let d = (u as f32 + 0.5).hypot(v as f32 + 0.5);
                    if d > r {
                        continue;
                    }
                    let v5 = v as f32 / r;
                    let round = if v5 < -0.45 {
                        b'a'
                    } else if v5 < 0.1 {
                        b'b'
                    } else if v5 < 0.6 {
                        b'c'
                    } else {
                        b'd'
                    };
                    // Its end is wound up.
                    let end = if d > r - s.k.max(1.0) {
                        b'c'
                    } else if d > r - 2.0 * s.k.max(1.0) {
                        b'f'
                    } else {
                        b'b'
                    };
                    let (x, y) = ((cx + u as f32).floor() as i32, (cy + v as f32).floor() as i32);
                    g.set(x, y, if q == 0 && r > 2.0 { end } else { round });
                    if let Some(l) = low.get_mut(x as usize) {
                        *l = y.max(*l);
                    }
                }
            }
        }
        // Its shade on the butter.
        for (x, y) in low.into_iter().enumerate().filter(|l| r > 1.5 && l.1 >= 0) {
            for down in 1..=s.px(1.0).max(1) {
                if matches!(g.at(x as i32, y + down), b'a'..=b'd') {
                    g.set(x as i32, y + down, b'g');
                }
            }
        }
    } else {
        all.draw(&mut g, x, y);
    }
    if let Some((len, angle)) = p.flap {
        let len = len * s.k * much;
        let (sin, cos) = angle.to_radians().sin_cos();
        let (back, rise, over) = (sin * len, cos * len, angle < 0.0);
        let hem = 1.2 / len.max(1.0);
        let checked = |i: f32, j: f32, wide: i32| (((i * wide as f32 / s.square) as i32) + ((j * len / 3.0) as i32)) & 1 == 1;
        let corner = |down: f32| (x as f32 + 2.0 * ends, y as f32 + ends + down);
        // Its side opens like a door towards us, its top like a lid.
        if !over {
            sheet(&mut g, corner(1.0), (0.0, high as f32), (-rise - back, rise / 2.0 - back / 2.0), |_, j| if j > 1.0 - hem { b'm' } else { b'p' });
        }
        sheet(&mut g, corner(0.0), (2.0 * deep as f32, -deep as f32), (-back, -rise - back / 2.0), |i, j| match () {
            _ if j > 1.0 - hem => b'n',
            _ if over && !checked(i, j, deep) => b'o',
            _ if over => b'n',
            _ => b'w',
        });
    }
    g
}
/// As much of it as there is room for.
fn fitted(s: &Size, p: &Pose, reach: Reach) -> Grid {
    let m = room(s.n);
    let fits = |g: &Grid| {
        let [l, u, r, d] = g.over(m);
        u <= reach.up && d <= reach.down && l.max(r) <= reach.side
    };
    (0..=10).map(|i| draw(s, p, 1.0 - i as f32 / 10.0, reach)).find(fits).unwrap_or_else(|| draw(s, &P, 1.0, reach))
}

/// Everything one way needs, at one size: its pictures, and in which order and for how long they are seen.
#[derive(Clone, Debug, Default)]
pub struct Strip {
    pub n: i32,
    pub frames: Vec<Grid>,
    pub open: Vec<(u16, usize)>,
    pub close: Vec<(u16, usize)>,
    pub land: Vec<(u16, usize)>,
}
impl Strip {
    pub const REST: usize = 0;
    pub const OVER: usize = 1;
    pub const HELD: usize = 2;
    /// `n`: how many pixels wide the block is. `neutral`: pointed at, only its paper goes back a little.
    pub fn new(n: i32, way: Way, reach: Reach, neutral: bool) -> Strip {
        let s = Size::of(n);
        let reach = reach.within(Reach::free(n));
        let w = match way {
            Way::Melt | Way::Random => &MELT,
            Way::Paper => &PAPER,
            Way::Slice => &SLICE,
            Way::Soft => &SOFT,
            Way::Curl => &CURL,
        };
        let over = if neutral { Pose { tear: -0.5, ..P } } else { w.hover };
        let mut frames: Vec<_> = [P, over, w.held].iter().map(|p| fitted(&s, p, reach)).collect();
        let mut row = |all: &[(u16, Pose)]| {
            all.iter()
                .map(|(ms, p)| {
                    frames.push(fitted(&s, p, reach));
                    (*ms, frames.len() - 1)
                })
                .collect()
        };
        let (open, close, land) = (row(w.open), row(w.close), row(LAND));
        Strip { n, frames, open, close, land }
    }
    /// The picture that tells this way from the others when nothing moves.
    pub fn portrait(&self, way: Way) -> usize {
        match way {
            Way::Random => Strip::REST,
            // Open, it only stands there again; what it is known for is how far it gives way.
            Way::Soft => self.open[1].1,
            _ => Strip::HELD,
        }
    }
    fn way(&self, open: bool) -> &[(u16, usize)] {
        if open {
            &self.open
        } else {
            &self.close
        }
    }
    /// The pictures from here on until it is open, or closed. `now`: the one that is seen, if it is on its way; then it goes
    /// on from the one that looks most like it.
    pub fn from(&self, open: bool, now: Option<usize>) -> &[(u16, usize)] {
        let all = self.way(open);
        let Some(now) = now.and_then(|i| self.frames.get(i)) else { return all };
        let far = |i: usize| self.frames[i].px.iter().zip(&now.px).filter(|(a, b)| a != b).count();
        let first = (0..all.len()).min_by_key(|i| far(all[*i].1)).unwrap_or(0);
        &all[first..]
    }
}

/// Always the same for the same number, 0 to 1.
fn ragged(i: i32) -> f32 {
    let s = (i as f32 * 127.1 + 3.7).sin() * 43758.547;
    s - s.floor()
}

/// The block as a packet, and how it is unwrapped: the sign of a new version.
pub mod packet {
    use super::*;

    /// How many pictures there are from wrapped to bare, both of them included.
    pub const STEPS: usize = 15;
    /// How long each picture of a light is seen, in milliseconds.
    const TURN: u16 = 40;
    /// The small jump that goes with it: so long after the beginning it leaves the ground and lands.
    pub const LEAVES: u16 = 90;
    pub const LANDS: u16 = 390;

    fn pose(n: i32, p: Pose) -> Grid {
        draw(&Size::of(n), &p, 1.0, Reach::free(n))
    }
    /// `gone`: how much of the paper is.
    pub fn peeled(n: i32, gone: f32) -> Grid {
        pose(n, Pose { peel: Some(gone), ..P })
    }
    pub fn all_steps(n: i32) -> Vec<Grid> {
        (0..STEPS).map(|i| peeled(n, i as f32 / (STEPS - 1) as f32)).collect()
    }
    /// One step lighter where the paper is in the shade: for whoever does not want anything to move.
    pub fn brighter(n: i32) -> Grid {
        let mut g = peeled(n, 0.0);
        g.px.iter_mut().filter(|c| **c == b'm').for_each(|c| *c = b'n');
        dotted(g, n, DOT)
    }
    /// The green dot at its corner: there is something to fetch. It has a hollow of its own, so it can be told from the paper and from
    /// any bar. While the version comes it runs empty, and with the last of it it is gone.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Dot {
        /// How much of its size it has.
        pub size: f32,
        /// How much has run out of it.
        pub gone: f32,
        /// How far down it stands with the packet that ducks.
        pub low: i32,
    }
    pub const DOT: Dot = Dot { size: 1.0, gone: 0.0, low: 0 };
    /// How wide it is on a block of `n`.
    pub fn wide(n: i32) -> i32 {
        (n * 7 + 11) / 22
    }
    pub fn dotted(mut g: Grid, n: i32, dot: Dot) -> Grid {
        let d = wide(n) as f32;
        // It stands out a little over the corner of the square.
        let out = ((n + 11) / 22) as f32;
        let (cx, cy) = ((room(n) + n) as f32 + out - d / 2.0, room(n) as f32 - out + d / 2.0 + dot.low as f32);
        let r = d * dot.size / 2.0;
        if r < 0.7 {
            return g;
        }
        let gap = out.max(1.0);
        for y in 0..g.h {
            for x in 0..g.w {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let far = dx.hypot(dy);
                // A large one gets a pixel more at its shoulders, or it would have eight corners.
                if far <= r + if r > 5.9 { 0.15 } else { 0.0 } {
                    let c = match () {
                        _ if (dy + r) / (2.0 * r) < dot.gone => b'0',
                        // The light comes from the upper left, as on the block.
                        _ if (dx + r * 0.36).hypot(dy + r * 0.36) < r * 0.34 => b'1',
                        // What the light does not reach is a crescent.
                        _ if (dx + r * 0.3).hypot(dy + r * 0.3) > r * 0.98 => b'3',
                        _ => b'2',
                    };
                    g.set(x, y, c);
                } else if far <= r + gap {
                    g.set(x, y, b'.');
                }
            }
        }
        g
    }
    /// How it stands there for a new version.
    pub fn offered(n: i32) -> Grid {
        dotted(peeled(n, 0.0), n, DOT)
    }
    /// The dot comes after the packet, swells and settles.
    pub fn greets(n: i32) -> Vec<(u16, Grid)> {
        [(300, 0.0), (40, 0.45), (40, 0.8), (70, 1.3), (60, 1.15)].into_iter().map(|(ms, size)| (ms, dotted(peeled(n, 0.0), n, Dot { size, ..DOT }))).collect()
    }
    /// All the steps of the paper, and the dot runs empty with them.
    pub fn comes(n: i32) -> Vec<Grid> {
        let last = STEPS - 1;
        all_steps(n).into_iter().enumerate().map(|(i, g)| if i == last { g } else { dotted(g, n, Dot { gone: i as f32 / last as f32, ..DOT }) }).collect()
    }
    /// So many steps towards the light.
    fn lit(c: u8, steps: i32) -> u8 {
        const PAPER: &[u8] = b"lmnopw";
        const BUTTER: &[u8] = b"fedcba";
        const GREEN: &[u8] = b"3214";
        let up = |all: &[u8], i: usize| all[(i + steps as usize).min(all.len() - 1)];
        match c {
            _ if steps <= 0 => c,
            b'g' => up(BUTTER, 1),
            b'1'..=b'4' => GREEN.iter().position(|x| *x == c).map_or(c, |i| up(GREEN, i)),
            _ => PAPER.iter().position(|x| *x == c).map(|i| up(PAPER, i)).or_else(|| BUTTER.iter().position(|x| *x == c).map(|i| up(BUTTER, i))).unwrap_or(c),
        }
    }
    /// A light lies across it like a band. `at`: 0 to 1 from the upper left to the lower right.
    fn shine(g: &mut Grid, n: i32, at: f32, wide: f32, steps: [i32; 2]) {
        let (m, k) = (room(n), n as f32 / 22.0);
        let mid = -k + at * (n as f32 * 1.5 + 2.0 * k);
        for y in 0..g.h {
            for x in 0..g.w {
                let d = ((x - m) as f32 + (y - m) as f32 * 0.5 - mid).abs() / k;
                let n = if d < wide {
                    steps[0]
                } else if d < wide + 1.2 {
                    steps[1]
                } else {
                    continue;
                };
                g.set(x, y, lit(g.at(x, y), n));
            }
        }
    }
    /// A sign: it ducks, jumps, lands, and a light runs over its paper. `loud`: how much of that.
    pub fn sign(n: i32, loud: f32) -> Vec<(u16, Grid)> {
        (0..23)
            .map(|i| {
                let t = i * TURN;
                let low = t < LEAVES - 10 || (LANDS..LANDS + 80).contains(&(t + 10));
                let g = pose(n, Pose { peel: Some(0.0), tall: if low { -1.0 } else { 0.0 }, ..P });
                let mut g = dotted(g, n, Dot { low: low as i32, ..DOT });
                let at = (t as f32 - 220.0) / 680.0;
                if (0.0..1.0).contains(&at) {
                    shine(&mut g, n, at, 1.15 * loud, [if loud > 0.75 { 3 } else { 2 }, 1]);
                }
                (TURN, g)
            })
            .collect()
    }
    /// The same light on the bare block, which stays where it is.
    pub fn gleam(n: i32) -> Vec<(u16, Grid)> {
        (0..13)
            .map(|i| {
                let mut g = peeled(n, 1.0);
                shine(&mut g, n, (i as f32 + 0.5) / 13.0, 1.4, [3, 1]);
                (TURN, g)
            })
            .collect()
    }
    /// It runs down into a small puddle: the bar is about to make way. The last picture stays.
    pub fn melts(n: i32) -> Vec<(u16, Grid)> {
        [(60, 0.12, 0.0, 0.0), (60, 0.35, 0.0, 0.3), (70, 0.65, -1.0, 0.8), (80, 0.95, -1.0, 1.6), (90, 1.0, -2.0, 2.2), (90, 1.0, -3.0, 2.8)]
            .into_iter()
            .map(|(ms, drip, tall, pool)| (ms, pose(n, Pose { peel: Some(1.0), drip, tall, pool, ..P })))
            .collect()
    }
    /// It has fallen, and settles.
    pub fn lands(n: i32) -> Vec<(u16, Grid)> {
        [(70, -3.0, 2.0), (60, -1.0, 1.0), (50, 1.0, -1.0)].into_iter().map(|(ms, tall, wide)| (ms, pose(n, Pose { peel: Some(1.0), tall, wide, ..P }))).collect()
    }
}

/// The block that leads through the welcome: it jumps from place to place, loses its paper, and shows the butter of each theme.
pub mod actor {
    use super::*;

    /// Milliseconds, and which picture is seen for so long.
    pub type Turn = (u16, usize);
    /// All its pictures at one size, and what it does with them. In its paper it does the same things as without.
    #[derive(Clone, Debug, Default)]
    pub struct Cast {
        pub frames: Vec<Grid>,
        jump: [Vec<Turn>; 2],
        land: [Vec<Turn>; 2],
        pub nod: Vec<Turn>,
        pub slice: Vec<Turn>,
        pub heal: Vec<Turn>,
        /// Out of its paper, which hangs on it by the last bit.
        pub peel: Vec<Turn>,
        /// It leans to one side or the other, three steps each way, and how it breathes asleep.
        lean: [usize; 6],
        pub doze: Vec<Turn>,
    }
    impl Cast {
        pub const REST: usize = 0;
        pub const HELD: usize = 1;
        pub const WRAPPED: usize = 2;
        /// All it takes to be chosen on a tile, and nothing of the paper: a third of the pictures.
        pub fn small(n: i32) -> Cast {
            Self::with(n, false)
        }
        pub fn new(n: i32) -> Cast {
            Self::with(n, true)
        }
        fn with(n: i32, all_of_it: bool) -> Cast {
            let s = Size::of(n);
            let mut frames: Vec<Grid> = [P, SLICE.held, Pose { peel: Some(0.0), nick: true, ..P }].iter().map(|p| fitted(&s, p, Reach::free(n))).collect();
            let mut row = |all: &[(u16, Pose)], peel: Option<f32>| -> Vec<Turn> {
                all.iter()
                    .map(|(ms, p)| {
                        frames.push(fitted(&s, &Pose { peel, nick: peel.is_some(), ..*p }, Reach::free(n)));
                        (*ms, frames.len() - 1)
                    })
                    .collect()
            };
            const JUMP: &[(u16, Pose)] = &[(40, Pose { tall: -3.0, wide: 2.0, ..P })];
            const NOD: &[(u16, Pose)] = &[(60, Pose { tall: -2.0, wide: 1.0, ..P }), (60, Pose { tall: 1.0, wide: -1.0, ..P })];
            let wears = [Some(None), all_of_it.then_some(Some(0.0))];
            let jump = wears.map(|p| p.map_or(vec![], |p| row(JUMP, p)));
            let land = wears.map(|p| p.map_or(vec![], |p| row(LAND, p)));
            let nod = if all_of_it { row(NOD, None) } else { vec![] };
            let slice = row(&SLICE.open[..6], None);
            let heal = row(&SLICE.close[1..4], None);
            // What is left at the end is as much as it wears everywhere else.
            let peel = (0..if all_of_it { 12 } else { 0 }).flat_map(|i| row(&[(34, P)], Some(i as f32 / 12.0 * 0.74))).collect();
            let doze = if all_of_it { row(&[(1200, Pose { tall: -2.0, wide: 1.0, ..P }), (1200, Pose { tall: -3.0, wide: 1.0, ..P })], None) } else { vec![] };
            // Its foot stays, and row by row it is further aside.
            let lean = [-3, -2, -1, 1, 2, 3].map(|by| {
                if !all_of_it {
                    return Self::REST;
                }
                let (g, m) = (&frames[Self::REST], room(n));
                let mut to = Grid::new(g.w, g.h);
                for y in 0..g.h {
                    let far = (by as f32 * n as f32 / 22.0 * (m + n - 1 - y) as f32 / n as f32).round() as i32;
                    (0..g.w).filter(|x| g.at(*x, y) != b'.').for_each(|x| to.set(x + far, y, g.at(x, y)));
                }
                frames.push(to);
                frames.len() - 1
            });
            Cast { frames, jump, land, nod, slice, heal, peel, lean, doze }
        }
        /// How it stands when it leans so far, from -3 to 3.
        pub fn leans(&self, by: i32) -> usize {
            match by.clamp(-3, 3) {
                0 => Self::REST,
                by => self.lean[(by + 3 - (by > 0) as i32) as usize],
            }
        }
        pub fn jump(&self, wrapped: bool) -> &[Turn] {
            &self.jump[wrapped as usize]
        }
        pub fn land(&self, wrapped: bool) -> &[Turn] {
            &self.land[wrapped as usize]
        }
        /// A theme that has just been chosen: it hops, and is cut open.
        pub fn chosen(&self) -> Vec<Turn> {
            [self.jump[0].clone(), vec![(230, Self::REST)], self.slice.clone()].concat()
        }
    }
}

/// The very first opening: it falls, lands, and runs down. The first `FALLS` of them are seen while it falls, and the last one stays.
pub mod first {
    use super::*;
    pub const FALLS: usize = 2;
    pub fn frames(n: i32) -> Vec<(u16, Grid)> {
        let pose = |p: Pose| draw(&Size::of(n), &p, 1.0, Reach::free(n));
        let mut all = vec![(300, P), (320, Pose { tall: 1.0, ..P }), (120, Pose { tall: -3.0, wide: 2.0, ..P }), (120, Pose { tall: 1.0, wide: -1.0, ..P }), (120, P)];
        // From here on more and more of it lies under what has run down.
        all.extend((1..=18).map(|i| {
            let m = i as f32 / 18.0;
            (61, Pose { drip: (m * 2.4).min(1.0), tall: -(m * 6.0).round(), peel: Some(1.0), ..P })
        }));
        all.into_iter().map(|(ms, p)| (ms, pose(Pose { peel: Some(1.0), ..p }))).collect()
    }
}

/// The way for the next time Start opens: another one than the last, whatever `dice` says.
pub fn next(last: Option<Way>, dice: u64) -> Way {
    let all: Vec<_> = Way::ALL.iter().copied().filter(|w| *w != Way::Random && Some(*w) != last).collect();
    all[(dice % all.len() as u64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIZES: [i32; 18] = [16, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 48, 52, 56, 64];
    fn ways() -> impl Iterator<Item = Way> {
        Way::ALL.iter().copied().filter(|w| *w != Way::Random)
    }
    fn tight(n: i32) -> Reach {
        Reach { up: n * 3 / 32, down: n * 3 / 32, side: n / 16 }
    }

    #[test]
    fn at_rest_it_is_the_block_that_is_everywhere() {
        for n in SIZES {
            let file = std::fs::read_to_string(format!("{}/../shell/res/pixel/block-{n}.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
            let want: Vec<&[u8]> = file.lines().take(n as usize).map(str::as_bytes).collect();
            let (g, m) = (&Strip::new(n, Way::Melt, Reach::free(n), false).frames[0], room(n));
            for y in 0..g.h {
                for x in 0..g.w {
                    let inside = (m..m + n).contains(&x) && (m..m + n).contains(&y);
                    assert_eq!(g.at(x, y), if inside { want[(y - m) as usize][(x - m) as usize] } else { b'.' }, "{n}: {x} {y}");
                }
            }
        }
    }
    #[test]
    fn it_stays_within_its_reach_and_is_never_cut_off() {
        for (n, way) in SIZES.into_iter().flat_map(|n| ways().map(move |w| (n, w))) {
            for reach in [Reach::free(n), tight(n)] {
                for (i, g) in Strip::new(n, way, reach, false).frames.iter().enumerate() {
                    let [l, u, r, d] = g.over(room(n));
                    assert!(u <= reach.up && d <= reach.down && l.max(r) <= reach.side, "{way:?} {n} {i}: {l} {u} {r} in {reach:?}");
                    assert!([l, u, r, d].iter().all(|v| *v < room(n)), "{way:?} {n} {i}: nothing left around it");
                }
            }
        }
    }
    /// At every size one can tell that it is open, that it is pointed at, and which way it is.
    #[test]
    fn each_of_them_says_something_of_its_own() {
        let apart = |a: &Grid, b: &Grid| a.px.iter().zip(&b.px).filter(|(a, b)| a != b).count() as i32;
        for (n, reach) in SIZES.into_iter().flat_map(|n| [(n, Reach::free(n)), (n, tight(n))]) {
            let all: Vec<_> = ways().map(|w| Strip::new(n, w, reach, false)).collect();
            for (i, a) in all.iter().enumerate() {
                assert!(apart(&a.frames[0], &a.frames[1]) >= n / 4, "{i} {n}: pointed at");
                assert!(apart(&a.frames[0], &a.frames[2]) >= n, "{i} {n}: open");
                assert!(all[..i].iter().all(|b| apart(&a.frames[2], &b.frames[2]) >= n), "{i} {n}: like another one");
            }
        }
    }
    #[test]
    fn it_is_short_and_closes_quicker_than_it_opens() {
        for way in ways() {
            let s = Strip::new(22, way, Reach::free(22), false);
            let time = |l: &[(u16, usize)]| l.iter().map(|f| f.0).sum::<u16>();
            assert!((250..=450).contains(&time(&s.open)) && time(&s.close) < time(&s.open), "{way:?}");
        }
    }
    #[test]
    fn halfway_it_goes_on_from_what_is_seen() {
        for way in ways() {
            let s = Strip::new(22, way, Reach::free(22), false);
            let apart = |a: usize, b: usize| s.frames[a].px.iter().zip(&s.frames[b].px).filter(|(a, b)| a != b).count();
            assert_eq!(s.from(true, None).len(), s.open.len());
            for open in [true, false] {
                for (_, i) in s.way(!open) {
                    let next = s.from(open, Some(*i));
                    assert!(!next.is_empty() && s.way(open).iter().all(|f| apart(*i, f.1) >= apart(*i, next[0].1)), "{way:?} {i}");
                }
            }
        }
    }
    #[test]
    fn chance_never_shows_the_same_twice_in_a_row() {
        let mut seen = std::collections::HashSet::new();
        let mut last = None;
        for dice in 0..200u64 {
            let w = next(last, dice.wrapping_mul(0x9e3779b97f4a7c15) >> 7);
            assert!(Some(w) != last && w != Way::Random);
            seen.insert(format!("{w:?}"));
            last = Some(w);
        }
        assert_eq!(seen.len(), 5);
    }
    /// For looking at them: every picture as text, in the folder that `SMOOTH_GRIDS` names.
    #[test]
    #[ignore = "writes files"]
    fn write_them_down() {
        let Ok(dir) = std::env::var("SMOOTH_GRIDS") else { return };
        for (n, way) in SIZES.into_iter().flat_map(|n| ways().map(move |w| (n, w))) {
            for (name, reach) in [("free", Reach::free(n)), ("tight", tight(n))] {
                let s = Strip::new(n, way, reach, false);
                let order = [0, 1].into_iter().chain(s.open.iter().map(|f| f.1)).chain([2]).chain(s.close.iter().map(|f| f.1));
                let text: String = order.flat_map(|i| s.frames[i].px.chunks(s.frames[i].w as usize).map(|l| String::from_utf8_lossy(l).into_owned() + "\n").collect::<Vec<_>>()).collect();
                std::fs::write(format!("{dir}/{way:?}-{n}-{name}.txt").to_lowercase(), text).unwrap();
            }
        }
    }

    /// All of it is paper at first and nothing in the end, and in between it only ever gets less.
    #[test]
    fn the_actor_keeps_its_size_and_loses_its_paper() {
        use actor::Cast;
        for n in [16, 22, 36, 44, 64] {
            let c = Cast::new(n);
            let side = n + 2 * room(n);
            assert!(c.frames.iter().all(|g| (g.w, g.h) == (side, side)));
            let all = [&c.nod, &c.slice, &c.heal, &c.peel].into_iter().map(|v| &v[..]).chain([true, false].into_iter().flat_map(|w| [c.jump(w), c.land(w)]));
            assert!(all.flatten().all(|t| t.0 > 0 && t.1 < c.frames.len()));
            let bare = |i: usize| c.frames[i].px.iter().filter(|c| (b'a'..=b'g').contains(c)).count();
            // A corner is torn from the first.
            let all_of_it = c.frames[Cast::WRAPPED].px.iter().filter(|c| **c != b'.').count();
            assert!((all_of_it / 40..all_of_it / 6).contains(&bare(Cast::WRAPPED)), "{n}: {} of {all_of_it}", bare(Cast::WRAPPED));
            assert!(c.peel.windows(2).all(|w| bare(w[0].1) <= bare(w[1].1)) && bare(c.peel[11].1) > 0);
        }
    }
    #[test]
    fn a_packet_is_unwrapped() {
        for n in SIZES {
            let blue = |g: &Grid| g.px.iter().filter(|c| matches!(c, b'l'..=b'p' | b'w')).count();
            let all = packet::all_steps(n);
            let solid = all[0].px.iter().filter(|c| **c != b'.').count();
            assert_eq!(blue(&all[0]), solid, "{n}: wrapped");
            assert_eq!(blue(&all[packet::STEPS - 1]), 0, "{n}: bare");
            // The first step of a small one is less than a pixel.
            assert!(all[1..].windows(2).all(|w| blue(&w[1]) < blue(&w[0])) && blue(&all[1]) <= solid, "{n}: {:?}", all.iter().map(blue).collect::<Vec<_>>());
            // Its outline is that of the block of Start.
            let start = draw(&Size::of(n), &P, 1.0, Reach::free(n));
            assert!(all.iter().all(|g| g.px.iter().zip(&start.px).all(|(a, b)| (*a == b'.') == (*b == b'.'))), "{n}");
        }
    }
    /// The dot can be seen at every size, there is air around it, it runs empty from the top, and nothing of it is left on the block.
    #[test]
    fn its_dot_runs_empty() {
        let green = |g: &Grid| g.px.iter().filter(|c| matches!(c, b'1'..=b'4')).count();
        let any = |g: &Grid| g.px.iter().filter(|c| c.is_ascii_digit()).count();
        for n in SIZES {
            let all = packet::comes(n);
            let whole = green(&all[0]);
            assert_eq!(all[0], packet::offered(n), "{n}: a click changes nothing at first");
            assert!(whole as i32 >= packet::wide(n).pow(2) * 7 / 10 && packet::wide(n) >= 5, "{n}: {whole}");
            assert!(all.windows(2).all(|w| green(&w[1]) <= green(&w[0])), "{n}");
            let half = green(&all[packet::STEPS / 2]);
            assert!((whole / 4..whole * 3 / 4).contains(&half), "{n}: {half} of {whole}");
            assert!(any(&all[packet::STEPS - 2]) == whole && any(&all[packet::STEPS - 1]) == 0, "{n}");
            assert!(packet::gleam(n).iter().chain(&packet::melts(n)).chain(&packet::lands(n)).all(|g| any(&g.1) == 0), "{n}: news are nothing to fetch");
            // Nothing of the paper touches it.
            let g = &all[0];
            for y in 0..g.h {
                for x in 0..g.w {
                    if g.at(x, y).is_ascii_digit() {
                        for (a, b) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                            let c = g.at(x + a, y + b);
                            assert!(c == b'.' || c.is_ascii_digit(), "{n}: {x} {y}");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn its_signs_begin_and_end_as_it_stands() {
        for n in SIZES {
            for loud in [1.0, 0.85, 0.7, 0.6] {
                let all = packet::sign(n, loud);
                assert_eq!(all.last().unwrap().1, packet::offered(n), "{n} {loud}");
                // The light runs over its dot as well.
                assert!(all.iter().any(|f| f.1.px.contains(&b'4')), "{n} {loud}");
                let ms: u16 = all.iter().map(|f| f.0).sum();
                assert!((880..=1000).contains(&ms), "{ms}");
                // The light can be seen at every strength, and less of it when it is quiet.
                assert!(all.iter().filter(|f| f.1.px.contains(&b'w') || f.1.px.contains(&b'p')).count() >= 5, "{n} {loud}");
            }
            let bright = |loud: f32| packet::sign(n, loud).iter().map(|f| f.1.px.iter().filter(|c| matches!(c, b'o' | b'p' | b'w')).count()).sum::<usize>();
            assert!(bright(0.6) < bright(1.0), "{n}");
            let m = room(n);
            for g in packet::melts(n).into_iter().chain(packet::lands(n)).chain(packet::gleam(n)).chain(packet::greets(n)) {
                let [l, u, r, d] = g.1.over(m);
                assert!(l.max(u).max(r).max(d) < m, "{n}: it is cut off");
            }
        }
    }
}
