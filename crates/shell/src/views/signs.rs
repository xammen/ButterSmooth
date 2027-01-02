// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Signs that are drawn with one line, on a square of 20 with a line of 1.5 and round ends: Windows has none that look alike for these.
use smooth_compose::Painter;
use smooth_core::color::Color;
use smooth_core::path::{Path, Seg};
use smooth_core::Rect;
use std::sync::LazyLock;

pub struct Sign(LazyLock<Vec<Vec<(f32, f32)>>>);
macro_rules! signs {
    ($($name:ident = $d:literal;)*) => { $(pub static $name: Sign = Sign(LazyLock::new(|| lines(concat!("<path d=\"", $d, "\"/>"))));)* };
}
signs! {
    BOX = "M4.500 7.500h11a1 1 0 0 1 1 1V15a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1V8.500a1 1 0 0 1 1-1M7.500 7.500V5.500a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v2M3.500 11.500h13M10 10.500v2";
    AREA = "M3 6V4.500A1.500 1.500 0 0 1 4.500 3H6M14 3h1.500A1.500 1.500 0 0 1 17 4.500V6M17 14v1.500A1.500 1.500 0 0 1 15.500 17H14M6 17H4.500A1.500 1.500 0 0 1 3 15.500V14M10 7.500v5M7.500 10h5";
    TEXT = "M4.500 6V4h11v2M10 4v12M8 16h4";
    SCREEN = "M4.500 4h11A1.500 1.500 0 0 1 17 5.500v7a1.500 1.500 0 0 1-1.500 1.500h-11A1.500 1.500 0 0 1 3 12.500v-7A1.500 1.500 0 0 1 4.500 4M7.500 17h5";
    DROP = "M11.500 5.500l3 3M13 4l1.200-1.200a1.900 1.900 0 0 1 2.900 2.900L15.900 7 13 4M12.200 6.200L5 13.400 4 16l2.600-1 7.200-7.200";
    MIC = "M10 3a2.500 2.500 0 0 1 2.500 2.500v4a2.500 2.500 0 0 1-5 0v-4A2.500 2.500 0 0 1 10 3M5 9.500a5 5 0 0 0 10 0M10 14.500V17";
    MIC_OFF = "M10 3a2.500 2.500 0 0 1 2.500 2.500v4a2.500 2.500 0 0 1-5 0v-4A2.500 2.500 0 0 1 10 3M5 9.500a5 5 0 0 0 10 0M10 14.500V17M4 4l12 12";
    CLOSE = "M5 5l10 10M15 5L5 15";
    RING = "M10 4.500c4 0 7 2.300 7 5.500s-3 5.500-7 5.500S3 13.200 3 10s3-5.500 7-5.500";
    CROP = "M6 2.500V14h11.500M2.500 6H14v11.500";
    BLUR = "M10 3s5.500 5.600 5.500 9.200A5.500 5.500 0 0 1 10 17.500a5.500 5.500 0 0 1-5.500-5.300C4.500 8.600 10 3 10 3M12.800 12.300a2.800 2.800 0 0 1-2.500 2.600";
    ARROW = "M4 16L15.500 4.500M8 4.500h7.500V12";
    MARKER = "M12.500 3.500l4 4L10 14H6v-4zM3.500 17h13";
    TAKE = "M5 3.500l11 5.400-4.700 1.600-2.200 4.500z";
    PEN = "M3 13.500C5 7 7.500 4 9.200 5.200c2 1.500-3 7.600-.9 8.600 1.900.9 3.700-4.300 5.300-3.700 1.400.5-.4 3 .7 3.400.8.300 1.700-.4 2.700-1.500";
    SQUARE = "M4.500 5h11A1 1 0 0 1 16.500 6v8a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1";
    READ = "M3.500 6.500v-2a1 1 0 0 1 1-1h2M13.500 3.500h2a1 1 0 0 1 1 1v2M16.500 13.500v2a1 1 0 0 1-1 1h-2M6.500 16.500h-2a1 1 0 0 1-1-1v-2M7.300 8V7.300h5.400V8M10 7.300v5.700M9 13h2";
    REDO = "M12.500 4.500L16 8l-3.500 3.500M16 8H8.500a4.200 4.200 0 0 0 0 8.400H12";
    BIN = "M4 6h12M8 6V4.200h4V6M5.800 6l.7 10h7l.7-10";
    UNDO = "M7.500 4.500L4 8l3.500 3.500M4 8h7.500a4.200 4.200 0 0 1 0 8.400H8";
}
impl Sign {
    /// In the middle of `r`, `side` wide.
    pub fn draw(&self, p: &Painter, r: Rect, side: f32, col: Color) {
        let k = side / 20.0;
        let (x, y) = (r.cx() - side / 2.0, r.cy() - side / 2.0);
        for l in self.0.iter() {
            let l: Vec<_> = l.iter().map(|q| (x + q.0 * k, y + q.1 * k)).collect();
            p.trace(&l, 1.5 * k, true, col);
        }
    }
}

/// Each figure as a row of points, close enough together for a sign.
fn lines(svg: &str) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = vec![];
    let mut at = (0.0, 0.0);
    for s in Path::of_svg(svg).expect("a sign").segs {
        match s {
            Seg::Move(p) => {
                out.push(vec![p]);
                at = p;
            }
            Seg::Close => {
                let l = out.last_mut().unwrap();
                l.push(l[0]);
                at = l[0];
            }
            Seg::Line(p) => {
                out.last_mut().unwrap().push(p);
                at = p;
            }
            Seg::Quad(b, p) => {
                let on = |t: f32, i: fn((f32, f32)) -> f32| (1.0 - t).powi(2) * i(at) + 2.0 * t * (1.0 - t) * i(b) + t * t * i(p);
                let more: Vec<_> = (1..=8).map(|n| n as f32 / 8.0).map(|t| (on(t, |p| p.0), on(t, |p| p.1))).collect();
                out.last_mut().unwrap().extend(more);
                at = p;
            }
            Seg::Cubic(b, c, p) => {
                let on = |t: f32, i: fn((f32, f32)) -> f32| (1.0 - t).powi(3) * i(at) + 3.0 * t * (1.0 - t).powi(2) * i(b) + 3.0 * t * t * (1.0 - t) * i(c) + t.powi(3) * i(p);
                let more: Vec<_> = (1..=10).map(|n| n as f32 / 10.0).map(|t| (on(t, |p| p.0), on(t, |p| p.1))).collect();
                out.last_mut().unwrap().extend(more);
                at = p;
            }
            // Only parts of circles, and none longer than half of one.
            Seg::Arc((r, _), _, _, clockwise, p) => {
                let (mx, my, dx, dy) = ((at.0 + p.0) / 2.0, (at.1 + p.1) / 2.0, p.0 - at.0, p.1 - at.1);
                let far = dx.hypot(dy);
                let up = (r * r - far * far / 4.0).max(0.0).sqrt() * if clockwise { 1.0 } else { -1.0 };
                let c = (mx - dy / far * up, my + dx / far * up);
                let from = (at.1 - c.1).atan2(at.0 - c.0);
                let mut turn = (p.1 - c.1).atan2(p.0 - c.0) - from;
                if clockwise && turn < 0.0 {
                    turn += std::f32::consts::TAU;
                } else if !clockwise && turn > 0.0 {
                    turn -= std::f32::consts::TAU;
                }
                let more: Vec<_> = (1..=10).map(|n| from + turn * n as f32 / 10.0).map(|a| (c.0 + r * a.cos(), c.1 + r * a.sin())).collect();
                out.last_mut().unwrap().extend(more);
                at = p;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_arc_ends_where_it_should_and_bends_outwards() {
        const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
        let all = lines("<path d=\"M3 6V4.500A1.500 1.500 0 0 1 4.500 3H6\"/>");
        assert_eq!(all.len(), 1);
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
        assert!(near(all[0][11], (4.5, 3.0)) && near(all[0][6], (4.5 - 1.5 * HALF, 4.5 - 1.5 * HALF)), "{all:?}");
    }
}
