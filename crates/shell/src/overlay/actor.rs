// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The block of butter that leads through the welcome, and its small brothers in the colours of the themes. Its pictures are drawn in
//! `core/butter.rs` with one pixel for each of theirs, and the compositor makes them as large as they are wanted. A jump is worked
//! out here in one go and runs there.
use crate::logo;
use smooth_compose::flip::Flip;
use smooth_compose::glass::go;
use smooth_compose::table::run;
use smooth_compose::{Bitmap, Gfx};
use smooth_core::butter::{self, actor::Cast};
use smooth_core::color::Color;
use smooth_motion::Spring;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// Where it stands: the middle of its foot, and how wide it is. In pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    pub x: f32,
    pub y: f32,
    pub size: f32,
}
/// On its way: where from, how high it goes, since when and for how long.
#[derive(Clone, Copy)]
struct Flight {
    from: Stand,
    high: f32,
    since: Instant,
    time: Duration,
}
/// How it looks when nothing moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pose {
    #[default]
    Rest,
    /// Cut open.
    Held,
    /// In all of its paper.
    Wrapped,
}
impl Pose {
    pub fn still(self) -> usize {
        match self {
            Pose::Rest => Cast::REST,
            Pose::Held => Cast::HELD,
            Pose::Wrapped => Cast::WRAPPED,
        }
    }
}
/// The points of a jump at `u`, 0 to 1. It is quicker on its way down.
pub fn way(a: Stand, b: Stand, high: f32, u: f32) -> Stand {
    let (e, mix) = (u * u * (3.0 - 2.0 * u), |a: f32, b: f32, t: f32| a + (b - a) * t);
    Stand { x: mix(a.x, b.x, (u + e) / 2.0), y: mix(a.y, b.y, u * u * 0.6 + u * 0.4) - high * 4.0 * u * (1.0 - u), size: mix(a.size, b.size, e) }
}
const POINTS: usize = 28;
/// All of the same size share their drawings, as long as there is one of them.
pub(super) fn drawn(n: i32, small: bool) -> Rc<Cast> {
    thread_local!(static DRAWN: RefCell<Vec<(i32, bool, Weak<Cast>)>> = const { RefCell::new(vec![]) });
    DRAWN.with_borrow_mut(|all| {
        all.retain(|d| d.2.strong_count() > 0);
        if let Some(c) = all.iter().find(|d| (d.0, d.1) == (n, small)).and_then(|d| d.2.upgrade()) {
            return c;
        }
        let c = Rc::new(if small { Cast::small(n) } else { Cast::new(n) });
        all.push((n, small, Rc::downgrade(&c)));
        c
    })
}

pub struct Actor {
    /// Its foot is here, and here it is made smaller and larger.
    pub visual: ContainerVisual,
    flip: Flip,
    cast: Rc<Cast>,
    /// It only stands on a tile and is chosen or not.
    small: bool,
    theme: &'static str,
    /// The colours of its paper, for what it stands on.
    coat: logo::Coat,
    /// How many pixels its drawing is wide, and how many of the screen each of them gets.
    grid: (i32, u32),
    to: Stand,
    pub pose: Pose,
    flight: Option<Flight>,
    /// Until when it does something of its own, and how far it leans.
    busy: Cell<Instant>,
    tilt: Cell<i32>,
}
impl Actor {
    pub fn new(gfx: &Rc<Gfx>, theme: &'static str, ground: Color, at: Stand, pose: Pose) -> Result<Actor> {
        let c = &gfx.compositor;
        let (visual, flip) = (c.CreateContainerVisual()?, Flip::new(gfx)?);
        visual.Children()?.InsertAtTop(&flip.visual)?;
        Ok(Actor {
            visual,
            flip,
            cast: Rc::default(),
            small: false,
            theme,
            coat: logo::coat(theme, ground),
            grid: (0, 0),
            to: at,
            pose,
            flight: None,
            busy: Cell::new(Instant::now()),
            tilt: Cell::new(0),
        })
    }
    /// One of the themes on its tile.
    pub fn small(gfx: &Rc<Gfx>, theme: &'static str, ground: Color, at: Stand, pose: Pose) -> Result<Actor> {
        Ok(Actor { small: true, ..Self::new(gfx, theme, ground, at, pose)? })
    }
    /// The drawing that fills this size best. A large one may be a little smaller than that, or it would be too coarse.
    pub(super) fn fit(size: f32) -> (i32, u32) {
        if size > 150.0 {
            for n in [64, 48, 44, 36] {
                let k = ((size + 0.5) / n as f32) as u32;
                if k > 2 && (n * k as i32) as f32 > size * 0.92 {
                    return (n, k);
                }
            }
        }
        logo::block(size)
    }
    /// The pictures for this size, if they are not there yet. `wall`: see `logo::cast`.
    pub fn dress(&mut self, size: f32, wall: Option<&Bitmap>) -> Result<()> {
        let grid = Self::fit(size);
        if grid == self.grid && !self.flip.stale() {
            return Ok(());
        }
        if grid.0 != self.grid.0 {
            self.cast = drawn(grid.0, self.small);
        }
        self.grid = grid;
        let (n, k) = (grid.0, grid.1 as f32);
        let m = butter::room(n);
        let side = (n + 2 * m) as f32;
        self.flip.paint((side, side), self.cast.frames.len(), 1.0, |p| logo::cast(p, self.theme, &self.coat, wall, &self.cast.frames, n))?;
        self.flip.coarse()?;
        self.flip.visual.SetScale(Vector3 { X: k, Y: k, Z: 1.0 })?;
        self.flip.visual.SetOffset(Vector3 { X: -(side * k / 2.0).round(), Y: -((m + n) as f32 * k), Z: 0.0 })?;
        self.flip.stand(self.pose.still())
    }
    /// There is another ground under it.
    pub fn wears(&mut self, ground: Color, wall: Option<&Bitmap>) -> Result<()> {
        let coat = logo::coat(self.theme, ground);
        if coat == self.coat {
            return Ok(());
        }
        self.coat = coat;
        if self.grid.0 == 0 {
            return Ok(());
        }
        let side = (self.grid.0 + 2 * butter::room(self.grid.0)) as f32;
        self.flip.paint((side, side), self.cast.frames.len(), 1.0, |p| logo::cast(p, self.theme, &self.coat, wall, &self.cast.frames, self.grid.0))?;
        self.flip.coarse()
    }
    /// How large it really is there.
    fn full(&self) -> f32 {
        (self.grid.0 * self.grid.1 as i32) as f32
    }
    /// Where it is going to stand.
    pub fn target(&self) -> Stand {
        self.to
    }
    pub fn now(&self, now: Instant) -> Stand {
        let Some(f) = self.flight else { return self.to };
        let u = now.saturating_duration_since(f.since).as_secs_f32() / f.time.as_secs_f32().max(0.001);
        if u >= 1.0 {
            self.to
        } else {
            way(f.from, self.to, f.high, u)
        }
    }
    pub fn flies(&self, now: Instant) -> bool {
        self.flight.is_some_and(|f| now < f.since + f.time)
    }
    fn whole(s: Stand) -> Stand {
        Stand { x: s.x.round(), y: s.y.round(), ..s }
    }
    fn put(&self, all: &[Stand], time: Duration) -> Result<()> {
        let full = self.full().max(1.0);
        let of = |f: &dyn Fn(&Stand) -> f32| all.iter().map(f).collect::<Vec<_>>();
        run(&self.visual, h!("Offset.X"), &of(&|s| s.x), time, Duration::ZERO)?;
        run(&self.visual, h!("Offset.Y"), &of(&|s| s.y), time, Duration::ZERO)?;
        let size = of(&|s| s.size / full);
        [h!("Scale.X"), h!("Scale.Y")].iter().try_for_each(|n| run(&self.visual, n, &size, time, Duration::ZERO))
    }
    /// It is there at once.
    pub fn stand(&mut self, at: Stand, wall: Option<&Bitmap>) -> Result<()> {
        self.dress(at.size, wall)?;
        (self.to, self.flight) = (Stand { size: self.full(), ..Self::whole(at) }, None);
        self.put(&[self.to], Duration::ZERO)?;
        self.flip.stand(self.pose.still())
    }
    /// It jumps there from wherever it is, and lands. `lands`: whether one sees that it does.
    pub fn fly(&mut self, at: Stand, high: f32, time: Duration, lands: bool, wall: Option<&Bitmap>) -> Result<()> {
        let now = Instant::now();
        let from = self.now(now);
        self.dress(at.size, wall)?;
        self.to = Stand { size: self.full(), ..Self::whole(at) };
        self.flight = Some(Flight { from, high, since: now, time });
        let points: Vec<Stand> = (0..=POINTS).map(|i| way(from, self.to, high, i as f32 / POINTS as f32)).collect();
        self.put(&points, time)?;
        let (wrapped, still) = (self.pose == Pose::Wrapped, self.pose.still());
        let mut turns = self.cast.jump(wrapped).to_vec();
        turns.push(((time.as_millis() as u16).saturating_sub(turns.iter().map(|t| t.0).sum()).max(1), still));
        if lands {
            turns.extend(self.cast.land(wrapped));
        }
        self.play(&turns)
    }
    fn play(&self, turns: &[butter::actor::Turn]) -> Result<()> {
        let all: Vec<_> = turns.iter().map(|(ms, i)| (Duration::from_millis(*ms as u64), *i)).collect();
        self.busy.set(Instant::now() + all.iter().map(|t| t.0).sum::<Duration>());
        self.tilt.set(0);
        self.flip.play(&all, self.pose.still())
    }
    /// What it stands on goes somewhere else with this spring, and it with that.
    pub fn rides(&mut self, at: Stand, on: Option<Spring>) -> Result<()> {
        let from = self.now(Instant::now());
        self.flight = None;
        self.to = Stand { size: self.to.size, ..Self::whole(at) };
        go(&self.visual, h!("Offset.X"), Some(from.x), self.to.x, on, Duration::ZERO)?;
        go(&self.visual, h!("Offset.Y"), Some(from.y), self.to.y, on, Duration::ZERO)
    }
    /// It is there, and has grown out of the ground `after` a while.
    pub fn pops(&self, after: Duration, time: Duration) -> Result<()> {
        let one = self.to.size / self.full().max(1.0);
        let size: Vec<f32> = (0..=16).map(|i| i as f32 / 16.0).map(|u| one * (1.0 - (1.0 - u).powi(3) * (1.0 - 1.9 * u))).collect();
        [h!("Scale.X"), h!("Scale.Y")].iter().try_for_each(|n| run(&self.visual, n, &size, time, after))
    }
    /// It leans over to where something is to be seen, as far as that is away: -3 to 3.
    pub fn leans(&self, by: i32) -> Result<()> {
        if self.pose != Pose::Rest || self.tilt.get() == by || Instant::now() < self.busy.get() {
            return Ok(());
        }
        self.tilt.set(by);
        self.flip.stand(self.cast.leans(by))
    }
    /// Nobody does anything: it breathes a few times, and sleeps.
    pub fn dozes(&self) -> Result<()> {
        let all = (0..3).flat_map(|_| self.cast.doze.iter()).map(|(ms, i)| (Duration::from_millis(*ms as u64), *i)).collect::<Vec<_>>();
        self.tilt.set(0);
        self.flip.play(&all, self.cast.doze[0].1)
    }
    pub fn wakes(&self) -> Result<()> {
        self.flip.stand(self.pose.still())
    }
    /// Something has landed beside it.
    pub fn nods(&self, after: Duration) -> Result<()> {
        if self.flies(Instant::now()) {
            return Ok(());
        }
        self.play(&[vec![(after.as_millis().max(1) as u16, self.pose.still())], self.cast.nod.clone()].concat())
    }
    /// It falls `far` in this time, lands, and loses its paper.
    pub fn unwraps(&mut self, at: Stand, time: Duration) -> Result<()> {
        let from = self.now(Instant::now());
        self.to = Stand { size: self.full(), ..Self::whole(at) };
        self.flight = None;
        let points: Vec<Stand> = (0..=12).map(|i| i as f32 / 12.0).map(|u| Stand { y: from.y + (self.to.y - from.y) * u * u, ..self.to }).collect();
        self.put(&points, time)?;
        let turns = [vec![(time.as_millis().max(1) as u16, Cast::WRAPPED)], self.cast.land(true).to_vec(), self.cast.peel.clone()].concat();
        self.pose = Pose::Rest;
        self.play(&turns)
    }
    /// It is the one that is chosen, or not any more.
    pub fn choose(&mut self, on: bool, moves: bool) -> Result<()> {
        let to = if on { Pose::Held } else { Pose::Rest };
        if to == self.pose {
            return Ok(());
        }
        self.pose = to;
        if !moves {
            return self.flip.stand(to.still());
        }
        if on {
            let points: Vec<f32> = (0..=16).map(|i| i as f32 / 16.0).map(|u| self.to.y - self.to.size * 0.32 * 4.0 * u * (1.0 - u)).collect();
            run(&self.visual, h!("Offset.Y"), &points, Duration::from_millis(300), Duration::ZERO)?;
            return self.play(&self.cast.chosen());
        }
        self.play(&self.cast.heal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_jump_begins_and_ends_where_it_should_and_goes_up_in_between() {
        let (a, b) = (Stand { x: 10.0, y: 500.0, size: 22.0 }, Stand { x: 400.0, y: 480.0, size: 150.0 });
        assert_eq!((way(a, b, 90.0, 0.0), way(a, b, 90.0, 1.0)), (a, b));
        let high = (0..=20).map(|i| way(a, b, 90.0, i as f32 / 20.0).y).fold(f32::MAX, f32::min);
        assert!((390.0..430.0).contains(&high), "{high}");
        // It gets there faster than it has left.
        assert!(b.y - way(a, b, 90.0, 0.95).y < 0.0 || way(a, b, 90.0, 0.95).y < b.y);
    }
    #[test]
    fn a_large_one_is_not_too_coarse() {
        for size in [47.0, 66.0, 99.0, 150.0, 240.0, 300.0, 450.0, 600.0] {
            let (n, k) = Actor::fit(size);
            let full = (n * k as i32) as f32;
            assert!(full <= size + 0.5 && full > size * 0.8, "{size}: {n} by {k}");
        }
    }
}
