// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The very first opening, as pictures: the block has landed on the taskbar and melts, the butter runs to both sides, sets, and has
//! the shape and the colour of the bar. All of it is a function of the time, on a grid as coarse as the block is.
//!
//! Only the right half is worked out, the left one is its mirror image. `shell/overlay/pour.rs` shows it.
use crate::color::Color;

/// Seconds since the block began to fall. It lands, begins to melt, the bar can be seen under the butter, the butter is gone.
pub const LANDS: f32 = 0.62;
pub const MELTS: f32 = 0.98;
pub const FLOWS: f32 = 1.0;
pub const BARE: f32 = 4.3;
pub const CLEARS: (f32, f32) = (4.72, 4.94);
/// The taskbar of Windows goes under it, and has gone.
pub const SINKS: (f32, f32) = (1.7, 2.9);
/// All of it is over, and the first card may open.
pub const OVER: f32 = 7.1;
/// Skipping it takes this long, sound included.
pub const SKIPS: f32 = 0.17;
/// How many rows a picture has, above the lower end of what the butter runs over.
pub const ROWS: usize = 40;
/// Faster while the front runs: it is far quicker than the rest of it.
const QUICK: f32 = 1.0 / 120.0;
const SLOW: f32 = 1.0 / 60.0;

/// The bar it becomes, in pixels of the grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bed {
    /// From its middle to its end.
    pub half: usize,
    pub high: usize,
    /// Between it and the end of the screen.
    pub gap: usize,
    pub corner: usize,
}

fn soft(a: f32, b: f32, t: f32) -> f32 {
    let x = ((t - a) / (b - a)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Always the same for the same pixel, 0 to 1.
fn chance(x: usize, y: usize) -> f32 {
    let s = (x as f32 * 7.3 + y as f32 * 131.7).sin() * 43758.547;
    s - s.floor()
}

/// When each picture is shown, and at the end when the last one is over.
pub fn times(bed: Bed) -> Vec<f32> {
    let quick = if bed.half > 500 { SLOW } else { QUICK };
    let mut v = vec![FLOWS];
    while let Some(t) = v.last().copied().filter(|t| *t < CLEARS.1) {
        v.push(t + if t < 3.5 { quick } else { SLOW });
    }
    v
}
/// How far the front has come.
pub fn front(bed: Bed, t: f32) -> f32 {
    let run = (1.0 - (-5.2 * ((t - FLOWS) / 2.5).clamp(0.0, 1.0)).exp()) * 1.006;
    mix(6.0f32.min(bed.half as f32), bed.half as f32, run.min(1.0))
}
/// The picture at `t`: letters of the butter, `k` for what has the colour of the bar, `.` for nothing.
pub fn picture(bed: Bed, t: f32) -> Vec<u8> {
    let (w, rows) = (bed.half, ROWS as f32);
    let mut px = vec![b'.'; w * ROWS];
    let half = front(bed, t);
    let still = soft(3.0, 3.75, t);
    let since = t - FLOWS;
    // It stands on the end of the screen, and rises to where the bar is.
    let foot = mix(rows + 1.0, rows - bed.gap as f32, soft(2.9, 3.6, t));
    let high = mix(bed.high as f32 * 0.57, bed.high as f32, (since / 0.9).clamp(0.0, 1.0));
    for x in 0..w {
        let q = x as f32 + 0.5;
        if q > half {
            break;
        }
        // The front is a round, thicker lip while it runs, and has the corner of the bar once it rests.
        let e = half - q;
        let lip = (1.0 - still) * 2.4 * (-(e - 5.0).powi(2) / 14.0).exp() * (3.4 - t).clamp(0.0, 1.0);
        let r = mix(9.0, bed.corner as f32, still);
        let corner = if e < r { r - (r * r - (r - e).powi(2)).max(0.0).sqrt() } else { 0.0 };
        let wave = (1.0 - still) * ((q * 0.16 - t * 9.0).sin() * 1.5 * (-q / 70.0).exp() * (-since * 0.55).exp() + (q * 0.055 - t * 3.4).sin() * 0.9);
        let wide = 9.0 + 26.0 * soft(1.0, 2.4, t);
        let heap = (1.0 - soft(1.15, 2.5, t)) * 12.0 * (-(q * q) / (2.0 * wide * wide)).exp();
        let top = (foot - high - lip - wave - heap + corner).round().max(0.0) as usize;
        let low = (foot - corner * still).round().max(0.0) as usize;
        // It cools from the middle.
        let cool = (t - 3.62 - q / w as f32 * 0.62) / 0.24;
        for y in top..low.min(ROWS) {
            let (down, up) = (y - top, low - y);
            let mut c = match (down, up) {
                (0, _) => b'a',
                (1, _) => b'b',
                (2 | 3, _) => b'c',
                (_, 1) => b'f',
                (_, 2 | 3) => b'e',
                _ => b'd',
            };
            // Streaks of light ride along on what runs.
            if (4..6).contains(&down) && still < 0.6 && (q * 0.21 - t * 5.5 + down as f32 * 0.55).sin() > 0.86 {
                c = b'b';
            }
            if cool > 0.0 {
                let when = chance(x, y) * 0.8;
                if cool > when + 0.2 {
                    c = b'k';
                } else if cool > when {
                    c = if down < 4 { b'c' } else { b'f' };
                }
            }
            px[y * w + x] = c;
        }
    }
    px
}

/// All pictures on one sheet, row by row, as premultiplied BGRA.
pub struct Sheet {
    pub w: usize,
    pub h: usize,
    pub bgra: Vec<u8>,
    /// When each is shown, in seconds, and its upper left corner on the sheet.
    pub at: Vec<(f32, usize, usize)>,
}
/// `col`: what a letter looks like. It takes a moment, so it belongs on a thread of its own.
pub fn sheet(bed: Bed, col: impl Fn(u8) -> Option<Color>) -> Sheet {
    let times = times(bed);
    // Nothing lies between two of them: where an edge is no whole pixel on the screen, a little of what is next to it is seen.
    let (wide, tall) = (bed.half + 1, ROWS + 1);
    let across = (4096 / wide).clamp(1, times.len());
    let (w, h) = (across * wide, times.len().div_ceil(across) * tall);
    let mut look = [[0u8; 4]; 256];
    for (c, l) in look.iter_mut().enumerate() {
        if let Some(c) = col(c as u8) {
            let q = |v: f32| (v * c.a * 255.0).round() as u8;
            *l = [q(c.b), q(c.g), q(c.r), q(1.0)];
        }
    }
    let (mut bgra, mut at) = (vec![0; w * h * 4], vec![]);
    for (i, t) in times.into_iter().enumerate() {
        let (x, y) = (i % across * wide, i / across * tall);
        at.push((t, x, y));
        for (j, row) in picture(bed, t).chunks_exact(bed.half).enumerate() {
            let from = ((y + j) * w + x) * 4;
            for (to, c) in bgra[from..from + bed.half * 4].as_chunks_mut::<4>().0.iter_mut().zip(row) {
                *to = look[*c as usize];
            }
        }
    }
    Sheet { w, h, bgra, at }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BED: Bed = Bed { half: 197, high: 14, gap: 3, corner: 5 };
    fn is(p: &[u8], x: usize, y: usize) -> bool {
        p[y * BED.half + x] != b'.'
    }
    /// What the bar looks like on this grid.
    fn bar(b: Bed) -> Vec<bool> {
        let (top, low) = (ROWS - b.gap - b.high, ROWS - b.gap);
        (0..ROWS * b.half)
            .map(|i| {
                let (x, y) = (i % b.half, i / b.half);
                let (e, r) = (b.half as f32 - x as f32 - 0.5, b.corner as f32);
                let c = if e < r { r - (r * r - (r - e).powi(2)).sqrt() } else { 0.0 };
                (((top as f32 + c).round() as usize)..((low as f32 - c).round() as usize)).contains(&y)
            })
            .collect()
    }
    #[test]
    fn nothing_lies_next_to_a_picture() {
        let s = sheet(BED, |c| (c != b'.').then_some(Color::WHITE));
        let clear = |x: usize, y: usize| x >= s.w || y >= s.h || s.bgra[(y * s.w + x) * 4 + 3] == 0;
        for (_, x, y) in &s.at {
            assert!((0..BED.half).all(|i| (*y == 0 || clear(x + i, y - 1)) && clear(x + i, y + ROWS)), "above and below {x} {y}");
            assert!((0..ROWS).all(|j| (*x == 0 || clear(x - 1, y + j)) && clear(x + BED.half, y + j)), "beside {x} {y}");
        }
    }
    /// Before the butter goes, it is the bar: the same shape, and all of it in its colour.
    #[test]
    fn it_ends_as_the_bar() {
        for b in [BED, Bed { half: 427, high: 16, gap: 0, corner: 0 }, Bed { half: 60, high: 13, gap: 4, corner: 6 }] {
            for t in [CLEARS.0, CLEARS.1] {
                let p = picture(b, t);
                assert!(p.iter().all(|c| matches!(c, b'k' | b'.')), "something is still warm at {t}");
                assert_eq!(p.iter().map(|c| *c != b'.').collect::<Vec<_>>(), bar(b), "{b:?} at {t}");
            }
        }
    }
    /// The bar is there under it from `BARE` on, and nothing of that may look out from behind the butter.
    #[test]
    fn it_covers_the_bar_that_is_under_it() {
        for i in 0..40 {
            let p = picture(BED, BARE + i as f32 * 0.01);
            assert!(bar(BED).iter().zip(&p).all(|(b, c)| !b || *c != b'.'));
        }
    }
    #[test]
    fn it_only_runs_outwards_and_in_small_steps() {
        let all = times(BED);
        assert!(all.len() < 420 && all.windows(2).all(|w| w[1] > w[0] && w[1] - w[0] < 0.0168));
        let mut was = 0.0;
        for t in &all {
            let now = front(BED, *t);
            assert!(now >= was && (was == 0.0 || now - was < 3.6), "{} at {t}", now - was);
            was = now;
        }
        assert_eq!(was, BED.half as f32);
        // No holes, nothing cut off at the top, and one piece from the middle to the front.
        for t in all.iter().step_by(7) {
            let p = picture(BED, *t);
            assert!((0..BED.half).all(|x| !is(&p, x, 0)), "cut off at {t}");
            let filled: Vec<bool> = (0..BED.half).map(|x| (0..ROWS).any(|y| is(&p, x, y))).collect();
            let n = filled.iter().filter(|f| **f).count();
            assert!(n >= 6 && filled[..n].iter().all(|f| *f), "torn at {t}");
        }
    }
    #[test]
    fn a_sheet_holds_all_of_them() {
        let s = sheet(BED, |c| (c != b'.').then_some(Color::WHITE));
        assert!(s.w <= 4096 && s.h <= 4096 && s.bgra.len() == s.w * s.h * 4, "{}x{}", s.w, s.h);
        assert_eq!(s.at.len(), times(BED).len());
        for (t, x, y) in s.at.iter().step_by(31) {
            let p = picture(BED, *t);
            for j in 0..ROWS {
                for i in 0..BED.half {
                    assert_eq!(s.bgra[((y + j) * s.w + x + i) * 4 + 3] == 255, is(&p, i, j));
                }
            }
        }
        // As wide as the widest screens it still fits on one.
        let wide = Bed { half: 860, ..BED };
        let n = times(wide).len();
        assert!(n.div_ceil(4096 / (wide.half + 1)) * (ROWS + 1) <= 4096);
    }
}
