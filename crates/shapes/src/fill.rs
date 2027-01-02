//! How much of each pixel an outline covers. It is worked out and not sampled, so an edge has as many shades as there are.
use crate::ink::Point;

/// Outlines on so many pixels. Those of one thing are put on it one after the other, and where they lie over each other it is not more
/// than one of them.
#[derive(Clone, Debug, Default)]
pub struct Mask {
    /// The corner of it and its size, in pixels.
    pub at: (i32, i32),
    pub size: (usize, usize),
    pub much: Vec<f32>,
    /// What each edge changes from its pixel on, to the end of the row.
    edges: Vec<f32>,
}
impl Mask {
    /// Nothing is on it, and it is this large.
    pub fn begin(&mut self, at: (i32, i32), size: (i32, i32)) {
        (self.at, self.size) = (at, (size.0.max(0) as usize, size.1.max(0) as usize));
        self.much.clear();
        self.much.resize(self.size.0 * self.size.1, 0.0);
    }
    /// All that lies in a closed outline that never crosses itself the other way round.
    pub fn add(&mut self, outline: &[Point]) {
        let (Some(first), (w, h)) = (outline.first(), self.size) else { return };
        let (l, t, r, b) = outline.iter().fold((first.0, first.1, first.0, first.1), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)));
        // Nobody draws that far, and what is no number is no place.
        if !outline.iter().all(|p| p.0.abs() < 1e6 && p.1.abs() < 1e6) {
            return;
        }
        // It is worked out from its own corner and never from that of the mask: a pixel is covered as much, to the last bit, whichever part
        // of the picture is painted. Only the rows of the mask are looked at, and there nothing to the right of it.
        let (x, y) = (l.floor(), t.floor());
        let on = |v: f32, from: i32, long: usize| (v as i64 - from as i64).clamp(0, long as i64) as usize;
        let (x0, x1) = (on(x, self.at.0, w), on(r.ceil(), self.at.0, w));
        let (y0, y1) = (on(y, self.at.1, h), on(b.ceil(), self.at.1, h));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let (wide, high) = ((r.ceil() - x) as usize, y1 - y0);
        // So far into the outline the mask begins.
        let (left, above) = ((self.at.0 as i64 + x0 as i64 - x as i64) as usize, (self.at.1 as i64 + y0 as i64 - y as i64) as usize);
        let row = wide + 2;
        self.edges.clear();
        self.edges.resize(row * high, 0.0);
        let to = |p: Point| (p.0 - x, p.1 - y);
        let mut a = to(*outline.last().unwrap());
        for p in outline {
            let b = to(*p);
            edge(&mut self.edges, wide, above..above + high, a, b);
            a = b;
        }
        for y in 0..high {
            let edges = &self.edges[y * row..][..row];
            let mut sum = edges[..left].iter().fold(0.0f32, |a, e| a + e);
            for (m, e) in self.much[(y0 + y) * w + x0..][..x1 - x0].iter_mut().zip(&edges[left..]) {
                sum += e;
                *m = m.max(sum.abs().min(1.0));
            }
        }
    }
}
/// One side of an outline: what it leaves in each of these rows it goes through. All of it lies within the width.
fn edge(out: &mut [f32], w: usize, rows: std::ops::Range<usize>, a: Point, b: Point) {
    if a.1 == b.1 {
        return;
    }
    let (way, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
    let (top, end) = (a.1.max(rows.start as f32), b.1.min(rows.end as f32));
    if top >= end {
        return;
    }
    let lean = (b.0 - a.0) / (b.1 - a.1);
    let (least, most) = (a.0.min(b.0), a.0.max(b.0));
    let at = |y: f32| (a.0 + (y - a.1) * lean).clamp(least, most);
    let mut x = at(top);
    for y in top as usize..(end.ceil() as usize).min(rows.end) {
        let (from, to) = (top.max(y as f32), end.min((y + 1) as f32));
        let next = at(to);
        let d = (to - from) * way;
        let (l, r) = if x < next { (x, next) } else { (next, x) };
        let first = l.floor();
        let i = (y - rows.start) * (w + 2) + first as usize;
        if r <= first + 1.0 {
            // All in one pixel.
            let m = d * (1.0 - ((l + r) / 2.0 - first));
            out[i] += m;
            out[i + 1] += d - m;
        } else {
            let s = 1.0 / (r - l);
            let e = l - first;
            let a0 = 0.5 * s * (1.0 - e) * (1.0 - e);
            let last = r.ceil();
            let q = r - last + 1.0;
            let am = 0.5 * s * q * q;
            let n = (last - first) as usize;
            out[i] += d * a0;
            if n == 2 {
                out[i + 1] += d * (1.0 - a0 - am);
            } else {
                let a1 = s * (1.5 - e);
                out[i + 1] += d * (a1 - a0);
                out[i + 2..i + n - 1].iter_mut().for_each(|o| *o += d * s);
                let a2 = a1 + (n - 3) as f32 * s;
                out[i + n - 1] += d * (1.0 - a2 - am);
            }
            out[i + n] += d * am;
        }
        x = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::Form;
    use crate::rect;
    fn on(outlines: &[Vec<Point>], at: (i32, i32), size: (i32, i32)) -> Mask {
        let mut m = Mask::default();
        m.begin(at, size);
        outlines.iter().for_each(|o| m.add(o));
        m
    }
    #[test]
    fn a_pixel_is_covered_as_much_as_it_is() {
        let m = on(&[vec![(1.25, 1.5), (4.0, 1.5), (4.0, 3.0), (1.25, 3.0)]], (0, 0), (6, 4));
        let row = |y: usize| m.much[y * 6..][..6].to_vec();
        assert_eq!(row(0), [0.0; 6]);
        assert_eq!(row(1), [0.0, 0.375, 0.5, 0.5, 0.0, 0.0]);
        assert_eq!(row(2), [0.0, 0.75, 1.0, 1.0, 0.0, 0.0]);
        // Half of a pixel by a slope, whichever way round it goes.
        for o in [vec![(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)], vec![(0.0, 2.0), (2.0, 0.0), (0.0, 0.0)]] {
            let m = on(&[o], (0, 0), (2, 2));
            assert!(m.much.iter().zip([1.0, 0.5, 0.5, 0.0]).all(|(a, b)| (a - b).abs() < 1e-6), "{:?}", m.much);
        }
    }
    #[test]
    fn a_part_of_it_looks_as_all_of_it() {
        let mut all: Vec<Vec<Point>> = vec![];
        for f in [Form::Ring(rect(-20.0, 11.3, 170.0, 60.0)), Form::Box(rect(8.2, -14.0, 90.0, 71.7)), Form::Line((-40.0, 3.0), (300.0, 77.0))] {
            all.extend(f.pieces(6.3, 1.0).into_iter().map(|p| p.outline));
        }
        let whole = on(&all, (0, 0), (120, 80));
        assert!(whole.much.iter().filter(|m| **m > 0.99).count() > 1000);
        for (x, y, w, h) in [(0, 0, 10, 80), (37, 5, 21, 40), (110, 60, 30, 40), (-10, -10, 60, 30), (64, 64, 1, 1)] {
            let part = on(&all, (x, y), (w, h));
            for j in 0..h {
                for i in 0..w {
                    if (0..120).contains(&(x + i)) && (0..80).contains(&(y + j)) {
                        let (a, b) = (part.much[(j * w + i) as usize], whole.much[((y + j) * 120 + x + i) as usize]);
                        assert!(a == b, "{x} {y}: {a} and {b} at {i} {j}");
                    }
                }
            }
        }
    }
    /// A ring and a box are one even line, without a seam between their pieces, and they are where they were drawn.
    #[test]
    fn no_seam_is_seen() {
        for k in [1.0, 1.5, 2.0] {
            for size in [3.0 * k, 7.5 * k] {
                let r = rect(30.3, 30.7, 140.0, 90.0);
                for f in [Form::Ring(r), Form::Box(r)] {
                    let all: Vec<_> = f.pieces(size, k).into_iter().map(|p| p.outline).collect();
                    let m = on(&all, (0, 0), (200, 150));
                    // Straight through every side there is as much of it as it is thick.
                    for x in 60..140 {
                        let sum: f32 = (0..75).map(|y| m.much[y * 200 + x]).sum();
                        let slope = if let Form::Ring(_) = f {
                            let u = (x as f32 + 0.5 - r.cx()) / (r.w / 2.0);
                            (1.0 + (r.h / r.w * u / (1.0 - u * u).sqrt()).powi(2)).sqrt()
                        } else {
                            1.0
                        };
                        assert!((sum - size * slope).abs() < 0.08 * size, "{f:?} {size} at {x}: {sum}");
                    }
                }
            }
        }
    }
    #[test]
    fn nothing_breaks_on_what_is_no_outline() {
        let m = on(
            &[
                vec![],
                vec![(1.0, 1.0)],
                vec![(f32::NAN, 0.0), (3.0, 3.0), (1.0, 5.0)],
                vec![(0.0, 0.0), (f32::MAX, 3.0), (1.0, 5.0)],
                vec![(9.0, 9.0), (99.0, 9.0), (99.0, 99.0)],
                vec![(-9.0, -9.0), (-1.0, 40.0), (-20.0, 40.0)],
            ],
            (0, 0),
            (8, 8),
        );
        assert!(m.much.iter().all(|m| *m == 0.0));
        on(&[vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]], (0, 0), (0, -3));
    }
}
