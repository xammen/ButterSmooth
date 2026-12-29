// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What stands at the end of the bar for a new version: a packet of butter, how its paper goes back while the version is on its
//! way, and the bare block afterwards. The pictures are drawn in `smooth_core::butter::packet`.
use crate::logo;
use crate::state::Sign;
use crate::surface::Cx;
use smooth_compose::flip::Flip;
use smooth_compose::glass::fade;
use smooth_compose::play::jump;
use smooth_compose::{Gfx, Painter};
use smooth_core::butter::{self, packet, Grid};
use smooth_core::color::Palette;
use smooth_core::{rect, Rect};
use std::rc::Rc;
use std::time::Duration;
use windows::core::{Interface, Result};
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// How high it jumps, in units of the interface.
const JUMP: f32 = 2.2;
/// Where in the book of an offer the dot comes, and where the sign begins.
const GREETS: usize = 2;
const SIGNS: usize = GREETS + 5;

/// Which pictures are on its sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Book {
    /// The packet, the brighter one, how its dot comes, and all pictures of a sign this loud.
    Offer(u8),
    /// From wrapped to bare while its dot runs empty, and how it melts.
    Way,
    /// How it lands, and a light on it.
    Bare,
}
#[derive(Clone, Copy, PartialEq)]
struct Dress {
    n: i32,
    k: u32,
    dark: bool,
    book: Book,
}

pub struct Packet {
    flip: Flip,
    /// Jumps, and all of it with it.
    pub visual: ContainerVisual,
    dress: Option<Dress>,
    at: Rect,
    frames: Vec<Grid>,
    turns: Vec<u16>,
    is: Option<Sign>,
    still: bool,
    hidden: bool,
}
impl Packet {
    pub fn new(gfx: &Rc<Gfx>) -> Result<Packet> {
        let (flip, visual) = (Flip::new(gfx)?, gfx.compositor.CreateContainerVisual()?);
        visual.Children()?.InsertAtTop(&flip.visual)?;
        Ok(Packet { flip, visual, dress: None, at: Rect::default(), frames: vec![], turns: vec![], is: None, still: false, hidden: false })
    }
    /// How far it is unwrapped, as a picture of `Book::Way`.
    fn step(part: f32) -> usize {
        // The last picture is only for one that is whole and checked.
        (part * (packet::STEPS - 1) as f32).floor().clamp(0.0, packet::STEPS as f32 - 2.0) as usize
    }
    fn rest(&self) -> usize {
        match self.is {
            Some(Sign::Loading(v)) => Packet::step(v),
            Some(Sign::Held) => packet::STEPS - 1,
            Some(Sign::Restarting) => self.frames.len() - 1,
            Some(Sign::Offer) => self.still as usize,
            Some(Sign::News) | None => 0,
        }
    }
    /// Put it into this square and show what it stands for. What changes is seen to change.
    pub fn dress(&mut self, cx: &Cx, at: Rect, sign: Sign) -> Result<()> {
        let (was, from) = (self.is, self.is.map(|_| self.rest()));
        let still = cx.motion.reduced;
        let hidden = cx.st.update.landing && sign == Sign::News;
        if hidden != std::mem::replace(&mut self.hidden, hidden) {
            let time = if hidden { Duration::ZERO } else { Duration::from_millis(240) };
            fade(&self.visual, None, if hidden { 0.0 } else { 1.0 }, time, Duration::ZERO)?;
        }
        let calm = self.still == still;
        if was == Some(sign) && self.at == at && calm && self.dress.is_some_and(|d| d.dark == cx.st.pal.dark) && !self.flip.stale() {
            return Ok(());
        }
        (self.is, self.at, self.still) = (Some(sign), at, still);
        let book = match (sign, self.dress.map(|d| d.book)) {
            (Sign::Offer, Some(b @ Book::Offer(_))) => b,
            // Nobody wants it after all: it is wrapped again.
            (Sign::Offer, Some(Book::Way)) if matches!(was, Some(Sign::Loading(_) | Sign::Offer)) && !still => Book::Way,
            (Sign::Offer, _) => Book::Offer(100),
            (Sign::News, _) => Book::Bare,
            _ => Book::Way,
        };
        let anew = self.open(cx, book)?;
        let to = self.rest();
        let known = from.filter(|_| !anew);
        // It only has another place. Whatever it is doing goes on.
        if was == Some(sign) && calm && !anew {
            return Ok(());
        }
        match (was, sign, known) {
            (None, Sign::Offer, _) if !still => self.flip.play(&(GREETS..SIGNS).map(|i| (cx.motion.frame(self.turns[i]), i)).collect::<Vec<_>>(), to),
            (Some(Sign::Loading(_)), Sign::Offer, Some(from)) if from != to && !still => self.walk(cx, from, to),
            // It is unwrapped as far as it has come, picture by picture, and wrapped again if nobody wants it.
            (Some(Sign::Offer), Sign::Loading(_), _) => self.flip.stand(to),
            (_, Sign::Loading(_) | Sign::Held, Some(from)) if from != to && !still => self.walk(cx, from, to),
            (_, Sign::Restarting, _) if !still => {
                let first = known.filter(|f| *f < packet::STEPS).unwrap_or(packet::STEPS - 1);
                let mut all: Vec<_> = (first..packet::STEPS).map(|i| (cx.motion.frame(30), i)).collect();
                all.extend((packet::STEPS..self.frames.len()).map(|i| (cx.motion.frame(self.turns[i]), i)));
                self.flip.play(&all, to)
            }
            (_, _, Some(from)) if from != to => self.flip.cross(from, to, cx.motion.content_in()),
            _ => self.flip.stand(to),
        }
    }
    fn walk(&self, cx: &Cx, from: usize, to: usize) -> Result<()> {
        let all: Vec<usize> = if to > from { (from + 1..=to).collect() } else { (to..from).rev().collect() };
        // As long as it takes until the next word about it, or it would stand and jump.
        let each = cx.motion.frame((240 / all.len() as u16).clamp(24, 90));
        self.flip.play(&all.iter().map(|i| (each, *i)).collect::<Vec<_>>(), to)
    }
    /// Paint what this needs, if it is not there. Says whether it was not.
    fn open(&mut self, cx: &Cx, book: Book) -> Result<bool> {
        let (n, k) = logo::block(self.at.w);
        let d = Dress { n, k, dark: cx.st.pal.dark, book };
        let side = ((n + 2 * butter::room(n)) * k as i32) as f32;
        let to = |from: f32| from + (self.at.w.round() - side).div_euclid(2.0);
        self.flip.visual.SetOffset(Vector3 { X: to(self.at.x), Y: to(self.at.y), Z: 0.0 })?;
        if self.dress == Some(d) && !self.flip.stale() {
            return Ok(false);
        }
        self.dress = Some(d);
        let still = |g: Grid| (0, g);
        let all: Vec<(u16, Grid)> = match book {
            Book::Offer(loud) => [packet::offered(n), packet::brighter(n)].map(still).into_iter().chain(packet::greets(n)).chain(packet::sign(n, loud as f32 / 100.0)).collect(),
            Book::Way => packet::comes(n).into_iter().map(still).chain(packet::melts(n)).collect(),
            Book::Bare => std::iter::once(still(packet::peeled(n, 1.0))).chain(packet::lands(n)).chain(packet::gleam(n)).collect(),
        };
        (self.turns, self.frames) = all.into_iter().unzip();
        self.flip.paint((side, side), self.frames.len(), 1.0, |p| logo::sheet(p, d.dark, &self.frames, k))?;
        Ok(true)
    }
    fn turns(&self, cx: &Cx, from: usize) -> Vec<(Duration, usize)> {
        (from..self.frames.len()).map(|i| (cx.motion.frame(self.turns[i]), i)).collect()
    }
    /// A light runs over it once, and as a packet it jumps a little.
    pub fn shine(&mut self, cx: &Cx, loud: f32) -> Result<()> {
        if cx.motion.reduced {
            return Ok(());
        }
        match self.is {
            Some(Sign::Offer) => {
                self.open(cx, Book::Offer((loud * 100.0) as u8))?;
                self.flip.play(&self.turns(cx, SIGNS), 0)?;
                let up = JUMP * loud * cx.scale;
                jump(&self.visual.cast()?, up, cx.motion.frame(packet::LANDS - packet::LEAVES), cx.motion.frame(packet::LEAVES))
            }
            Some(Sign::News) => self.flip.play(&self.turns(cx, 4), 0),
            _ => Ok(()),
        }
    }
    /// The new version is there: the block falls into its place.
    pub fn land(&mut self, cx: &Cx) -> Result<Duration> {
        let time = cx.motion.frame(190);
        if self.is != Some(Sign::News) || cx.motion.reduced {
            return Ok(Duration::ZERO);
        }
        self.hidden = false;
        smooth_compose::play::fall(&self.visual.cast()?, (15.0 * cx.scale).round(), time, Duration::ZERO, false)?;
        let mut all = vec![(time, 0)];
        all.extend((1..4).map(|i| (cx.motion.frame(self.turns[i]), i)));
        self.flip.play(&all, 0)?;
        Ok(time)
    }
    #[cfg(test)]
    pub fn pictures(&self) -> (&[Grid], u32) {
        (&self.frames, self.dress.unwrap().k)
    }
}

/// For pictures, where nothing moves.
pub fn portrait(p: &Painter, c: &Palette, r: Rect, sign: Sign) {
    let (n, k) = logo::block(r.w * p.scale);
    let g = match sign {
        Sign::Offer => packet::offered(n),
        Sign::Loading(v) => packet::comes(n).swap_remove(Packet::step(v)),
        Sign::Held | Sign::News => packet::peeled(n, 1.0),
        Sign::Restarting => packet::melts(n).pop().unwrap().1,
    };
    logo::one(p, c.dark, &g, k, rect(r.x, r.y, r.w, r.h));
}
