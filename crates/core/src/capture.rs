//! A picture of the screen: which part of it, what is drawn on it, and how something in it is covered for good.
//! Everything here is in pixels of the picture, and nothing here asks Windows for anything.
use crate::color::{rgb, Color};
use crate::{rect, Rect};
pub use squares::{beside, reach, Squares, Tile};

mod squares;

/// A press that goes no further than this is a click and not a drag.
pub const DRAG: i32 = 8;
/// Smaller than that nobody meant.
pub const LEAST: i32 = 6;
/// A crop that is smaller was a slip of the hand.
pub const CROP: (i32, i32) = (24, 16);
/// What can be drawn with.
pub const INKS: [Color; 4] = [rgb(0xff5b45), rgb(0xffd23f), rgb(0x4cb4f0), rgb(0xffffff)];

/// Whole pixels. On the desktop the first two can be below nothing: a screen may lie left of the main one or above it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area { x, y, w, h }
    }
    /// Between two points, whichever came first.
    pub fn between(a: (i32, i32), b: (i32, i32)) -> Area {
        Area { x: a.0.min(b.0), y: a.1.min(b.1), w: (a.0 - b.0).abs(), h: (a.1 - b.1).abs() }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    /// What is in both. If that is nothing, it is nothing in either direction, and lies at the edge of `o` and not beyond it: whoever
    /// goes through its rows finds none, and whoever counts from its corner stays inside.
    pub fn meet(&self, o: Area) -> Area {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (w, h) = (self.right().min(o.right()) - x, self.bottom().min(o.bottom()) - y);
        if w <= 0 || h <= 0 {
            return Area { x: x.min(o.right()), y: y.min(o.bottom()), w: 0, h: 0 };
        }
        Area { x, y, w, h }
    }
    pub fn offset(&self, x: i32, y: i32) -> Area {
        Area { x: self.x + x, y: self.y + y, ..*self }
    }
    /// What is left of it without `o`, in at most four parts.
    pub fn without(&self, o: Area) -> impl Iterator<Item = Area> {
        let m = o.meet(*self);
        let parts = if m.is_empty() {
            [*self, Area::default(), Area::default(), Area::default()]
        } else {
            [
                Area::new(self.x, self.y, self.w, m.y - self.y),
                Area::new(self.x, m.bottom(), self.w, self.bottom() - m.bottom()),
                Area::new(self.x, m.y, m.x - self.x, m.h),
                Area::new(m.right(), m.y, self.right() - m.right(), m.h),
            ]
        };
        parts.into_iter().filter(|a| !a.is_empty())
    }
    pub fn grown(&self, by: i32) -> Area {
        Area { x: self.x - by, y: self.y - by, w: self.w + 2 * by, h: self.h + 2 * by }
    }
    pub fn rect(&self) -> Rect {
        rect(self.x as f32, self.y as f32, self.w as f32, self.h as f32)
    }
    /// The whole pixels that something between pixels touches.
    pub fn around(r: Rect) -> Area {
        let (x, y) = (r.x.floor() as i32, r.y.floor() as i32);
        Area { x, y, w: r.right().ceil() as i32 - x, h: r.bottom().ceil() as i32 - y }
    }
}

/// A window as it lies on the desktop. The first in a list is the uppermost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pane {
    pub win: isize,
    pub at: Area,
    /// A helper of some program, like a line of help beside the pointer, or something that lets clicks through. Nobody means it, but it
    /// covers what is under it.
    pub small: bool,
}
/// The window under a point, and the part of it that this screen shows.
pub fn pane_at(all: &[Pane], screen: Area, (x, y): (i32, i32)) -> Option<Pane> {
    let p = all.iter().find(|p| !p.small && p.at.contains(x, y))?;
    let at = p.at.meet(screen);
    (!at.is_empty()).then_some(Pane { at, ..*p })
}

/// Does anything lie over this part of that window?
pub fn covered(all: &[Pane], win: isize, part: Area) -> bool {
    all.iter().take_while(|p| p.win != win).any(|p| !p.at.meet(part).is_empty())
}
/// Has the photograph this part of that window, and nothing else? Only if that was so before it was taken and after, and the window has
/// not moved in between.
pub fn seen_whole(before: &[Pane], after: &[Pane], win: isize, part: Area) -> bool {
    let at = |all: &[Pane]| all.iter().find(|p| p.win == win).map(|p| p.at);
    at(before).is_some() && at(before) == at(after) && !covered(before, win, part) && !covered(after, win, part)
}

/// Something that is covered: where, and the number its made-up letters come from. That stays the same while it is moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cover {
    pub at: Area,
    pub seed: u64,
}
/// Covers parts of a picture (BGRA) so that nothing can bring back what was there: the pixels in them are not even read. What is put
/// in their place is made up, and looks like text that was made into squares. It comes from where they are, how large they are, their
/// numbers and what lies around them. `keep`: what is left of the picture later. Beyond it nothing is looked at either, as it is to be
/// gone too.
///
/// This only finds out what they look like, in two halves, and there is no other way to do so, for the screen or for what is kept.
#[cfg(test)]
pub fn cover_only(picture: &[u8], size: (i32, i32), covers: &[Cover], keep: Area, k: f32) -> Vec<Option<Squares>> {
    let rests = rests_of(picture, size, covers, keep, k, |_| None);
    cover_some(picture, size, (covers, &rests), keep, k, |_| true)
}
/// The first half of it: what goes beside each cover, because it is the rest of a letter. `known`: those that are as they were.
pub fn rests_of(picture: &[u8], size: (i32, i32), covers: &[Cover], keep: Area, k: f32, known: impl Fn(usize) -> Option<Vec<Area>>) -> Vec<Vec<Area>> {
    let keep = keep.meet(Area::new(0, 0, size.0, size.1));
    let hidden: Vec<Area> = covers.iter().map(|c| c.at.meet(keep)).filter(|a| !a.is_empty()).collect();
    let one = |(i, c): (usize, &Cover)| {
        let a = c.at.meet(keep);
        known(i).unwrap_or_else(|| if a.is_empty() { vec![] } else { squares::rests(picture, size, a, &hidden, keep, k) })
    };
    covers.iter().enumerate().map(one).collect()
}
/// The second half, for some of them if the others are as they were: `which`. No cover sees what goes beside another one.
pub fn cover_some(picture: &[u8], size: (i32, i32), (covers, rests): (&[Cover], &[Vec<Area>]), keep: Area, k: f32, which: impl Fn(usize) -> bool) -> Vec<Option<Squares>> {
    let keep = keep.meet(Area::new(0, 0, size.0, size.1));
    let hidden: Vec<Area> = covers.iter().map(|c| c.at).chain(rests.iter().flatten().copied()).collect();
    let one = |(i, c): (usize, &Cover)| {
        let a = c.at.meet(keep);
        (!a.is_empty() && which(i)).then(|| squares::squares(picture, size, (a, &rests[i]), &hidden, keep, k, (c.seed ^ c.seed >> 32) as i32))
    };
    covers.iter().enumerate().map(one).collect()
}

/// Is what lies there dark for the most part?
pub fn dark(bgra: &[u8], w: i32, a: Area) -> bool {
    let (mut sum, mut n) = (0u64, 0u64);
    for y in (a.y..a.bottom()).step_by(2) {
        for x in (a.x..a.right()).step_by(3) {
            let i = ((y * w + x) * 4) as usize;
            sum += bgra[i..i + 3].iter().map(|c| *c as u64).sum::<u64>();
            n += 3;
        }
    }
    sum < n * 118
}

/// Cut its corners round, as Windows does with a window: outside of them it can be seen through.
pub fn rounded(bgra: &mut [u8], (w, h): (i32, i32), round: f32) {
    let r = round.min(w as f32 / 2.0).min(h as f32 / 2.0);
    let n = r.ceil() as i32;
    for y in 0..n {
        for x in 0..n {
            let out = (r - x as f32 - 0.5).max(0.0).hypot((r - y as f32 - 0.5).max(0.0)) - r;
            let much = (0.5 - out).clamp(0.0, 1.0);
            if much >= 1.0 {
                continue;
            }
            for (x, y) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                let i = ((y * w + x) * 4) as usize;
                bgra[i..i + 4].iter_mut().for_each(|c| *c = (*c as f32 * much).round() as u8);
            }
        }
    }
}

/// `Capture 2026-12-30 141502.png`: sorted by name they are sorted by time.
pub fn file_name(word: &str, (y, mo, d): (i32, u32, u32), (h, mi, s): (u32, u32, u32)) -> String {
    format!("{word} {y:04}-{mo:02}-{d:02} {h:02}{mi:02}{s:02}.png")
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIZE: (i32, i32) = (400, 120);
    /// White, with black letters of a kind in one line. They are different for each `n`.
    fn page(n: u32, inside: Area) -> Vec<u8> {
        let mut px = vec![255u8; (SIZE.0 * SIZE.1 * 4) as usize];
        let mut r = n.wrapping_mul(2_654_435_761) | 1;
        for y in inside.y..inside.bottom() {
            for x in inside.x..inside.right() {
                r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if r >> 30 == 0 {
                    put(&mut px, SIZE.0, (x, y), [(r >> 8) as u8; 3]);
                }
            }
        }
        px
    }
    fn put(px: &mut [u8], w: i32, (x, y): (i32, i32), c: [u8; 3]) {
        px[((y * w + x) * 4) as usize..][..3].copy_from_slice(&c);
    }
    fn covered(mut px: Vec<u8>, areas: &[Area], keep: Area) -> Vec<u8> {
        let covers: Vec<Cover> = areas.iter().enumerate().map(|(i, a)| Cover { at: *a, seed: i as u64 + 1 }).collect();
        for s in cover_only(&px.clone(), SIZE, &covers, keep, 1.0).into_iter().flatten() {
            s.parts.iter().for_each(|a| s.tile.lay(&mut px, SIZE.0, *a));
        }
        px
    }
    const ALL: Area = Area::new(0, 0, SIZE.0, SIZE.1);

    #[test]
    fn what_shares_nothing_is_nothing_and_not_beyond_the_edge() {
        let a = Area::new(0, 0, 100, 100);
        for (x, y) in [(110, 99), (-40, 50), (50, -40), (50, 110), (110, 110), (-40, -40), (100, 0), (0, 100)] {
            let m = Area::new(x, y, 20, 1).meet(a);
            assert!(m.is_empty() && (m.w, m.h) == (0, 0), "{x} {y}: {m:?}");
            assert!((0..=100).contains(&m.x) && (0..=100).contains(&m.y), "{x} {y}: {m:?}");
        }
        assert_eq!(Area::new(90, -10, 20, 20).meet(a), Area::new(90, 0, 10, 10));
    }
    #[test]
    fn two_texts_under_the_blur_give_the_same_pixels() {
        let a = Area::new(40, 40, 300, 24);
        let (one, two) = (page(1, a), page(2, a));
        assert_ne!(one, two);
        assert_eq!(covered(one, &[a], ALL), covered(two, &[a], ALL));
    }
    #[test]
    fn nor_does_a_picture_shine_through() {
        // Colours that run, so that the rim is not plain.
        let a = Area::new(60, 20, 200, 80);
        let scene = |n| {
            let mut px = page(n, a);
            for y in 0..SIZE.1 {
                for x in 0..SIZE.0 {
                    if !a.contains(x, y) {
                        put(&mut px, SIZE.0, (x, y), [(x / 2) as u8, (y * 2) as u8, 90]);
                    }
                }
            }
            px
        };
        let (one, two) = (covered(scene(1), &[a], ALL), covered(scene(2), &[a], ALL));
        assert_eq!(one, two);
        // No letters there, only what is around it running into each other: one square is not very different from the next.
        for x in a.x + 12..a.right() - 24 {
            let i = ((60 * SIZE.0 + x) * 4) as usize;
            assert!((one[i] as i32 - one[i + 4] as i32).abs() <= 30, "at {x}");
        }
    }
    #[test]
    fn covers_that_touch_tell_nothing_about_each_other() {
        let (a, b) = (Area::new(40, 30, 200, 24), Area::new(100, 50, 200, 30));
        let scene = |n| {
            let (mut px, under) = (page(n, a), page(n + 7, b));
            for y in b.y..b.bottom() {
                let r = ((y * SIZE.0 + b.x) * 4) as usize..((y * SIZE.0 + b.right()) * 4) as usize;
                px[r.clone()].copy_from_slice(&under[r]);
            }
            px
        };
        assert_eq!(covered(scene(1), &[a, b], ALL), covered(scene(2), &[a, b], ALL));
    }
    /// A page with something written on it, of blocks that are as high as letters. `kind`: paper, night, or a scene without any ground.
    fn written(kind: usize, k: f32) -> Vec<u8> {
        let (w, h) = SIZE;
        let u = |v: i32| (v as f32 / k) as i32;
        let at = |x: i32, y: i32| -> [u8; 3] {
            let (line, row, letter) = (u(y) / 20, u(y) % 20, u(x) / 6);
            let word = chance_of(line * 97 + letter) > 40;
            let inked = word && u(x) % 6 < 4 && ((8..15).contains(&row) || (4..8).contains(&row) && letter % 5 == 0 && u(x) % 6 < 2) && !(u(x) % 6 == 1 && row == 10);
            match kind {
                0 => [if inked { 40 } else { 248 }; 3],
                1 => [if inked { 230 } else { 24 }, if inked { 228 } else { 22 }, if inked { 226 } else { 30 }],
                _ => [(x * 200 / w) as u8, (y * 220 / h) as u8, ((x + y) % 97) as u8 + 60],
            }
        };
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| [at(x, y)[0], at(x, y)[1], at(x, y)[2], 255]).collect()
    }
    fn chance_of(n: i32) -> i32 {
        ((n as u32).wrapping_mul(2_654_435_761) >> 16) as i32 % 256
    }
    /// Something else under every one of these, and nowhere else: noise of one kind or another, or one colour.
    fn under(px: &[u8], areas: &[Area], keep: Area, n: u32) -> Vec<u8> {
        let mut px = px.to_vec();
        let mut r = n.wrapping_mul(2_654_435_761) | 1;
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 {
                r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if areas.iter().any(|a| a.contains(x, y)) || !keep.contains(x, y) {
                    put(&mut px, SIZE.0, (x, y), if n == 0 { [255, 0, 255] } else { [(r >> 8) as u8, (r >> 16) as u8, (r >> 24) as u8] });
                }
            }
        }
        px
    }
    /// The promise, on everything there is: what is under a cover, or cut off, is in no byte of what comes of it.
    #[test]
    fn noise_or_one_colour_under_a_cover_is_the_same_to_it() {
        let a = Area::new;
        let cases: [(&str, Vec<Area>, Area); 13] = [
            ("a few words", vec![a(100, 44, 120, 20)], ALL),
            ("one letter", vec![a(100, 47, 7, 9)], ALL),
            ("next to nothing", vec![a(100, 47, 1, 1), a(130, 47, 2, 40)], ALL),
            ("in a corner", vec![a(0, 0, 90, 30)], ALL),
            ("in the other", vec![a(330, 90, 70, 30)], ALL),
            ("from side to side", vec![a(0, 40, 400, 24)], ALL),
            ("everything", vec![ALL], ALL),
            ("all but a rim", vec![a(1, 1, 398, 118)], ALL),
            ("two side by side", vec![a(60, 44, 80, 20), a(140, 44, 90, 20)], ALL),
            ("two over each other", vec![a(60, 40, 120, 30), a(120, 55, 160, 40)], ALL),
            ("one within the other", vec![a(60, 20, 220, 80), a(100, 40, 60, 20)], ALL),
            ("in a crop", vec![a(100, 44, 120, 20)], a(80, 30, 200, 60)),
            ("at the edge of a crop", vec![a(60, 44, 120, 20), a(200, 80, 90, 30)], a(80, 30, 200, 60)),
        ];
        for k in [1.0, 1.25, 1.5, 2.0] {
            for kind in 0..3 {
                let page = written(kind, k);
                for (name, areas, keep) in &cases {
                    let done = |px: &[u8]| {
                        let covers: Vec<Cover> = areas.iter().enumerate().map(|(i, a)| Cover { at: *a, seed: i as u64 + 1 }).collect();
                        cover_only(px, SIZE, &covers, *keep, k)
                    };
                    let one = done(&page);
                    for (s, at) in one.iter().zip(areas) {
                        let s = s.as_ref().unwrap();
                        assert_eq!(s.parts[0], at.meet(*keep), "{name}: all of it is covered");
                        assert!(s.parts.iter().all(|p| p.meet(*keep) == *p) && s.tile.bgra.iter().all(|p| p[3] == 255), "{name}");
                    }
                    for n in 0..4 {
                        assert_eq!(one, done(&under(&page, areas, *keep, n)), "{name}, {kind}, {k}, {n}");
                    }
                }
            }
        }
    }
    /// What makes a difference to a cover lies as near to it as `reach` says, or it would not be made anew when it has to be.
    #[test]
    fn nothing_far_away_makes_a_difference() {
        let (size, a) = ((1400, 900), Area::new(600, 430, 160, 24));
        let small = written(0, 1.0);
        let mut px = vec![0; 1400 * 900 * 4];
        for y in 0..900 {
            for x in 0..1400 {
                let (i, j) = (((y % 120) * 400 + x % 400) * 4, (y * 1400 + x) * 4);
                px[j..j + 4].copy_from_slice(&small[i..i + 4]);
            }
        }
        let done = |px: &[u8]| cover_only(px, size, &[Cover { at: a, seed: 4 }], Area::new(0, 0, 1400, 900), 1.0);
        let was = done(&px);
        let near = reach(a, 1.0);
        for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if !near.contains((i % 1400) as i32, (i / 1400) as i32) {
                *p = [i as u8, (i / 7) as u8, 3, 255];
            }
        }
        assert_eq!(was, done(&px));
    }
    /// Half a letter beside a cover would help to guess it.
    #[test]
    fn a_letter_that_is_cut_goes_as_a_whole() {
        for k in [1.0, 2.0] {
            let page = written(0, k);
            let u = |v: i32| (v as f32 * k) as i32;
            // A letter that is there, with something beside it: its columns, and the row in the middle of it.
            let y = u(20 + 11);
            let dark = |px: &[u8], x: i32| px[((y * SIZE.0 + x) * 4) as usize] < 90;
            let from = (u(40)..).find(|x| !dark(&page, *x - 1) && dark(&page, *x) && dark(&page, *x + 1)).unwrap();
            let to = (from..).find(|x| !dark(&page, *x)).unwrap();
            let mid = (from + to) / 2;
            for a in [Area::new(mid, u(22), u(60), u(18)), Area::new(mid - u(40), u(22), u(40), u(18))] {
                let px = {
                    let mut px = page.clone();
                    let s = cover_only(&page, SIZE, &[Cover { at: a, seed: 1 }], ALL, k).remove(0).unwrap();
                    assert!((2..=3).contains(&s.parts.len()), "{k}: {:?}", s.parts);
                    s.parts.iter().for_each(|p| s.tile.lay(&mut px, SIZE.0, *p));
                    px
                };
                let beside = if a.x == mid { from..mid } else { mid..to };
                let same = beside.clone().filter(|x| (u(28)..u(35)).all(|y| px[((y * SIZE.0 + x) * 4) as usize] == page[((y * SIZE.0 + x) * 4) as usize])).count();
                assert_eq!(same, 0, "{k}: {beside:?} of {from}..{to} is still there");
            }
        }
    }
    /// What goes beside a cover, because it is the rest of a letter, is as hidden as what is under it: no other cover tells it.
    #[test]
    fn what_goes_beside_a_cover_is_not_told_by_another() {
        let mut told = 0;
        for (kind, k) in [(0, 1.0), (1, 1.0), (0, 1.5), (1, 2.0)] {
            let page = written(kind, k);
            for x in 0..24 {
                let u = |v: i32| (v as f32 * k) as i32;
                let covers = [Area::new(u(60) + x, u(24), u(40), u(16)), Area::new(u(104) + x, u(20), u(30), u(22)), Area::new(u(62), u(44), u(60), u(18))];
                let covers = covers.map(|at| Cover { at, seed: at.y as u64 });
                let keep = |_: usize| None;
                let rests = rests_of(&page, SIZE, &covers, ALL, k, keep);
                let done = |px: &[u8], rests: &[Vec<Area>]| cover_some(px, SIZE, (&covers, rests), ALL, k, |_| true);
                let all: Vec<Area> = rests.iter().flatten().copied().collect();
                told += all.len();
                // The rests stay where they are, and what is in them is anything else.
                assert_eq!(done(&page, &rests), done(&under(&page, &all, ALL, 5), &rests), "{kind} {k} {x}");
            }
        }
        assert!(told > 50, "only {told}");
    }
    /// The two ends of a c are no line, and still they are the rest of a letter.
    #[test]
    fn what_is_left_of_a_letter_goes_even_if_it_is_little() {
        let mut px = vec![250; (SIZE.0 * SIZE.1 * 4) as usize];
        for (y, x) in [(50, 150), (51, 150), (50, 151), (57, 150), (58, 150), (58, 151)] {
            put(&mut px, SIZE.0, (x, y), [20; 3]);
        }
        let a = Area::new(100, 44, 50, 20);
        let clean = covered(px.clone(), &[a], ALL);
        assert!([50, 51, 57, 58].iter().all(|y| clean[((y * SIZE.0 + 150) * 4) as usize] > 230));
        // What goes on is no letter.
        (150..400).for_each(|x| put(&mut px, SIZE.0, (x, 54), [20; 3]));
        let line = covered(px, &[a], ALL);
        assert!((150..400).all(|x| line[((54 * SIZE.0 + x) * 4) as usize] == 20));
    }
    /// Where nobody has written anything, nothing is made up.
    #[test]
    fn an_empty_place_stays_empty() {
        for c in [[250, 249, 247], [20, 18, 24]] {
            let mut px = vec![255; (SIZE.0 * SIZE.1 * 4) as usize];
            px.as_chunks_mut::<4>().0.fill([c[0], c[1], c[2], 255]);
            for a in [Area::new(40, 30, 200, 60), Area::new(3, 3, 5, 5), Area::new(0, 0, 400, 100)] {
                assert_eq!(covered(under(&px, &[a], ALL, 3), &[a], ALL), px);
            }
        }
    }
    /// Pulled and moved over the same lines, what was seen under it stays what it is, square by square.
    #[test]
    fn the_letters_stay_while_a_cover_is_pulled_and_moved() {
        for (kind, k) in [(0, 1.0), (1, 1.0), (0, 1.5), (1, 2.0)] {
            let page = written(kind, k);
            let u = |v: i32| (v as f32 * k) as i32;
            let of = |a: Area| cover_only(&page, SIZE, &[Cover { at: a, seed: 9 }], ALL, k).remove(0).unwrap().tile;
            for way in 0..3 {
                let at = |i: i32| match way {
                    0 => Area::new(u(20), u(23), 60 + i, u(18)),
                    1 => Area::new(u(20) + i, u(23), u(80), u(18)),
                    _ => Area::new(u(20), u(23), 70, u(18) + i),
                };
                let (mut was, mut far, mut all) = (of(at(0)), 0, 0);
                for i in 1..40 {
                    let now = of(at(i));
                    assert_eq!(was.cell, now.cell, "{kind} {k} {way} {i}");
                    let m = at(i).meet(at(i - 1)).grown(-3 * now.cell / 2);
                    for y in (m.y..m.bottom()).step_by(2) {
                        for x in (m.x..m.right()).step_by(2) {
                            let (a, b) = (was.at(x, y).unwrap(), now.at(x, y).unwrap());
                            all += 1;
                            far += (0..3).any(|n| a[n].abs_diff(b[n]) > 24) as i32;
                        }
                    }
                    was = now;
                }
                assert!(far * 50 <= all, "{kind} {k} {way}: {far} of {all}");
            }
        }
    }
    #[test]
    fn what_is_cut_off_does_not_colour_what_stays() {
        let (a, keep) = (Area::new(0, 40, 300, 24), Area::new(0, 40, 400, 60));
        let inside = |px: Vec<u8>| -> Vec<u8> { (keep.y..keep.bottom()).flat_map(|y| px[(y * SIZE.0 * 4) as usize..((y + 1) * SIZE.0 * 4) as usize].to_vec()).collect() };
        let above = Area::new(0, 30, 400, 10);
        assert_eq!(inside(covered(page(1, above), &[a], keep)), inside(covered(page(2, above), &[a], keep)));
    }
    #[test]
    fn a_cover_over_everything_or_beyond_the_edge_is_no_trouble() {
        let two = [Area::new(-50, -50, 1000, 1000), Area::new(390, 110, 50, 50)];
        assert_eq!(covered(page(1, ALL), &two, ALL), covered(page(2, ALL), &two, ALL));
        covered(page(1, ALL), &[Area::new(900, 900, 10, 10), Area::new(5, 5, 0, 9), Area::new(3, 3, 1, 1)], ALL);
    }
    #[test]
    fn a_window_is_found_on_a_screen_left_of_the_main_one() {
        let screen = Area::new(-2560, -300, 2560, 1440);
        let small = Pane { win: 3, at: Area::new(-1990, -190, 30, 18), small: true };
        let all = [small, Pane { win: 1, at: Area::new(-2000, -200, 500, 400), small: false }, Pane { win: 2, at: Area::new(-2600, -400, 1200, 900), small: false }];
        assert_eq!(pane_at(&all, Area::new(-3000, -900, 3000, 1800), (-1980, -180)).map(|p| p.win), Some(1), "nobody means that one");
        assert!(super::covered(&all, 1, all[1].at) && !super::covered(&all, 1, Area::new(-1900, -100, 50, 50)) && super::covered(&all, 2, all[2].at) && !super::covered(&all, 3, small.at));
        // Something was there only before the photograph, or only after it, or the window has moved in between.
        let (free, part) = (&all[1..], Area::new(all[1].at.x, all[1].at.y, 5, 5));
        let moved = [Pane { at: all[1].at.offset(1, 0), ..all[1] }];
        assert!(seen_whole(free, free, all[1].win, part));
        let over = [&[Pane { win: 99, at: part, small: true }], free].concat();
        assert!(![(free, &over[..]), (&over, free), (free, &moved), (free, &[])].iter().any(|(a, b)| seen_whole(a, b, all[1].win, part)));
        assert_eq!(pane_at(&all, screen, (-1900, -100)).unwrap().win, 1);
        let two = pane_at(&all, screen, (-2500, 100)).unwrap();
        assert_eq!((two.win, two.at), (2, Area::new(-2560, -300, 1160, 800)), "only what this screen shows of it");
        assert_eq!(pane_at(&all, screen, (-10, 1000)), None);
        assert_eq!(Area::between((-5, 9), (-20, -3)), Area::new(-20, -3, 15, 12));
    }
    #[test]
    fn names_sort_by_time() {
        assert_eq!(file_name("Capture", (2026, 12, 30), (9, 5, 7)), "Capture 2026-12-30 090507.png");
    }
}
