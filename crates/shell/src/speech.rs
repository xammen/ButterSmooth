// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A conversation on the glass. Every paragraph is painted once, on a layer of its own under what the page paints itself.
//! While an answer is being written only its new words are painted: they fade in on small layers of theirs, and a moment
//! later they are part of the paragraph. What stands above them is not touched, however long it is.
use crate::flow::Flow;
use crate::sheet::{Ground, Item, Sheet};
use crate::surface::{px, strip, tile, Cx};
use smooth_compose::glass::{fade_along, put, span, steer};
use smooth_compose::pieces::{Plate, Veil};
use smooth_compose::Layer;
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, SOFT};
use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// How soft the edges of the view are. As those of the page that lies on it.
const EDGE: f32 = 26.0;
/// So many views above and below the view something is there before it can be seen.
const NEAR: f32 = 0.6;
/// A paragraph that grows has so much room below it that not every line needs a larger layer.
const ROOM: f32 = 96.0;
/// How long a word takes to be there.
const COMES: Duration = Duration::from_millis(320);
/// How far a question rises to its place.
const RISE: f32 = 14.0;
/// The sign that an answer is coming.
const DOT: f32 = 9.0;

struct Row {
    host: ContainerVisual,
    item: Rc<Item>,
    y: f32,
    tiles: BTreeMap<i32, Layer>,
    /// How high it was painted, and how many of its letters.
    room: f32,
    done: u32,
    /// Words that are on their way: up to which letter, and when they are there.
    fresh: VecDeque<(Layer, u32, Instant)>,
}

pub struct Speech {
    id: Option<String>,
    sheet: Rc<Sheet>,
    root: ContainerVisual,
    cards: ContainerVisual,
    marks: ContainerVisual,
    words: ContainerVisual,
    veil: Veil,
    rows: BTreeMap<usize, Row>,
    boxes: BTreeMap<usize, Plate>,
    marked: Vec<Plate>,
    dot: Option<Layer>,
    scroll: f32,
    view: f32,
}

impl Speech {
    /// It lies on `scroller`, in the view `clip` that is `view` high, and is there when `wait` is over.
    pub fn new(cx: &Cx, clip: &ContainerVisual, scroller: &ContainerVisual, sheet: Rc<Sheet>, scroll: f32, view: f32, wait: Duration) -> Result<Speech> {
        let make = || cx.gfx.compositor.CreateContainerVisual();
        let (root, cards, marks, words) = (make()?, make()?, make()?, make()?);
        scroller.Children()?.InsertAtBottom(&root)?;
        for v in [&cards, &marks, &words] {
            root.Children()?.InsertAtTop(v)?;
        }
        let veil = Veil::new(cx.gfx, clip, scroller, EDGE * cx.scale)?;
        veil.total(sheet.total * cx.scale)?;
        let mut s = Speech { id: cx.st.chat.open.clone(), sheet, root, cards, marks, words, veil, rows: BTreeMap::new(), boxes: BTreeMap::new(), marked: vec![], dot: None, scroll, view };
        s.fill(cx, false)?;
        fade_along(&s.root, Some(0.0), 1.0, cx.motion.soft(), wait, SOFT)?;
        Ok(s)
    }
    /// Whether this is the conversation that is to be shown.
    pub fn is(&self, cx: &Cx, sheet: &Sheet) -> bool {
        self.id == cx.st.chat.open && self.sheet.w == sheet.w
    }
    /// It makes room for another one, and stays where it is to the eye while the page under it goes `by` so much.
    pub fn leave(self, flow: &mut Flow, scroller: &ContainerVisual, by: (f32, f32), time: Duration) -> Result<()> {
        self.root.SetOffset(Vector3 { X: by.0, Y: by.1, Z: 0.0 })?;
        self.veil.shift(by.1)?;
        flow.dismiss_with(self.root.cast()?, scroller, time, self.veil)
    }

    /// The parts of the sheet that are wanted now.
    fn seen(&self) -> (f32, f32) {
        (self.scroll - self.view * NEAR, self.scroll + self.view * (1.0 + NEAR))
    }
    /// Bring it to what the sheet says now. `new`: what was not there before arrives, it was not just out of sight.
    pub fn update(&mut self, cx: &Cx, sheet: Rc<Sheet>, view: f32) -> Result<()> {
        self.view = view;
        self.veil.total(sheet.total * cx.scale)?;
        let before = self.sheet.items.len();
        let same = Rc::ptr_eq(&self.sheet, &sheet);
        self.sheet = sheet;
        if !same {
            // What a new answer has taken the place of.
            let stale: Vec<usize> = self.rows.keys().copied().filter(|i| self.sheet.items.get(*i).is_none()).collect();
            stale.into_iter().try_for_each(|i| self.drop_row(i))?;
            for i in self.rows.keys().copied().collect::<Vec<_>>() {
                self.renew(cx, i)?;
            }
        }
        self.fill(cx, self.sheet.items.len() > before)?;
        self.mark(cx)
    }
    /// The page has been scrolled.
    pub fn go(&mut self, cx: &Cx, scroll: f32) -> Result<()> {
        let was = self.scroll;
        self.scroll = scroll;
        // What can still be seen on the way stays for now.
        let (a, b) = (was.min(scroll) - self.view * NEAR, was.max(scroll) + self.view * (1.0 + NEAR));
        let far: Vec<usize> = self.rows.iter().filter(|(_, r)| r.y + r.item.h < a || r.y > b).map(|r| *r.0).collect();
        far.into_iter().try_for_each(|i| self.drop_row(i))?;
        self.fill(cx, false)?;
        self.mark(cx)
    }
    fn drop_row(&mut self, i: usize) -> Result<()> {
        if let Some(r) = self.rows.remove(&i) {
            self.words.Children()?.Remove(&r.host)?;
        }
        if let Some(b) = self.boxes.remove(&i) {
            self.cards.Children()?.Remove(&b.visual)?;
        }
        Ok(())
    }
    /// Everything near the view is there.
    fn fill(&mut self, cx: &Cx, new: bool) -> Result<()> {
        let (a, b) = self.seen();
        let from = self.sheet.items.partition_point(|(_, y, i)| y + i.h < a);
        let to = self.sheet.items.partition_point(|(_, y, _)| *y < b);
        for i in from..to.max(from) {
            if !self.rows.contains_key(&i) {
                self.row(cx, i, new)?;
            }
            self.tiles(cx, i, false)?;
        }
        self.waits(cx)
    }
    fn row(&mut self, cx: &Cx, i: usize, new: bool) -> Result<()> {
        let k = cx.scale;
        let (_, y, item) = &self.sheet.items[i];
        let (y, item) = (*y, item.clone());
        let host = cx.gfx.compositor.CreateContainerVisual()?;
        let top = (y * k).round();
        host.SetOffset(Vector3 { X: 0.0, Y: top, Z: 0.0 })?;
        self.words.Children()?.InsertAtTop(&host)?;
        let asked = matches!(item.card, Some((_, _, Ground::Ask)));
        let rise = cx.motion.follow().filter(|_| new && asked);
        let way = |by: f32| Animated::launch(cx.now, by + RISE * k, 0.0, by, rise);
        if let Some(on) = rise {
            steer(&host, h!("Offset.Y"), &way(top), cx.now)?;
            let _ = on;
        }
        if new {
            let time = cx.motion.soft();
            fade_along(&host, Some(0.0), 1.0, time, Duration::ZERO, SOFT)?;
        }
        if let Some((r, radius, g)) = item.card {
            let col = match g {
                Ground::Ask => cx.st.pal.card.alpha(cx.st.pal.card.a * 1.45),
                Ground::Code => cx.st.pal.card,
            };
            let r = px(r.offset(0.0, y), k);
            let mut p = Plate::new(cx.gfx, r, radius * k, col, Some(&self.veil))?;
            if rise.is_some() {
                p.go(r.offset(0.0, RISE * k), (0.0, 0.0), None, cx.now)?;
                p.go(r, (0.0, 0.0), rise, cx.now)?;
            }
            if new {
                fade_along(&p.visual, Some(0.0), 1.0, cx.motion.soft(), Duration::ZERO, SOFT)?;
            }
            self.cards.Children()?.InsertAtTop(&p.visual)?;
            self.boxes.insert(i, p);
        }
        let (room, done) = (item.h, item.len);
        self.rows.insert(i, Row { host, item, y, tiles: BTreeMap::new(), room, done, fresh: VecDeque::new() });
        Ok(())
    }
    /// The painted pieces of a paragraph that are near the view. `again`: also those that are there.
    fn tiles(&mut self, cx: &Cx, i: usize, again: bool) -> Result<()> {
        let k = cx.scale;
        let (a, b) = self.seen();
        let Some(r) = self.rows.get_mut(&i) else { return Ok(()) };
        let t = tile(k);
        let last = ((r.room / t).ceil() as i32 - 1).max(0);
        let at = |y: f32| (((y - r.y) / t).floor() as i32).clamp(0, last);
        let (from, to) = (at(a), at(b));
        let kids = r.host.Children()?;
        r.tiles.retain(|n, l| {
            let keep = (from - 1..=to + 1).contains(n) && *n <= last;
            if !keep {
                let _ = kids.Remove(&l.visual);
            }
            keep
        });
        for n in from..=to {
            let there = r.tiles.contains_key(&n);
            if there && !again {
                continue;
            }
            let (y, h) = strip(n, r.room, k);
            let l = match r.tiles.remove(&n) {
                Some(l) => l,
                None => cx.gfx.layer()?,
            };
            // Letters that lean over the edge need a little more than the column.
            l.paint(self.sheet.w + OVER, h, k, |p| p.inner(rect(0.0, -y, self.sheet.w + OVER, r.room), |p| r.item.paint(p, 0..r.done, &cx.st.pal)))?;
            if !there {
                let top = (y * k).round();
                l.visual.SetOffset(Vector3 { X: 0.0, Y: top, Z: 0.0 })?;
                self.veil.over_on(&l, top, &r.host.cast()?)?;
                kids.InsertAtBottom(&l.visual)?;
            }
            r.tiles.insert(n, l);
        }
        Ok(())
    }
    /// A paragraph may have become longer, or another one.
    fn renew(&mut self, cx: &Cx, i: usize) -> Result<()> {
        let k = cx.scale;
        let (_, y, item) = &self.sheet.items[i];
        let (y, item) = (*y, item.clone());
        let r = self.rows.get_mut(&i).unwrap();
        if y != r.y {
            r.y = y;
            put(&r.host, h!("Offset.Y"), (y * k).round())?;
            if let (Some(b), Some((q, ..))) = (self.boxes.get_mut(&i), item.card) {
                b.go(px(q.offset(0.0, y), k), (0.0, 0.0), None, cx.now)?;
            }
        }
        if Rc::ptr_eq(&item, &r.item) {
            return Self::settle(cx, r, false);
        }
        // Another thing altogether has another box, or none.
        if item.card.map(|c| c.2) != r.item.card.map(|c| c.2) {
            self.drop_row(i)?;
            return self.row(cx, i, false);
        }
        if let (Some(b), Some((q, radius, _))) = (self.boxes.get_mut(&i), item.card) {
            let q = px(q.offset(0.0, y), k);
            b.corners(cx.gfx, q, radius * k)?;
            b.go(q, (0.0, 0.0), cx.motion.follow(), cx.now)?;
        }
        let goes_on = item.goes_on(&r.item);
        let was = r.item.len;
        r.item = item;
        if !goes_on {
            // It is broken into lines anew: what was there is in its new place, and only the rest comes.
            for (l, ..) in r.fresh.drain(..) {
                r.host.Children()?.Remove(&l.visual)?;
            }
            r.done = was.min(r.item.len);
        } else {
            Self::settle(cx, r, false)?;
        }
        let more = r.item.h > r.room;
        if more {
            r.room = (r.item.h / ROOM).ceil() * ROOM;
        }
        let new = was.min(r.item.len)..r.item.len;
        if cx.motion.reduced {
            r.done = r.item.len;
        } else if !new.is_empty() {
            let b = px(r.item.bounds(new.clone()), k);
            // No smaller than the paragraph is high in the view: far less would do, but never more.
            if b.w >= 1.0 && b.h >= 1.0 {
                let l = cx.gfx.layer()?;
                let q = rect(b.x / k, b.y / k, b.w / k, b.h / k);
                l.paint(q.w - 0.01 / k, q.h - 0.01 / k, k, |p| p.inner(rect(-q.x, -q.y, q.right(), q.bottom()), |p| r.item.paint(p, new.clone(), &cx.st.pal)))?;
                l.visual.SetOffset(Vector3 { X: b.x, Y: b.y, Z: 0.0 })?;
                self.veil.over_on(&l, b.y, &r.host.cast()?)?;
                fade_along(&l.visual, Some(0.0), 1.0, COMES, Duration::ZERO, SOFT)?;
                r.host.Children()?.InsertAtTop(&l.visual)?;
                r.fresh.push_back((l, new.end, cx.now + COMES));
            } else {
                r.fresh.push_back((cx.gfx.layer()?, new.end, cx.now));
            }
        }
        if more || !goes_on || cx.motion.reduced {
            return self.tiles(cx, i, true);
        }
        Ok(())
    }
    /// Words that are there become part of their paragraph. `all`: whether they are or not.
    fn settle(cx: &Cx, r: &mut Row, all: bool) -> Result<()> {
        let mut gone = vec![];
        let from = r.done;
        while r.fresh.front().is_some_and(|f| all || f.2 <= cx.now) {
            let (l, to, _) = r.fresh.pop_front().unwrap();
            r.done = to;
            gone.push(l);
        }
        if gone.is_empty() {
            return Ok(());
        }
        let (k, done) = (cx.scale, r.done.min(r.item.len));
        r.done = done;
        let b = r.item.bounds(from.min(done)..done);
        for (n, l) in &r.tiles {
            let (y, h) = strip(*n, r.room, k);
            let part = rect(b.x, b.y - y, b.w, b.h);
            if part.bottom() > 0.0 && part.y < h {
                l.touch(part, k, |p| p.inner(rect(0.0, -y, p.area().w, r.room), |p| r.item.paint(p, 0..done, &cx.st.pal)))?;
            }
        }
        gone.iter().try_for_each(|l| r.host.Children()?.Remove(&l.visual).map(|_| ()))
    }
    /// The point that breathes where the answer is going to be.
    fn waits(&mut self, cx: &Cx) -> Result<()> {
        let k = cx.scale;
        let Some((x, y)) = self.sheet.waits else {
            return self.dot.take().map_or(Ok(()), |d| self.words.Children()?.Remove(&d.visual));
        };
        let y = ((y + 7.0) * k).round();
        if self.dot.is_none() {
            let l = cx.gfx.layer()?;
            l.paint(DOT, DOT, k, |p| p.circle(DOT / 2.0, DOT / 2.0, DOT / 2.0, cx.st.pal.text))?;
            self.words.Children()?.InsertAtTop(&l.visual)?;
            self.veil.over(&l, y)?;
            breathe(&l.visual, cx.motion.reduced)?;
            self.dot = Some(l);
        }
        self.dot.as_ref().unwrap().visual.SetOffset(Vector3 { X: ((x + 1.0) * k).round(), Y: y, Z: 0.0 })
    }

    /// The light behind what is marked.
    pub fn mark(&mut self, cx: &Cx) -> Result<()> {
        let k = cx.scale;
        let mut all: Vec<Rect> = vec![];
        if let Some(((a, from), (b, to))) = cx.st.chat.marks() {
            for (i, r) in self.rows.range(a..=b) {
                let part: Range<u32> = if *i == a { from } else { 0 }..if *i == b { to } else { r.item.len };
                for q in r.item.rects(part) {
                    let q = px(q.offset(0.0, r.y), k);
                    // Words beside each other in one line are one piece.
                    match all.last_mut().filter(|l| l.y == q.y && l.h == q.h && q.x - l.right() < 8.0 * k && q.x >= l.x) {
                        Some(l) => l.w = l.w.max(q.right() - l.x),
                        None => all.push(q),
                    }
                }
            }
        }
        all.retain(|r| r.w >= 1.0);
        let kids = self.marks.Children()?;
        for p in self.marked.drain(all.len().min(self.marked.len())..) {
            kids.Remove(&p.visual)?;
        }
        let col = cx.st.pal.accent.alpha(0.3);
        for (i, r) in all.into_iter().enumerate() {
            match self.marked.get_mut(i) {
                Some(p) => {
                    if p.at(cx.now) != r {
                        p.corners(cx.gfx, r, 3.0 * k)?;
                        p.go(r, (0.0, 0.0), None, cx.now)?;
                    }
                }
                None => {
                    let p = Plate::new(cx.gfx, r, 3.0 * k, col, Some(&self.veil))?;
                    kids.InsertAtTop(&p.visual)?;
                    self.marked.push(p);
                }
            }
        }
        Ok(())
    }
    /// How many layers there are, and how many of them hold words that have just come.
    #[cfg(test)]
    pub fn layers(&self) -> (usize, usize) {
        (self.rows.values().map(|r| r.tiles.len()).sum(), self.rows.values().map(|r| r.fresh.len()).sum())
    }
}
/// How far a letter may reach over the end of its line.
const OVER: f32 = 4.0;

/// Slowly brighter and darker, for as long as it is there.
fn breathe(v: &SpriteVisual, still: bool) -> Result<()> {
    if still {
        return v.SetOpacity(0.6);
    }
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    let soft = c.CreateCubicBezierEasingFunction(windows_numerics::Vector2 { X: 0.4, Y: 0.0 }, windows_numerics::Vector2 { X: 0.6, Y: 1.0 })?;
    a.InsertKeyFrame(0.0, 0.25)?;
    a.InsertKeyFrameWithEasingFunction(0.5, 0.9, &soft)?;
    a.InsertKeyFrameWithEasingFunction(1.0, 0.25, &soft)?;
    a.SetDuration(span(Duration::from_millis(1500)))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    v.StartAnimation(h!("Opacity"), &a)
}
