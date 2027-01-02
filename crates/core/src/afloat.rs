// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A picture that somebody carries over the screens: how large it is, how far it goes when it is thrown, and that it is never lost.
use crate::Rect;

/// A new one is in nobody's way: no wider and no higher than this part of the screen, unless that is very small or very large.
const FIRST: (f32, f32) = (0.2, 0.26);
const WIDE: (f32, f32) = (280.0, 420.0);
/// As wide and as high it can be made, as a part of the screen.
const MOST: f32 = 0.88;
/// As narrow and as low, in units: below that nobody can take hold of it. One that is very long may be lower, or it would fill the screen.
const LEAST: (f32, f32) = (96.0, 24.0);
const LONG: f32 = 0.4;

/// How wide it may be, in units. `picture`: how large it is in its own pixels there; `screen`: how large the screen is.
fn range(picture: (f32, f32), screen: (f32, f32)) -> (f32, f32) {
    let tall = picture.1.max(1.0) / picture.0.max(1.0);
    let most = (MOST * screen.0).min(MOST * screen.1 / tall);
    let least = LEAST.0.max((LEAST.1 / tall).min(LONG * screen.0));
    (least.min(most), most)
}
/// How large a new one is.
pub fn popup(picture: (f32, f32), screen: (f32, f32)) -> (f32, f32) {
    let tall = picture.1.max(1.0) / picture.0.max(1.0);
    let wide = (FIRST.0 * screen.0).clamp(WIDE.0, WIDE.1).min(picture.0).min(FIRST.1 * screen.1 / tall);
    let wide = within(wide, picture, screen);
    (wide, wide * tall)
}
pub fn within(wide: f32, picture: (f32, f32), screen: (f32, f32)) -> f32 {
    let (least, most) = range(picture, screen);
    wide.clamp(least, most)
}
/// What the wheel makes of a width. A step up makes it larger.
pub fn wheeled(wide: f32, delta: i32) -> f32 {
    wide * (delta as f32 / 120.0 * 0.11).exp()
}

/// Enough of it stays on a screen to take it again: how far it has to go so that its middle is at least a bit inside of one of these.
pub fn inside((x, y): (f32, f32), screens: &[Rect], bit: f32) -> (f32, f32) {
    let ways = screens.iter().map(|r| {
        let (bx, by) = (bit.min(r.w / 2.0), bit.min(r.h / 2.0));
        (x.clamp(r.x + bx, r.right() - bx) - x, y.clamp(r.y + by, r.bottom() - by) - y)
    });
    ways.min_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1))).unwrap_or_default()
}

/// How fast the hand goes, in pixels for a millisecond.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speed {
    x: f32,
    y: f32,
}
/// What is thrown loses its speed like this, in milliseconds, and what the hand does is forgotten like that.
pub const SLOWS: f32 = 130.0;
const FORGETS: f32 = 90.0;
/// After resting this long it is put down and not thrown.
const RESTS: f32 = 60.0;
/// Slower than this, in pixels for a millisecond, nobody throws.
const SLOW: f32 = 0.12;
impl Speed {
    /// It went so far in so many milliseconds. Hands tremble, so half of what was known stays.
    pub fn tell(&mut self, by: (f32, f32), ms: f32) {
        let (left, ms) = ((-ms / FORGETS).exp(), ms.max(1.0));
        self.x = (self.x * left + by.0 / ms) / 2.0;
        self.y = (self.y * left + by.1 / ms) / 2.0;
    }
    pub fn aside(&self) -> f32 {
        self.x
    }
    /// How far it goes on, let go `ms` after the hand has moved last.
    pub fn throw(&self, ms: f32) -> (f32, f32) {
        if ms > RESTS || self.x.hypot(self.y) < SLOW {
            return (0.0, 0.0);
        }
        (self.x * SLOWS, self.y * SLOWS)
    }
}

/// A picture made smaller. Each pixel is the middle of all it stands for, down to the parts of pixels at its edge, so that letters stay
/// even. First along the rows and then along the columns, which is the same and much quicker.
pub fn smaller(bgra: &[u8], (w, h): (usize, usize), (tw, th): (usize, usize)) -> Vec<u8> {
    assert!(bgra.len() == w * h * 4 && (1..=w).contains(&tw) && (1..=h).contains(&th));
    // What each pixel takes: the first one of them, and how much of each.
    let shares = |from: usize, to: usize| -> Vec<(usize, Vec<f32>)> {
        let step = from as f32 / to as f32;
        let one = |i: usize| {
            let (a, b) = (i as f32 * step, ((i + 1) as f32 * step).min(from as f32));
            let first = (a as usize).min(from - 1);
            let all: Vec<f32> = (first..(b.ceil() as usize).clamp(first + 1, from)).map(|p| (b.min(p as f32 + 1.0) - a.max(p as f32)).max(0.0) / step).collect();
            (first, all)
        };
        (0..to).map(one).collect()
    };
    let (across, down) = (shares(w, tw), shares(h, th));
    let mut out = vec![0u8; tw * th * 4];
    let (mut row, mut sum) = (vec![0f32; tw * 4], vec![0f32; tw * 4]);
    let mut last = usize::MAX;
    for (y, (first, all)) in down.iter().enumerate() {
        sum.fill(0.0);
        for (n, much) in all.iter().enumerate() {
            let from = first + n;
            // Two rows of the small one share the row between them.
            if last != from {
                last = from;
                let px = bgra[from * w * 4..][..w * 4].as_chunks::<4>().0;
                for (to, (first, all)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&across) {
                    *to = [0.0; 4];
                    for (p, much) in px[*first..].iter().zip(all) {
                        for c in 0..4 {
                            to[c] += p[c] as f32 * much;
                        }
                    }
                }
            }
            sum.iter_mut().zip(&row).for_each(|(s, r)| *s += r * much);
        }
        out[y * tw * 4..][..tw * 4].iter_mut().zip(&sum).for_each(|(o, s)| *o = (s + 0.5) as u8);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rect;

    #[test]
    fn it_is_as_large_as_in_the_drawing() {
        let screen = (2048.0, 1152.0);
        let first = |p| popup(p, screen).0;
        assert_eq!(first((1200.0, 750.0)), 0.2 * 2048.0);
        assert_eq!(popup((900.0, 1200.0), screen).1, 0.26 * 1152.0);
        // Never larger than it is, and never too small to be taken.
        assert_eq!(first((300.0, 200.0)), 300.0);
        assert_eq!(first((20.0, 10.0)), 96.0);
        assert_eq!(popup((800.0, 40.0), screen), (480.0, 24.0));
        assert_eq!(first((4000.0, 8.0)), 0.4 * 2048.0);
        let (mut w, p) = (first((1200.0, 750.0)), (1200.0, 750.0));
        for _ in 0..40 {
            w = within(wheeled(w, 120), p, screen);
        }
        assert!(w <= 0.88 * 2048.0 && w * 750.0 / 1200.0 <= 0.88 * 1152.0 + 0.01);
        for _ in 0..80 {
            w = within(wheeled(w, -120), p, screen);
        }
        assert_eq!(w, 96.0);
    }
    #[test]
    fn its_middle_stays_on_a_screen() {
        let all = [rect(0.0, 0.0, 100.0, 100.0), rect(100.0, 50.0, 100.0, 200.0)];
        assert_eq!(inside((50.0, 50.0), &all, 8.0), (0.0, 0.0));
        assert_eq!(inside((50.0, -40.0), &all, 8.0), (0.0, 48.0));
        // Below the first one the second one is nearer.
        assert_eq!(inside((90.0, 200.0), &all, 8.0), (18.0, 0.0));
        assert_eq!(inside((5.0, 5.0), &[], 8.0), (0.0, 0.0));
        assert_eq!(inside((0.0, 0.0), &[rect(10.0, 10.0, 4.0, 4.0)], 8.0), (12.0, 12.0));
    }
    #[test]
    fn a_hand_that_rests_does_not_throw() {
        let mut s = Speed::default();
        (0..20).for_each(|_| s.tell((8.0, 0.0), 4.0));
        let (x, y) = s.throw(4.0);
        assert!((200.0..270.0).contains(&x) && y == 0.0, "{x}");
        assert_eq!(s.throw(61.0), (0.0, 0.0));
        // It counts the same at any rate of pictures.
        let mut fast = Speed::default();
        (0..60).for_each(|_| fast.tell((5.6, 0.0), 2.8));
        assert!((fast.aside() - s.aside()).abs() < 0.1, "{} {}", fast.aside(), s.aside());
        let mut slow = Speed::default();
        (0..20).for_each(|_| slow.tell((0.2, 0.0), 4.0));
        assert_eq!(slow.throw(4.0), (0.0, 0.0));
    }
    #[test]
    fn a_smaller_picture_is_the_middle_of_the_larger_one() {
        let (w, h) = (9usize, 6usize);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 20) as u8, (i / w * 40) as u8, 77, 255]).collect();
        assert_eq!(smaller(&px, (w, h), (w, h)), px);
        let s = smaller(&px, (w, h), (4, 5));
        assert_eq!(s.len(), 4 * 5 * 4);
        assert!(s.as_chunks::<4>().0.iter().all(|p| p[2] == 77 && p[3] == 255));
        // The first of four from nine takes two whole ones and a quarter of the third: (0 + 20 + 40 / 4) / 2.25.
        assert_eq!(s[0], 13);
        let mean = |v: &[u8]| v.as_chunks::<4>().0.iter().map(|p| p[0] as f32).sum::<f32>() / (v.len() / 4) as f32;
        assert!((mean(&s) - mean(&px)).abs() < 1.0);
    }
}
