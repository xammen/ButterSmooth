// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Alt+Tab in the middle of the screen: where the pictures of the windows go. Each keeps the shape of its window, every row is full, and
//! each row is lower than the one above it, so the windows used last are the largest.
use crate::{rect, Rect};

/// Around the pictures, and between two of them.
pub const PAD: f32 = 20.0;
pub const GAP: f32 = 12.0;
pub const ROUND: f32 = 8.0;
/// The line with the title of the chosen one, and what is free around it.
const LINE: f32 = 46.0;
/// The title has this much room at least.
const LEAST: f32 = 380.0;
/// It is laid out as if the screen were that much smaller, so that most of what is behind it stays in sight.
const PART: f32 = 0.6;
/// But not as if it were smaller than this, on its longer side: nobody would know their windows again.
const SMALL: f32 = 1100.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub size: (f32, f32),
    pub pictures: Vec<Rect>,
    pub line: Rect,
}

/// Longer or higher ones than that would leave nothing for the others.
fn shape((w, h): (f32, f32)) -> f32 {
    if w >= 1.0 && h >= 1.0 {
        (w / h).clamp(0.42, 2.3)
    } else {
        1.6
    }
}

/// `sizes`: how large the windows are, in the order they come in. `screen`: how large that is.
pub fn plan(sizes: &[(f32, f32)], (sw, sh): (f32, f32)) -> Plan {
    let part = (SMALL / sw.max(sh).max(1.0)).clamp(PART, 1.0);
    let screen = (sw * part, sh * part);
    let shapes: Vec<f32> = sizes.iter().map(|s| shape(*s)).collect();
    if shapes.is_empty() {
        return Plan { size: (LEAST + 2.0 * PAD, 2.0 * LINE), pictures: vec![], line: rect(PAD, LINE / 2.0, LEAST, LINE) };
    }
    recent(&shapes, screen).unwrap_or_else(|| wall(&shapes, screen))
}

struct Best {
    cost: f32,
    w: f32,
    /// How many are in a row, and how high it is.
    rows: Vec<(usize, f32)>,
}
/// How high the rows are to be, and how good what has been found so far is.
struct Search<'a> {
    /// The sum of the shapes up to each of them.
    sums: &'a [f32],
    first: f32,
    ratio: f32,
    high: f32,
    most: usize,
    w: f32,
    bias: f32,
    best: Option<Best>,
}
impl Search<'_> {
    fn go(&mut self, from: usize, above: f32, used: f32, rows: &mut Vec<(usize, f32)>, cost: f32) {
        if self.best.as_ref().is_some_and(|b| cost + self.bias >= b.cost) {
            return;
        }
        let n = self.sums.len() - 1;
        if from == n {
            self.best = Some(Best { cost: cost + self.bias, w: self.w, rows: rows.clone() });
            return;
        }
        if rows.len() >= self.most {
            return;
        }
        let wanted = self.first * self.ratio.powi(rows.len() as i32);
        for to in from + 1..=n {
            let h = (self.w - (to - from - 1) as f32 * GAP) / (self.sums[to] - self.sums[from]);
            if h < 34.0 {
                break;
            }
            if h > above * 0.9 || used + h > self.high {
                continue;
            }
            let off = (h / wanted).ln();
            rows.push((to - from, h));
            self.go(to, h, used + h + GAP, rows, cost + off * off + 0.03);
            rows.pop();
        }
    }
}
/// Full rows: how wide the panel is decides how high they are.
fn recent(shapes: &[f32], (sw, sh): (f32, f32)) -> Option<Plan> {
    let up = sh > sw;
    let mut sums = vec![0.0];
    shapes.iter().for_each(|s| sums.push(sums[sums.len() - 1] + s));
    let (first, ratio, high, most) = if up { (sh * 0.24, 0.78, sh * 0.7, 7) } else { (sh * 0.32, 0.66, sh * 0.74, 5) };
    let widths: &[f32] = if up { &[0.88] } else { &[0.5, 0.58, 0.66, 0.74, 0.82] };
    let mut s = Search { sums: &sums, first, ratio, high: high - PAD - LINE, most, w: 0.0, bias: 0.0, best: None };
    for k in widths {
        (s.w, s.bias) = (sw * k - 2.0 * PAD, (k - 0.5) * 0.35);
        s.go(0, first * 1.12 / 0.9, 0.0, &mut vec![], 0.0);
    }
    let best = s.best?;
    let (mut y, mut all) = (PAD, shapes.iter());
    let mut pictures = vec![];
    for (n, h) in best.rows {
        let mut x = PAD;
        for a in all.by_ref().take(n) {
            pictures.push(rect(x, y, a * h, h));
            x += a * h + GAP;
        }
        y += h + GAP;
    }
    Some(Plan { size: (best.w + 2.0 * PAD, y - GAP + LINE), pictures, line: rect(PAD, y - GAP, best.w, LINE) })
}

/// Where to begin each of `k` rows so that the longest is as short as it can be.
fn cut(shapes: &[f32], k: usize) -> Vec<(usize, usize)> {
    let n = shapes.len();
    let mut sums = vec![0.0];
    shapes.iter().for_each(|s| sums.push(sums[sums.len() - 1] + s));
    let across = |i: usize, j: usize| sums[j] - sums[i] + (j - i - 1) as f32 * 0.1;
    let mut longest = vec![vec![f32::MAX; n + 1]; k + 1];
    let mut begins = vec![vec![0; n + 1]; k + 1];
    longest[0][0] = 0.0;
    for r in 1..=k {
        for j in r..=n {
            for i in r - 1..j {
                let v = longest[r - 1][i].max(across(i, j));
                if v < longest[r][j] {
                    (longest[r][j], begins[r][j]) = (v, i);
                }
            }
        }
    }
    let (mut out, mut j) = (vec![], n);
    for r in (1..=k).rev() {
        out.push((begins[r][j], j));
        j = begins[r][j];
    }
    out.reverse();
    out
}
/// All of one height. For so few windows that they cannot fill a row, and for shapes that fit in no other way.
fn wall(shapes: &[f32], (sw, sh): (f32, f32)) -> Plan {
    let up = sh > sw;
    let (wide, high, cap, most) = if up { (sw * 0.9, sh * 0.62, sh * 0.19, 6) } else { (sw * 0.86, sh * 0.7, sh * 0.3, 3) };
    let (wide, high) = (wide - 2.0 * PAD, high - PAD - LINE);
    let sum = |(i, j): (usize, usize)| shapes[i..j].iter().sum::<f32>();
    let air = |(i, j): (usize, usize)| (j - i - 1) as f32 * GAP;
    let mut best: Option<(f32, Vec<(usize, usize)>)> = None;
    // Dozens of windows need more rows, however low these are.
    for k in 1..=shapes.len().min(most.max(shapes.len() / 12)) {
        let rows = cut(shapes, k);
        let fits = rows.iter().map(|r| (wide - air(*r)) / sum(*r)).fold(cap.min((high - (k - 1) as f32 * GAP) / k as f32), f32::min);
        // One row more only if that can be seen.
        if best.as_ref().is_none_or(|b| fits > b.0 * 1.18) {
            best = Some((fits, rows));
        }
    }
    let (h, rows) = best.unwrap();
    let w = rows.iter().map(|r| sum(*r) * h + air(*r)).fold(LEAST.min(wide), f32::max);
    let (mut y, mut pictures) = (PAD, vec![]);
    for r in rows {
        let mut x = PAD + (w - sum(r) * h - air(r)) / 2.0;
        for a in &shapes[r.0..r.1] {
            pictures.push(rect(x, y, a * h, h));
            x += a * h + GAP;
        }
        y += h + GAP;
    }
    Plan { size: (w + 2.0 * PAD, y - GAP + LINE), pictures, line: rect(PAD, y - GAP, w, LINE) }
}

impl Plan {
    /// The one below this one, or above it, that is nearest. At the edge it stays.
    pub fn beside(&self, at: usize, down: bool) -> usize {
        let Some(c) = self.pictures.get(at) else { return at };
        let far = |r: &Rect| {
            let dy = (r.cy() - c.cy()) * if down { 1.0 } else { -1.0 };
            let beside = (r.x - c.cx()).max(c.cx() - r.right()).max(0.0);
            (dy >= 4.0).then_some(dy * 4.0 + beside * 2.0 + (r.cx() - c.cx()).abs() * 0.1)
        };
        let all = self.pictures.iter().enumerate().filter_map(|(i, r)| Some((i, far(r)?)));
        all.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(at, |b| b.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(n: usize) -> Vec<(f32, f32)> {
        const SOME: [(f32, f32); 7] = [(1600.0, 960.0), (900.0, 1000.0), (1280.0, 800.0), (420.0, 860.0), (2560.0, 1040.0), (0.0, 0.0), (760.0, 520.0)];
        (0..n).map(|i| SOME[i * 5 % 7]).collect()
    }
    #[test]
    fn any_number_fits_on_any_screen() {
        for screen in [(1920.0, 1080.0), (1536.0, 864.0), (1097.0, 617.0), (3440.0, 1440.0), (1080.0, 1920.0), (720.0, 1280.0)] {
            for n in (0..=40).chain([80, 200]) {
                let s = sizes(n);
                let p = plan(&s, screen);
                assert_eq!(p.pictures.len(), n);
                assert!(p.size.0 <= screen.0 * 0.92 && p.size.1 <= screen.1 * 0.8, "{n} on {screen:?}: {:?}", p.size);
                assert!(p.line.y >= 0.0 && p.line.bottom() <= p.size.1 + 0.1 && p.line.w >= 300.0);
                for (i, r) in p.pictures.iter().enumerate() {
                    assert!(r.x >= PAD - 0.1 && r.right() <= p.size.0 - PAD + 0.1 && r.bottom() <= p.line.y + 0.1, "{n} on {screen:?}: {r:?}");
                    assert!((r.w / r.h - shape(s[i])).abs() < 0.01, "it has the shape of its window");
                    if let Some(q) = p.pictures.get(i + 1) {
                        assert!(q.y > r.bottom() || q.x >= r.right() + GAP - 0.1 && q.y == r.y, "in reading order, and none on another");
                    }
                }
            }
        }
    }
    #[test]
    fn most_of_the_screen_stays_in_sight() {
        for screen in [(2560.0, 1440.0), (1920.0, 1080.0), (1440.0, 2560.0)] {
            for n in 1..=30 {
                let (w, h) = plan(&sizes(n), screen).size;
                assert!(w * h < screen.0 * screen.1 * 0.27, "{n} on {screen:?}: {w} by {h}");
            }
        }
    }
    #[test]
    fn the_last_used_are_the_largest() {
        for screen in [(1920.0, 1080.0), (1080.0, 1920.0)] {
            for n in [8, 15, 30] {
                let p = plan(&vec![(1280.0, 800.0); n], screen).pictures;
                assert!(p.windows(2).all(|w| w[1].h <= w[0].h + 0.1), "{n}: {p:?}");
                assert!(p[0].h > 1.6 * p[n - 1].h, "{n}: {p:?}");
            }
        }
    }
    #[test]
    fn up_and_down() {
        let p = plan(&[(1280.0, 800.0); 15], (1920.0, 1080.0));
        let below = p.beside(0, true);
        assert!(p.pictures[below].y > p.pictures[0].bottom() && p.pictures[below].x < p.pictures[0].cx());
        assert_eq!((p.beside(below, false), p.beside(0, false), p.beside(14, true), p.beside(99, true)), (0, 0, 14, 99));
        // From anywhere every row can be reached.
        let mut at = 14;
        while p.beside(at, false) != at {
            at = p.beside(at, false);
        }
        assert_eq!(p.pictures[at].y, PAD);
    }
    #[test]
    #[ignore = "measures"]
    fn how_long_it_takes() {
        for n in [8, 15, 30, 60, 200] {
            let s = sizes(n);
            let t = std::time::Instant::now();
            for _ in 0..20 {
                std::hint::black_box(plan(&s, (1920.0, 1080.0)));
            }
            println!("{n}: {:?}", t.elapsed() / 20);
        }
    }
}
