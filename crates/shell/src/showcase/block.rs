// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The dot in the number of a version is a block of butter. It falls into its place when the notes open, hops over to the question about
//! the welcome, and rests in the corner of the last page with a slice cut off. It never passes over anything there is to read: from the
//! number it leaves at the top of the panel, and it comes and goes at the foot.
use super::*;
use crate::overlay::actor::{Actor, Pose, Stand};
use smooth_compose::table::run;
use smooth_compose::Painter;
use smooth_core::release::Version;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seat {
    /// It is the dot.
    Dot,
    /// Beside the question.
    Asks,
    /// On the last page.
    End,
}
/// Where the number is, and where the block belongs just now. In units of the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Perch {
    pub seat: Seat,
    pub version: Version,
    /// The room of the number, and how large it is written.
    pub number: Rect,
    pub size: f32,
    /// Where it stands when it is not the dot.
    pub there: Stand,
    /// How high the panel is.
    pub high: f32,
}
/// The room of the dot, how large the block is in there, and how far below the middle of the line it stands. Parts of the size of the number.
const SLOT: f32 = 0.42;
const BLOCK: f32 = 0.30;
const FOOT: f32 = 0.36;
const FIRST: Duration = Duration::from_millis(260);
const FALLS: Duration = Duration::from_millis(440);
const HOP: Duration = Duration::from_millis(620);
/// Out at the top, in at the foot, out there.
const AWAY: Duration = Duration::from_millis(300);
const RISES: Duration = Duration::from_millis(460);
const SINKS: Duration = Duration::from_millis(300);
const SLICES: Duration = Duration::from_millis(420);
/// How high it jumps when it comes in at the foot.
const LEAP: f32 = 30.0;

impl Perch {
    /// What stands before the dot and after it.
    pub fn halves(&self) -> (String, String) {
        let s = self.version.short();
        s.split_once('.').map_or((s.clone(), String::new()), |(a, b)| (a.into(), b.into()))
    }
    /// Where the dot begins and where it ends.
    pub fn slot(&self, sh: &Shared) -> (f32, f32) {
        let x = self.number.x + sh.measure(&self.halves().0, self.size, 600, None).0;
        (x, x + self.size * SLOT)
    }
    pub fn dot(&self, sh: &Shared) -> Stand {
        let (a, b) = self.slot(sh);
        Stand { x: (a + b) / 2.0, y: self.number.cy() + self.size * FOOT, size: self.size * BLOCK }
    }
    pub fn stand(&self, sh: &Shared) -> Stand {
        if self.seat == Seat::Dot {
            self.dot(sh)
        } else {
            self.there
        }
    }
    /// So high it hops over to the question that it stays below the edge of the panel.
    pub fn hop(&self, sh: &Shared) -> f32 {
        let (a, b) = (self.dot(sh), self.there);
        // The size grows with it, and all of it has to be seen.
        let top = |high: f32| (1..20).map(|i| crate::overlay::actor::way(a, b, high, i as f32 / 20.0)).map(|s| s.y - s.size * 1.1).fold(f32::MAX, f32::min);
        (0..60).rev().map(|i| i as f32 * 5.0).find(|h| top(*h) >= 6.0).unwrap_or(0.0)
    }
    /// All the places it passes from this one to another, if it goes straight there. It stands on a corner: what is beside that is empty.
    #[cfg(test)]
    pub fn path(&self, sh: &Shared, to: Stand, high: f32) -> Vec<Rect> {
        let a = self.stand(sh);
        (0..=60)
            .map(|i| crate::overlay::actor::way(a, to, high, i as f32 / 60.0))
            .flat_map(|s| [rect(s.x - s.size * 0.5, s.y - s.size, s.size, s.size * 0.8), rect(s.x - s.size * 0.25, s.y - s.size, s.size * 0.5, s.size)])
            .collect()
    }
    /// For a picture.
    pub fn draw(&self, p: &Painter, text: smooth_core::color::Color, dark: bool) {
        let sh = p.shared();
        let (x0, x1) = self.slot(sh);
        let (a, b) = self.halves();
        let style = Ui::style(self.size, 600, text, Align::Left);
        let at = |x: f32| rect(x, self.number.y, self.number.right() - x, self.number.h);
        p.text(&a, at(self.number.x), style);
        p.text(&b, at(x1), style);
        if self.seat != Seat::Dot {
            p.text(".", at(x0 + self.off(sh)), style);
        }
        let s = self.stand(sh);
        let (n, k) = crate::logo::block(s.size * p.scale);
        let w = (n * k as i32) as f32 / p.scale;
        let pose = if self.seat == Seat::End { Pose::Held } else { Pose::Rest };
        crate::logo::one(p, dark, &smooth_core::butter::actor::Cast::small(n).frames[pose.still()], k, rect(s.x - w / 2.0, s.y - w, w, w));
    }
    /// A dot that is written stands in the middle of its room.
    fn off(&self, sh: &Shared) -> f32 {
        (self.size * SLOT - sh.measure(".", self.size, 600, None).0) / 2.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// It is somewhere out of sight, and jumps from there. How high, how long, and whether one sees it land.
    Jump(Stand, Stand, f32, Duration),
    /// The figures beside it give way.
    Lands,
    Slice,
}
struct On {
    perch: Perch,
    actor: Actor,
    figures: [Layer; 2],
    dot: Layer,
    due: Vec<(Instant, Step)>,
    /// What the figures are painted with.
    look: (f32, smooth_core::color::Color, Version),
    k: f32,
    root: ContainerVisual,
    base: [f32; 2],
}
#[derive(Default)]
pub struct Block {
    on: Option<Box<On>>,
}
impl Block {
    #[cfg(test)]
    pub fn seat(&self) -> Option<Seat> {
        self.on.as_ref().filter(|o| o.due.is_empty() && !o.actor.flies(Instant::now())).map(|o| o.perch.seat)
    }
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, new: Option<Perch>, gone: &mut Gone) -> Result<()> {
        let Some(perch) = new else {
            if let Some(o) = self.on.take() {
                gone.push((host.clone(), o.root.cast()?, cx.now));
            }
            return Ok(());
        };
        let still = cx.motion.follow().is_none();
        match &mut self.on {
            Some(o) => {
                let was = std::mem::replace(&mut o.perch, perch);
                o.write(cx, was)?;
                if was.seat != perch.seat {
                    o.moves(cx, still)
                } else if was != perch && o.due.is_empty() {
                    o.actor.stand(o.px(perch.stand(&cx.gfx.shared)), None)
                } else {
                    Ok(())
                }
            }
            none => {
                let root = cx.gfx.compositor.CreateContainerVisual()?;
                host.Children()?.InsertAtTop(&root)?;
                let ground = theme::over(cx.st.pal.card, cx.st.pal.solid);
                let to = perch.stand(&cx.gfx.shared);
                let actor = Actor::new(cx.gfx, "butter", ground, Stand { x: to.x * cx.scale, y: to.y * cx.scale, size: to.size * cx.scale }, Pose::Rest)?;
                let (figures, dot) = ([cx.gfx.layer()?, cx.gfx.layer()?], cx.gfx.layer()?);
                for l in figures.iter().chain([&dot]) {
                    root.Children()?.InsertAtTop(&l.visual)?;
                }
                root.Children()?.InsertAtTop(&actor.visual)?;
                let o = none.insert(Box::new(On { perch, actor, figures, dot, due: vec![], look: (0.0, cx.st.pal.text, Version::default()), k: cx.scale, root, base: [0.0; 2] }));
                o.write(cx, perch)?;
                fade(&o.dot.visual, None, (perch.seat != Seat::Dot) as u8 as f32, Duration::ZERO, Duration::ZERO)?;
                if still || perch.seat != Seat::Dot {
                    o.actor.pose = if perch.seat == Seat::End { Pose::Held } else { Pose::Rest };
                    return o.actor.stand(o.px(to), None);
                }
                // It falls into the number from above the panel.
                let from = Stand { y: -to.size, ..to };
                o.actor.stand(o.px(from), None)?;
                o.due = vec![(cx.now + FIRST, Step::Jump(from, to, 0.0, FALLS)), (cx.now + FIRST + FALLS, Step::Lands)];
                Ok(())
            }
        }
    }
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let o = self.on.as_mut()?;
        while let Some((_, s)) = o.due.first().copied().filter(|d| now >= d.0) {
            o.due.remove(0);
            let _ = o.step(s);
        }
        o.due.first().map(|d| d.0)
    }
}
impl On {
    fn px(&self, s: Stand) -> Stand {
        Stand { x: s.x * self.k, y: s.y * self.k, size: s.size * self.k }
    }
    fn step(&mut self, s: Step) -> Result<()> {
        match s {
            Step::Jump(from, to, high, time) => {
                self.actor.stand(self.px(from), None)?;
                self.actor.fly(self.px(to), high * self.k, time, true, None)
            }
            Step::Lands => {
                // They swing back at once, as anything soft does.
                const BY: f32 = 2.8;
                let points = |x: f32, by: f32| -> Vec<f32> { (0..=30).map(|i| i as f32 / 30.0).map(|u| x + by * (-4.2 * u).exp() * (u * 11.0).sin() * 1.35).collect() };
                for (i, l) in self.figures.iter().enumerate() {
                    run(&l.visual, h!("Offset.X"), &points(self.base[i], if i == 0 { -BY } else { BY } * self.k), Duration::from_millis(480), Duration::ZERO)?;
                }
                Ok(())
            }
            Step::Slice => self.actor.choose(true, true),
        }
    }
    /// The figures, if they are others or elsewhere.
    fn write(&mut self, cx: &Cx, was: Perch) -> Result<()> {
        let (p, sh, k) = (self.perch, &cx.gfx.shared, cx.scale);
        let look = (p.size * k, cx.st.pal.text, p.version);
        self.k = k;
        let there = [&self.figures[0], &self.figures[1], &self.dot].iter().all(|l| !l.stale());
        if look == self.look && was.number == p.number && there {
            return Ok(());
        }
        self.look = look;
        let (x0, x1) = p.slot(sh);
        let (a, b) = p.halves();
        let style = Ui::style(p.size, 600, cx.st.pal.text, Align::Left);
        for (i, (l, s, x)) in [(&self.figures[0], a.as_str(), p.number.x), (&self.figures[1], b.as_str(), x1), (&self.dot, ".", x0 + p.off(sh))].into_iter().enumerate() {
            let w = sh.measure(s, p.size, 600, None).0.ceil() + 4.0;
            l.paint(w, p.number.h, k, |q| q.text(s, q.area(), style))?;
            l.visual.SetOffset(Vector3 { X: (x * k).round(), Y: (p.number.y * k).round(), Z: 0.0 })?;
            if let Some(b) = self.base.get_mut(i) {
                *b = (x * k).round();
            }
        }
        Ok(())
    }
    /// It belongs somewhere else now.
    fn moves(&mut self, cx: &Cx, still: bool) -> Result<()> {
        let (p, sh, now) = (self.perch, &cx.gfx.shared, cx.now);
        let to = p.stand(sh);
        let away = p.seat != Seat::Dot;
        fade(&self.dot.visual, None, away as u8 as f32, if still { Duration::ZERO } else { Duration::from_millis(160) }, if away || still { Duration::ZERO } else { SINKS + FALLS })?;
        self.due.clear();
        self.actor.pose = if still && p.seat == Seat::End { Pose::Held } else { Pose::Rest };
        if still {
            return self.actor.stand(self.px(to), None);
        }
        let (at, dot) = (self.actor.now(now), p.dot(sh));
        let at = Stand { x: at.x / self.k, y: at.y / self.k, size: at.size / self.k };
        let home = (at.x - dot.x).abs() < 60.0;
        let hidden = at.y <= 0.0 || at.y - at.size >= p.high;
        // Below the panel, under where it stands or will stand.
        let under = |s: Stand| Stand { y: p.high + s.size * 1.2, ..s };
        let mut due = |list: &[(Duration, Step)]| self.due = list.iter().map(|(d, s)| (now + *d, *s)).collect();
        let full = LEAP + (p.high - to.y) * 0.5;
        match p.seat {
            Seat::Dot if home => {
                due(&[(HOP / 2, Step::Lands)]);
                self.actor.fly(self.px(to), 14.0 * self.k, HOP / 2, true, None)
            }
            Seat::Dot => {
                let above = Stand { y: -to.size, ..to };
                let wait = if hidden { Duration::ZERO } else { SINKS };
                due(&[(wait, Step::Jump(above, to, 0.0, FALLS)), (wait + FALLS, Step::Lands)]);
                if hidden {
                    return Ok(());
                }
                self.actor.fly(self.px(under(at)), 18.0 * self.k, SINKS, false, None)
            }
            Seat::Asks if home => self.actor.fly(self.px(to), p.hop(sh) * self.k, HOP, true, None),
            Seat::Asks if hidden => {
                due(&[(Duration::ZERO, Step::Jump(under(to), to, full, RISES))]);
                Ok(())
            }
            Seat::Asks => self.actor.fly(self.px(to), 18.0 * self.k, RISES, true, None),
            Seat::End if home || hidden => {
                let wait = if hidden { Duration::ZERO } else { AWAY };
                due(&[(wait, Step::Jump(under(to), to, full, RISES)), (wait + RISES + SLICES, Step::Slice)]);
                if hidden {
                    return Ok(());
                }
                self.actor.fly(self.px(Stand { y: -4.0, ..at }), 0.0, AWAY, false, None)
            }
            // On the spot, and smaller.
            Seat::End => {
                due(&[(RISES + SLICES, Step::Slice)]);
                self.actor.fly(self.px(to), 22.0 * self.k, RISES, true, None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;

    #[test]
    fn the_dot_has_its_place_between_the_figures() {
        let sh = Gfx::fonts().unwrap();
        for (size, v) in [(48.0, Version(0, 2, 0)), (60.0, Version(0, 2, 1))] {
            let p = Perch { seat: Seat::Dot, version: v, number: rect(26.0, 20.0, 204.0, 65.0), size, there: Stand::default(), high: 452.0 };
            let ((a, b), d) = (p.slot(&sh), p.dot(&sh));
            assert!(d.x - d.size / 2.0 > a && d.x + d.size / 2.0 < b, "{d:?} in {a}..{b}");
            assert_eq!(p.halves().1, if v.2 == 0 { "2" } else { "2.1" });
        }
    }
}
