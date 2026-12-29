// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The block of butter that Start opens with, alive: in the bar, and on the tiles in the settings where one chooses what it
//! does. The pictures are drawn in `smooth_core::butter`; here is which of them is seen when.
use crate::logo;
use crate::surface::Cx;
use smooth_compose::pieces::Veil;
use smooth_compose::{flip::Flip, Gfx};
use smooth_core::butter::{self, Reach, Strip};
use smooth_core::config::StartMotion as Way;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use std::cell::Cell;
use std::hash::{BuildHasher, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// How far it may leave its square, in units of the interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    pub up: f32,
    pub down: f32,
    pub side: f32,
}
impl Air {
    pub const FREE: Air = Air { up: f32::MAX, down: f32::MAX, side: f32::MAX };
}

thread_local!(static LAST: Cell<Option<Way>> = const { Cell::new(None) });
/// Another one than the last time, wherever that was.
fn chance() -> Way {
    let w = butter::next(LAST.get(), std::hash::RandomState::new().build_hasher().finish());
    LAST.set(Some(w));
    w
}

/// Where it is.
#[derive(Clone, Copy, PartialEq)]
enum Home {
    Bar,
    /// In the settings, for one of the ways.
    Tile(Way),
}

/// Everything its pictures depend on.
#[derive(Clone, Copy, PartialEq)]
struct Dress {
    n: i32,
    k: u32,
    dark: bool,
    way: Way,
    /// Pointed at, it does not tell what it is going to do.
    neutral: bool,
    reach: Reach,
    more: u32,
}
type Turns = Vec<(Duration, usize)>;

pub struct Block {
    flip: Flip,
    home: Home,
    dress: Option<Dress>,
    /// The square it fills, in pixels of what it lies on.
    at: Rect,
    strip: Strip,
    pub way: Way,
    pub open: bool,
    over: bool,
    down: bool,
    /// Since when it has been on its way, and through what.
    run: Option<(Instant, Turns)>,
}
impl Block {
    /// `open`: that is how it is first seen, and `way` is how it got there.
    pub fn new(gfx: &Rc<Gfx>, way: Way, open: bool) -> Result<Block> {
        Ok(Block { flip: Flip::new(gfx)?, home: Home::Bar, dress: None, at: Rect::default(), strip: Strip::default(), way, open, over: false, down: false, run: None })
    }
    pub fn visual(&self) -> &ContainerVisual {
        &self.flip.visual
    }
    /// Put it into this square, and paint what it needs there if it is not there yet. `set`: what was chosen in the
    /// settings. `more`: how many times finer than it is seen. `edges`: how what scrolls fades at its ends.
    pub fn dress(&mut self, cx: &Cx, at: Rect, set: Way, air: Air, more: u32, edges: Option<&Veil>) -> Result<()> {
        if set != Way::Random {
            self.way = set;
        }
        let (n, k) = logo::block(at.w);
        let px = |v: f32| (v * cx.scale / k as f32).floor().clamp(0.0, 1e4) as i32;
        let reach = Reach { up: px(air.up), down: px(air.down), side: px(air.side) }.within(Reach::free(n));
        let d = Dress { n, k, dark: cx.st.pal.dark, way: self.way, neutral: set == Way::Random, reach, more };
        let same = self.dress == Some(d) && !self.flip.stale();
        if same && self.at == at {
            return Ok(());
        }
        (self.dress, self.at) = (Some(d), at);
        let side = ((n + 2 * butter::room(n)) * k as i32) as f32;
        let to = |from: f32| from + (at.w.round() - side).div_euclid(2.0);
        self.flip.visual.SetOffset(Vector3 { X: to(at.x), Y: to(at.y), Z: 0.0 })?;
        if !same {
            self.paint()?;
            self.run = None;
            self.flip.stand(self.still())?;
        }
        edges.map_or(Ok(()), |v| self.flip.veil(v, to(at.y)))
    }
    fn paint(&mut self) -> Result<()> {
        let Some(d) = self.dress else { return Ok(()) };
        self.strip = Strip::new(d.n, d.way, d.reach, d.neutral);
        let side = ((d.n + 2 * butter::room(d.n)) * d.k as i32) as f32;
        let all = &self.strip.frames;
        self.flip.paint((side, side), all.len(), d.more as f32, |p| logo::sheet(p, d.dark, all, d.k * d.more))
    }
    /// The next one by chance. All of them look the same at rest.
    fn draw_lots(&mut self) -> Result<()> {
        self.way = chance();
        self.dress.iter_mut().for_each(|d| d.way = self.way);
        self.paint()
    }
    /// What is seen when nothing moves.
    fn still(&self) -> usize {
        if let Home::Tile(way) = self.home {
            return self.strip.portrait(way);
        }
        match (self.down, self.open, self.over) {
            // Under the finger it gives way as it is about to.
            (true, open, _) => self.strip.from(!open, None).first().map_or(Strip::REST, |f| f.1),
            (_, true, _) => Strip::HELD,
            (.., true) => Strip::OVER,
            _ => Strip::REST,
        }
    }
    /// What is left of its way, beginning with what is seen right now.
    fn left(&self, now: Instant) -> Option<Turns> {
        let (since, all) = self.run.as_ref()?;
        let mut gone = now.saturating_duration_since(*since);
        let i = all.iter().position(|(time, _)| {
            let here = gone < *time;
            if !here {
                gone -= *time;
            }
            here
        })?;
        let mut left = all[i..].to_vec();
        left[0].0 -= gone;
        Some(left)
    }
    #[cfg(test)]
    pub fn pictures(&self) -> (&Strip, u32) {
        (&self.strip, self.dress.unwrap().k)
    }
    #[cfg(test)]
    pub fn turns_left(&self) -> Vec<usize> {
        self.run.iter().flat_map(|r| &r.1).map(|t| t.1).collect()
    }
    pub fn moving(&self) -> bool {
        self.left(Instant::now()).is_some()
    }
    fn go(&mut self, all: Turns) -> Result<()> {
        self.flip.play(&all, self.still())?;
        self.run = Some((Instant::now(), all));
        Ok(())
    }
    fn turns(m: &Motion, all: &[(u16, usize)]) -> Turns {
        all.iter().map(|(ms, i)| (m.frame(*ms), *i)).collect()
    }
    /// In the bar: whether Start is open, and whether the pointer is on it and holds it down. Halfway it goes on from what
    /// is seen. `set`: as in `dress`.
    pub fn to(&mut self, cx: &Cx, set: Way, (open, over, down): (bool, bool, bool)) -> Result<()> {
        let was = (self.open, self.over, self.down);
        if was == (open, over, down) {
            return Ok(());
        }
        let (from, left) = (self.still(), self.left(Instant::now()));
        (self.open, self.over, self.down) = (open, over, down);
        if open != was.0 {
            if open && left.is_none() && set == Way::Random {
                self.draw_lots()?;
            }
            if !cx.motion.reduced {
                let all = Self::turns(&cx.motion, self.strip.from(open, left.map(|l| l[0].1)));
                return self.go(all);
            }
        } else if let Some(left) = left {
            return self.go(left);
        }
        self.run = None;
        let time = if down || was.2 { Duration::ZERO } else { cx.motion.content_in() };
        self.flip.cross(from, self.still(), time)
    }
    /// It has fallen for this long, and lands. Nobody has touched it yet.
    pub fn land(&mut self, m: &Motion, after: Duration) -> Result<()> {
        if m.reduced || self.run.is_some() {
            return Ok(());
        }
        let mut all = vec![(after, Strip::REST)];
        all.extend(Self::turns(m, &self.strip.land));
        self.go(all)
    }
    /// Whatever it was about to do, it stands there now.
    pub fn rest(&mut self) -> Result<()> {
        self.run = None;
        self.flip.stand(self.still())
    }
    /// On a tile: closed and open again, and then as it was. If nobody knows what comes it is closed first and last.
    fn show(&mut self, cx: &Cx, set: Way) -> Result<()> {
        if cx.motion.reduced || self.moving() {
            return Ok(());
        }
        const WAIT: u16 = 140;
        if set == Way::Random {
            self.draw_lots()?;
        }
        let first = set == Way::Random;
        let mut all = self.strip.from(first, None).to_vec();
        all.push(if first { (3 * WAIT, Strip::HELD) } else { (WAIT, Strip::REST) });
        all.extend(self.strip.from(!first, None));
        if set == Way::Soft {
            all.extend([(WAIT, Strip::HELD), (40, self.strip.open[0].1)]);
        }
        self.go(Self::turns(&cx.motion, &all))
    }
}

/// A tile with the block on it. `r`: the square of the block. `at`: the number of its spot. `on`: it is the chosen one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub way: Way,
    pub r: Rect,
    pub at: usize,
    pub on: bool,
}
/// All tiles of a list.
#[derive(Default)]
pub struct Tiles(Vec<(Tile, Block, bool)>);
impl Tiles {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Those that are still there stay what they are; one that has just been chosen shows what it does. Returns what is over.
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, all: &[Tile], edges: Option<&Veil>) -> Result<(Vec<ContainerVisual>, Vec<ContainerVisual>)> {
        let mut old = std::mem::take(&mut self.0);
        let mut new = vec![];
        for t in all {
            let (was, mut b, lit) = match old.iter().position(|o| o.0.way == t.way) {
                Some(i) => old.swap_remove(i),
                None => {
                    let b = Block { home: Home::Tile(t.way), ..Block::new(cx.gfx, t.way, false)? };
                    host.Children()?.InsertAtTop(b.visual())?;
                    new.push(b.visual().clone());
                    (*t, b, false)
                }
            };
            let r = crate::surface::px(t.r, cx.scale);
            b.dress(cx, rect(r.x, r.y, r.w, r.w), t.way, Air::FREE, 1, edges)?;
            if t.on && !was.on {
                b.show(cx, t.way)?;
            }
            self.0.push((*t, b, lit));
        }
        Ok((new, old.into_iter().map(|o| o.1.visual().clone()).collect()))
    }
    /// `on`: where the pointer and the keyboard are. What they come to shows what it does.
    pub fn point(&mut self, cx: &Cx, on: [Option<usize>; 2]) -> Result<()> {
        for (t, b, lit) in &mut self.0 {
            let now = on.contains(&Some(t.at));
            if now && !*lit {
                b.show(cx, t.way)?;
            }
            *lit = now;
        }
        Ok(())
    }
}
