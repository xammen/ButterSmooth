// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The pictures of the program: a block of butter, set by hand pixel by pixel. Every size is a drawing of its own, and
//! a pixel of it is always a whole number of pixels on the screen, so nothing here is ever scaled or blurred.
//! `docs/identity/src` makes the grids.
use smooth_compose::{Bitmap, Painter};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::{rect, Rect};
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use smooth_core::butter::{self, Strip};
use smooth_core::config::StartMotion;

type Grid = (u32, &'static str);
macro_rules! grids {
    ($($n:literal $file:literal),+) => { &[$(($n, include_str!(concat!("../res/pixel/", $file, ".txt")))),+] };
}
/// By size. Each holds three positions of the paper, one below the other; the first is the block as it is everywhere. What
/// else it does is drawn by `smooth_core::butter`.
const BLOCK: &[Grid] = grids!(
    16 "block-16", 20 "block-20", 22 "block-22", 24 "block-24", 26 "block-26", 28 "block-28", 30 "block-30", 32 "block-32", 34 "block-34",
    36 "block-36", 38 "block-38", 40 "block-40", 42 "block-42", 44 "block-44", 48 "block-48", 52 "block-52", 56 "block-56", 64 "block-64"
);
/// The party popper of BetterTrumpet, the sister of this program.
const POPPER: &[Grid] = grids!(16 "popper-16", 20 "popper-20", 24 "popper-24", 32 "popper-32");
const STILL: &[Grid] = grids!(0 "whole", 1 "slice", 2 "dish");
/// Set in Departure Mono; the licence lies beside it.
const WORD: &str = include_str!("../res/pixel/word.txt");

/// What there is to see where there is nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Still {
    /// Not even begun.
    Whole,
    /// The block, on its dish.
    Slice,
    /// All gone.
    Dish,
}
/// How large they are, in units of the interface.
pub const STILL_SIZE: (f32, f32) = (48.0, 32.0);

pub fn butter(c: char) -> Option<Color> {
    Some(rgb(match c {
        'a' => 0xfffbe6,
        'b' => 0xfff0b0,
        'c' => 0xffe58c,
        'd' => 0xfdd96e,
        'e' => 0xf2bf52,
        'f' => 0xcc9033,
        'g' => 0xdda543,
        'l' => 0x14309a,
        'm' => 0x1f56d6,
        'n' => 0x3b8cf5,
        'o' => 0x74c0fc,
        'p' => 0xb5d9f7,
        'w' => 0xf4fbff,
        // The dot of something to fetch: chives, which go with butter, and not the green of who is there or in a call.
        '0' => 0x33431c,
        '1' => 0xc6ec7c,
        '2' => 0x8fca3e,
        '3' => 0x5f9626,
        '4' => 0xf0fdc8,
        _ => return None,
    }))
}
/// The popper has the blues of the paper, and streamers.
fn party(c: char) -> Option<Color> {
    Some(rgb(match c {
        'k' => 0x0b1c5e,
        'y' => 0xf28c28,
        'r' => 0xd93a3f,
        'v' => 0x35b45a,
        'u' => 0x9a5ce0,
        c => return butter(c),
    }))
}
/// On light glass the lightest of them would be gone.
fn butter_on_light(c: char) -> Option<Color> {
    match c {
        'a' => butter('c'),
        'w' => Some(rgb(0xd6e9fb)),
        '0' => Some(rgb(0xc4d3a6)),
        '1' => Some(rgb(0xa5d94f)),
        '2' => Some(rgb(0x71b024)),
        '3' => Some(rgb(0x467c14)),
        c => butter(c),
    }
}

/// The drawing that fills `room` pixels best, and how many pixels of the screen each of its pixels gets. If two come out
/// the same size, it is the finer one.
fn fit(room: f32) -> (Grid, u32) {
    fit_of(BLOCK, room)
}
fn fit_of(all: &[Grid], room: f32) -> (Grid, u32) {
    let room = room.round().max(1.0) as u32;
    all.iter().filter(|g| g.0 <= room).map(|g| (*g, room / g.0)).max_by_key(|((n, _), k)| (n * k, *n)).unwrap_or((all[0], 1))
}
/// The block at rest, out of the three in its file.
fn rest((n, all): Grid) -> &'static str {
    let line = all.find('\n').map_or(all.len(), |i| i + 1);
    &all[..line * n as usize]
}
/// How large the drawing is that fills so many pixels best, and how many pixels of the screen each of its pixels gets.
pub fn block(room: f32) -> (i32, u32) {
    let ((n, _), k) = fit(room);
    (n as i32, k)
}

fn picture(grid: &str, col: impl Fn(char) -> Option<Color>) -> Rc<Bitmap> {
    paint(&grid.lines().map(str::as_bytes).collect::<Vec<_>>(), col)
}
fn paint(rows: &[&[u8]], col: impl Fn(char) -> Option<Color>) -> Rc<Bitmap> {
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(1);
    let mut px = vec![0; w * rows.len() * 4];
    for (y, r) in rows.iter().enumerate() {
        for (x, c) in r.iter().enumerate() {
            let Some(c) = col(*c as char) else { continue };
            let q = |v: f32| (v * c.a * 255.0).round() as u8;
            px[(y * w + x) * 4..][..4].copy_from_slice(&[q(c.b), q(c.g), q(c.r), q(1.0)]);
        }
    }
    Bitmap::new(w as u32, rows.len() as u32, px)
}
/// Each is made once: whoever compares pages looks at where a picture lies in memory. They are never let go: when the
/// thread ends it is too late for that, and the last picture would take the graphics device down with it.
fn kept(grid: &'static str, look: (u8, [u32; 3]), col: impl Fn(char) -> Option<Color>) -> Rc<Bitmap> {
    type Key = (*const u8, (u8, [u32; 3]));
    thread_local!(static KEPT: ManuallyDrop<RefCell<HashMap<Key, Rc<Bitmap>>>> = ManuallyDrop::default());
    KEPT.with(|k| k.borrow_mut().entry((grid.as_ptr(), look)).or_insert_with(|| picture(grid, col)).clone())
}
fn bits(c: Color) -> [u32; 3] {
    [c.r, c.g, c.b].map(f32::to_bits)
}

/// The icon of the program, in the middle of `r`.
pub fn icon(p: &Painter, r: Rect) {
    let (grid, k) = fit(r.w.min(r.h) * p.scale);
    p.pixels(&kept(rest(grid), (0, [0; 3]), butter), r, k);
}
/// The sign of BetterTrumpet, in the middle of `r`. `much`: less than 1 while it is not there.
pub fn popper(p: &Painter, r: Rect, much: f32) {
    let ((_, grid), k) = fit_of(POPPER, r.w.min(r.h) * p.scale);
    p.pixels(&kept(grid, (2, [much.to_bits(), 0, 0]), |c| party(c).map(|c| c.alpha(much))), r, k);
}
pub fn still(p: &Painter, s: Still, r: Rect) {
    let grid = STILL[s as usize].1;
    let k = (r.w * p.scale / STILL_SIZE.0 + 0.01).floor().max(1.0) as u32;
    p.pixels(&kept(grid, (0, [0; 3]), butter), r, k);
}
/// The name of the program, at the left of `r`. `size`: how many units a pixel of it is. Returns how wide it is.
pub fn word(p: &Painter, r: Rect, size: f32, col: Color) -> f32 {
    let k = (size * p.scale).round().max(1.0) as u32;
    let b = kept(WORD, (1, bits(col)), |c| (c == '#').then_some(col));
    let (w, h) = ((b.w * k) as f32 / p.scale, (b.h * k) as f32 / p.scale);
    p.pixels(&b, rect(r.x, r.cy() - h / 2.0, w, h), k);
    w
}

/// How large that is, in units.
pub fn word_size(size: f32, scale: f32) -> (f32, f32) {
    let k = (size * scale).round().max(1.0) / scale;
    let w = WORD.lines().map(str::len).max().unwrap_or(1);
    (w as f32 * k, WORD.lines().count() as f32 * k)
}

fn colours(dark: bool) -> fn(char) -> Option<Color> {
    if dark {
        butter
    } else {
        butter_on_light
    }
}
/// Many pictures of the block side by side, over all of `p`.
pub fn sheet(p: &Painter, dark: bool, all: &[butter::Grid], k: u32) {
    let Some(g) = all.first() else { return };
    let rows: Vec<Vec<u8>> = (0..g.h).map(|y| all.iter().flat_map(|g| &g.px[(y * g.w) as usize..((y + 1) * g.w) as usize]).copied().collect()).collect();
    p.pixels(&paint(&rows.iter().map(Vec::as_slice).collect::<Vec<_>>(), colours(dark)), p.area(), k);
}
/// The butter of each theme from its light to its foot, a to g, and the paper around it, l to p and w. What is not in here is butter.
const CUT: [(&str, [u32; 13]); 8] = [
    ("graphite", [0xffffff, 0xf4f5f7, 0xe6e8ec, 0xd3d7dd, 0xa8aeb8, 0x757c88, 0x8d949f, 0x111214, 0x24262a, 0x35383f, 0x4cb4f0, 0xb9c6d2, 0xffffff]),
    ("onyx", [0x9c9c9c, 0x303030, 0x6a6a6a, 0x1c1c1c, 0x0b0b0b, 0x000000, 0x141414, 0xc9c9c9, 0xf4f4f4, 0xffffff, 0xdedede, 0xa8a8a8, 0xffffff]),
    ("lime", [0xf8ffda, 0xe4fa92, 0xd9f66c, 0xc6f135, 0x9ccc1c, 0x6d9410, 0x84b016, 0x0c1c0e, 0x1a381d, 0x2f5f34, 0x47894d, 0xd2e8c2, 0xf6fff0]),
    ("iris", [0xf6f1ff, 0xdccfff, 0xcbb9ff, 0xb39aff, 0x8c6eea, 0x5a3fb8, 0x7253d2, 0x180c40, 0x301b74, 0x5735bb, 0x7f5de6, 0xd8ccf9, 0xf8f4ff]),
    ("ember", [0xfff1e4, 0xffd6b8, 0xffc199, 0xff9d6c, 0xe67748, 0xa4452a, 0xc65c38, 0x360f09, 0x681f13, 0x9e3721, 0xd8633b, 0xf5cdb7, 0xfff5ee]),
    ("paper", [0xffffff, 0xfcf9f0, 0xf3eddf, 0xe9e2d1, 0xcdc3aa, 0xa1947a, 0xb7ab90, 0x2b4fae, 0xe6e9f0, 0xf1f2f5, 0x2b4fae, 0xb9c5e2, 0xffffff]),
    ("frost", [0xffffff, 0xe6f8fe, 0xd0f0fb, 0xace2f6, 0x7cc2de, 0x478aa8, 0x61a5c3, 0x173748, 0x28596f, 0x4c94b3, 0x8fd0e7, 0xd7f0f8, 0xffffff]),
    ("echo", [0xfffbe6, 0xfff0b0, 0xffe58c, 0xfdd96e, 0xf2bf52, 0xcc9033, 0xdda543, 0x0a1238, 0x172870, 0x2d45b8, 0x5b79ee, 0xbccaf8, 0xf4f6ff]),
];
/// A colour of the block as that theme has it.
pub fn cut(theme: &str, c: char) -> Option<Color> {
    let own = CUT.iter().find(|t| t.0 == theme).and_then(|t| Some(rgb(t.1["abcdefglmnopw".find(c)?])));
    own.or_else(|| butter(c))
}
/// The paper of a block, l to p and w.
pub type Coat = [Color; 6];
/// How different its colours have to be from what it stands on.
const APART: f32 = 0.1;
/// And two of them from each other, so that the pattern stays.
const STEP: f32 = 0.05;
/// The paper of that theme so that it can be told from `ground`. Mostly it is as it always is. On its own colour it is the same paper in
/// more light, and what even then is too near goes further away.
pub fn coat(theme: &str, ground: Color) -> Coat {
    let own = ["lmnopw", "lopwww"].map(|all| std::array::from_fn(|i| cut(theme, all.as_bytes()[i] as char).unwrap_or(Color::BLACK)));
    let near = |c: &Coat| c[..4].iter().map(|c| c.apart(ground)).fold(9.0, f32::min);
    let best = if near(&own[0]) >= APART || near(&own[0]) >= near(&own[1]) { own[0] } else { own[1] };
    let light = ground.luminance();
    // Two that were different stay it, also where both have to give way.
    let mut last: Option<(Color, Color)> = None;
    best.map(|own| {
        // On dark ground what is darker still becomes darker, and the rest lighter.
        let to = if light > 0.3 || own.luminance() < light { Color::BLACK } else { rgb(0xffffff) };
        let fits = |c: &Color| c.apart(ground) >= APART && last.is_none_or(|(was, is)| was == own || own.apart(ground) >= APART || c.apart(is) >= STEP);
        let c = (0..=20).map(|i| own.mix(to, i as f32 / 20.0)).find(fits).unwrap_or(to);
        last = Some((own, c));
        c
    })
}
fn worn(coat: &Coat, c: char) -> Option<Color> {
    "lmnopw".find(c).map(|i| coat[i])
}
/// The butter of a theme that takes its colours from the wallpaper is a piece of that: how light each side of it is.
fn lit(c: u8) -> Option<(f32, f32)> {
    Some(match c {
        b'a' => (1.5, 0.16),
        b'b' => (1.12, 0.03),
        b'c' => (1.22, 0.16),
        b'd' => (0.95, 0.03),
        b'e' => (0.7, 0.03),
        b'f' => (0.42, 0.03),
        b'g' => (0.55, 0.03),
        _ => return None,
    })
}
/// Many pictures of the block side by side in the colours of a theme, one unit of `p` for each of their pixels.
pub fn cast(p: &Painter, theme: &str, coat: &Coat, wall: Option<&Bitmap>, all: &[butter::Grid], n: i32) {
    let Some(g) = all.first() else { return };
    let (w, m) = (g.w as usize, butter::room(n) as f32);
    let wall = wall.filter(|b| theme == "echo" && b.w > 0 && b.h > 0);
    let mut px = vec![0u8; w * all.len() * g.h as usize * 4];
    let bytes = |c: Color| [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0).round() as u8);
    // There are many pixels and few colours.
    let plain: [Option<[u8; 4]>; 256] = std::array::from_fn(|c| worn(coat, c as u8 as char).or_else(|| cut(theme, c as u8 as char)).map(bytes));
    for (i, g) in all.iter().enumerate() {
        for (j, c) in g.px.iter().enumerate().filter(|p| *p.1 != b'.') {
            let (x, y) = (j % w, j / w);
            let col = match wall.and_then(|b| Some((b, lit(*c)?))) {
                Some((b, (k, more))) => {
                    let at = |v: usize, from: f32, over: f32| from + ((v as f32 - m) / n as f32).clamp(0.0, 1.0) * over;
                    let (u, v) = ((at(x, 0.3, 0.4) * b.w as f32) as u32, (at(y, 0.25, 0.45) * b.h as f32) as u32);
                    let q = &b.bgra[((v.min(b.h - 1) * b.w + u.min(b.w - 1)) * 4) as usize..][..4];
                    let one = |v: u8| (v as f32 / 255.0 * k + more).min(1.0);
                    Some(bytes(Color { r: one(q[2]), g: one(q[1]), b: one(q[0]), a: 1.0 }))
                }
                None => plain[*c as usize],
            };
            let Some(c) = col else { continue };
            px[((y * w * all.len()) + i * w + x) * 4..][..4].copy_from_slice(&c);
        }
    }
    p.pixels(&Bitmap::new((w * all.len()) as u32, g.h as u32, px), p.area(), 1);
}
/// One picture of the block, its square in the middle of `r` and the room around it outside.
pub fn one(p: &Painter, dark: bool, g: &butter::Grid, k: u32, r: Rect) {
    let rows: Vec<&[u8]> = g.px.chunks(g.w as usize).collect();
    let side = (g.w * k as i32) as f32 / p.scale;
    p.pixels(&paint(&rows, colours(dark)), r.center(side, side), k);
}
/// The block in `r` the way one knows it by. For pictures: elsewhere it moves, see `block.rs`.
pub fn portrait(p: &mut Painter, c: &Palette, r: Rect, way: StartMotion) {
    let (n, k) = block(r.w * p.scale);
    let s = Strip::new(n, way, butter::Reach::free(n), false);
    let side = ((n + 2 * butter::room(n)) * k as i32) as f32 / p.scale;
    p.inner(r.center(side, side), |p| sheet(p, c.dark, &s.frames[s.portrait(way)..][..1], k));
}

/// The mark of Start.
pub fn mark(p: &Painter, c: &Palette, r: Rect) {
    let room = r.w.min(r.h) * p.scale;
    let (grid, k) = fit(room);
    let b = kept(rest(grid), (if c.dark { 0 } else { 2 }, [0; 3]), colours(c.dark));
    let size = (grid.0 * k) as f32;
    if size > room.round() {
        // Smaller than the smallest drawing, as in the picture of the bar in the settings: only the likeness counts there.
        return p.image_fit(&b, r, 1.0);
    }
    let one = 1.0 / p.scale;
    let from = |at: f32, room: f32| (at / one).round() + ((room / one).round() - size).div_euclid(2.0);
    p.pixels(&b, rect(from(r.x, r.w) * one, from(r.y, r.h) * one, size * one, size * one), k);
}

// What lies around in the welcome, painted here pixel by pixel.

/// The paper a code is written on, what it is written with, and the sign that it was copied.
pub const PAPER: Color = rgb(0xfffdf4);
pub const INK: Color = rgb(0x1b1815);
pub const DONE: Color = rgb(0x127538);
/// The pictures worked out so far, by name and colours.
type Made = HashMap<(&'static str, [u32; 3]), Rc<Bitmap>>;

/// A picture that is worked out, as large as its pixels fit into `r`.
fn made(p: &Painter, name: (&'static str, [u32; 3]), r: Rect, (w, h): (usize, usize), col: impl Fn(usize, usize) -> Option<Color>) {
    thread_local!(static MADE: ManuallyDrop<RefCell<Made>> = ManuallyDrop::default());
    let paint = || {
        let mut px = vec![0u8; w * h * 4];
        for (i, q) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if let Some(c) = col(i % w, i / w) {
                *q = [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0).round() as u8);
            }
        }
        Bitmap::new(w as u32, h as u32, px)
    };
    let b = MADE.with(|k| k.borrow_mut().entry(name).or_insert_with(paint).clone());
    p.pixels(&b, r, ((r.w * p.scale / w as f32 + 0.1) as u32).max(1));
}
pub fn envelope(p: &Painter, r: Rect) {
    const W: usize = 38;
    const H: usize = 25;
    made(p, ("envelope", [0; 3]), r, (W, H), |i, j| {
        let (side, foot) = (i == 0 || i == W - 1, j == H - 1);
        if side && (j == 0 || foot) {
            return None;
        }
        let m = i.min(W - 1 - i) as f32;
        let fold = j as i32 - (m * 0.66) as i32;
        butter(match () {
            _ if foot => 'e',
            _ if side || j == 0 => 'b',
            _ if fold < 0 => 'w',
            _ if fold == 0 => 'n',
            _ if fold == 1 => 'p',
            _ if j as i32 >= (H - 1) as i32 - (m * 0.5) as i32 => 'b',
            _ => 'a',
        })
    });
}
/// The paper of the block, rolled up.
pub fn ball(p: &Painter, r: Rect, ground: Color) {
    const N: usize = 24;
    const FOLDS: [(f32, f32, char); 11] = [
        (6.0, 7.0, 'o'),
        (12.0, 4.0, 'w'),
        (17.0, 8.0, 'o'),
        (11.0, 11.0, 'n'),
        (4.0, 13.0, 'n'),
        (18.0, 14.0, 'm'),
        (8.0, 17.0, 'm'),
        (14.0, 18.0, 'l'),
        (20.0, 11.0, 'n'),
        (12.0, 21.0, 'l'),
        (5.0, 19.0, 'l'),
    ];
    let coat = coat("butter", ground);
    made(p, ("ball", bits(ground)), r, (N, N), |i, j| {
        let (x, y) = (i as f32, j as f32);
        let (a, far) = ((y - 12.0).atan2(x - 12.0), (x - 11.5).hypot((y - 12.5) * 1.1));
        if far > 10.0 + 0.9 * (a * 5.0 + 0.6).cos() + 0.6 * (a * 8.0).cos() {
            return None;
        }
        let mut d = FOLDS.map(|(u, v, c)| ((x - u).hypot(y - v), c));
        d.sort_by(|a, b| a.0.total_cmp(&b.0));
        let edge = d[1].0 - d[0].0 < 0.75;
        worn(
            &coat,
            match (d[0].1, edge) {
                ('w', false) | ('w', true) => 'p',
                ('o', true) => 'p',
                ('n', true) => 'o',
                ('m', true) => 'n',
                ('l', true) => 'm',
                (c, _) => c,
            },
        )
    });
}
/// The cover of a record nobody has made: lights in the north.
pub fn aurora(p: &Painter, r: Rect, radius: f32) {
    const N: usize = 43;
    const LIGHT: [u32; 6] = [0x0c1440, 0x16246b, 0x1f56d6, 0x3b8cf5, 0x8fd8c8, 0xffe58c];
    p.within(r, radius);
    p.fill(r, 0.0, rgb(LIGHT[0]));
    // It has to fill the whole of its place, so its pixels are cut at the edge rather than left out.
    let k = (r.w * p.scale / N as f32).ceil();
    let side = N as f32 * k / p.scale;
    made(p, ("aurora", [0; 3]), r.center(side, side), (N, N), |i, j| {
        let (x, y) = (i as f32, j as f32);
        let hill = 33.0 - 3.2 * (x * 0.13 + 0.6).sin() - 1.6 * (x * 0.37).sin();
        if y > hill {
            return Some(rgb(0x070b22));
        }
        let wave = (x * 0.19 + (y * 0.11).sin() * 1.7).sin() * 0.5 + 0.5;
        let high = (1.0 - (y - 19.0 - 5.0 * (x * 0.16 + 1.0).sin()).abs() / 17.0).clamp(0.0, 1.0);
        let v = (0.25 + high * wave * 1.25 + y * 0.004) * 4.2;
        let grain = ((i & 1) * 2 + (j & 1) * 3) as f32 % 4.0 / 4.0;
        Some(rgb(LIGHT[((v + grain * 0.9 - 0.2).floor().max(0.0) as usize).min(5)]))
    });
    p.out();
}
/// The popper without most of its streamers: what comes out of it are the volumes. Where its blues would be lost it is made of butter.
pub fn fired(p: &Painter, r: Rect, ground: Color) {
    let warm = "lmno".chars().filter_map(party).any(|c| c.apart(ground) < APART);
    let grid = POPPER[3].1.lines().map(str::as_bytes).collect::<Vec<_>>();
    made(p, ("fired", [warm as u32, 0, 0]), r, (32, 32), |i, j| {
        let c = *grid.get(j)?.get(i)? as char;
        let stays = "klmnopwyv".contains(c) && !(c == 'v' && j > 9 || c == 'o' && j < 11 && i > 17 || c == 'y' && i > 22);
        let c = if warm { "lmnop".find(c).map_or(c, |i| b"yedba"[i] as char) } else { c };
        party(c).filter(|_| stays)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_is_lost_on_the_panel_of_any_theme() {
        use smooth_core::theme::ALL;
        for (on, dark) in ALL.iter().flat_map(|t| [(t, true), (t, false)]) {
            let ground = on.palette(dark, rgb(0x2b6f9c), None, on.tint).solid;
            for t in ALL {
                let c = coat(t.id, ground);
                let near = c.iter().map(|c| c.apart(ground)).fold(9.0, f32::min);
                assert!(near >= APART, "the paper of {} on {}: {near}", t.id, on.id);
                assert!(c[0].apart(c[1]) >= 0.04 || c[1].apart(c[2]) >= 0.04, "nothing is left of the pattern of {} on {}", t.id, on.id);
            }
            let warm = party('y').unwrap().apart(ground);
            let blue = "lmno".chars().filter_map(party).map(|c| c.apart(ground)).fold(9.0, f32::min);
            assert!(blue >= APART || warm >= APART, "the popper on {}: {blue} {warm}", on.id);
        }
        // Everywhere else the block is what it always was.
        assert_eq!(coat("butter", Color::BLACK).map(Some), ['l', 'm', 'n', 'o', 'p', 'w'].map(butter));
    }
    #[test]
    fn every_drawing_has_the_size_it_says_and_only_known_colours() {
        for g in BLOCK {
            let s = rest(*g);
            assert!(s.len() * 3 == g.1.len() && g.1.lines().all(|l| l.len() == g.0 as usize) && s.lines().count() == g.0 as usize, "{}", g.0);
            // It fills its square.
            assert!(s.lines().all(|l| l.contains(|c| c != '.')), "{}", g.0);
            assert!([true, false].map(|first| s.lines().any(|l| if first { !l.starts_with('.') } else { !l.ends_with('.') })) == [true; 2], "{}", g.0);
        }
        for (_, g) in STILL {
            assert!(g.lines().all(|l| l.len() == STILL_SIZE.0 as usize) && g.lines().count() == STILL_SIZE.1 as usize);
        }
        for (_, g) in BLOCK.iter().chain(STILL) {
            assert!(g.chars().filter(|c| !matches!(c, '.' | '\n' | '\r')).all(|c| butter(c).is_some()));
        }
    }
    #[test]
    fn every_colour_of_what_moves_is_known() {
        for (g, way) in BLOCK.iter().flat_map(|g| StartMotion::ALL.iter().map(move |w| (g, *w))) {
            let n = g.0 as i32;
            for f in Strip::new(n, way, butter::Reach::free(n), false).frames {
                assert!(f.px.iter().all(|c| *c == b'.' || butter(*c as char).is_some()), "{n} {way:?}");
            }
        }
    }
    #[test]
    fn every_theme_has_butter_of_its_own() {
        let of = |t: &str| "abcdefglmnopw".chars().map(|c| cut(t, c).unwrap()).collect::<Vec<_>>();
        let all: Vec<_> = smooth_core::theme::ALL.iter().map(|t| of(t.id)).collect();
        assert!(all.iter().enumerate().all(|(i, a)| all[..i].iter().all(|b| a != b)));
        assert_eq!(of("butter")[0], butter('a').unwrap());
    }
    #[test]
    fn the_mark_is_as_large_as_the_icons_at_every_size_and_scale() {
        for units in [16.0, 20.0, 22.0, 26.0, 28.0, 32.0] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let room: f32 = units * scale;
                let ((n, _), k) = fit(room);
                assert_eq!(k, 1, "{units} at {scale}");
                assert!(n as f32 <= room.round() && n as f32 >= room - 4.0, "{units} at {scale}: {n}");
            }
        }
        let at = |room: f32| {
            let ((n, _), k) = fit(room);
            (n, k)
        };
        assert_eq!([22.0, 27.5, 33.0, 44.0, 96.0, 128.0].map(at), [(22, 1), (28, 1), (32, 1), (44, 1), (48, 2), (64, 2)]);
        assert_eq!(at(9.0).0, 16, "too small for all of them");
    }
}
