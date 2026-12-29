// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Where the window of the settings opens, and how it stays within reach. In pixels of the desktop.
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};

/// How it was left. The size is in units of the interface, so it fits screens of every scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub x: i32,
    pub y: i32,
    pub w: f32,
    pub h: f32,
    pub maximized: bool,
}

/// A screen without what is reserved at its edges, and how many pixels a unit has there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desk {
    pub work: Rect,
    pub scale: f32,
}

/// How much of the title area has to be in sight to take hold of it.
const GRIP: (f32, f32) = (120.0, 24.0);
/// How high the title area is.
const TITLE: f32 = 40.0;

/// `size`, no larger than there is room and, as far as that allows, no smaller than `least`.
fn fitting(size: (f32, f32), least: (f32, f32), d: &Desk) -> (f32, f32) {
    let one = |size: f32, least: f32, room: f32| (size.max(least) * d.scale).round().min(room);
    (one(size.0, least.0, d.work.w), one(size.1, least.1, d.work.h))
}
/// All of it on this screen.
pub fn inside(r: Rect, work: Rect) -> Rect {
    let (w, h) = (r.w.min(work.w), r.h.min(work.h));
    rect(r.x.clamp(work.x, work.right() - w).round(), r.y.clamp(work.y, work.bottom() - h).round(), w, h)
}

/// Where it opens on this screen: where it was left, if that was here, and otherwise in the middle.
pub fn place(kept: Option<Kept>, usual: (f32, f32), least: (f32, f32), d: &Desk) -> Rect {
    // A file written by hand may say anything.
    let kept = kept.filter(|k| k.w.is_finite() && k.h.is_finite() && k.w > 0.0 && k.h > 0.0);
    let (w, h) = fitting(kept.map_or(usual, |k| (k.w, k.h)), least, d);
    let there = kept.map(|k| rect(k.x as f32, k.y as f32, w, h)).filter(|r| d.work.contains(r.cx(), r.cy()));
    let middle = rect(d.work.cx() - w / 2.0, d.work.cy() - h / 2.0, w, h);
    inside(there.unwrap_or(middle), d.work)
}

/// The screens have changed. `Some` with a new place when the window cannot be taken hold of any more.
pub fn rescue(r: Rect, desks: &[Desk]) -> Option<Rect> {
    let held = |d: &Desk| {
        let (w, h) = (r.right().min(d.work.right()) - r.x.max(d.work.x), (r.y + TITLE * d.scale).min(d.work.bottom()) - r.y.max(d.work.y));
        w >= (GRIP.0 * d.scale).min(r.w) && h >= GRIP.1 * d.scale
    };
    if desks.is_empty() || desks.iter().any(held) {
        return None;
    }
    let far = |d: &&Desk| (d.work.cx() - r.cx()).hypot(d.work.cy() - r.cy());
    let near = desks.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
    Some(inside(r, near.work))
}

/// What a point of the window is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// An edge or a corner to pull: -1, 0 or 1 across and down.
    Edge(i8, i8),
    /// Something to hold it by.
    Title,
    Inside,
}
/// `size`: of the window. `edge`: how wide its edges are, 0 for none. `title`: how high the title area is; `holes`: the buttons in it.
pub fn part((x, y): (i32, i32), (w, h): (i32, i32), edge: i32, title: i32, holes: &[Rect]) -> Part {
    let side = |v: i32, all: i32| if v < edge { -1 } else { (v >= all - edge) as i8 };
    // Only a corner takes some of the space of a button that is near it.
    let hole = holes.iter().any(|r| r.contains(x as f32 + 0.5, y as f32 + 0.5));
    match (side(x, w), side(y, h)) {
        (0, 0) if !hole && (0..title).contains(&y) => Part::Title,
        (0, 0) => Part::Inside,
        (a, b) => Part::Edge(a, b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: (f32, f32) = (880.0, 620.0);
    const LEAST: (f32, f32) = (800.0, 460.0);
    fn desk(x: f32, y: f32, w: f32, h: f32, scale: f32) -> Desk {
        Desk { work: rect(x, y, w, h), scale }
    }

    #[test]
    fn it_opens_in_the_middle_at_first() {
        assert_eq!(place(None, USUAL, LEAST, &desk(0.0, 0.0, 1920.0, 1040.0, 1.0)), rect(520.0, 210.0, 880.0, 620.0));
        assert_eq!(place(None, USUAL, LEAST, &desk(1920.0, 0.0, 3840.0, 2080.0, 2.0)), rect(2960.0, 420.0, 1760.0, 1240.0));
    }
    #[test]
    fn it_comes_back_where_it_was_left() {
        let k = Kept { x: 40, y: 60, w: 900.0, h: 700.0, maximized: false };
        assert_eq!(place(Some(k), USUAL, LEAST, &desk(0.0, 0.0, 1920.0, 1040.0, 1.0)), rect(40.0, 60.0, 900.0, 700.0));
        // Asked for on another screen it opens there, with the size it had.
        assert_eq!(place(Some(k), USUAL, LEAST, &desk(1920.0, 0.0, 1920.0, 1040.0, 1.0)), rect(2430.0, 170.0, 900.0, 700.0));
    }
    #[test]
    fn all_of_it_is_on_the_screen() {
        let d = desk(0.0, 0.0, 1920.0, 1040.0, 1.0);
        let k = Kept { x: 1300, y: -80, w: 880.0, h: 620.0, maximized: false };
        assert_eq!(place(Some(k), USUAL, LEAST, &d), rect(1040.0, 0.0, 880.0, 620.0));
        // Larger than the screen, which is smaller than what it needs.
        let small = desk(0.0, 0.0, 1024.0, 560.0, 1.5);
        assert_eq!(place(None, USUAL, LEAST, &small), small.work);
    }
    #[test]
    fn nonsense_in_the_file_is_ignored() {
        let d = desk(0.0, 0.0, 1920.0, 1040.0, 1.0);
        for w in [f32::NAN, f32::INFINITY, -5.0, 0.0] {
            assert_eq!(place(Some(Kept { x: 10, y: 10, w, h: 600.0, maximized: false }), USUAL, LEAST, &d), place(None, USUAL, LEAST, &d));
        }
        let tiny = Kept { x: 10, y: 10, w: 3.0, h: 3.0, maximized: false };
        assert_eq!(place(Some(tiny), USUAL, LEAST, &d), rect(10.0, 10.0, 800.0, 460.0));
    }
    #[test]
    fn a_lost_window_is_brought_back() {
        let one = desk(0.0, 0.0, 1920.0, 1040.0, 1.0);
        let two = desk(1920.0, 0.0, 1920.0, 1040.0, 1.0);
        let there = rect(2400.0, 200.0, 880.0, 620.0);
        assert_eq!(rescue(there, &[one, two]), None);
        assert_eq!(rescue(there, &[one]), Some(rect(1040.0, 200.0, 880.0, 620.0)));
        // Half out at the side is somebody's own choice. Without its title area it could not be moved back.
        assert_eq!(rescue(rect(1500.0, 200.0, 880.0, 620.0), &[one]), None);
        assert_eq!(rescue(rect(500.0, -300.0, 880.0, 620.0), &[one]), Some(rect(500.0, 0.0, 880.0, 620.0)));
        assert_eq!(rescue(there, &[]), None);
    }
    #[test]
    fn the_title_area_moves_it_and_its_buttons_do_not() {
        let holes = [rect(830.0, 20.0, 32.0, 32.0)];
        let at = |x, y| part((x, y), (880, 620), 6, 58, &holes);
        assert_eq!(at(400, 30), Part::Title);
        assert_eq!(at(840, 30), Part::Inside);
        assert_eq!(at(400, 100), Part::Inside);
        assert_eq!((at(2, 300), at(400, 1), at(400, 619)), (Part::Edge(-1, 0), Part::Edge(0, -1), Part::Edge(0, 1)));
        assert_eq!((at(879, 619), at(0, 0)), (Part::Edge(1, 1), Part::Edge(-1, -1)));
        // Maximised it has no edges.
        assert_eq!(part((400, 1), (880, 620), 0, 58, &holes), Part::Title);
        assert_eq!(part((0, 400), (880, 620), 0, 58, &holes), Part::Inside);
    }
}
