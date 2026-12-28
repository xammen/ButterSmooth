//! One kind of corner for everything: it bends little by little instead of all at once, and what lies in something
//! else has the corners that fit in there.
use crate::Rect;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, SQRT_2};

/// How gently a corner begins, from 0 (a quarter of a circle) to 1. Design tools call it corner smoothing.
pub const SMOOTH: f32 = 0.8;
/// Nothing that has round corners gets sharper than this.
pub const LEAST: f32 = 4.0;

/// The radius of something that lies `gap` inside something with the radius `outer`: both corners then have the same
/// centre, and the space between them is as wide in the corner as along the edges.
pub const fn inner(outer: f32, gap: f32) -> f32 {
    (outer - gap).max(LEAST.min(outer)).min(outer.max(0.0))
}
/// The other way round: what surrounds something with this radius, `gap` outside of it.
pub const fn outer(inner: f32, gap: f32) -> f32 {
    inner + gap
}

/// One corner of a box. Its points are counted from where the two edges would meet, into the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub radius: f32,
    /// How much of the smoothing there is room for. None at all in a capsule, which is as round as can be.
    pub smooth: f32,
}

/// The same corner from three ordinary ones, for those who can only cut with circles and ellipses: what lies in all
/// three boxes is the shape. The first is a circle, the others are the same ellipse, lying and standing.
/// Each is `[at no smoothing, more with each unit of it]`, in radii.
pub const CIRCLE: [f32; 2] = [1.0, 0.0093];
pub const LONG: [f32; 2] = [1.0, 0.3895];
pub const SHORT: [f32; 2] = [0.4297, 0.1672];

impl Corner {
    /// The corner of a box of this size.
    pub fn new(w: f32, h: f32, radius: f32) -> Corner {
        let half = (w.min(h) / 2.0).max(0.0);
        let radius = radius.clamp(0.0, half);
        Corner { radius, smooth: if radius > 0.0 { (half / radius - 1.0).clamp(0.0, SMOOTH) } else { 0.0 } }
    }
    /// How far along the edges it reaches.
    pub fn reach(&self) -> f32 {
        self.radius * (1.0 + self.smooth)
    }
    /// Three curves, each a cubic Bézier, from one edge (`y` = 0) to the other (`x` = 0).
    pub fn curves(&self) -> [[(f32, f32); 4]; 3] {
        let (r, s) = (self.radius, self.smooth);
        // The circle is left with the middle of the corner; on both sides a curve leads up to it whose bend begins at nothing.
        let from = FRAC_PI_4 * s;
        let end = (1.0 - from.sin(), 1.0 - from.cos());
        let c = (from / 2.0).tan() * from.cos();
        let half = (FRAC_PI_2 - 2.0 * from) / 2.0;
        let b = ((1.0 + s) - half.sin() * SQRT_2 - c - c * from.tan()) / 3.0;
        let p = |x: f32, y: f32| (x * r, y * r);
        let lead = [p(1.0 + s, 0.0), p(1.0 + s - 2.0 * b, 0.0), p(1.0 + s - 3.0 * b, 0.0), p(end.0, end.1)];
        let k = 4.0 / 3.0 * (half / 2.0).tan();
        let turn = |(x, y): (f32, f32)| (y, x);
        let near = p(end.0 - k * from.cos(), end.1 + k * from.sin());
        [lead, [lead[3], near, turn(near), turn(lead[3])], [turn(lead[3]), turn(lead[2]), turn(lead[1]), turn(lead[0])]]
    }
    /// The radii of the three boxes, see `CIRCLE`.
    pub fn boxes(&self) -> [(f32, f32); 3] {
        let [c, l, s] = [CIRCLE, LONG, SHORT].map(|[a, b]| (a + b * self.smooth) * self.radius);
        [(c, c), (l, s), (s, l)]
    }
    /// To ask how far points are from the edge.
    pub fn edge(&self) -> Edge {
        const STEPS: usize = 14;
        let mut line = vec![];
        for c in self.curves() {
            line.extend((0..STEPS).map(|i| along(&c, i as f32 / STEPS as f32)));
        }
        line.push((0.0, self.reach()));
        let mut parts = vec![];
        for some in line.windows(2).collect::<Vec<_>>().chunks(LANES) {
            // What is left over repeats the last one.
            let of = |f: fn(&[(f32, f32)]) -> f32| std::array::from_fn(|i| f(some[i.min(some.len() - 1)]));
            parts.push(Part {
                x: of(|s| s[0].0),
                y: of(|s| s[0].1),
                dx: of(|s| s[1].0 - s[0].0),
                dy: of(|s| s[1].1 - s[0].1),
                per: of(|s| match (s[1].0 - s[0].0).powi(2) + (s[1].1 - s[0].1).powi(2) {
                    0.0 => 0.0,
                    long => 1.0 / long,
                }),
            });
        }
        Edge { line, parts }
    }
}

/// A point of a curve, `t` from 0 to 1.
pub fn along(c: &[(f32, f32); 4], t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    c.iter().zip(k).fold((0.0, 0.0), |a, (p, k)| (a.0 + p.0 * k, a.1 + p.1 * k))
}

/// The edge of a box around one of its corners, both sides going on without end.
pub struct Edge {
    line: Vec<(f32, f32)>,
    parts: Vec<Part>,
}
/// So many pieces of the line are looked at in one go: a shadow asks for tens of thousands of points, while something moves.
const LANES: usize = 8;
/// Where pieces begin, how far they go, and one through the square of their length.
struct Part {
    x: [f32; LANES],
    y: [f32; LANES],
    dx: [f32; LANES],
    dy: [f32; LANES],
    per: [f32; LANES],
}
impl Edge {
    /// How far a point is outside; less than nothing inside. `x` and `y` as in `Corner`.
    pub fn distance(&self, x: f32, y: f32) -> f32 {
        let reach = self.line[0].0;
        // Next to a straight side there is nothing to search.
        if x >= reach || y >= reach {
            return if x >= reach && y >= reach {
                -x.min(y)
            } else if x >= reach {
                -y
            } else {
                -x
            };
        }
        let mut near = [f32::MAX; LANES];
        for p in &self.parts {
            for i in 0..LANES {
                let (rx, ry) = (x - p.x[i], y - p.y[i]);
                let t = ((rx * p.dx[i] + ry * p.dy[i]) * p.per[i]).clamp(0.0, 1.0);
                let (ox, oy) = (rx - p.dx[i] * t, ry - p.dy[i] * t);
                near[i] = near[i].min(ox * ox + oy * oy);
            }
        }
        let near = near.into_iter().fold(f32::MAX, f32::min).sqrt();
        // The curve only goes one way: from the right to the left, and down.
        let after = self.line.partition_point(|p| p.0 > x);
        let above = after.checked_sub(1).and_then(|i| self.line.get(i..i + 2)).is_some_and(|s| y < s[0].1 + (s[1].1 - s[0].1) * (x - s[0].0) / (s[1].0 - s[0].0));
        let out = x < 0.0 || y < 0.0 || above;
        if out {
            near
        } else {
            -near
        }
    }
}

/// The outline of a box, once around: for each corner where it begins and its curves. Straight lines are in between.
pub fn outline(a: Rect, radius: f32) -> [[[(f32, f32); 4]; 3]; 4] {
    let there = Corner::new(a.w, a.h, radius).curves();
    let back = [2, 1, 0].map(|i| [3, 2, 1, 0].map(|j| there[i][j]));
    let put = |c: [[(f32, f32); 4]; 3], x: f32, y: f32, right: f32, down: f32| c.map(|c| c.map(|p| (x + p.0 * right, y + p.1 * down)));
    [put(back, a.x, a.y, 1.0, 1.0), put(there, a.right(), a.y, -1.0, 1.0), put(back, a.right(), a.bottom(), -1.0, -1.0), put(there, a.x, a.bottom(), 1.0, -1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rect;

    fn points(c: &Corner) -> Vec<(f32, f32)> {
        c.curves().iter().flat_map(|c| (0..=200).map(|i| along(c, i as f32 / 200.0)).collect::<Vec<_>>()).collect()
    }
    /// How far a point is outside the box with these radii.
    fn ellipse((a, b): (f32, f32), (x, y): (f32, f32)) -> bool {
        x < 0.0 || y < 0.0 || x < a && y < b && ((a - x) / a).powi(2) + ((b - y) / b).powi(2) > 1.0
    }

    #[test]
    fn what_lies_inside_has_the_same_centre() {
        assert_eq!((inner(30.0, 18.0), inner(26.0, 8.0), inner(18.0, 8.0)), (12.0, 18.0, 10.0));
        // Never sharp, never rounder than what is around it.
        assert_eq!((inner(10.0, 9.0), inner(3.0, 9.0), inner(0.0, 2.0), inner(12.0, 0.0)), (LEAST, 3.0, 0.0, 12.0));
        assert_eq!(inner(outer(9.0, 7.0), 7.0), 9.0);
        // The space between two of them is even all the way around.
        let (out, gap) = (Corner::new(400.0, 300.0, 30.0), 12.0);
        let edge = out.edge();
        let within = Corner::new(400.0 - 2.0 * gap, 300.0 - 2.0 * gap, inner(30.0, gap));
        for (x, y) in points(&within) {
            let d = -edge.distance(x + gap, y + gap);
            assert!((d - gap).abs() < 0.45, "{d}");
        }
    }

    #[test]
    fn a_corner_begins_without_a_break() {
        for (w, h, r) in [(400.0, 300.0, 28.0), (90.0, 62.0, 17.0), (300.0, 30.0, 11.0), (100.0, 44.0, 21.0)] {
            let c = Corner::new(w, h, r);
            assert!(c.smooth > 0.0);
            let v = c.curves();
            assert!((v[0][0].0 - c.reach()).abs() < 1e-3 && v[0][0].1 == 0.0);
            // Straight at first: the first three points are in line, so the bend begins at nothing.
            assert!(v[0][1].1 == 0.0 && v[0][2].1 == 0.0);
            for i in 0..2 {
                let ([_, _, p, q], [a, b, ..]) = (v[i], v[i + 1]);
                assert_eq!(q, a);
                let (d, e) = ((q.0 - p.0, q.1 - p.1), (b.0 - a.0, b.1 - a.1));
                let sine = (d.0 * e.1 - d.1 * e.0) / (d.0.hypot(d.1) * e.0.hypot(e.1));
                assert!(sine.abs() < 0.01, "a kink of {sine}");
            }
            // The bend grows from nothing to that of the circle, in no sudden step.
            let bend = |c: &[(f32, f32); 4], t: f32| {
                let e = 0.02;
                let (a, b, d) = (along(c, t - e), along(c, t), along(c, t + e));
                let (u, v) = ((b.0 - a.0, b.1 - a.1), (d.0 - b.0, d.1 - b.1));
                ((u.0 * v.1 - u.1 * v.0) / (u.0.hypot(u.1) * v.0.hypot(v.1))).abs().asin() / ((u.0.hypot(u.1) + v.0.hypot(v.1)) / 2.0) * r
            };
            assert!(bend(&v[0], 0.02) < 0.25);
            let all: Vec<f32> = (1..50).map(|i| bend(&v[0], i as f32 / 50.0)).collect();
            assert!(all.windows(2).all(|w| (w[1] - w[0]).abs() < 0.2), "{all:?}");
            assert!((bend(&v[1], 0.5) - 1.0).abs() < 0.03);
        }
    }

    #[test]
    fn a_capsule_stays_a_capsule() {
        for h in [6.0, 24.0, 44.0] {
            let c = Corner::new(200.0, h, 99.0);
            assert_eq!((c.radius, c.smooth), (h / 2.0, 0.0));
            for (x, y) in points(&c) {
                let d = (x - c.radius).hypot(y - c.radius);
                assert!((d - c.radius).abs() < 0.001 * h, "{d}");
            }
        }
    }

    #[test]
    fn nothing_is_too_small() {
        for (w, h) in [(0.0, 0.0), (1.0, 1.0), (0.3, 40.0), (3.0, 2.0), (-4.0, 10.0)] {
            for r in [0.0, 0.5, 4.0, 30.0] {
                let c = Corner::new(w, h, r);
                assert!(c.radius >= 0.0 && c.reach() <= (w.min(h) / 2.0).max(0.0) + 1e-4, "{w} {h} {r}: {c:?}");
                assert!(outline(rect(0.0, 0.0, w, h), r).iter().flatten().flatten().all(|p| p.0.is_finite() && p.1.is_finite()));
                assert!(c.edge().distance(0.2, 0.2).is_finite());
            }
        }
    }

    #[test]
    fn three_boxes_make_the_same_corner() {
        for smooth in [0.0, 0.1, 0.25, 0.5, 0.65, SMOOTH] {
            let c = Corner { radius: 1.0, smooth };
            let boxes = c.boxes();
            for (x, y) in points(&c) {
                // Half a percent of the radius further in it is inside all of them, and further out it is not.
                const OFF: f32 = 0.005;
                let (dx, dy) = (2.0 - x, 2.0 - y);
                let l = dx.hypot(dy);
                // Along the sides this way in is at a slant, so it has to go further.
                let slant = if x.min(y) < 0.05 { 1.5 } else { 1.0 };
                let at = |by: f32| (x + dx / l * by * slant, y + dy / l * by * slant);
                assert!(boxes.iter().all(|b| !ellipse(*b, at(OFF))), "{smooth}: too small at {x} {y}");
                assert!(boxes.iter().any(|b| ellipse(*b, at(-OFF))), "{smooth}: too large at {x} {y}");
            }
        }
    }

    #[test]
    fn the_edge_is_where_the_curve_is() {
        let c = Corner::new(200.0, 160.0, 24.0);
        let e = c.edge();
        for (x, y) in points(&c) {
            assert!(e.distance(x, y).abs() < 0.03, "{x} {y}");
            assert!(e.distance(x + 2.0, y + 2.0) < -1.9 && e.distance(x - 2.0, y - 2.0) > 1.9);
        }
        assert_eq!((e.distance(90.0, 5.0), e.distance(70.0, -3.0), e.distance(60.0, 70.0)), (-5.0, 3.0, -60.0));
    }
}
