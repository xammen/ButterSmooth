// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The small picture in the guide to our extension: a browser, a camera above it, a pointer. What happens in it is written down
//! here, moment by moment; `shell/peek.rs` paints it and lets the compositor move it.
//!
//! All places are in units of the picture. Those in the browser are in units of a window of `PAGE`.
use crate::{rect, Rect};

/// How large the picture is, and the window in it.
pub const SIZE: (f32, f32) = (312.0, 176.0);
pub const PAGE: (f32, f32) = (820.0, 592.0);
/// Above the page are the tabs and the address.
pub const TABS: f32 = 38.0;
pub const TOP: f32 = 76.0;
/// The block with our mark, and where the pointer holds it.
pub const BLOCK: f32 = 34.0;
const HOLD: f32 = 20.0;
/// It plays so often, and then rests.
pub const ROUNDS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Type the address.
    Paste,
    /// Turn on the switch, and drop the block.
    Drop,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}
impl Camera {
    /// All of the window.
    pub const FAR: Camera = Camera { x: 0.0, y: 0.0, zoom: SIZE.0 / PAGE.0 };
    /// Where a place of the window is seen.
    pub fn see(&self, r: Rect) -> Rect {
        rect((r.x - self.x) * self.zoom, (r.y - self.y) * self.zoom, r.w * self.zoom, r.h * self.zoom)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// An empty tab, without and with the address in it.
    Blank,
    Typed,
    /// The page with the extensions.
    Page,
}
/// One moment, and what is to be seen until the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub ms: u64,
    pub camera: Camera,
    pub shown: Shown,
    /// The developer mode is on.
    pub on: bool,
    /// The page is ready to catch the block; our extension is there.
    pub ready: bool,
    pub added: bool,
    /// The ring around the switch.
    pub ring: bool,
    pub pointer: Option<(f32, f32)>,
    /// Where the block is, and whether it can be seen.
    pub block: (f32, f32),
    pub held: bool,
    /// Which line of the guide this is, and which of its keys goes down.
    pub line: u8,
    pub key: Option<u8>,
}

/// The switch on the page. `text`: how wide its name is.
pub fn switch(edge: bool, text: f32) -> Rect {
    if edge {
        rect(28.0, TOP + 398.0, 174.0, 32.0)
    } else {
        let w = text + 12.0 + 27.0 + 8.0;
        rect(PAGE.0 - 12.0 - w, TOP + 9.0, w, 28.0)
    }
}

pub fn beats(scene: Scene, edge: bool) -> Vec<Beat> {
    let far = Camera::FAR;
    let start = Beat { ms: 900, camera: far, shown: Shown::Blank, on: false, ready: false, added: false, ring: false, pointer: None, block: (200.0, 150.0), held: false, line: 0, key: None };
    let mut all = vec![];
    let mut b = start;
    let mut then = |b: Beat| all.push(b);
    match scene {
        Scene::Paste => {
            then(b);
            b.camera = Camera { x: 0.0, y: 0.0, zoom: 0.86 };
            then(b);
            (b.shown, b.key, b.ms) = (Shown::Typed, Some(0), 180);
            then(b);
            (b.key, b.ms) = (None, 900);
            then(b);
            (b.key, b.ms) = (Some(1), 180);
            then(b);
            (b.shown, b.key, b.camera, b.ms) = (Shown::Page, None, far, 1700);
            then(b);
        }
        Scene::Drop => {
            let see = |c: Camera, x: f32, y: f32| Some(((x - c.x) * c.zoom, (y - c.y) * c.zoom));
            (b.shown, b.ms, b.pointer) = (Shown::Page, 800, see(far, 420.0, 330.0));
            then(b);
            // Towards the switch itself, which is at the right end of its name.
            b.camera = if edge { Camera { x: 0.0, y: 340.0, zoom: 0.86 } } else { Camera { x: 450.0, y: 50.0, zoom: 0.84 } };
            let s = switch(edge, 0.0);
            (b.pointer, b.ms) = (see(b.camera, s.right() - 14.0, s.y + 16.0), 740);
            then(b);
            (b.ring, b.ms) = (true, 850);
            then(b);
            (b.ring, b.ms) = (false, 260);
            then(b);
            (b.on, b.ms) = (true, 700);
            then(b);
            let hold = |at: (f32, f32)| Some((at.0 + HOLD, at.1 + HOLD));
            (b.camera, b.line, b.pointer, b.ms) = (far, 1, hold(b.block), 640);
            then(b);
            (b.held, b.ms) = (true, 420);
            then(b);
            (b.ready, b.block, b.ms) = (true, (139.0, 88.0), 900);
            b.pointer = hold(b.block);
            then(b);
            (b.held, b.ready, b.added, b.pointer, b.ms) = (false, false, true, None, 1700);
            then(b);
        }
    }
    all
}
/// The one moment that says the most, for whoever wants nothing to move.
pub fn telling(scene: Scene) -> usize {
    match scene {
        Scene::Paste => 3,
        Scene::Drop => 2,
    }
}
/// Where it is after so many moments: which one, and whether it rests there for good.
pub fn at(scene: Scene, n: usize) -> (usize, bool) {
    let len = match scene {
        Scene::Paste => 6,
        Scene::Drop => 9,
    };
    if n + 1 >= len * ROUNDS {
        (len - 1, true)
    } else {
        (n % len, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_plays_twice_and_rests() {
        for scene in [Scene::Paste, Scene::Drop] {
            let all = beats(scene, false);
            let mut n = 0;
            while !at(scene, n).1 {
                assert!(at(scene, n).0 < all.len());
                n += 1;
            }
            assert_eq!((n, at(scene, n).0), (all.len() * ROUNDS - 1, all.len() - 1));
            assert_eq!(at(scene, 500), at(scene, n));
            assert!((4000..9000).contains(&all.iter().map(|b| b.ms).sum::<u64>()));
            assert!(telling(scene) < all.len());
        }
    }
    #[test]
    fn the_camera_stays_on_the_window() {
        for (scene, edge) in [(Scene::Paste, false), (Scene::Drop, false), (Scene::Drop, true)] {
            for b in beats(scene, edge) {
                let (c, w, h) = (b.camera, SIZE.0 / b.camera.zoom, SIZE.1 / b.camera.zoom);
                assert!(c.x >= 0.0 && c.y >= 0.0 && c.x + w <= PAGE.0 + 2.0 && c.y + h <= PAGE.1 + 0.5, "{b:?}");
                assert!(b.pointer.is_none_or(|p| (0.0..SIZE.0).contains(&p.0) && (0.0..SIZE.1).contains(&p.1)), "{b:?}");
                if b.ring {
                    let r = c.see(switch(edge, 130.0));
                    assert!(r.x > 4.0 && r.y > 4.0 && r.right() < SIZE.0 - 4.0 && r.bottom() < SIZE.1 - 4.0, "{r:?}");
                    let p = b.pointer.unwrap();
                    assert!(p.0 > r.x && p.0 < r.right() && p.1 > r.y && p.1 < r.bottom());
                }
            }
        }
    }
    #[test]
    fn the_switch_comes_before_the_block() {
        for edge in [false, true] {
            let all = beats(Scene::Drop, edge);
            assert!(all.iter().all(|b| !(b.held || b.added) || b.on));
            assert!(all.iter().all(|b| (b.line == 1) == (b.camera == Camera::FAR && b.on)));
            assert!(all.last().unwrap().added);
        }
    }
}
