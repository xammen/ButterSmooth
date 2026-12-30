// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How a page changes: what stays on it glides to its new place, what goes fades quickly, and what is new appears. A
//! view only names its parts (`Ui::part`, `Ui::plate`); which of them do what is worked out in `core/flow.rs`, and
//! here the compositor gets to do it. It runs on pieces of the pictures before and after, which exist only for that
//! long. Everything that moves is known at any moment, so another change goes on from there.
//! All places are pixels of the page or of the scrolled part.
use crate::surface::{px, Cx};
use crate::ui::{self, Out};
use smooth_compose::glass::{fade_along, steer, LATE};
use smooth_compose::pieces::{assemble, within, Picture, Plate, Veil};
use smooth_compose::Layer;
use smooth_core::flow::{plan, How, Item, Now, Part, Plan, Rules, Strip};
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Fade, Manner, Spring, GENTLE, SOFT};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// How much is kept free above the next heading while something opens above it.
const EDGE: f32 = 4.0;
/// What is found while somebody types can be read at once; the rest of its light follows.
const BRISK: f32 = 0.35;

/// What a page turns into, and how.
pub struct Turn {
    pub parts: Vec<Part>,
    /// What is turned by itself on this page.
    pub strips: Vec<Strip>,
    pub plates: Vec<ui::Plate>,
    /// It is another page, not news on the same.
    pub swap: bool,
    pub brisk: bool,
    /// The first letter, or the last one taken back: what was there goes in a moment, under what comes.
    pub edge: bool,
    pub settled: bool,
    /// Where the new page lies, seen from the old one: 1 is to the right and below.
    pub dir: (i32, i32),
    /// Some of what was there is there now, or it is the same page.
    pub kin: bool,
    /// Something else goes from where it comes.
    pub waits: bool,
    /// Nobody has seen the page yet.
    pub first: bool,
    pub on: Option<Spring>,
    pub manner: Manner,
    /// How far the whole list still has to go, to the right and downwards, and how fast it gets nearer. If nothing on it
    /// stays, only its edge moves: the old one stands still until it is gone, and the new one is where it belongs.
    pub drift: [(f32, f32); 2],
    /// What can be seen of it.
    pub view: Rect,
    /// What of it is painted.
    pub drawn: Rect,
    pub far: f32,
}
impl Turn {
    pub fn new(cx: &Cx, out: &mut Out, manner: Manner, on: Option<Spring>, view: Rect, far: f32) -> Turn {
        let k = cx.scale;
        let mut parts = std::mem::take(&mut out.parts);
        parts.iter_mut().for_each(|p| p.r = whole(p.r, k));
        let mut plates = out.plates.clone();
        plates.iter_mut().for_each(|p| (p.r, p.radius, p.home) = (px(p.r, k), p.radius * k, p.home.map(|h| px(h, k))));
        let strips = out.strips.iter().map(|s| Strip { step: (s.step.0 * k, s.step.1 * k), ..*s }).collect();
        Turn {
            parts,
            strips,
            plates,
            swap: false,
            kin: true,
            waits: false,
            brisk: out.brisk,
            edge: false,
            settled: out.settled,
            dir: (0, 0),
            first: false,
            on,
            manner,
            drift: [(0.0, 0.0); 2],
            view,
            drawn: view,
            far,
        }
    }
    /// It is as quick as somebody types if they did before or do now, but not on the way to another place.
    pub fn typing(&mut self, before: bool) {
        let now = self.brisk;
        self.brisk = (now || before) && self.dir == (0, 0) && !self.settled;
        self.edge = self.brisk && now != before;
    }
    /// How what goes loses its light: from where, and in what time.
    pub fn leaving(&self) -> (f32, Duration) {
        match (self.brisk, self.edge) {
            (false, _) => (1.0, self.manner.leave),
            (_, true) => (0.5, self.manner.leave.mul_f32(0.6)),
            _ => (0.0, Duration::ZERO),
        }
    }
    fn rules(&self) -> Rules {
        Rules { swap: self.swap, brisk: self.brisk, view: self.view, drawn: self.drawn, far: self.far }
    }
}

/// What a change means for painting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// All is where it was: paint over it.
    Nothing,
    /// The same, and what is on its way stays so.
    Going,
    /// The pictures of before are still wanted: paint on new ones.
    Both,
}

/// One or several parts of the page on their way.
struct Shown {
    host: ContainerVisual,
    part: usize,
    at: [Animated; 2],
    light: Fade,
}
struct Stage {
    items: Vec<Shown>,
    by: Vec<usize>,
    ends: Instant,
    /// What was painted, and is shown in pieces for now.
    whole: Vec<Visual>,
}

struct Ghost {
    /// The part it stands for on its way out of sight, where that is not painted. 0 if it just goes.
    key: u64,
    host: ContainerVisual,
    at: [Animated; 2],
    until: Instant,
}

pub struct Flow {
    /// Below what is painted.
    under: ContainerVisual,
    /// Above it.
    pub over: ContainerVisual,
    going: ContainerVisual,
    coming: ContainerVisual,
    veil: Option<Veil>,
    parts: Vec<Part>,
    strips: Vec<Strip>,
    plates: Vec<(ui::Plate, Plate)>,
    stage: Option<Stage>,
    /// Names of new parts and plates that show no further than the plate they lie on, as long as that grows.
    held: HashSet<u64>,
    /// Plates that came with the last change.
    fresh: HashSet<u64>,
    /// While somebody types nothing moves by itself, but all of it stays with a glass that gets another size: how far it
    /// still has to go, and how the glass goes.
    ride: Option<([Animated; 2], Spring)>,
    /// How far the page had to go when it last changed; see `Turn`.
    pub drift: [(f32, f32); 2],
    /// Pieces of old pictures and plates that fade, and until when.
    ghosts: Vec<Ghost>,
    fading: Vec<(ui::Plate, Plate, Instant)>,
    /// Whatever else is on its way out, and what it lies in.
    leaving: Vec<(Visual, ContainerVisual, Instant, Option<Veil>)>,
    /// Pieces that are not shown any more, but still there.
    husks: Vec<Box<dyn std::any::Any>>,
}
/// To let go of all pieces of a page takes longer than one picture of the screen is there, so it is this many at a time.
const HUSKS: usize = 6;

/// All pixels it touches. What is painted between two of them would otherwise be cut from it and stay behind.
pub fn whole(r: Rect, k: f32) -> Rect {
    // Not one more for what is off by the rounding of a number.
    let (down, up) = (|x: f32| (x * k + 0.01).floor(), |x: f32| (x * k - 0.01).ceil());
    let (x, y) = (down(r.x), down(r.y));
    rect(x, y, (up(r.right()) - x).max(0.0), (up(r.bottom()) - y).max(0.0))
}
/// Something new gets its place. Each number that moves by itself is dear, and most stay as they are.
fn set_out(v: &ContainerVisual, now: Now, to: (f32, f32), on: Option<Spring>, at: Instant) -> Result<[Animated; 2]> {
    let way = [Animated::launch(at, now.at.0, now.speed.0, to.0, on), Animated::launch(at, now.at.1, now.speed.1, to.1, on)];
    v.SetOffset(Vector3 { X: to.0, Y: to.1, Z: 0.0 })?;
    for (name, a) in [h!("Offset.X"), h!("Offset.Y")].into_iter().zip(&way).filter(|w| !w.1.settled(at)) {
        steer(v, name, a, at)?;
    }
    Ok(way)
}
/// The light of something new.
fn shine(v: &impl Interface, f: &Fade) -> Result<()> {
    if f.from == f.to {
        return if f.to == 1.0 { Ok(()) } else { v.cast::<Visual>()?.SetOpacity(f.to) };
    }
    fade_along(v, Some(f.from), f.to, f.time, f.delay, f.curve)
}
/// What fades while the room it had closes: where it was, its size if it has none of its own, and the plate it lay on. Whether it
/// goes up or down, or that plate does.
type Closing = (Visual, Rect, Option<(f32, f32)>, Option<SpriteVisual>, bool);

/// It looks different and is far away: it goes out here and on there.
fn leaps(t: &Turn, i: &Item) -> bool {
    let (Some(w), r) = (i.was, t.parts[i.part].r) else { return false };
    !t.brisk && matches!(i.how, How::Turn | How::Melt) && (w.at.0 - r.x).hypot(w.at.1 - r.y) > t.manner.reach * r.h
}
fn take_out(host: &ContainerVisual, v: &impl Interface) {
    let _ = v.cast::<Visual>().and_then(|v| host.Children()?.Remove(&v));
}

impl Flow {
    /// `host` gets what lies below and above the painted page, which has to go in between.
    pub fn new(cx: &Cx, host: &ContainerVisual, veil: Option<Veil>) -> Result<Flow> {
        let c = &cx.gfx.compositor;
        let make = || c.CreateContainerVisual();
        let (under, over, going, coming) = (make()?, make()?, make()?, make()?);
        host.Children()?.InsertAtBottom(&under)?;
        host.Children()?.InsertAtTop(&over)?;
        over.Children()?.InsertAtTop(&going)?;
        over.Children()?.InsertAtTop(&coming)?;
        Ok(Flow {
            under,
            over,
            going,
            coming,
            veil,
            parts: vec![],
            strips: vec![],
            plates: vec![],
            stage: None,
            held: HashSet::new(),
            fresh: HashSet::new(),
            ride: None,
            drift: Default::default(),
            ghosts: vec![],
            fading: vec![],
            leaving: vec![],
            husks: vec![],
        })
    }
    pub fn veil(&self) -> Option<&Veil> {
        self.veil.as_ref()
    }
    /// Let go of something that lies on the page.
    pub fn dismiss(&mut self, v: Visual, host: &ContainerVisual, time: Duration) -> Result<()> {
        fade_along(&v, None, 0.0, time, Duration::ZERO, SOFT)?;
        self.leaving.push((v, host.clone(), Instant::now() + time + LATE, None));
        Ok(())
    }
    /// The same for something with a veil of its own. Without it nothing under it could be seen any more, so it is kept as long.
    pub fn dismiss_with(&mut self, v: Visual, host: &ContainerVisual, time: Duration, veil: Veil) -> Result<()> {
        self.dismiss(v, host, time)?;
        self.leaving.last_mut().unwrap().3 = Some(veil);
        Ok(())
    }
    /// Where the painted page belongs: right above this.
    pub fn below(&self) -> &ContainerVisual {
        &self.under
    }

    /// Where every part is. `by`: how much further on that is, counted from the page to come.
    fn now(&self, at: Instant, by: (f32, f32)) -> Vec<Now> {
        let rest = |p: &Part| Now { at: (p.r.x + by.0, p.r.y + by.1), speed: (0.0, 0.0), light: 1.0 };
        let Some(s) = &self.stage else { return self.parts.iter().map(rest).collect() };
        self.parts
            .iter()
            .zip(&s.by)
            .map(|(p, i)| {
                if let Some(g) = self.ghosts.iter().find(|g| g.key == p.key && g.key != 0) {
                    let [(x, vx), (y, vy)] = g.at.map(|a| a.at(at));
                    return Now { at: (x + by.0, y + by.1), speed: (vx, vy), light: 1.0 };
                }
                let (s, r) = (&s.items[*i], rest(p));
                let of = self.parts[s.part].r;
                let [(x, vx), (y, vy)] = s.at.map(|a| a.at(at));
                Now { at: (r.at.0 + x - of.x, r.at.1 + y - of.y), speed: (vx, vy), light: s.light.at(at) }
            })
            .collect()
    }
    fn plan(&self, t: &Turn, by: (f32, f32), at: Instant) -> Plan {
        plan(&self.parts, &self.now(at, by), &t.parts, t.rules())
    }
    /// The glass gets another size, and with that all places are `by` further on.
    pub fn board(&mut self, by: (f32, f32), on: Option<Spring>, at: Instant) {
        if by == (0.0, 0.0) {
            return;
        }
        let now = self.riding(at).map_or([(0.0, 0.0); 2], |r| r.0.map(|a| a.at(at)));
        self.ride = on.map(|on| {
            let to = |(x, speed): (f32, f32), by: f32| Animated::launch(at, x + by, speed, 0.0, Some(on));
            ([to(now[0], by.0), to(now[1], by.1)], on)
        });
    }
    /// How all of it goes along with the glass, if that is on its way.
    pub fn riding(&self, at: Instant) -> Option<([Animated; 2], Spring)> {
        self.ride.filter(|r| {
            r.0.iter().any(|a| {
                let (x, speed) = a.at(at);
                x.abs() > 0.05 || speed.abs() > 1.0
            })
        })
    }
    /// How what stays gets to its place.
    fn way(&self, t: &Turn, at: Instant) -> Option<Spring> {
        if t.brisk {
            self.riding(at).map(|r| r.1)
        } else {
            t.on
        }
    }

    /// Whether the light behind what is chosen is about to go elsewhere.
    pub fn glides(&self, t: &Turn) -> bool {
        t.plates.iter().any(|n| n.home.is_some() && self.plates.iter().any(|(o, _)| o.key == n.key && o.r != n.r))
    }
    /// Asked before painting.
    pub fn need(&self, t: &Turn, by: (f32, f32), at: Instant) -> Need {
        if t.first || t.on.is_none() {
            return Need::Nothing;
        }
        let p = self.plan(t, by, at);
        if p.still(&t.parts) {
            return Need::Nothing;
        }
        let same = by == (0.0, 0.0) && self.stage.is_some() && self.parts.len() == t.parts.len() && self.parts.iter().zip(&t.parts).all(|(a, b)| (a.key, a.r) == (b.key, b.r));
        if same && p.gone.is_empty() && p.items.iter().all(|i| i.how == How::Same) {
            return Need::Going;
        }
        Need::Both
    }

    /// Show the new page. `old` and `new` are the pictures of both, `whole` is what shows the new ones at rest.
    #[allow(clippy::too_many_arguments)]
    pub fn turn(&mut self, cx: &Cx, mut t: Turn, need: Need, by: (f32, f32), at: Instant, old: &[Picture], new: &[Picture], whole: Vec<Visual>) -> Result<()> {
        let plan = (need == Need::Both).then(|| self.plan(&t, by, at));
        t.kin = !t.swap || t.parts.iter().skip(1).any(|p| self.parts.iter().any(|o| o.key == p.key));
        if t.first || t.kin {
            t.drift = Default::default();
        }
        self.drift = t.drift;
        let cover = plan.as_ref().map_or(vec![], |p| p.gone.iter().map(|g| self.cover(g.part)).collect());
        // The part itself takes over from the picture that stood for it.
        let going = &self.going;
        self.ghosts.retain(|g| {
            let back = g.key != 0 && plan.as_ref().is_some_and(|p| p.items.iter().any(|i| i.was.is_some() && t.parts[i.part].key == g.key));
            if back {
                take_out(going, &g.host);
            }
            !back
        });
        // Those on their way out go on doing so.
        if by != (0.0, 0.0) {
            for Ghost { at: way, host: v, .. } in &mut self.ghosts {
                for ((a, by), name) in way.iter_mut().zip([by.0, by.1]).zip([h!("Offset.X"), h!("Offset.Y")]) {
                    let (x, speed) = a.at(at);
                    *a = Animated::launch(at, x + by, speed, a.target() + by, t.on);
                    steer(v, name, a, at)?;
                }
            }
            for (look, p, _) in &mut self.fading {
                look.r = look.r.offset(by.0, by.1);
                p.go(look.r, by, t.on, at)?;
            }
        }
        let going = self.fading.len();
        self.plates(cx, &t, plan.as_ref(), by, at)?;
        match plan {
            Some(p) => self.stage(cx, &t, p, by, at, old, new, &cover, going, whole)?,
            None if need == Need::Nothing => self.rest()?,
            None => {}
        }
        (self.parts, self.strips) = (t.parts, t.strips);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn stage(&mut self, cx: &Cx, t: &Turn, plan: Plan, by: (f32, f32), at: Instant, old: &[Picture], new: &[Picture], cover: &[Option<SpriteVisual>], going: usize, whole: Vec<Visual>) -> Result<()> {
        let (m, k) = (t.manner, cx.scale);
        let on = self.way(t, at);
        let gap = if plan.gone.is_empty() && !t.waits || t.brisk { Duration::ZERO } else { m.gap };
        let late = |p: &Part, comes: bool| if on.is_some() && !t.brisk { ui::wait(p.late, comes) } else { Duration::ZERO };
        let from = self.coming_from(t, k, at);
        let was_at: Vec<(f32, f32)> = self.now(at, by).iter().map(|n| n.at).collect();
        let held: Vec<Option<usize>> = t.parts.iter().map(|p| self.ground(p.r, None)).collect();
        let shows = |cut: &[Rect], of: &[Picture]| cut.iter().any(|r| of.iter().any(|p| r.x < p.at.right() && r.right() > p.at.x && r.y < p.at.bottom() && r.bottom() > p.at.y));
        // What goes from a page that stays, and what it lay on.
        let mut closing: Vec<Closing> = vec![];
        for (look, p, _) in &self.fading[going..] {
            closing.push((p.visual.cast()?, look.r.offset(-by.0, -by.1), None, None, !p.stands(at)));
        }
        for (g, cover) in plan.gone.iter().zip(cover).filter(|(g, _)| (!t.brisk || t.edge) && shows(&g.cut, old)) {
            let r = self.parts[g.part].r;
            let v = assemble(cx.gfx, old, &g.cut, (r.x, r.y), self.veil.as_ref())?;
            let there = |key: u64| t.parts.iter().find(|p| p.key == key && key != 0).map(|p| (p.r.x, p.r.y));
            // It is only out of sight on the new page: it goes there with the others.
            let off = g.to.is_none().then(|| there(self.parts[g.part].key)).flatten().filter(|to| (to.0 - g.was.at.0).hypot(to.1 - g.was.at.1) <= t.far);
            let head = Some(self.parts[g.part].with).filter(|w| *w > 0);
            let calm = |w: usize| t.parts.iter().position(|p| p.key == self.parts[w].key).is_some_and(|n| leaps(t, &plan.items[plan.by[n]]));
            let to = match (g.to, off, head.and_then(|w| Some((there(self.parts[w].key)?, was_at[w])))) {
                (Some(n), ..) if leaps(t, &plan.items[plan.by[n]]) => g.was.at,
                (Some(n), ..) => (t.parts[n].r.x, t.parts[n].r.y),
                (_, Some(to), _) => to,
                // What closes goes with its heading.
                (_, _, Some((to, from))) if !head.is_some_and(calm) => (g.was.at.0 + to.0 - from.0, g.was.at.1 + to.1 - from.1),
                _ => {
                    let way = Strip::way(&self.strips, &t.strips, self.parts[g.part].strip);
                    (g.was.at.0 - t.drift[0].0 - way.0, g.was.at.1 - t.drift[1].0 - way.1)
                }
            };
            let way = set_out(&v, g.was, to, on, at)?;
            let time = match off {
                Some(_) => m.all,
                None if g.melts && to != g.was.at => m.melt,
                None => t.leaving().1,
            };
            // It stays until what comes in its place does.
            let wait = g.to.map_or(Duration::ZERO, |n| late(&t.parts[n], false)) + if g.stays { m.melt } else { Duration::ZERO };
            let light = Fade::new(at, g.was.light * t.leaving().0, 0.0, wait, time);
            shine(
                &v,
                &match off {
                    Some(_) => Fade::still(g.was.light),
                    None => light.soft(),
                },
            )?;
            if cover.is_some() {
                within(&v, Some((r.w, r.h)), cover.as_ref(), None)?;
            }
            let climbs = cover.is_some() || !way[1].settled(at);
            self.going.Children()?.InsertAtTop(&v)?;
            let key = off.map_or(0, |_| self.parts[g.part].key);
            if key == 0 && g.to.is_none() && head.is_none() {
                closing.push((v.cast()?, r, Some((r.w, r.h)), cover.clone(), climbs));
            }
            self.ghosts.push(Ghost { key, host: v, at: way, until: at + wait + time + LATE });
        }
        let mut items = vec![];
        let mut holding = vec![];
        if let Some(s) = self.stage.take() {
            self.clear(s.items)?;
        }
        for i in &plan.items {
            let r = t.parts[i.part].r;
            let (to, wait) = ((r.x, r.y), late(&t.parts[i.part], i.how == How::Come));
            let way = Strip::way(&self.strips, &t.strips, t.parts[i.part].strip);
            let from = if way != (0.0, 0.0) && !t.brisk && !t.first { (way, (0.0, 0.0)) } else { self.beside(t, &plan, t.parts[i.part].with, from, at) };
            // Who types looks for a name where the list has it, and not on its way there.
            let was = i.was.map(|w| if t.brisk { Now { at: (to.0 + from.0 .0, to.1 + from.0 .1), speed: from.1, ..w } } else { w });
            let (from, light) = match (i.how, was) {
                (How::Come, _) | (_, None) => {
                    let start = Now { at: (to.0 + from.0 .0, to.1 + from.0 .1), speed: from.1, light: 0.0 };
                    (start, if t.brisk { Fade::new(at, BRISK, 1.0, Duration::ZERO, m.enter.mul_f32(0.6)).soft() } else { Fade::new(at, 0.0, 1.0, gap + wait, m.enter).on(GENTLE) })
                }
                (_, Some(_)) if leaps(t, i) => (Now { at: to, speed: (0.0, 0.0), light: 0.0 }, Fade::new(at, 0.0, 1.0, gap, m.enter).on(GENTLE)),
                (How::Same, Some(w)) => (w, if w.light < 0.995 { Fade::new(at, w.light, 1.0, Duration::ZERO, m.enter) } else { Fade::still(1.0) }),
                (How::Melt, Some(w)) => (w, Fade::new(at, 0.0, 1.0, wait, m.melt).soft()),
                (How::Turn, Some(w)) => (w, Fade::new(at, 0.0, 1.0, gap + wait, m.enter).on(GENTLE)),
            };
            let v = if shows(&i.cut, new) { assemble(cx.gfx, new, &i.cut, to, self.veil.as_ref())? } else { cx.gfx.compositor.CreateContainerVisual()? };
            let way = set_out(&v, from, to, on, at)?;
            shine(&v, &light)?;
            let name = t.parts[i.part].key;
            if on.is_some() && i.part > 0 && (i.how == How::Come || leaps(t, i) || self.held.contains(&name)) {
                holding.push(i.part);
            }
            self.coming.Children()?.InsertAtTop(&v)?;
            items.push(Shown { host: v, part: i.part, at: way, light });
        }
        // What opens under a heading ends where the next one is.
        let next = |r: Rect, with: usize| {
            let below = |p: &Part| p.r.y >= r.bottom() - 1.0;
            // Something for which others make room, or else the heading after its own.
            let stays = |(i, p): (usize, &Part)| i > 0 && below(p) && plan.items[plan.by[i]].was.is_some() && p.r.x < r.right() && p.r.right() > r.x;
            let n = match t.parts.iter().enumerate().position(stays).filter(|_| !t.swap) {
                Some(n) => n,
                None if with > 0 => t.parts.iter().skip(with + 1).position(|p| p.with != with && below(p))? + with + 1,
                None => return None,
            };
            let s: &Shown = &items[plan.by[n]];
            (s.part > 0).then(|| (s.host.cast::<Visual>().ok(), t.parts[n].r.y - t.parts[s.part].r.y - EDGE * k, s.at[1].settled(at)))
        };
        // The room of what goes closes over it.
        for (v, r, size, cover, climbs) in closing.iter().filter(|_| !t.swap && on.is_some()) {
            let after = self.parts.iter().filter(|p| p.r.y >= r.bottom() - 1.0 && p.r.x < r.right() && p.r.right() > r.x);
            let Some(n) = after.filter_map(|p| t.parts.iter().position(|n| n.key == p.key)).next() else { continue };
            let s: &Shown = &items[plan.by[n]];
            if s.part > 0 && (*climbs || !s.at[1].settled(at)) {
                within(v, *size, cover.as_ref(), Some((&s.host.cast()?, t.parts[n].r.y - t.parts[s.part].r.y - EDGE * k)))?;
            }
        }
        for p in &holding {
            let (r, with) = (t.parts[*p].r, t.parts[*p].with);
            let end = next(r, with);
            let (s, on) = (&items[plan.by[*p]], held[*p].map(|p| &self.plates[p].1));
            // As long as none of them goes up or down there is nothing to cut off.
            if s.at[1].settled(at) && on.is_none_or(|p| p.stands(at)) && end.as_ref().is_none_or(|e| e.2) {
                continue;
            }
            within(&s.host, Some((r.w, r.h)), on.map(|p| &p.visual), end.as_ref().and_then(|e| Some((e.0.as_ref()?, e.1))))?;
        }
        for i in 0..self.plates.len() {
            let (look, p) = &self.plates[i];
            if on.is_some() && (self.fresh.contains(&look.key) || self.held.contains(&look.key)) {
                let end = next(look.r, look.with);
                within(&p.visual, None, self.ground(look.r, Some(i)).map(|g| &self.plates[g].1.visual), end.as_ref().and_then(|e| Some((e.0.as_ref()?, e.1))))?;
            }
        }
        self.held = holding.iter().map(|p| t.parts[*p].key).chain(self.plates.iter().map(|p| p.0.key).filter(|k| self.fresh.contains(k) || self.held.contains(k))).collect();
        whole.iter().try_for_each(|v| v.SetIsVisible(false))?;
        let last = plan.items.iter().filter(|i| i.how != How::Same).map(|i| late(&t.parts[i.part], i.how == How::Come)).max().unwrap_or_default();
        self.stage = Some(Stage { items, by: plan.by, ends: at + m.all + last, whole });
        Ok(())
    }
    /// Where what is new comes from, seen from where it goes.
    fn coming_from(&self, t: &Turn, k: f32, at: Instant) -> (f32, f32) {
        let (x, y) = match t.dir {
            _ if t.first => return (0.0, 0.0),
            _ if t.brisk => return self.riding(at).map_or((0.0, 0.0), |r| (r.0[0].value(at), r.0[1].value(at))),
            (x, y) => (x as f32 * t.manner.come * k, y as f32 * t.manner.come * k),
        };
        (x + t.drift[0].0, y + t.drift[1].0)
    }

    /// Where something new comes from, and how fast it is there: from the same side as its heading `with` if that is on
    /// its way too, or else from `start`.
    fn beside(&self, t: &Turn, plan: &Plan, with: usize, start: (f32, f32), at: Instant) -> ((f32, f32), (f32, f32)) {
        let head = &plan.items[plan.by[with]];
        match head.was.filter(|_| with > 0 && !t.brisk && !leaps(t, head)) {
            Some(w) => {
                let r = t.parts[head.part].r;
                ((w.at.0 - r.x, w.at.1 - r.y), w.speed)
            }
            None if t.brisk => (start, self.riding(at).map_or((0.0, 0.0), |r| (r.0[0].at(at).1, r.0[1].at(at).1))),
            None => (start, (t.drift[0].1, t.drift[1].1)),
        }
    }
    /// The plate that `r` lies on in the end, if it was there before.
    fn ground(&self, r: Rect, own: Option<usize>) -> Option<usize> {
        let on = |p: Rect| p.x <= r.x + 1.0 && p.right() >= r.right() - 1.0 && p.y <= r.y + 1.0 && p.bottom() >= r.bottom() - 1.0;
        let last = own.unwrap_or(self.plates.len());
        self.plates[..last].iter().rposition(|p| !self.fresh.contains(&p.0.key) && on(p.0.r))
    }

    /// The plate that an old part still grows with.
    fn cover(&self, part: usize) -> Option<SpriteVisual> {
        let s = self.stage.as_ref()?;
        let p = &self.parts[s.items[s.by[part]].part];
        self.held.contains(&p.key).then(|| self.ground(p.r, None))?.map(|i| self.plates[i].1.visual.clone())
    }

    fn plates(&mut self, cx: &Cx, t: &Turn, plan: Option<&Plan>, by: (f32, f32), at: Instant) -> Result<()> {
        let (m, k) = (t.manner, cx.scale);
        let on = t.on.filter(|_| !t.first);
        let way = self.way(t, at).filter(|_| !t.first);
        let mut old: Vec<Option<(ui::Plate, Plate)>> = std::mem::take(&mut self.plates).into_iter().map(Some).collect();
        let near = |o: &(ui::Plate, Plate), n: &ui::Plate, far: f32| {
            let r = o.1.at(at);
            (r.x + by.0 - n.r.x).abs().max((r.y + by.1 - n.r.y).abs()) <= far
        };
        // The light behind what is chosen glides to a neighbour, counted in what both lie in.
        let close = |o: &ui::Plate, n: &ui::Plate| {
            let (a, b) = match (o.home, n.home) {
                (Some(a), Some(b)) => (a, b),
                _ if o.color == n.color || t.brisk => return true,
                _ => Default::default(),
            };
            let (x, y) = ((o.r.x - a.x) - (n.r.x - b.x), (o.r.y - a.y) - (n.r.y - b.y));
            x.abs() <= m.reach * n.r.w && y.abs() <= m.reach * n.r.h
        };
        let mut from: Vec<Option<usize>> = t.plates.iter().map(|n| old.iter().position(|o| o.as_ref().is_some_and(|o| o.0.key == n.key && (n.roams || near(o, n, t.far) && close(&o.0, n))))).collect();
        // What is left are boxes like any other: from top to bottom one becomes the next. Between pages that have nothing in
        // common only those that are in the same place anyway.
        let still = |o: &ui::Plate, n: &ui::Plate| t.kin || o.r == n.r;
        let mut free: Vec<usize> = (0..old.len()).filter(|i| old[*i].as_ref().is_some_and(|o| o.0.loose) && !from.contains(&Some(*i))).collect();
        for (n, f) in t.plates.iter().zip(&mut from).filter(|(n, f)| n.loose && f.is_none()) {
            let i = free.iter().position(|i| {
                old[*i].as_ref().is_some_and(|o| (o.0.radius - n.radius).abs() < 0.1 && o.0.color == n.color && still(&o.0, n) && (o.0.r.x - n.r.x).abs() < 40.0 * k && near(o, n, 200.0 * k))
            });
            *f = i.map(|i| free.remove(i));
        }
        let lit: Vec<u64> = old.iter().flatten().filter(|o| o.0.home.is_some()).map(|o| o.0.key).collect();
        let leaves = t.waits || plan.is_some_and(|p| !p.gone.is_empty());
        self.fresh.clear();
        let gap = if leaves && !t.brisk { m.gap } else { Duration::ZERO };
        let late = |ms: u16, comes: bool| if on.is_some() && !t.brisk { ui::wait(ms, comes) } else { Duration::ZERO };
        let start = self.coming_from(t, k, at);
        let kids = self.under.Children()?;
        let (mut below, mut last): (Option<Visual>, Option<usize>) = (None, None);
        for (n, f) in t.plates.iter().zip(from) {
            let p = match f.and_then(|i| old[i].take()) {
                Some((was, mut p)) => {
                    p.corners(cx.gfx, n.r, n.radius)?;
                    if was.color != n.color {
                        p.color_after(n.color, if on.is_some() { m.melt } else { Duration::ZERO }, late(n.late, false))?;
                    }
                    if by != (0.0, 0.0) || was.r != n.r || on.is_none() {
                        match n.pour {
                            // What is on its way goes on as it was.
                            Some(_) => {
                                p.go(Rect { w: was.r.w, ..n.r }, by, way, at)?;
                                if was.r.w != n.r.w {
                                    p.widen(n.r.w, cx.motion.pour(), at)?;
                                }
                            }
                            None => p.go(n.r, by, way, at)?,
                        }
                    }
                    if let Some(full) = n.pour.filter(|f| f.full.is_some() && was.pour.is_none_or(|w| w.full != f.full)) {
                        let (wait, time) = cx.motion.gleam();
                        p.gleam(full.gleam, wait, time)?;
                    }
                    // Only what has changed its rank is put elsewhere.
                    if last > f {
                        kids.Remove(&p.visual)?;
                        kids.InsertAbove(&p.visual, below.as_ref().unwrap())?;
                    }
                    last = last.max(f);
                    p
                }
                None => {
                    let mut p = Plate::new(cx.gfx, n.r, n.radius, n.color, self.veil.as_ref())?;
                    self.fresh.insert(n.key);
                    if let Some(full) = n.pour {
                        // It fills from the left, also on a page that is there at once.
                        if cx.motion.pour().is_some() {
                            p.widen(n.r.h, None, at)?;
                            p.widen(n.r.w, cx.motion.pour(), at)?;
                        }
                        if full.full.is_some() {
                            let (wait, time) = cx.motion.gleam();
                            p.gleam(full.gleam, wait, time)?;
                        }
                    }
                    if on.is_some() {
                        let start = plan.map_or(start, |p| self.beside(t, p, n.with, start, at).0);
                        // What is chosen changes over; nothing else waits there.
                        let light = Fade::new(at, 0.0, 1.0, if lit.contains(&n.key) { Duration::ZERO } else { gap } + late(n.late, true), m.enter).on(GENTLE);
                        shine(&p.visual, &if t.brisk { Fade::new(at, BRISK, 1.0, gap, m.enter.mul_f32(0.6)).soft() } else { light })?;
                        if start != (0.0, 0.0) {
                            p.go(n.r, start, way, at)?;
                        }
                    }
                    match &below {
                        Some(b) => kids.InsertAbove(&p.visual, b)?,
                        None => kids.InsertAtBottom(&p.visual)?,
                    }
                    p
                }
            };
            below = Some(p.visual.cast()?);
            self.plates.push((*n, p));
        }
        for (mut look, mut p) in old.into_iter().flatten() {
            if on.is_none() || t.brisk && !t.edge {
                kids.Remove(&p.visual)?;
                continue;
            }
            look.r = look.r.offset(by.0 - t.drift[0].0, by.1 - t.drift[1].0);
            p.go(look.r, by, on, at)?;
            let (light, time) = t.leaving();
            fade_along(&p.visual, t.edge.then_some(light), 0.0, time, Duration::ZERO, SOFT)?;
            self.fading.push((look, p, at + time + LATE));
        }
        Ok(())
    }

    /// How far the page is from where it comes to rest, and what leaves from where it goes.
    #[cfg(test)]
    pub fn astray(&self, at: Instant) -> f32 {
        let of = |w: &[Animated; 2]| (w[0].value(at) - w[0].target()).hypot(w[1].value(at) - w[1].target());
        let items = self.stage.iter().flat_map(|s| s.items.iter().map(|i| of(&i.at)));
        items.chain(self.ghosts.iter().map(|g| of(&g.at))).fold(0.0, f32::max)
    }
    /// These are all there are above the page.
    fn clear(&mut self, items: Vec<Shown>) -> Result<()> {
        self.husks.extend(items.into_iter().map(|i| Box::new(i.host) as _));
        self.coming.Children()?.RemoveAll()
    }
    /// Everything has arrived: the page is one picture again.
    fn rest(&mut self) -> Result<()> {
        if let Some(s) = self.stage.take() {
            s.whole.iter().try_for_each(|v| v.SetIsVisible(true))?;
            self.clear(s.items)?;
        }
        // All plates are as large as they will be.
        for (_, p) in self.plates.iter().filter(|p| self.held.contains(&p.0.key)) {
            within(&p.visual, None, None, None)?;
        }
        self.held.clear();
        Ok(())
    }
    /// Returns when to call again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        self.husks.truncate(self.husks.len().saturating_sub(HUSKS));
        if self.stage.as_ref().is_some_and(|s| now >= s.ends) {
            let _ = self.rest();
        }
        for g in self.ghosts.extract_if(.., |g| now >= g.until) {
            take_out(&self.going, &g.host);
            self.husks.push(Box::new(g.host));
        }
        for (_, p, _) in self.fading.extract_if(.., |f| now >= f.2) {
            take_out(&self.under, &p.visual);
            self.husks.push(Box::new(p));
        }
        self.leaving.retain(|(v, host, t, _)| {
            if now >= *t {
                take_out(host, v);
            }
            now < *t
        });
        let left = self.leaving.iter().map(|l| l.2);
        let husks = (!self.husks.is_empty()).then_some(now);
        self.stage.iter().map(|s| s.ends).chain(husks).chain(left).chain(self.ghosts.iter().map(|g| g.until)).chain(self.fading.iter().map(|f| f.2)).min()
    }
}

/// What these layers show, for the time after they have begun anew.
pub fn pictures<'a>(layers: impl Iterator<Item = (&'a Layer, f32)>) -> Result<Vec<Picture>> {
    let mut out = vec![];
    for (l, y) in layers {
        let size = l.visual.Size()?;
        out.extend(l.picture().map(|surface| Picture { surface, at: rect(0.0, y, size.X, size.Y) }));
    }
    Ok(out)
}
