// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What stands in for the icons and the pictures of Windows and of other programs, where a picture of ours is made to be shown
//! to others (`icons::MADE_UP`): a sign on a tile, a sheet of paper, a sun over hills. All of it is drawn here.
use crate::icons::{BIG, CARD_PICTURE, LARGE, SIZE};
use smooth_platform::image::Pixels;
use std::sync::atomic::Ordering::Relaxed;

type Rgb = [f32; 3];
const WHITE: Rgb = [255.0; 3];

/// `None`: it is a picture of ours already.
pub fn of(key: &str) -> Option<Pixels> {
    let path = [BIG, CARD_PICTURE, LARGE, "preview:"].iter().find_map(|p| key.strip_prefix(p)).unwrap_or(key);
    let low = path.to_lowercase();
    if low.contains(r"\windows\web\") {
        return Some(land(&low, if key == path || key.starts_with(BIG) { 256 } else { 960 }));
    }
    if let Some(k) = key.strip_prefix(crate::icons::KIND) {
        let side = SIZE.load(Relaxed).max(16) as u32;
        return Some(if k == "exe" { tile(side, "setup") } else { sheet(side, k) });
    }
    if key.is_empty() || key == crate::state::SETTINGS || low.split_once(':').is_some_and(|(p, _)| p.len() > 1) {
        return None;
    }
    let side = SIZE.load(Relaxed).max(16) as u32;
    let kind = std::path::Path::new(&low).extension().map_or(String::new(), |e| e.to_string_lossy().into_owned());
    let document = path.contains(":\\") && !["", "exe", "lnk"].contains(&kind.as_str());
    Some(if document { sheet(side, &kind) } else { tile(side, &low) })
}
fn hash(s: &str) -> usize {
    s.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) as usize
}

/// The distance from the edge of a rounded box, less than nothing inside.
fn block(x: f32, y: f32, [l, t, r, b]: [f32; 4], round: f32) -> f32 {
    let (qx, qy) = ((x - (l + r) / 2.0).abs() - (r - l) / 2.0 + round, (y - (t + b) / 2.0).abs() - (b - t) / 2.0 + round);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - round
}
/// The distance from a line with round ends.
fn line(x: f32, y: f32, [ax, ay, bx, by]: [f32; 4], half: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - ax - t * dx).hypot(y - ay - t * dy) - half
}
/// Paints a square: `f` says for a point, from 0 to 1, what colour there is and how far from its edge the point is.
fn paint(side: u32, layers: &[&dyn Fn(f32, f32) -> (f32, Rgb)]) -> Pixels {
    let k = side as f32;
    let mut bgra = Vec::with_capacity((side * side * 4) as usize);
    for i in 0..side * side {
        let (x, y) = (((i % side) as f32 + 0.5) / k, ((i / side) as f32 + 0.5) / k);
        let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
        for f in layers {
            let (d, col) = f(x, y);
            let part = (0.5 - d * k).clamp(0.0, 1.0);
            c = std::array::from_fn(|n| col[n] * part + c[n] * (1.0 - part));
            a = part + a * (1.0 - part);
        }
        bgra.extend([c[2], c[1], c[0], a * 255.0].map(|v| v.round() as u8));
    }
    Pixels { w: side, h: side, bgra }
}

/// A sign on a coloured tile, the same for the same program every time.
fn tile(side: u32, key: &str) -> Pixels {
    const KNOWN: [(&str, usize, Rgb); 13] = [
        ("explorer", 0, [226.0, 160.0, 44.0]),
        ("notepad", 1, [58.0, 126.0, 224.0]),
        ("calc", 2, [28.0, 150.0, 138.0]),
        ("paint", 3, [214.0, 88.0, 142.0]),
        ("terminal", 4, [58.0, 64.0, 80.0]),
        ("edge", 5, [38.0, 142.0, 200.0]),
        ("chrome", 5, [70.0, 150.0, 84.0]),
        ("notes", 6, [224.0, 96.0, 74.0]),
        ("controlpanel", 7, [112.0, 118.0, 134.0]),
        ("discord", 6, [122.0, 92.0, 224.0]),
        ("trumpet", 3, [226.0, 160.0, 44.0]),
        ("folder", 0, [226.0, 160.0, 44.0]),
        ("taskmgr", 8, [28.0, 150.0, 138.0]),
    ];
    let h = hash(key);
    let (sign, col) = KNOWN.iter().find(|k| key.contains(k.0)).map_or((h % 9, KNOWN[h / 9 % 10].2), |k| (k.1, k.2));
    let ground = move |x: f32, y: f32| (block(x, y, [0.06, 0.06, 0.94, 0.94], 0.21), col.map(|v| (v * (1.1 - 0.24 * y)).min(255.0)));
    let front = move |x: f32, y: f32| {
        let bars = |all: &[[f32; 4]]| all.iter().map(|l| line(x, y, *l, 0.036)).fold(9.0, f32::min);
        let d = match sign {
            0 => block(x, y, [0.25, 0.36, 0.75, 0.71], 0.05).min(block(x, y, [0.25, 0.29, 0.47, 0.5], 0.05)),
            1 => bars(&[[0.3, 0.35, 0.7, 0.35], [0.3, 0.5, 0.7, 0.5], [0.3, 0.65, 0.54, 0.65]]),
            2 => [(0.38, 0.38), (0.62, 0.38), (0.38, 0.62), (0.62, 0.62)].iter().map(|(a, b)| (x - a).hypot(y - b) - 0.075).fold(9.0, f32::min),
            3 => ((x - 0.5).hypot(y - 0.5) - 0.23).max(-((x - 0.58).hypot(y - 0.42) - 0.09)),
            4 => bars(&[[0.31, 0.37, 0.44, 0.5], [0.44, 0.5, 0.31, 0.63], [0.53, 0.65, 0.7, 0.65]]),
            5 => ((x - 0.5).hypot(y - 0.5) - 0.19).abs() - 0.04,
            6 => ((x - 0.5).abs() + (y - 0.5).abs()) * std::f32::consts::FRAC_1_SQRT_2 - 0.18,
            7 => bars(&[[0.3, 0.4, 0.7, 0.4], [0.3, 0.6, 0.7, 0.6]]).min((x - 0.42).hypot(y - 0.4) - 0.075).min((x - 0.58).hypot(y - 0.6) - 0.075),
            _ => bars(&[[0.34, 0.66, 0.34, 0.52], [0.5, 0.66, 0.5, 0.34], [0.66, 0.66, 0.66, 0.44]]),
        };
        (d, WHITE)
    };
    paint(side, &[&ground, &front])
}
/// A document: paper with a band in the colour of its kind.
fn sheet(side: u32, kind: &str) -> Pixels {
    const COLOURS: [Rgb; 5] = [[58.0, 126.0, 224.0], [28.0, 150.0, 138.0], [224.0, 96.0, 74.0], [122.0, 92.0, 224.0], [226.0, 160.0, 44.0]];
    let col = COLOURS[hash(kind) % 5];
    let edge = |x: f32, y: f32| (block(x, y, [0.18, 0.06, 0.82, 0.94], 0.09), [204.0, 208.0, 216.0]);
    let paper = |x: f32, y: f32| (block(x, y, [0.195, 0.075, 0.805, 0.925], 0.075), [250.0, 250.0, 252.0]);
    let lines = |x: f32, y: f32| ([0.28, 0.4, 0.52].iter().map(|l| line(x, y, [0.32, *l, 0.68, *l], 0.02)).fold(9.0, f32::min), [186.0, 192.0, 204.0]);
    let band = move |x: f32, y: f32| (block(x, y, [0.3, 0.66, 0.7, 0.8], 0.045), col);
    paint(side, &[&edge, &paper, &lines, &band])
}
/// A sun over two hills, in the colours of another hour for each name.
fn land(name: &str, w: u32) -> Pixels {
    const HOURS: [[Rgb; 4]; 6] = [
        [[24.0, 30.0, 74.0], [226.0, 104.0, 84.0], [255.0, 206.0, 120.0], [26.0, 24.0, 52.0]],
        [[92.0, 160.0, 214.0], [214.0, 232.0, 240.0], [255.0, 250.0, 226.0], [44.0, 96.0, 92.0]],
        [[14.0, 18.0, 42.0], [54.0, 70.0, 134.0], [236.0, 240.0, 255.0], [10.0, 14.0, 30.0]],
        [[116.0, 60.0, 128.0], [244.0, 164.0, 134.0], [255.0, 232.0, 196.0], [58.0, 32.0, 74.0]],
        [[236.0, 190.0, 92.0], [250.0, 232.0, 188.0], [222.0, 84.0, 52.0], [140.0, 78.0, 40.0]],
        [[22.0, 88.0, 98.0], [150.0, 212.0, 186.0], [255.0, 244.0, 190.0], [12.0, 50.0, 62.0]],
    ];
    let n = hash(name);
    let [top, low, sun, hill] = HOURS[n / 7 % 6];
    let (h, at, turn) = (w * 5 / 8, 0.28 + (n % 5) as f32 * 0.11, (n % 11) as f32);
    let mix = |a: Rgb, b: Rgb, t: f32| -> Rgb { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0)) };
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for i in 0..w * h {
        let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / w as f32);
        let part = |d: f32| (0.5 - d * w as f32).clamp(0.0, 1.0);
        let mut c = mix(top, low, y / 0.46);
        c = mix(c, sun, part((x - at).hypot(y - 0.27) - 0.075));
        c = mix(c, mix(hill, low, 0.35), part(0.4 + 0.045 * (x * 5.0 + turn).sin() - y));
        c = mix(c, hill, part(0.48 + 0.05 * (x * 3.4 + turn * 1.7).sin() - y));
        bgra.extend([c[2], c[1], c[0], 255.0].map(|v| v.round() as u8));
    }
    Pixels { w, h, bgra }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_of_others_is_left() {
        for (key, w) in
            [("MSEdge", 64), (r"C:\Windows\regedit.exe", 64), (r"C:\Users\Ada\Documents\a.docx", 64), (r"C:\Windows\Web\Screen\img100.jpg", 256), (r"large:C:\Windows\Web\Screen\img100.jpg", 960)]
        {
            let p = of(key).unwrap();
            assert_eq!((p.w, p.bgra.len() as u32), (w, p.w * p.h * 4), "{key}");
            assert!(p.bgra.chunks(4).filter(|p| p[3] == 255).count() as u32 > p.w * p.h / 2, "{key}");
        }
        assert!([crate::icons::MINE, crate::icons::TUBE, "cover:x", "", crate::state::SETTINGS].iter().all(|k| of(k).is_none()));
        assert_eq!(of("Paint").unwrap().bgra, of("Paint").unwrap().bgra);
    }
}
