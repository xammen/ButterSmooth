// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The butter that runs down over the welcome when another theme is chosen, as numbers; `shell/overlay/table.rs` moves it.

/// Always the same for the same number, 0 to 1.
fn chance(i: f32, seed: f32) -> f32 {
    let s = (i * 127.1 + seed * 311.7 + 3.7).sin() * 43758.547;
    s - s.floor()
}
/// The butter between two grounds, in pixels of its own: how far its upper edge reaches above the middle and its lower one below it,
/// for each column.
pub struct Edge {
    pub up: Vec<f32>,
    pub low: Vec<f32>,
}
/// How thick it is at least, in units of the drawing of 800 by 640.
pub const THICK: f32 = 118.0;
/// What was there ends so far above its lower edge.
pub const CUT: f32 = 56.0;
/// The most it reaches above and below that.
pub const ABOVE: f32 = 62.0;
pub const BELOW: f32 = 180.0;
/// `wide`: how many columns, `cell`: how many units each of them is.
pub fn edge(wide: usize, cell: f32, seed: f32) -> Edge {
    let all = wide as f32 * cell;
    let some = |per: f32| ((all / per).round() as usize).max(2);
    let (drips, waves) = (some(89.0), some(133.0));
    let r = |i: usize, more: f32| chance(i as f32 + more, seed);
    let place = |i: usize, n: usize, k: f32, more: f32| (i as f32 + (1.0 - k) / 2.0 + r(i, more) * k) / n as f32 * (all + 40.0) - 20.0;
    let drips: Vec<_> = (0..drips).map(|i| (place(i, drips, 0.6, 1.0), 15.0 + r(i, 20.0) * 13.0, 24.0 + r(i, 40.0).powf(1.7) * 116.0)).collect();
    let waves: Vec<_> = (0..waves).map(|i| (place(i, waves, 0.8, 60.0), 34.0 + r(i, 80.0) * 30.0, 12.0 + r(i, 90.0) * 34.0)).collect();
    let up = |x: f32| waves.iter().map(|(c, w, h)| h * (-((x - c) / w).powi(2)).exp()).fold(0.0, f32::max) + 5.0 * (x / 69.0 + 2.0).sin() + 5.0;
    let low = |x: f32| {
        let one = |(c, w, h): &(f32, f32, f32)| {
            let u = (x - c).abs() / w;
            let drop = if u < 1.0 { h * (1.0 - u.powf(2.6)).powf(0.6) + if *h > 40.0 { 6.0 * (1.0 - u) } else { 0.0 } } else { 0.0 };
            drop.max(h * 0.34 * (-(u / 1.9).powi(2)).exp())
        };
        drips.iter().map(one).fold(0.0, f32::max) + 4.0 * (x / 51.0).sin() + 4.0
    };
    let at = |f: &dyn Fn(f32) -> f32| (0..wide).map(|i| f(i as f32 * cell) / cell).collect();
    Edge { up: at(&up), low: at(&low) }
}
/// The letter of the butter (see `butter.rs`) at column `x` of a drawing, `y` below its upper end, where the butter goes from `from` to
/// `to`.
pub fn cream(x: usize, y: i32, from: i32, to: i32) -> u8 {
    let (u, w) = (y - from, to - y);
    let streak = chance((x >> 2) as f32, 7.0) > 0.8;
    match () {
        _ if u < 0 || w <= 0 => b'.',
        _ if w == 1 => b'f',
        _ if w < 4 => b'e',
        _ if u == 0 => b'a',
        _ if u == 1 => b'b',
        _ if u < 4 || streak && u > 6 && (u as f32) < (to - from) as f32 * 0.62 => b'c',
        _ => b'd',
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_butter_stays_within_its_drawing() {
        for (wide, cell) in [(267, 3.0), (640, 3.0), (1280, 2.0)] {
            for seed in 0..12 {
                let e = edge(wide, cell, seed as f32);
                assert_eq!((e.up.len(), e.low.len()), (wide, wide));
                assert!(e.up.iter().all(|v| (0.0..=ABOVE / cell).contains(v)) && e.low.iter().all(|v| (0.0..=BELOW / cell / 1.15).contains(v)));
                // It hangs in drops, and is no line.
                assert!(e.low.iter().fold(0.0f32, |a, b| a.max(*b)) > 40.0 / cell);
            }
        }
        assert_eq!([0, 1, 9, 10].map(|y| cream(0, y, 0, 10)), [b'a', b'b', b'f', b'.']);
    }
}
