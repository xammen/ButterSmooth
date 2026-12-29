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

#[cfg(test)]
mod tests {
    use super::*;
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
