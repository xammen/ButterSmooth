// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Where the pictures of an app's windows go: each in its true proportions, all about as large, with as much room around
//! the outer ones as the corners need to fit into each other.
use crate::{inner, rect, Rect};

/// The corners of the panel; the cards in it, and the pictures in those, follow from them.
pub const GROUP: f32 = 26.0;
/// Between the panel and its cards, and between a card and what is in it.
pub const EDGE: f32 = 8.0;
pub const CARD: f32 = inner(GROUP, EDGE);
pub const PICTURE: f32 = inner(CARD, EDGE);
/// Between two cards.
const GAP: f32 = 4.0;
/// The line with the name, and what is free below it.
const NAME: f32 = 20.0;
const UNDER: f32 = 8.0;
/// How high a picture is at most, and how wide.
const TALL: f32 = 140.0;
const WIDE: f32 = 280.0;
/// A card has room for a name, however narrow its window is.
const LEAST: f32 = 128.0;
/// Below this one sees nothing; more of them in a row then.
const SMALL: f32 = 64.0;
const ROW: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub all: Rect,
    /// The line at the top, from the icon to the button that closes.
    pub name: Rect,
    /// A round button in the corner, as far from both edges as fits its curve.
    pub close: Rect,
    pub picture: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub size: (f32, f32),
    pub cards: Vec<Card>,
}

/// A window of this size in a picture at most `tall` high.
fn fit((w, h): (f32, f32), tall: f32) -> (f32, f32) {
    let (w, h) = if w >= 1.0 && h >= 1.0 { (w, h) } else { (16.0, 10.0) };
    let k = (tall / h).min(WIDE / w).min(1.0);
    ((w * k).max(24.0).round(), (h * k).max(16.0).min(tall).round())
}

fn rows(sizes: &[(f32, f32)], tall: f32, most: usize, wide: f32) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = vec![];
    let mut used = 0.0;
    for s in sizes {
        let p = fit(*s, tall);
        let w = p.0.max(LEAST) + 2.0 * EDGE;
        match out.last_mut() {
            Some(r) if r.len() < most && used + GAP + w <= wide => {
                used += GAP + w;
                r.push(p);
            }
            _ => {
                used = w;
                out.push(vec![p]);
            }
        }
    }
    out
}

/// `room`: how large the panel may get.
pub fn plan(sizes: &[(f32, f32)], room: (f32, f32)) -> Plan {
    let head = EDGE + NAME + UNDER + EDGE;
    let wide = (room.0 - 2.0 * EDGE).max(LEAST + 2.0 * EDGE);
    let mut found = vec![];
    for most in ROW..=ROW * 4 {
        let mut tall = TALL;
        // Lower pictures are narrower, and then there may be fewer rows.
        for _ in 0..8 {
            found = rows(sizes, tall, most, wide);
            let n = found.len().max(1) as f32;
            let fits = ((room.1 - 2.0 * EDGE - (n - 1.0) * GAP) / n - head).floor().max(16.0);
            if tall <= fits {
                break;
            }
            tall = fits;
        }
        if tall >= SMALL {
            break;
        }
    }
    let across = |r: &[(f32, f32)]| r.iter().map(|p| p.0.max(LEAST) + 2.0 * EDGE).sum::<f32>() + GAP * (r.len() as f32 - 1.0);
    let w = found.iter().map(|r| across(r)).fold(0.0, f32::max);
    let (mut y, mut cards) = (EDGE, vec![]);
    for r in &found {
        let tall = r.iter().map(|p| p.1).fold(0.0, f32::max);
        let mut x = EDGE + ((w - across(r)) / 2.0).round();
        for p in r {
            let all = rect(x, y, p.0.max(LEAST) + 2.0 * EDGE, head + tall);
            // The middle of the button is the middle of the corner.
            let close = rect(all.right() - CARD - 12.0, all.y + CARD - 12.0, 24.0, 24.0);
            let name = rect(all.x + EDGE + 3.0, all.y + EDGE, close.x - 4.0 - (all.x + EDGE + 3.0), NAME);
            let place = rect(all.x + EDGE, all.y + EDGE + NAME + UNDER, all.w - 2.0 * EDGE, tall);
            let picture = rect(place.x + ((place.w - p.0) / 2.0).round(), place.y + ((place.h - p.1) / 2.0).round(), p.0, p.1);
            cards.push(Card { all, name, close, picture });
            x += all.w + GAP;
        }
        y += head + tall + GAP;
    }
    Plan { size: (w + 2.0 * EDGE, y - GAP + EDGE), cards }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOM: (f32, f32) = (1896.0, 990.0);
    const HD: (f32, f32) = (1920.0, 1080.0);

    #[test]
    fn the_corners_have_one_centre() {
        assert_eq!((CARD, PICTURE), (18.0, 10.0));
        let c = plan(&[HD], ROOM).cards[0];
        assert_eq!((c.all.right() - c.close.cx(), c.close.cy() - c.all.y), (CARD, CARD));
        assert_eq!(c.close.cy(), c.name.cy());
    }
    #[test]
    fn as_much_room_on_every_side() {
        let p = plan(&[HD, HD, HD], ROOM);
        let (a, z) = (p.cards[0], p.cards[2]);
        assert_eq!(a.picture.x, 2.0 * EDGE);
        assert_eq!(p.size.0 - z.picture.right(), 2.0 * EDGE);
        assert_eq!(p.size.1 - z.picture.bottom(), 2.0 * EDGE);
        assert!(p.cards.iter().all(|c| c.all.y == a.all.y && c.all.h == a.all.h));
    }
    #[test]
    fn a_picture_has_the_shape_of_its_window() {
        for s in [HD, (3440.0, 1440.0), (500.0, 1400.0), (1000.0, 1000.0), (5120.0, 700.0)] {
            let r = plan(&[s, HD], ROOM).cards[0].picture;
            assert!((r.w - r.h * s.0 / s.1).abs() <= 1.0 + s.0 / s.1, "{s:?} became {r:?}");
            assert!(r.w <= WIDE && r.h <= TALL);
        }
        // Small ones are not blown up.
        let r = plan(&[(200.0, 90.0)], ROOM).cards[0].picture;
        assert_eq!((r.w, r.h), (200.0, 90.0));
    }
    #[test]
    fn many_and_odd_windows_stay_inside() {
        for room in [ROOM, (1342.0, 678.0), (1000.0, 210.0)] {
            for n in 1..=16 {
                let all = [HD, (400.0, 1200.0), (3840.0, 900.0), (0.0, 0.0)];
                let sizes: Vec<_> = (0..n).map(|i| all[i % 4]).collect();
                let p = plan(&sizes, room);
                assert_eq!(p.cards.len(), n);
                assert!(p.size.0 <= room.0, "{n} in {room:?}: {:?}", p.size);
                assert!(p.size.1 <= room.1 || room.1 < 300.0 && n > 4, "{n} in {room:?}: {:?}", p.size);
                for (i, c) in p.cards.iter().enumerate() {
                    assert!(c.all.x >= EDGE && c.all.right() <= p.size.0 - EDGE + 0.5);
                    assert!(c.name.w >= 60.0 && c.picture.y >= c.name.bottom());
                    assert!(c.picture.x >= c.all.x + EDGE && c.picture.right() <= c.all.right() - EDGE);
                    assert!(p.cards[..i].iter().all(|o| o.all.right() <= c.all.x || o.all.bottom() <= c.all.y));
                }
            }
        }
    }
}
