// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the round faces have in common: where they stand, and what is said in the corners they leave.
use super::Look;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::{rect, Rect};

/// Around the circle, if it is not small.
const AIR: f32 = 13.0;
pub fn round(all: Rect, small: bool) -> Rect {
    let side = all.w.min(all.h) - if small { 0.0 } else { AIR * 2.0 };
    all.center(side, side)
}
const EDGE: f32 = 20.0;
/// How far the circle is away from the words at this height.
pub fn free(r: Rect, y: f32) -> f32 {
    let up = (y + 8.0 - r.cy()).abs().max((y - 8.0 - r.cy()).abs());
    r.cx() - ((r.w / 2.0 + 6.0).powi(2) - up * up).max(0.0).sqrt() - EDGE
}
/// The day stands in one corner and the week in the one across, where the circle leaves room for them.
pub fn corners(p: &Painter, all: Rect, l: &Look) {
    let r = round(all, false);
    let put = |s: &str, y: f32, left: bool, weight: u16, color: Color| {
        let free = free(r, y);
        let size = (13.0 * (free / p.measure(s, 13.0, weight)).min(1.0)).max(11.0);
        let w = free.max(40.0) + 40.0;
        let at = if left { rect(all.x + EDGE, y - 10.0, w, 20.0) } else { rect(all.right() - EDGE - w, y - 10.0, w, 20.0) };
        p.text(s, at, TextStyle { size, weight, align: if left { Align::Left } else { Align::Right }, color, wrap: false });
    };
    let (day, month) = &l.says.day;
    put(day, all.y + 24.0, true, 600, l.c.text);
    put(month, all.y + 42.0, true, 400, l.c.dim);
    let (word, number) = &l.says.week;
    put(word, all.bottom() - 42.0, false, 400, l.c.dim);
    put(number, all.bottom() - 24.0, false, 600, l.c.text);
    if let Some(t) = &l.says.tip {
        let lines = [all.bottom() - 42.0, all.bottom() - 24.0].map(|y| rect(all.x + EDGE, y - 10.0, free(r, y), 20.0));
        crate::tips::corner(p, t, lines, (l.c.dim, l.c.text));
    }
}

/// A breath of light in the middle of it.
pub fn sun(p: &Painter, r: Rect, l: &Look) {
    let lit = |a: f32| l.c.text.alpha(a);
    p.glow(r.cx(), r.cy(), r.w / 2.0, &[(0.0, lit(0.05)), (0.62, lit(0.022)), (1.0, lit(0.0))]);
}
/// The point `d` from the middle of the disc, so many radians from the needle.
pub fn at((x, y): (f32, f32), a: f32, d: f32) -> (f32, f32) {
    (x + a.sin() * d, y - a.cos() * d)
}
/// Light that is another at every angle, from `inner` to `outer`.
pub fn fan(p: &Painter, m: (f32, f32), (inner, outer): (f32, f32), (from, to): (f32, f32), n: usize, col: impl Fn(f32) -> Color) {
    let step = (to - from) / n as f32;
    for i in 0..n {
        let a = from + i as f32 * step;
        let c = col(a + step / 2.0);
        if c.a > 0.0005 {
            p.area_of(&[at(m, a, inner), at(m, a, outer), at(m, a + step / 2.0, outer), at(m, a + step, outer), at(m, a + step, inner)], c);
        }
    }
}
/// A piece of a circle as a line, from one angle to another.
pub fn arc(m: (f32, f32), r: f32, (from, to): (f32, f32)) -> Vec<(f32, f32)> {
    let n = ((to - from).abs() * r).ceil().max(8.0) as usize;
    (0..=n).map(|i| at(m, from + (to - from) * i as f32 / n as f32, r)).collect()
}
