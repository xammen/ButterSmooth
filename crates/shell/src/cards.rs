// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The row of what was copied, as it moves. Every card is painted once, on a layer of its own, and then only moved: the row
//! hangs on one number, so a finger, the wheel, a key and a spring all do the same thing. Only the cards near the window onto
//! it exist. What a card looks like is in `views/clips.rs`.
use crate::fold::Gone;
use crate::state::State;
use crate::surface::{px, Cx};
use crate::ui::{Spot, Ui, CARD};
use crate::views::clips::{self, CARD_H, CARD_W, PITCH, RING};
use smooth_compose::glass::{fade, fade_along, scale, steer};
use smooth_compose::parts::{Frame, Slide};
use smooth_compose::Layer;
use smooth_core::stash::StashItem;
use smooth_core::{outer, rect, Rect};
use smooth_motion::{Animated, Spring, SOFT};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// The window onto the row, and where one of its things is shown from close by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub area: Rect,
    pub closer: Option<Rect>,
}
/// How the row gets from what it shows to what it is to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Something was done to one of them: the others make room, or close up.
    Settled,
    /// Somebody is typing: what is found is there at once.
    Brisk,
    /// Another row.
    Swap,
}
/// What the row tells the program: whether there are cards it has not painted yet, and which it has.
#[derive(Default)]
pub struct Near {
    pub behind: Cell<bool>,
    pub ids: RefCell<Vec<u64>>,
}

/// So many cards beyond the ones that can be seen are painted at a time. The rest waits for a quiet moment.
const AT_ONCE: usize = 4;
/// From where a new one comes, and how large it is there.
const COMES: (f32, f32) = (-60.0, 0.9);
/// The neighbour of the chosen one stays in sight so far.
const PEEK: f32 = 56.0;
/// How quickly a row that was thrown comes to rest.
const THROW: f32 = 4.2;

/// Something painted that fades over into what takes its place.
struct Skin {
    host: ContainerVisual,
    now: Option<(Layer, u64)>,
}
impl Skin {
    fn new(cx: &Cx) -> Result<Skin> {
        Ok(Skin { host: cx.gfx.compositor.CreateContainerVisual()?, now: None })
    }
    /// `over`: the new one covers the old one, which stays until then.
    fn show(&mut self, cx: &Cx, mark: u64, (w, h): (f32, f32), over: bool, gone: &mut Gone, draw: impl FnOnce(&mut Ui)) -> Result<()> {
        if self.now.as_ref().is_some_and(|(l, m)| *m == mark && !l.stale()) {
            return Ok(());
        }
        let l = cx.gfx.layer()?;
        l.paint(w, h, cx.scale, |p| draw(&mut Ui::new(p, cx.st, cx.ctx)))?;
        self.host.Children()?.InsertAtTop(&l.visual)?;
        if let Some((old, _)) = self.now.replace((l, mark)) {
            let (time, new) = (cx.motion.content_in(), &self.now.as_ref().unwrap().0.visual);
            fade(new, Some(0.0), 1.0, time, Duration::ZERO)?;
            let (light, out) = if over { (1.0, time) } else { (0.0, cx.motion.content_out()) };
            fade(&old.visual, None, light, out, Duration::ZERO)?;
            gone.push((self.host.clone(), old.visual.cast()?, Instant::now() + time));
        }
        Ok(())
    }
}

struct Card {
    slide: Slide,
    /// In there, what gets larger and smaller around its middle.
    body: ContainerVisual,
    face: Skin,
    foot: Skin,
    /// Around one that is selected together with others.
    held: Option<Frame>,
    /// Behind the button that is pointed at.
    light: Option<Frame>,
}
/// The line at the foot of a card, on it.
const FOOT: Rect = Rect { x: 0.0, y: CARD_H - 34.0, w: CARD_W, h: 34.0 };

impl Card {
    fn new(cx: &Cx, host: &ContainerVisual) -> Result<Card> {
        let c = &cx.gfx.compositor;
        let (slide, body) = (Slide::new(cx.gfx)?, c.CreateContainerVisual()?);
        let r = px(rect(0.0, 0.0, CARD_W, CARD_H), cx.scale);
        body.SetSize(Vector2 { X: r.w, Y: r.h })?;
        body.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: r.h / 2.0, Z: 0.0 })?;
        let (face, foot) = (Skin::new(cx)?, Skin::new(cx)?);
        foot.host.SetOffset(Vector3 { X: 0.0, Y: (FOOT.y * cx.scale).round(), Z: 0.0 })?;
        body.Children()?.InsertAtTop(&face.host)?;
        body.Children()?.InsertAtTop(&foot.host)?;
        slide.visual.Children()?.InsertAtTop(&body)?;
        host.Children()?.InsertAtTop(&slide.visual)?;
        Ok(Card { slide, body, face, foot, held: None, light: None })
    }
    fn dress(&mut self, cx: &Cx, i: &StashItem, tools: bool, gone: &mut Gone) -> Result<()> {
        let st = cx.st;
        self.face.show(cx, clips::face_mark(st, i), (CARD_W, CARD_H), true, gone, |ui| clips::face(ui, i))?;
        // Which of the two it is belongs to the mark.
        let mark = if tools { clips::tools_mark(st, i) | 1 } else { clips::caption_mark(st, i) & !1 };
        self.foot.show(cx, mark, (FOOT.w, FOOT.h), false, gone, |ui| if tools { clips::tools(ui, i) } else { clips::caption(ui, i) })?;
        let time = cx.motion.content_out();
        match (&self.held, st.picked.contains(&i.id)) {
            (None, true) => {
                let f = Frame::new(cx.gfx, (2.0 * cx.scale).round(), st.pal.accent)?;
                self.body.Children()?.InsertAtTop(&f.visual)?;
                f.go(px(rect(0.0, 0.0, CARD_W, CARD_H), cx.scale), CARD * cx.scale, None, time)?;
                self.held = Some(f);
            }
            (Some(f), true) => f.go(px(rect(0.0, 0.0, CARD_W, CARD_H), cx.scale), CARD * cx.scale, None, time)?,
            (Some(f), false) => f.hide(time)?,
            _ => {}
        }
        if !tools {
            self.point(cx, None)?;
        }
        Ok(())
    }
    /// `r`: the button the pointer is on, as seen from the card, and the light for it.
    fn point(&mut self, cx: &Cx, on: Option<(Rect, f32, smooth_core::color::Color)>) -> Result<()> {
        let time = cx.motion.content_in().mul_f32(0.6);
        let Some((r, q, col)) = on else { return self.light.as_ref().map_or(Ok(()), |f| f.hide(time)) };
        if self.light.is_none() {
            let f = Frame::new(cx.gfx, 0.0, col)?;
            self.body.Children()?.InsertAbove(&f.visual, &self.face.host)?;
            self.light = Some(f);
        }
        let f = self.light.as_ref().unwrap();
        f.color(col, Duration::ZERO)?;
        f.go(px(r, cx.scale), q * cx.scale, cx.motion.feedback(), time)
    }
}

/// One of them from close by.
struct Closer {
    id: u64,
    r: Rect,
    slide: Slide,
    body: ContainerVisual,
    skin: Skin,
}

pub struct Row {
    slide: Slide,
    scroller: ContainerVisual,
    cards: HashMap<u64, Card>,
    ids: Vec<u64>,
    ring: Frame,
    focus: Option<Frame>,
    /// Where the scroller is, in pixels: the further on the row is, the further to the left.
    roll: Animated,
    /// How far the row is scrolled once it has come to rest.
    scroll: f32,
    closer: Option<Closer>,
    stage: Stage,
    pub spots: Vec<Spot>,
}

/// Bring the row to what the page says about it.
#[allow(clippy::too_many_arguments)]
pub fn update(slot: &mut Option<Row>, cx: &Cx, host: &ContainerVisual, stage: Option<Stage>, by: (f32, f32), on: Option<Spring>, now: Instant, first: bool, how: How, gone: &mut Gone) -> Result<()> {
    let Some(stage) = stage else {
        let Some(row) = slot.take() else { return Ok(()) };
        let (x, y) = row.slide.target();
        row.slide.ride((x + by.0, y + by.1), by, None, now)?;
        cx.st.row.ids.borrow_mut().clear();
        return row.leave(cx, host, by, on, now, gone);
    };
    let fresh = slot.is_none();
    if fresh {
        *slot = Some(Row::new(cx, host, stage)?);
    }
    let row = slot.as_mut().unwrap();
    row.go_to(cx, stage, if fresh { (0.0, 0.0) } else { by }, on, now)?;
    row.fill(cx, if fresh { How::Swap } else { how }, now, gone)?;
    if fresh && !first {
        fade(&row.slide.visual, Some(0.0), 1.0, cx.motion.content_in(), cx.motion.content_out())?;
    }
    row.show_closer(cx, host, by, on, now, gone)
}

impl Row {
    fn new(cx: &Cx, host: &ContainerVisual, stage: Stage) -> Result<Row> {
        let c = &cx.gfx.compositor;
        let slide = Slide::new(cx.gfx)?;
        let a = px(stage.area, cx.scale);
        slide.go(a.x, a.y, None, cx.now)?;
        slide.visual.SetClip(&c.CreateInsetClip()?)?;
        let scroller = c.CreateContainerVisual()?;
        slide.visual.Children()?.InsertAtTop(&scroller)?;
        let ring = Frame::new(cx.gfx, (2.0 * cx.scale).round(), cx.st.pal.chosen)?;
        scroller.Children()?.InsertAtTop(&ring.visual)?;
        host.Children()?.InsertAtTop(&slide.visual)?;
        Ok(Row { slide, scroller, cards: HashMap::new(), ids: vec![], ring, focus: None, roll: Animated::new(0.0), scroll: 0.0, closer: None, stage, spots: vec![] })
    }
    fn go_to(&mut self, cx: &Cx, stage: Stage, by: (f32, f32), on: Option<Spring>, now: Instant) -> Result<()> {
        let a = px(stage.area, cx.scale);
        self.slide.ride((a.x, a.y), by, on, now)?;
        self.slide.visual.SetSize(Vector2 { X: a.w, Y: a.h })?;
        self.stage = stage;
        Ok(())
    }
    fn leave(mut self, cx: &Cx, host: &ContainerVisual, by: (f32, f32), on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        self.stage.closer = None;
        self.show_closer(cx, host, by, on, now, gone)?;
        let time = cx.motion.content_out();
        fade(&self.slide.visual, None, 0.0, time, Duration::ZERO)?;
        gone.push((host.clone(), self.slide.visual.cast()?, Instant::now() + time));
        Ok(())
    }

    /// Only the row is looked after: all that is around it stays as it is.
    pub fn refresh(&mut self, cx: &Cx, how: How, gone: &mut Gone) -> Result<()> {
        self.fill(cx, how, Instant::now(), gone)?;
        if let Some((c, i)) = self.closer.as_mut().and_then(|c| Some((cx.st.stash.get(c.id)?, c))) {
            i.skin.show(cx, clips::sheet_mark(cx.st, c), (i.r.w, i.r.h), true, gone, |ui| clips::sheet(ui, c))?;
        }
        Ok(())
    }

    /// The things there are now, in their places.
    fn fill(&mut self, cx: &Cx, how: How, now: Instant, gone: &mut Gone) -> Result<()> {
        let (st, k) = (cx.st, cx.scale);
        let old = std::mem::replace(&mut self.ids, st.clips.clone());
        let changed = old != self.ids;
        let mut born: HashMap<u64, f32> = HashMap::new();
        if how == How::Swap || old.is_empty() {
            self.turn(cx, !old.is_empty(), gone)?;
        } else if changed {
            let room = cx.motion.room().filter(|_| how == How::Settled);
            let at = |ids: &[u64], id: u64| ids.iter().position(|x| *x == id);
            // Whoever looks at something further on sees it stay there, whatever comes in before it.
            let anchor = old.iter().skip((self.scroll / PITCH).ceil() as usize).find_map(|id| Some((at(&old, *id)?, at(&self.ids, *id)?)));
            let by = anchor.filter(|_| self.scroll > 1.0 && how == How::Settled).map_or(0.0, |(a, b)| (b as f32 - a as f32).max(0.0) * PITCH);
            let was: HashMap<u64, usize> = old.iter().enumerate().map(|(n, id)| (*id, n)).collect();
            let new: HashMap<u64, usize> = self.ids.iter().enumerate().map(|(n, id)| (*id, n)).collect();
            for id in self.cards.keys().copied().collect::<Vec<_>>() {
                let c = &self.cards[&id];
                if let Some(n) = new.get(&id) {
                    let to = px(clips::place(*n), k);
                    c.slide.ride((to.x, to.y), ((by * k).round(), 0.0), room, now)?;
                    continue;
                }
                let c = self.cards.remove(&id).unwrap();
                c.slide.ride(add(c.slide.target(), (by * k).round()), ((by * k).round(), 0.0), room, now)?;
                let time = if how == How::Brisk { Duration::ZERO } else { cx.motion.content_in() };
                scale(&c.body, None, COMES.1, room, Duration::ZERO)?;
                fade(&c.body, None, 0.0, time, Duration::ZERO)?;
                gone.push((self.scroller.clone(), c.slide.visual.cast()?, Instant::now() + time));
            }
            // What was there but out of sight comes from where it was. What was not there is new.
            for (id, _) in self.ids.iter().zip(0..).filter(|(id, _)| !self.cards.contains_key(id)) {
                born.insert(*id, was.get(id).map_or(f32::NAN, |n| *n as f32 * PITCH + by));
            }
            if by > 0.0 {
                self.shift(cx, by, now)?;
            }
            if how == How::Brisk {
                self.stand(0.0)?;
                fade(&self.scroller, Some(0.34), 1.0, cx.motion.content_in().mul_f32(0.6), Duration::ZERO)?;
            }
        }
        // It may have become shorter than where the view was.
        if self.scroll > self.limit() {
            let to = self.limit();
            self.travel(cx, to, cx.motion.room(), now)?;
        }
        self.paint(cx, now, how, &born, gone)?;
        self.spots = clips::spots(st);
        self.mark(
            cx,
            match (changed, how) {
                (true, How::Settled) => cx.motion.room(),
                (false, _) => cx.motion.ring(),
                _ => None,
            },
        )
    }
    /// Another row takes the place of this one.
    fn turn(&mut self, cx: &Cx, fades: bool, gone: &mut Gone) -> Result<()> {
        if fades {
            let (time, m) = (cx.motion.content_in(), cx.motion.content_out());
            let next = cx.gfx.compositor.CreateContainerVisual()?;
            self.slide.visual.Children()?.InsertAtTop(&next)?;
            let was = std::mem::replace(&mut self.scroller, next);
            fade(&was, None, 0.0, m, Duration::ZERO)?;
            gone.push((self.slide.visual.clone(), was.cast()?, Instant::now() + m));
            fade(&self.scroller, Some(0.0), 1.0, time, m / 2)?;
            self.ring = Frame::new(cx.gfx, (2.0 * cx.scale).round(), cx.st.pal.chosen)?;
            self.scroller.Children()?.InsertAtTop(&self.ring.visual)?;
        }
        self.focus = None;
        self.cards.clear();
        self.stand(0.0)
    }
    /// Everything in it is `by` further on, and so is the view: nobody sees a thing.
    fn shift(&mut self, cx: &Cx, by: f32, now: Instant) -> Result<()> {
        self.scroll += by;
        let by = (by * cx.scale).round();
        let (x, speed) = self.roll.at(now);
        self.roll = Animated::launch(now, x - by, speed, self.roll.target() - by, (!self.roll.settled(now)).then_some(self.roll.spring));
        self.ring.shift(by, 0.0)?;
        steer(&self.scroller, h!("Offset.X"), &self.roll, now)
    }
    /// How far the view is right now.
    fn seen(&self, k: f32, now: Instant) -> f32 {
        -self.roll.value(now) / k
    }

    /// Cards that are near exist, those that can be seen first. The others go.
    fn paint(&mut self, cx: &Cx, now: Instant, how: How, born: &HashMap<u64, f32>, gone: &mut Gone) -> Result<()> {
        let (st, k, w) = (cx.st, cx.scale, self.stage.area.w);
        let here = self.seen(k, now);
        let (from, to) = (here.min(self.scroll), here.max(self.scroll) + w);
        let of = |x: f32| (((x - PITCH) / PITCH).floor().max(0.0) as usize).min(self.ids.len());
        // One more on either side is ready before it is wanted.
        let near = of(from - PITCH)..(of(to + 2.0 * PITCH) + 1).min(self.ids.len());
        let far = |n: usize| {
            let r = clips::place(n);
            (here - r.right()).max(r.x - here - w).max(0.0)
        };
        let keep: Vec<u64> = self.ids[near.clone()].to_vec();
        let kids = self.scroller.Children()?;
        self.cards.retain(|id, c| {
            let stays = keep.contains(id);
            if !stays {
                let _ = kids.Remove(&c.slide.visual);
            }
            stays
        });
        let mut order: Vec<usize> = near.collect();
        order.sort_by(|a, b| far(*a).total_cmp(&far(*b)));
        let (mut left, mut behind) = (AT_ONCE, false);
        let tooled = clips::tooled(st).map(|i| i.id);
        for n in order {
            let Some(i) = st.stash.get(self.ids[n]) else { continue };
            let fresh = !self.cards.contains_key(&i.id);
            if fresh {
                if far(n) > 0.0 {
                    if left == 0 {
                        behind = true;
                        continue;
                    }
                    left -= 1;
                }
                let c = Card::new(cx, &self.scroller)?;
                let to = px(clips::place(n), k);
                match born.get(&i.id).filter(|_| how == How::Settled) {
                    // It was not there: it slides in while the others make room for it.
                    Some(x) if x.is_nan() => {
                        let on = cx.motion.room();
                        // Before the first one there is room, and it comes along with the others. Between two of them
                        // it waits until they have moved apart, or one text would lie on the other.
                        let (from, wait) = if n == 0 { (-PITCH, Duration::ZERO) } else { (COMES.0, cx.motion.content_in() / 2) };
                        c.slide.go(to.x + on.map_or(0.0, |_| (from * k).round()), to.y, None, now)?;
                        scale(&c.body, on.map(|_| COMES.1), 1.0, on, Duration::ZERO)?;
                        fade(&c.body, Some(0.0), 1.0, cx.motion.content_in(), wait)?;
                        c.slide.go(to.x, to.y, on, now)?;
                    }
                    Some(x) => {
                        c.slide.go(((x + clips::place(0).x) * k).round(), to.y, None, now)?;
                        c.slide.go(to.x, to.y, cx.motion.room(), now)?;
                    }
                    None => c.slide.go(to.x, to.y, None, now)?,
                }
                self.cards.insert(i.id, c);
            }
            self.cards.get_mut(&i.id).unwrap().dress(cx, i, tooled == Some(i.id), gone)?;
        }
        st.row.behind.set(behind);
        *st.row.ids.borrow_mut() = self.cards.keys().copied().collect();
        Ok(())
    }
    /// The frame around the chosen one, and how it gets there.
    fn mark(&mut self, cx: &Cx, on: Option<Spring>) -> Result<()> {
        if self.ids.is_empty() {
            return self.ring.hide(Duration::ZERO);
        }
        self.scroller.Children()?.Remove(&self.ring.visual)?;
        self.scroller.Children()?.InsertAtTop(&self.ring.visual)?;
        let r = px(clips::place(cx.st.selected).inset(-RING, -RING), cx.scale);
        self.ring.go(r, outer(CARD, RING) * cx.scale, on, Duration::ZERO)
    }

    // Where the row is.

    pub fn limit(&self) -> f32 {
        (clips::total(self.ids.len()) - self.stage.area.w).max(0.0)
    }
    pub fn scrolled(&self) -> f32 {
        self.scroll
    }
    pub fn area(&self) -> Rect {
        self.stage.area
    }
    /// At this place, now.
    fn stand(&mut self, to: f32) -> Result<()> {
        self.scroll = to;
        self.roll.set(-to);
        steer(&self.scroller, h!("Offset.X"), &self.roll, Instant::now())
    }
    fn travel(&mut self, cx: &Cx, to: f32, on: Option<Spring>, now: Instant) -> Result<()> {
        self.scroll = to;
        let (mut x, speed) = self.roll.at(now);
        let (goal, most) = (-(to * cx.scale).round(), self.stage.area.w * cx.scale * 1.5);
        // Of a long way only the end is shown: nobody could follow it, and every card on it would have to be painted.
        if (x - goal).abs() > most {
            x = goal + most * (x - goal).signum();
        }
        self.roll = Animated::launch(now, x, speed, goal, on);
        steer(&self.scroller, h!("Offset.X"), &self.roll, now)
    }
    /// Go there, and have the cards ready that come into sight.
    fn go(&mut self, cx: &Cx, to: f32, on: Option<Spring>, gone: &mut Gone) -> Result<()> {
        let (to, now) = (to.clamp(0.0, self.limit()), Instant::now());
        if to != self.scroll || !self.roll.settled(now) {
            self.travel(cx, to, on, now)?;
            self.paint(cx, now, How::Brisk, &HashMap::new(), gone)?;
        }
        Ok(())
    }
    /// Paint what had to wait.
    pub fn catch_up(&mut self, cx: &Cx, gone: &mut Gone) -> Result<()> {
        self.paint(cx, Instant::now(), How::Brisk, &HashMap::new(), gone)
    }
    /// Scroll no further than it takes to see a card, and a little of the next one.
    pub fn show(&mut self, cx: &Cx, n: usize, gone: &mut Gone) -> Result<()> {
        let (r, w) = (clips::place(n), self.stage.area.w);
        let to = reach(self.scroll, r, w);
        if to == self.scroll {
            return Ok(());
        }
        self.go(cx, to, cx.motion.follow().map(|s| Spring::new(s.omega, 1.0)), gone)
    }
    /// The wheel: one step is one card, and it comes to rest at the beginning of one.
    pub fn wheel(&mut self, cx: &Cx, by: f32, gone: &mut Gone) -> Result<bool> {
        if self.limit() <= 0.0 {
            return Ok(false);
        }
        let to = self.scroll + by;
        let to = if by.abs() >= PITCH * 0.5 { snap(to, by) } else { to };
        self.go(cx, to, cx.motion.settle(), gone).map(|()| true)
    }
    pub fn moves(&self) -> bool {
        !self.roll.settled(Instant::now())
    }
    /// A hand is put on it, and it stops. Returns where it is.
    pub fn hold(&mut self, cx: &Cx) -> Result<f32> {
        let now = Instant::now();
        let at = self.seen(cx.scale, now);
        if !self.roll.settled(now) {
            self.scroll = at.clamp(0.0, self.limit());
            self.roll.set(-(at * cx.scale));
            steer(&self.scroller, h!("Offset.X"), &self.roll, now)?;
        }
        Ok(at)
    }
    /// It hangs on the hand. Beyond its ends it follows less and less.
    pub fn pull(&mut self, cx: &Cx, to: f32, gone: &mut Gone) -> Result<()> {
        let at = rubber(to, self.limit());
        self.scroll = at.clamp(0.0, self.limit());
        self.roll.set(-(at * cx.scale).round());
        let now = Instant::now();
        steer(&self.scroller, h!("Offset.X"), &self.roll, now)?;
        self.paint(cx, now, How::Brisk, &HashMap::new(), gone)
    }
    /// The hand lets go of it, `speed` units a second to where the row goes on.
    pub fn throw(&mut self, cx: &Cx, speed: f32, gone: &mut Gone) -> Result<()> {
        let now = Instant::now();
        let at = self.seen(cx.scale, now);
        let to = if speed.abs() < 60.0 { at } else { snap(at + speed / THROW, speed) }.clamp(0.0, self.limit());
        // Out of bounds it hurries back.
        let on = cx.motion.settle().map(|s| if to == at { s } else { Spring::new(if (0.0..=self.limit()).contains(&at) { THROW * 1.6 } else { s.omega }, 1.0) });
        self.roll = Animated::launch(now, -at * cx.scale, -speed * cx.scale, -at * cx.scale, on);
        self.travel(cx, to, on, now)?;
        self.paint(cx, now, How::Brisk, &HashMap::new(), gone)
    }

    // What the pointer and the keyboard do on it.

    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let a = self.stage.area;
        self.spots.iter().rposition(|s| s.r.contains(x - a.x + self.scroll, y - a.y))
    }
    /// Where something in the row is on the page.
    pub fn on_page(&self, r: Rect) -> Rect {
        r.offset(self.stage.area.x - self.scroll, self.stage.area.y)
    }
    /// The button at the foot of the chosen card that is pointed at.
    pub fn point(&mut self, cx: &Cx, i: Option<usize>) -> Result<()> {
        let Some(item) = clips::tooled(cx.st) else { return Ok(()) };
        let at = clips::place(cx.st.selected);
        let on = i.filter(|i| *i >= self.ids.len()).and_then(|i| self.spots.get(i)).map(|s| (s.r.offset(-at.x, -at.y), s.glow.unwrap_or(9.0), clips::tool_light(cx.st, item)));
        self.cards.get_mut(&item.id).map_or(Ok(()), |c| c.point(cx, on))
    }
    /// A card gives way under the finger.
    pub fn press(&self, cx: &Cx, i: usize, down: bool) -> Result<()> {
        let Some(c) = self.ids.get(i).and_then(|id| self.cards.get(id)) else { return Ok(()) };
        scale(&c.body, None, if down { 0.985 } else { 1.0 }, cx.motion.feedback(), Duration::ZERO)
    }
    pub fn focus(&mut self, cx: &Cx, i: Option<usize>, gone: &mut Gone) -> Result<()> {
        let Some((i, s)) = i.and_then(|i| Some((i, self.spots.get(i)?))) else { return self.focus.as_ref().map_or(Ok(()), |f| f.hide(Duration::ZERO)) };
        let (r, q) = (s.r, s.glow.unwrap_or(CARD));
        if self.focus.is_none() {
            let f = Frame::new(cx.gfx, (2.0 * cx.scale).round(), cx.st.pal.text)?;
            self.scroller.Children()?.InsertAtTop(&f.visual)?;
            self.focus = Some(f);
        }
        self.focus.as_ref().unwrap().go(px(r, cx.scale), q * cx.scale, None, Duration::ZERO)?;
        if i < self.ids.len() {
            self.show(cx, i, gone)?;
        }
        Ok(())
    }
    /// So many cards there are on the glass, and so many are in the row.
    #[cfg(test)]
    pub fn count(&self) -> (usize, usize) {
        (self.cards.len(), self.ids.len())
    }

    // From close by.

    /// It grows out of its card, and goes back into it. From one to the next it only changes its light.
    fn show_closer(&mut self, cx: &Cx, host: &ContainerVisual, by: (f32, f32), on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        let (st, k) = (cx.st, cx.scale);
        let card = self.on_page(clips::place(st.selected));
        let want = self.stage.closer.zip(clips::closer(st));
        if let Some(c) = self.closer.take_if(|c| want.is_none_or(|(r, i)| i.id != c.id || r != c.r)) {
            let (r, time) = (px(c.r, k), if want.is_some() { cx.motion.content_out() } else { cx.motion.content_in() });
            if want.is_none() {
                let to = px(card, k);
                c.slide.ride((to.cx() - r.w / 2.0, to.cy() - r.h / 2.0), by, on, now)?;
                scale(&c.body, None, small(card, c.r), on, Duration::ZERO)?;
            } else {
                c.slide.ride(add(c.slide.target(), by.0), by, None, now)?;
            }
            fade_along(&c.body, None, 0.0, time, Duration::ZERO, SOFT)?;
            gone.push((host.clone(), c.slide.visual.cast()?, Instant::now() + time));
            if want.is_some() {
                // The next one is not to be read through this one.
                return self.open_closer(cx, host, want, None, on, now, gone);
            }
        }
        if let Some(c) = &self.closer {
            let r = px(c.r, k);
            return c.slide.ride((r.x, r.y), by, on, now);
        }
        self.open_closer(cx, host, want, Some(card), on, now, gone)
    }
    #[allow(clippy::too_many_arguments)]
    fn open_closer(&mut self, cx: &Cx, host: &ContainerVisual, want: Option<(Rect, &StashItem)>, from: Option<Rect>, on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        let Some((at, i)) = want else { return Ok(()) };
        let r = px(at, cx.scale);
        let (slide, body, mut skin) = (Slide::new(cx.gfx)?, cx.gfx.compositor.CreateContainerVisual()?, Skin::new(cx)?);
        skin.show(cx, clips::sheet_mark(cx.st, i), (at.w, at.h), true, gone, |ui| clips::sheet(ui, i))?;
        body.SetSize(Vector2 { X: r.w, Y: r.h })?;
        body.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: r.h / 2.0, Z: 0.0 })?;
        body.Children()?.InsertAtTop(&skin.host)?;
        slide.visual.Children()?.InsertAtTop(&body)?;
        match from.filter(|_| on.is_some()) {
            Some(c) => {
                let c0 = px(c, cx.scale);
                slide.go((c0.cx() - r.w / 2.0).round(), (c0.cy() - r.h / 2.0).round(), None, now)?;
                slide.go(r.x, r.y, on, now)?;
                scale(&body, Some(small(c, at)), 1.0, on, Duration::ZERO)?;
                fade(&body, Some(0.0), 1.0, cx.motion.content_out(), Duration::ZERO)?;
            }
            None => {
                slide.go(r.x, r.y, None, now)?;
                fade(&body, Some(0.0), 1.0, cx.motion.content_in(), cx.motion.content_out() / 2)?;
            }
        }
        host.Children()?.InsertAtTop(&slide.visual)?;
        self.closer = Some(Closer { id: i.id, r: at, slide, body, skin });
        Ok(())
    }
}

fn add((x, y): (f32, f32), by: f32) -> (f32, f32) {
    (x + by, y)
}
/// How large something is that lies over a card and has another shape.
fn small(card: Rect, r: Rect) -> f32 {
    (card.w / r.w.max(1.0)).min(card.h / r.h.max(1.0)).min(1.0)
}
/// Beyond the ends a hand pulls against more and more.
fn rubber(to: f32, limit: f32) -> f32 {
    let give = |over: f32| 90.0 * (1.0 - 1.0 / (over / 160.0 + 1.0));
    if to < 0.0 {
        -give(-to)
    } else if to > limit {
        limit + give(to - limit)
    } else {
        to
    }
}
/// The beginning of a card near there, in the direction it goes.
fn snap(to: f32, way: f32) -> f32 {
    let n = to / PITCH;
    // A little more than nothing counts as the next one already.
    if way > 0.0 {
        (n - 0.25).ceil() * PITCH
    } else {
        (n + 0.25).floor() * PITCH
    }
}
/// Where the view has to be to show `r`, if it is at `scroll` and `w` wide.
fn reach(scroll: f32, r: Rect, w: f32) -> f32 {
    let peek = PEEK.min((w - r.w) / 2.0).max(0.0);
    if r.x - peek < scroll {
        // At the beginning there is nothing before it.
        if r.x < PITCH {
            0.0
        } else {
            r.x - peek
        }
    } else if r.right() + peek > scroll + w {
        r.right() + peek - w
    } else {
        scroll
    }
}

/// How a hand moves the row: where it was put on, where the row was, and how fast it goes.
pub struct Swipe {
    from: f32,
    began: f32,
    last: (f32, Instant),
    speed: f32,
}
impl Swipe {
    pub fn new(x: f32, began: f32) -> Swipe {
        Swipe { from: x, began, last: (x, Instant::now()), speed: 0.0 }
    }
    /// The hand is there now. Returns where the row should be.
    pub fn to(&mut self, x: f32) -> f32 {
        let secs = self.last.1.elapsed().as_secs_f32().max(0.001);
        self.speed += ((self.last.0 - x) / secs - self.speed) * (secs / 0.04).min(1.0);
        self.last = (x, Instant::now());
        self.began + self.from - x
    }
    /// How fast it goes when the hand leaves. One that rested before does not throw.
    pub fn speed(&self) -> f32 {
        if self.last.1.elapsed() > Duration::from_millis(70) {
            0.0
        } else {
            self.speed.clamp(-6000.0, 6000.0)
        }
    }
}

/// Whether there is anything the row still has to paint.
pub fn behind(st: &State) -> bool {
    st.row.behind.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_view_goes_no_further_than_it_has_to() {
        let w = 1280.0;
        assert_eq!(reach(0.0, clips::place(2), w), 0.0);
        assert_eq!(reach(400.0, clips::place(0), w), 0.0, "the first one is shown with the edge before it");
        let to = reach(0.0, clips::place(6), w);
        assert_eq!(to, clips::place(6).right() + PEEK - w, "with a little of the next one");
        assert_eq!(reach(to, clips::place(5), w), to);
        // On something narrow, too, all of it can be seen.
        let r = clips::place(9);
        let to = reach(0.0, r, 240.0);
        assert!(to <= r.x && r.right() <= to + 240.0);
    }
    #[test]
    fn a_hand_gives_way_at_the_ends() {
        assert_eq!((rubber(50.0, 100.0), rubber(0.0, 100.0)), (50.0, 0.0));
        assert!(rubber(-100.0, 100.0) > -100.0 && rubber(-100.0, 100.0) < 0.0 && rubber(-10_000.0, 100.0) > -90.0);
        assert!(rubber(300.0, 100.0) > 100.0 && rubber(10_000.0, 100.0) < 190.0);
        assert_eq!((snap(PITCH * 1.4, 1.0), snap(PITCH * 1.4, -1.0)), (PITCH * 2.0, PITCH));
        assert_eq!((snap(PITCH * 2.0, 1.0), snap(PITCH * 2.0, -1.0)), (PITCH * 2.0, PITCH * 2.0));
    }
}
