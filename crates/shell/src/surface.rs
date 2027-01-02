//! A piece of glass together with what is in it. Painting happens only here; everything that
//! moves is handed to the compositor.
use crate::arrows::Arrows;
use crate::block::{Air, Block, Tiles};
use crate::canvas::Canvas;
use crate::cards::{self, How, Row};
use crate::clock::Clocks;
use crate::covers::Covers;
use crate::dial::{self, Dials};
use crate::faces::Faces;
use crate::fan::Fans;
use crate::flow::{pictures, Flow, Need, Turn};
use crate::fold::{come_after, leave, Fold, Gone};
use crate::gallery::Gallery;
use crate::layout::{self, Door};
use crate::level::{self, Level};
use crate::lifted::Lifted;
use crate::lights::Lights;
use crate::overlay::Panel;
use crate::packet::Packet;
use crate::peek::Peeks;
use crate::says::Says;
use crate::sheet::Sheet;
use crate::showcase::Showcase;
use crate::speech::Speech;
use crate::state::{Act, Field, Slide as Held, State, What};
use crate::swing::Swings;
use crate::ui::{draw_sprite, soft, Backdrop, Ctx, Drawn, Gauge, Line, Look, Out, Reveal, Role, Spot, Sprite, Ui, Word, Yield, COUNT, CROSS, LINE};
use crate::verses::Verses;
use crate::views;
use crate::views::bar::START;
use crate::whirl::Whirls;
use smooth_compose::butter;
use smooth_compose::flick::{Room, Shown};
use smooth_compose::glass::{fade, fade_along, go, put, scale, steer, sway, zoom, FOLDED, LATE, TURN};
use smooth_compose::melt::Melt;
use smooth_compose::painter::mix;
use smooth_compose::parts::{self, glide, Caret, End, Frame, Lens, Marquee, Slide, Timeline, Wave};
use smooth_compose::pieces::{hold, Picture, Veil};
use smooth_compose::play;
use smooth_compose::progress::Progress;
use smooth_compose::talk;
use smooth_compose::{Gfx, Glass, GlassStyle, Layer, Painter, Shape};
use smooth_core::centre::Thing;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Edge, Island, StartMotion};
use smooth_core::flow::stand;
use smooth_core::layout::carried;
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Manner, Motion, Spring, Style, GENTLE, SOFT};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What painting needs to know.
pub struct Cx<'a> {
    pub gfx: &'a Rc<Gfx>,
    pub st: &'a State,
    pub motion: Motion,
    pub ctx: Ctx,
    pub scale: f32,
    pub lens: &'a Lens,
    /// When all that moves together sets out.
    pub now: Instant,
}
impl Cx<'_> {
    /// The colours of what lies there.
    pub fn pal(&self) -> Palette {
        if self.ctx.night {
            self.st.night()
        } else {
            self.st.pal
        }
    }
}

/// Paint `l`, unless exactly that is on it already, or on another screen. `told`: what the rehearsal of it has returned.
fn paint_new(cx: &Cx, l: &Layer, told: Option<u64>, (w, h): (f32, f32), mut draw: impl FnMut(&mut Painter)) -> Result<()> {
    let mut same = false;
    if let Some(t) = told {
        same = l.holds(t) || l.share(t)?;
    }
    #[cfg(test)]
    proof::look(cx, told, same, (w, h), &mut draw)?;
    if same {
        return Ok(());
    }
    l.paint(w, h, cx.scale, &mut draw)?;
    if let Some(t) = told {
        l.is_now(t);
    }
    Ok(())
}
/// The same for one of the columns that begin at `cuts` and at the left edge, from left to right. The last one makes it whole.
fn paint_column(cx: &Cx, l: &Layer, told: Option<u64>, (w, h): (f32, f32), cuts: &[f32], n: usize, mut draw: impl FnMut(&mut Painter)) -> Result<()> {
    let x = if n == 0 { 0.0 } else { cuts[n - 1] };
    let part = rect(x, 0.0, cuts.get(n).copied().unwrap_or(w) - x, h);
    if n > 0 {
        l.touch(part, cx.scale, &mut draw)?;
    } else {
        l.paint(w, h, cx.scale, |p| {
            p.clip(part);
            draw(p);
            p.unclip();
        })?;
    }
    if let Some(t) = told.filter(|_| n == cuts.len()) {
        #[cfg(test)]
        proof::look(cx, told, false, (w, h), &mut draw)?;
        l.is_now(t);
    }
    Ok(())
}
/// Where to divide a strip, so that each column has one of the things in it that take long.
fn cuts(heavy: &[Rect], (y, h): (f32, f32)) -> Vec<f32> {
    /// Less than that is not worth a turn.
    const LEAST: f32 = 40.0;
    let mut v: Vec<f32> = heavy.iter().filter(|r| r.y < y + h && r.bottom() > y).map(|r| r.x).collect();
    v.sort_by(f32::total_cmp);
    v.dedup_by(|b, a| *b - *a < LEAST);
    v.drain(..v.len().min(1));
    v
}
/// Once somebody has begun with it, everything that is not painted again is compared with what it would have been, pixel by
/// pixel.
#[cfg(test)]
pub mod proof {
    use super::{Cx, Painter};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use windows::core::Result;
    #[derive(Default)]
    struct Proof {
        /// By what its rehearsal has returned.
        painted: HashMap<u64, Vec<u8>>,
        same: usize,
    }
    thread_local!(static ALL: RefCell<Option<Proof>> = const { RefCell::new(None) });
    pub fn begin() {
        ALL.set(Some(Proof::default()));
    }
    /// How often painting was saved, and looked right.
    pub fn end() -> usize {
        ALL.take().map_or(0, |p| p.same)
    }
    pub(super) fn look(cx: &Cx, told: Option<u64>, same: bool, (w, h): (f32, f32), draw: &mut impl FnMut(&mut Painter)) -> Result<()> {
        let Some(told) = told else { return Ok(()) };
        let Some(mut p) = ALL.take() else { return Ok(()) };
        let size = [w, h].map(|v| (v * cx.scale).ceil().max(1.0) as u32);
        let now = cx.gfx.offscreen(size[0], size[1], cx.scale, draw)?;
        if same {
            // The same thing painted twice may be one step lighter here and there.
            let off = p.painted[&told].iter().zip(&now).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off.is_none_or(|v| v <= 1), "it would look different by {off:?}, and was not painted: {w} by {h}");
            p.same += 1;
        }
        p.painted.insert(told, now);
        ALL.set(Some(p));
        Ok(())
    }
}

const TILE: f32 = 480.0;
/// A page that makes the panel so much wider or narrower has another order. The small month and the large one would be read
/// through each other, so what was there goes first.
const ANOTHER: f32 = 150.0;
/// Where strip `i` begins and how high it is. It ends on a whole pixel, or two strips would share one,
/// and what is translucent would show a line there.
pub fn strip(i: i32, total: f32, k: f32) -> (f32, f32) {
    let tile = tile(k);
    let y = i as f32 * tile;
    // A hair less than whole pixels, as layers round up.
    (y, (tile - 0.01 / k).min(total - y).max(1.0))
}
pub fn tile(k: f32) -> f32 {
    (TILE * k).round() / k
}
/// How much an icon grows right under the pointer.
const GROWTH: f32 = 1.4;
/// In the dock an icon only answers the pointer; it never reaches over the edge.
const DOCK_GROWTH: f32 = 1.18;
const DOCK_ICON: f32 = 34.0;
const DOCK_LEAP: f32 = 5.0;
/// Where icons do not grow, the one that is pointed at rises so far.
const LIFT: f32 = 2.0;

/// How much an icon this high grows under the pointer.
fn growth(st: &State, still: bool, icon: f32) -> f32 {
    match (st.cfg.bar.magnify && !still, st.cfg.bar.dock()) {
        (false, _) => 1.0,
        (_, true) => DOCK_GROWTH.min(DOCK_ICON / icon).max(1.0),
        _ => GROWTH,
    }
}
/// How far the mark of Start may leave its square without being cut off or touching its neighbour, as large as either of
/// them gets.
fn air(st: &State, still: bool, icon: f32) -> Air {
    let (dock, k) = (st.cfg.bar.dock(), growth(st, still, icon));
    // Between the two both have grown a little less than right under the pointer.
    let side = views::bar::slot(st) / (1.0 + (k - 1.0) * 0.86) - icon - 1.0;
    if dock {
        // It stands one unit above the middle of the strip, and grows around its own.
        let half = layout::strip(st) / 2.0;
        return Air { up: (half - 1.0) / k - icon / 2.0, down: (half + 1.0) / k - icon / 2.0, side };
    }
    // An island is free on one side. On the other is the edge of the screen, and towards that it stands still.
    let edge = (views::bar::H - icon) / 2.0 + layout::MARGIN - 4.0;
    match st.cfg.bar.edge {
        Edge::Bottom => Air { down: edge / k, side, ..Air::FREE },
        Edge::Top => Air { up: edge / k, side, ..Air::FREE },
    }
}

pub fn px(r: Rect, k: f32) -> Rect {
    let (x, y) = ((r.x * k).round(), (r.y * k).round());
    rect(x, y, (r.right() * k).round() - x, (r.bottom() * k).round() - y)
}

/// One of the clickable places of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Chrome(usize),
    Body(usize),
}

/// The scrolled part. It is painted in strips, and only the ones near the view exist.
struct Body {
    clip: ContainerVisual,
    scroller: ContainerVisual,
    flow: Flow,
    strips: BTreeMap<i32, Layer>,
    hover: Ground,
    ring: Option<Frame>,
    focus: Option<Frame>,
    caret: Option<Caret>,
    /// The field that is in.
    typing: Option<Field>,
    thumb: SpriteVisual,
    /// Place and size of the view on the page, and how far the scrolling is, in pixels.
    place: [Animated; 4],
    roll: Animated,
    area: Rect,
    total: f32,
    scroll: f32,
    staged: bool,
    hidden: Buttons,
    tiles: Tiles,
    gallery: Option<Gallery>,
    faces: Faces,
    lights: Lights,
    clock: Clocks,
    /// The words of the song.
    verses: Option<Verses>,
    /// A conversation.
    speech: Option<Speech>,
    /// Only one strip is painted at a time and none along with the page, and what all of it was told to look like, for later.
    sparing: bool,
    /// How far the rows on show have moved down since the last time, because something came above them.
    stays: f32,
    told: Option<u64>,
    /// The strip of which only the first so many columns are painted.
    begun: Option<(i32, usize)>,
    /// Things of their own that lie on it come after it is painted, as it comes in the place of another one, and since when.
    owes: Option<(Manner, Instant)>,
    out: Out,
}

/// Half of a change: painted, but not shown yet.
struct Ready {
    turn: Turn,
    need: Need,
    old: Vec<Picture>,
    /// It begins somewhere else.
    jumps: bool,
    /// The view on it is somewhere else at once, and by how much what was there is further on in it.
    apart: Option<(f32, f32)>,
    /// Nobody sees it for a moment, and there is only room for it.
    later: bool,
}

impl Body {
    fn new(cx: &Cx, host: &ContainerVisual, area: Rect, total: f32, staged: bool) -> Result<Body> {
        let c = &cx.gfx.compositor;
        let k = cx.scale;
        let a = px(area, k);
        let clip = c.CreateContainerVisual()?;
        clip.SetOffset(Vector3 { X: a.x, Y: a.y, Z: 0.0 })?;
        clip.SetSize(Vector2 { X: a.w, Y: a.h })?;
        clip.SetClip(&c.CreateInsetClip()?)?;
        let scroller = c.CreateContainerVisual()?;
        clip.Children()?.InsertAtTop(&scroller)?;
        let flow = Flow::new(cx, &scroller, Some(Veil::new(cx.gfx, &clip, &scroller, 26.0 * k)?))?;
        let hover = Ground::new(cx)?;
        scroller.Children()?.InsertBelow(&hover.visual, &flow.over)?;
        let thumb = c.CreateSpriteVisual()?;
        thumb.SetBrush(&c.CreateColorBrushWithColor(smooth_compose::glass::ui_color(cx.pal().faint))?)?;
        thumb.SetOpacity(0.0)?;
        clip.Children()?.InsertAtTop(&thumb)?;
        host.Children()?.InsertAtTop(&clip)?;
        let place = [a.x, a.y, a.w, a.h].map(Animated::new);
        Ok(Body {
            clip,
            scroller,
            flow,
            strips: BTreeMap::new(),
            hover,
            ring: None,
            focus: None,
            caret: None,
            typing: None,
            thumb,
            place,
            roll: Animated::new(0.0),
            area,
            total,
            scroll: 0.0,
            staged,
            hidden: Buttons::default(),
            tiles: Tiles::default(),
            gallery: None,
            faces: Faces::default(),
            lights: Lights::default(),
            clock: Clocks::default(),
            verses: None,
            speech: None,
            sparing: false,
            stays: 0.0,
            told: None,
            begun: None,
            owes: None,
            out: Out::default(),
        })
    }
    /// The first and the last strip that are wanted.
    fn range(total: f32, view: f32, scroll: f32, k: f32) -> (i32, i32) {
        let tile = tile(k);
        let last = ((total / tile).ceil() as i32 - 1).max(0);
        let at = |y: f32| ((y / tile).floor() as i32).clamp(0, last);
        (at(scroll - tile * 0.5), at(scroll + view + tile * 0.5))
    }
    /// Not all that is wanted is painted.
    fn lacks(&self, k: f32) -> bool {
        let (from, to) = Self::range(self.total, self.area.h, self.scroll, k);
        (from..=to).any(|i| self.begun.is_some_and(|b| b.0 == i) || self.strips.get(&i).is_none_or(|l| l.stale()))
    }
    /// Something of its own that lies on it is still to come.
    fn owes(&self) -> bool {
        self.owes.is_some()
            && (self.tiles.len() < self.out.tiles.len() || self.out.gallery.is_some() && self.gallery.as_ref().is_none_or(|g| g.dark) || self.out.clock.is_some() && !self.clock.is_there())
    }
    /// How they come: all of them together, whichever is painted first.
    fn owed(&self) -> Option<Manner> {
        self.owes.map(|(m, since)| Manner { gap: m.gap.saturating_sub(since.elapsed()), ..m })
    }
    /// One thing of what is left.
    fn rest(&mut self, cx: &Cx, w: &What, gone: &mut Gone) -> Result<()> {
        if self.lacks(cx.scale) {
            self.sparing = true;
            let done = self.paint(cx, w, false, self.told);
            self.sparing = false;
            return done;
        }
        let late = self.owed();
        if self.tiles.len() < self.out.tiles.len() {
            self.set_tiles(cx, late, self.tiles.len() + 1)
        } else if self.out.gallery.is_some() && self.gallery.as_ref().is_none_or(|g| g.dark) {
            self.themes(cx, late, true)
        } else {
            self.clock.update(cx, &self.scroller, self.out.clock.as_ref(), (0.0, 0.0), None, Instant::now(), false, gone)
        }
    }
    /// What would be painted if it stood at `scroll`.
    fn rehearse(cx: &Cx, w: &What, area: Rect, total: f32, scroll: f32) -> Result<(Out, u64)> {
        let (from, to) = Self::range(total, area.h, scroll, cx.scale);
        let t = tile(cx.scale);
        let seen = rect(0.0, from as f32 * t, area.w, (to - from + 1) as f32 * t);
        let mut out = Out::default();
        let told = cx.gfx.rehearse(area.w, total, cx.scale, seen, |p| {
            let mut ui = Ui::staged(p, cx.st, cx.ctx);
            views::body(&mut ui, w);
            out = ui.done();
        })?;
        Ok((out, told))
    }
    /// Paint the list as it is now. Nothing of it moves before `show_all`.
    #[allow(clippy::too_many_arguments)]
    fn prepare(&mut self, cx: &Cx, w: &What, (area, total): (Rect, f32), begin: f32, swap: bool, first: bool, dir: (i32, i32), still: bool, manner: Manner, on: Option<Spring>) -> Result<Ready> {
        let (k, now) = (cx.scale, Instant::now());
        let limit = (total - area.h).max(0.0);
        // Another list starts at its top or where it was left, unless it is the same one a step further.
        let mut scroll = if swap || first { begin.min(limit) } else { (self.scroll + self.stays).clamp(0.0, limit) };
        let (mut out, mut told) = (Out::default(), None);
        let mut rehearse = |scroll| -> Result<Out> {
            let (out, all) = Self::rehearse(cx, w, area, total, scroll)?;
            told = Some(all);
            Ok(out)
        };
        if self.staged {
            out = rehearse(scroll)?;
            if let Some(r) = out.about.filter(|_| swap) {
                scroll = stand(self.scroll, r, area.h, total);
                if Self::range(total, area.h, scroll, k) != Self::range(total, area.h, 0.0, k) {
                    out = rehearse(scroll)?;
                }
            }
        }
        let jumps = swap || scroll != self.scroll;
        let tall = area.h.max(self.area.h) * k;
        // What closes on a page that stays was open a moment ago, and what is below may come as far as that.
        let far = if swap { area.h * k } else { tall } * 0.75;
        let mut turn = Turn::new(cx, &mut out, manner, on, rect(0.0, (scroll * k).round(), area.w * k, tall), far);
        (turn.swap, turn.first, turn.dir) = (swap, first, dir);
        let (from, to) = Self::range(total, area.h, scroll, k);
        turn.drawn = px(rect(0.0, from as f32 * tile(k), area.w, (to - from + 1) as f32 * tile(k)), k);
        turn.typing(self.out.brisk);
        let a = px(area, k);
        let apart = (swap && still && !turn.brisk).then(|| (self.place[0].value(now) - a.x, self.place[1].value(now) - a.y));
        let (x, y) = apart.unwrap_or_default();
        // What was there may be seen beyond it.
        turn.view = rect(turn.view.x + x.min(0.0), turn.view.y + y.min(0.0), turn.view.w + x.abs(), turn.view.h + y.abs());
        let by = (x, y + if jumps { (scroll * k).round() - self.roll.value(now) } else { 0.0 });
        let need = if self.staged { self.flow.need(&turn, by, now) } else { Need::Nothing };
        let mut old = vec![];
        if need == Need::Both {
            old = self.pictures(k)?;
            self.strips.values().for_each(|l| l.afresh());
        }
        (self.area, self.total, self.scroll) = (area, total, scroll);
        if told.is_some() {
            self.out = out;
        }
        // What comes in the place of another page is dark until that is gone.
        let later = !self.sparing && need == Need::Both && swap && !first && !turn.brisk && !manner.gap.is_zero();
        if later {
            for i in from..=to {
                let h = strip(i, total, k).1;
                self.strip(cx, i, |l| l.room(area.w, h, k))?;
            }
            self.told = told;
        } else if self.sparing {
            self.told = told;
        } else {
            self.paint(cx, w, true, told)?;
        }
        Ok(Ready { turn, need, old, jumps, apart, later })
    }
    fn pictures(&self, k: f32) -> Result<Vec<Picture>> {
        pictures(self.strips.iter().map(|(i, l)| (l, (*i as f32 * tile(k) * k).round())))
    }
    /// `by`: how much further on the page this is as long as nothing moves.
    fn show_all(&mut self, cx: &Cx, r: Ready, by: (f32, f32), at: Instant, gone: &mut Gone) -> Result<()> {
        let k = cx.scale;
        let a = px(self.area, k);
        let mut r = r;
        if r.apart.is_some() {
            self.stand(a, r.turn.manner.leave, at)?;
        }
        for (i, (((s, to), by), name)) in self.place.iter_mut().zip([a.x, a.y, a.w, a.h]).zip([by.0, by.1, 0.0, 0.0]).zip([h!("Offset.X"), h!("Offset.Y"), h!("Size.X"), h!("Size.Y")]).enumerate() {
            if s.target() != to || by != 0.0 {
                let (x, speed) = s.at(at);
                *s = Animated::launch(at, x + by, speed, to, r.turn.on);
                steer(&self.clip, name, s, at)?;
                if i < 2 && !r.turn.brisk {
                    (r.turn.drift[i].0, r.turn.drift[i].1) = (to - x - by, -speed);
                }
            }
        }
        if let Some(v) = self.flow.veil() {
            v.total(self.total * k)?;
        }
        let mut by = r.apart.unwrap_or_default();
        if r.jumps {
            let to = (self.scroll * k).round();
            by.1 += to - self.roll.value(at);
            self.roll.set(to);
            glide(&self.scroller, 0.0, -to, None)?;
        }
        self.hover.shift(by.0, by.1)?;
        for f in [self.ring.as_ref(), self.focus.as_ref()].into_iter().flatten() {
            f.shift(by.0, by.1)?;
        }
        self.mark(k, None)?;
        let new = if r.need == Need::Both { self.pictures(k)? } else { vec![] };
        let whole = self.strips.values().map(|l| l.visual.cast()).collect::<Result<_>>()?;
        let (on, late) = (r.turn.on, r.turn.swap && !r.turn.brisk && r.turn.on.is_some());
        let (m, first) = (r.turn.manner, r.turn.first);
        self.flow.turn(cx, r.turn, r.need, by, at, &r.old, &new, whole)?;
        for v in self.hidden.update(cx, &self.scroller, &self.out, self.flow.veil())? {
            self.flow.dismiss(v.cast()?, &self.scroller, if late { m.leave } else { Duration::ZERO })?;
        }
        // What is still to come comes in the same way if something else changes before that.
        let comes = if self.owes() && !r.later { self.owed() } else { late.then_some(m) };
        self.owes = r.later.then_some((m, Instant::now()));
        if !r.later || self.tiles.len() > 0 {
            self.set_tiles(cx, comes, self.out.tiles.len())?;
        }
        if !r.later || self.gallery.is_some() {
            self.themes(cx, comes, false)?;
        }
        self.faces.update(cx, &self.scroller, &self.out.faces, by, on, at, first, self.flow.veil(), gone)?;
        if !r.later || self.clock.is_there() {
            self.clock.update(cx, &self.scroller, self.out.clock.as_ref(), by, on, at, first, gone)?;
        }
        self.lights.update(cx, &self.scroller, &self.out.lights, by, on, at, first, self.flow.veil(), gone)?;
        self.words(cx, by, late.then_some(m))?;
        self.speak(cx, by, late.then_some(m))?;
        self.frames(cx, by.1, on, late.then_some(m))
    }
    /// The first so many of the tiles.
    fn set_tiles(&mut self, cx: &Cx, late: Option<Manner>, first: usize) -> Result<()> {
        let (new, over) = self.tiles.update(cx, &self.scroller, &self.out.tiles[..first], self.flow.veil())?;
        if let Some(m) = late {
            new.iter().try_for_each(|v| fade(v, Some(0.0), 1.0, m.enter, m.gap))?;
        }
        over.into_iter().try_for_each(|v| self.flow.dismiss(v.cast()?, &self.scroller, late.map_or(Duration::ZERO, |m| m.leave)))
    }
    /// The gallery of the themes, right above what is painted. `few`: a slide at a time.
    fn themes(&mut self, cx: &Cx, late: Option<Manner>, few: bool) -> Result<()> {
        let Some(stage) = self.out.gallery else {
            return self.gallery.take().map_or(Ok(()), |g| self.flow.dismiss(g.visual.cast()?, &self.scroller, late.map_or(Duration::ZERO, |m| m.leave)));
        };
        if self.gallery.is_none() {
            let mut g = Gallery::new(cx, &stage)?;
            self.scroller.Children()?.InsertBelow(&g.visual, &self.hover.visual)?;
            if late.is_some() {
                g.visual.SetOpacity(0.0)?;
                g.dark = true;
            }
            self.gallery = Some(g);
        }
        let g = self.gallery.as_mut().unwrap();
        if g.update(cx, stage, self.flow.veil(), few)? && std::mem::take(&mut g.dark) {
            let (time, wait) = late.map_or_else(Default::default, |m| (m.enter, m.gap));
            fade(&g.visual, Some(0.0), 1.0, time, wait)?;
        }
        Ok(())
    }
    /// Bring the words of the song to what the page says. They fade in where their place is.
    /// `by`: how much further on the page those of before are.
    fn words(&mut self, cx: &Cx, by: (f32, f32), late: Option<Manner>) -> Result<()> {
        let plan = self.out.verses.clone();
        if let Some(v) = self.verses.take_if(|v| plan.as_ref().is_none_or(|p| !v.are(cx.st.lyrics.turn, p))) {
            v.leave(cx, &mut self.flow, &self.scroller, by, late.map_or(cx.motion.content_out(), |m| m.leave))?;
        }
        let Some(plan) = plan else { return Ok(()) };
        match &mut self.verses {
            Some(v) => v.light(cx, false),
            None => {
                self.verses = Some(Verses::new(cx, &self.clip, &self.scroller, plan, self.scroll, Some(late.map_or(Duration::ZERO, |m| m.gap)))?);
                Ok(())
            }
        }
    }
    /// The same for a conversation.
    fn speak(&mut self, cx: &Cx, by: (f32, f32), late: Option<Manner>) -> Result<()> {
        let sheet = self.out.sheet.clone();
        if let Some(s) = self.speech.take_if(|s| sheet.as_ref().is_none_or(|n| !s.is(cx, n))) {
            s.leave(&mut self.flow, &self.scroller, by, late.map_or(cx.motion.content_out(), |m| m.leave))?;
        }
        let Some(sheet) = sheet else { return Ok(()) };
        if let Some(s) = &mut self.speech {
            s.update(cx, sheet, self.area.h)?;
            return s.go(cx, self.scroll);
        }
        self.speech = Some(Speech::new(cx, &self.clip, &self.scroller, sheet, self.scroll, self.area.h, late.map_or(Duration::ZERO, |m| m.gap))?);
        Ok(())
    }
    /// More of an answer has come. Only that is painted, and the view stays at the end if it was there. `false`: there is
    /// something else on the page now than words.
    fn write(&mut self, cx: &Cx, w: &What) -> Result<bool> {
        let end = self.at_end();
        let (Some(s), Some(was)) = (&mut self.speech, &self.out.sheet) else { return Ok(false) };
        let now = cx.st.chat.sheet(&cx.gfx.shared, was.w);
        if !s.is(cx, &now) || !same_page(was, &now) {
            return Ok(false);
        }
        s.update(cx, now.clone(), self.area.h)?;
        self.out.sheet = Some(now.clone());
        if now.total != self.total {
            self.total = now.total;
            if let Some(v) = self.flow.veil() {
                v.total(self.total * cx.scale)?;
            }
            if end {
                self.follow(cx, w)?;
            } else {
                self.paint(cx, w, false, None)?;
                self.mark(cx.scale, None)?;
            }
        }
        Ok(true)
    }
    /// Whether the end of the page is to be seen.
    fn at_end(&self) -> bool {
        self.scroll >= self.limit() - 12.0
    }
    /// Go along with the end of the page, without a word about it.
    fn follow(&mut self, cx: &Cx, w: &What) -> Result<()> {
        self.scroll = self.limit();
        self.paint(cx, w, false, None)?;
        let (to, on) = ((self.scroll * cx.scale).round(), cx.motion.follow().map(|s| Spring::new(s.omega * 0.6, 1.0)));
        self.roll.go(Instant::now(), to, on);
        glide(&self.scroller, 0.0, -to, on)?;
        if let Some(s) = &mut self.speech {
            s.go(cx, self.scroll)?;
        }
        self.mark(cx.scale, on)
    }
    /// The song goes on. `go`: to the line that is sung.
    fn sing(&mut self, cx: &Cx, w: &What, go: bool) -> Result<()> {
        let Some(v) = &mut self.verses else { return Ok(()) };
        v.light(cx, false)?;
        let to = cx.st.lyrics.near();
        match self.out.verses.as_ref().filter(|_| go).map(|p| p.scroll(to)) {
            Some(to) => self.stride(cx, w, to, None),
            None => Ok(()),
        }
    }
    /// The page is there at once, and the lines on it come after. `hand`: somebody scrolls, and this is how it follows.
    fn stride(&mut self, cx: &Cx, w: &What, to: f32, hand: Option<Option<Spring>>) -> Result<()> {
        let to = to.clamp(0.0, self.limit());
        if to == self.scroll {
            return Ok(());
        }
        let was = (self.scroll * cx.scale).round();
        self.scroll = to;
        self.paint(cx, w, false, None)?;
        let at = (to * cx.scale).round();
        self.roll.set(at);
        glide(&self.scroller, 0.0, -at, None)?;
        let Some(v) = &mut self.verses else { return Ok(()) };
        v.go(cx, to, at - was, hand)?;
        v.light(cx, false)
    }
    /// The view is at `to` at once: only light changes in it. What was seen beyond stays in sight until it is gone.
    fn stand(&mut self, to: Rect, time: Duration, at: Instant) -> Result<()> {
        let [x, y, w, h] = self.place.map(|s| s.value(at));
        for ((s, to), name) in self.place.iter_mut().zip([to.x, to.y, to.w, to.h]).zip([h!("Offset.X"), h!("Offset.Y"), h!("Size.X"), h!("Size.Y")]) {
            s.set(to);
            steer(&self.clip, name, s, at)?;
        }
        // It is open as far as the old one was, that is, larger than itself, until all that has faded.
        let edge = self.clip.Compositor()?.CreateInsetClip()?;
        let (above, below) = (to.y - y, y + h - to.bottom());
        for (side, over) in [(h!("LeftInset"), to.x - x), (h!("TopInset"), above), (h!("RightInset"), x + w - to.right()), (h!("BottomInset"), below)] {
            hold(&edge, side, -over.max(0.0), time)?;
        }
        self.clip.SetClip(&edge)?;
        self.flow.veil().map_or(Ok(()), |v| v.open(above.max(0.0), below.max(0.0), time))
    }
    /// `told`: what the rehearsal of all of it has returned.
    fn paint(&mut self, cx: &Cx, w: &What, again: bool, told: Option<u64>) -> Result<()> {
        let k = cx.scale;
        let (from, to) = Self::range(self.total, self.area.h, self.scroll, k);
        let kids = self.scroller.Children()?;
        self.told = told;
        self.strips.retain(|i, l| {
            let keep = (from - !again as i32..=to + !again as i32).contains(i);
            if !keep {
                let _ = kids.Remove(&l.visual);
            }
            keep
        });
        self.begun = self.begun.filter(|b| !again && self.strips.contains_key(&b.0));
        for i in from..=to {
            let there = self.strips.get(&i).is_some_and(|l| !l.stale());
            let begun = self.begun.filter(|b| there && b.0 == i).map(|b| b.1);
            if there && !again && begun.is_none() {
                continue;
            }
            let (y, h) = strip(i, self.total, k);
            let (area, total, staged) = (self.area, self.total, self.staged);
            let mine = told.map(|t| mix(t, i as u64));
            let mut out = None;
            let draw = |p: &mut Painter| {
                p.inner(rect(0.0, -y, area.w, total), |p| {
                    let mut ui = if staged { Ui::staged(p, cx.st, cx.ctx) } else { Ui::new(p, cx.st, cx.ctx) };
                    views::body(&mut ui, w);
                    out = Some(ui.done());
                })
            };
            let cuts = if self.sparing { cuts(&self.out.heavy, (y, h)) } else { vec![] };
            let n = begun.unwrap_or(0);
            if n < cuts.len() || n > 0 && n == cuts.len() {
                self.strip(cx, i, |l| paint_column(cx, l, mine, (area.w, h), &cuts, n, draw))?;
                self.begun = (n < cuts.len()).then_some((i, n + 1));
            } else {
                self.strip(cx, i, |l| paint_new(cx, l, mine, (area.w, h), draw))?;
                self.begun = self.begun.filter(|b| b.0 != i);
            }
            self.out = out.unwrap_or(std::mem::take(&mut self.out));
            if self.sparing {
                break;
            }
        }
        Ok(())
    }
    /// Let `fill` have strip `i`, which gets its place if it is new.
    fn strip(&mut self, cx: &Cx, i: i32, fill: impl FnOnce(&Layer) -> Result<()>) -> Result<()> {
        let fresh = !self.strips.contains_key(&i);
        if fresh {
            self.strips.insert(i, cx.gfx.layer()?);
        }
        let l = &self.strips[&i];
        fill(l)?;
        if fresh {
            let top = (i as f32 * tile(cx.scale) * cx.scale).round();
            l.visual.SetOffset(Vector3 { X: 0.0, Y: top, Z: 0.0 })?;
            if let Some(v) = self.flow.veil() {
                v.over(l, top)?;
            }
            self.scroller.Children()?.InsertAbove(&l.visual, self.flow.below())?;
        }
        Ok(())
    }
    /// What moves on top of it. `by`: how much further on the page it was painted before.
    fn frames(&mut self, cx: &Cx, by: f32, on: Option<Spring>, late: Option<Manner>) -> Result<()> {
        let k = cx.scale;
        let kids = self.scroller.Children()?;
        let first = self.ring.is_none();
        match self.out.ring {
            Some((r, q)) => {
                if self.ring.is_none() {
                    let f = Frame::new(cx.gfx, (2.0 * k).round(), cx.pal().chosen)?;
                    kids.InsertAtTop(&f.visual)?;
                    self.ring = Some(f);
                }
                let f = self.ring.as_ref().unwrap();
                let r = px(r, k);
                if let (true, Some(m)) = (first, late) {
                    // It stands still with what it lies on, whatever the list does.
                    let [(x, _), (y, _)] = self.flow.drift;
                    f.go(r.offset(x, y), q * k, None, Duration::ZERO)?;
                    f.go(r, q * k, on, Duration::ZERO)?;
                    fade(&f.visual, Some(0.0), 1.0, m.enter, m.gap)?;
                } else {
                    f.go(r, q * k, cx.motion.ring(), Duration::ZERO)?;
                }
            }
            None => {
                if let Some(f) = self.ring.take() {
                    self.flow.dismiss(f.visual.cast()?, &self.scroller, late.map_or(Duration::ZERO, |m| m.leave))?;
                }
            }
        }
        caret(cx, &kids, &mut self.caret, &mut self.typing, (self.out.caret, self.out.caret_late), (0.0, by), on, None, late)
    }
    /// Scroll no further than it takes to see all of `r`.
    fn show(&mut self, cx: &Cx, w: &What, r: Rect) -> Result<()> {
        // The mixer is small, and nobody wants to wait for it.
        let k = if *w == crate::trumpet::PANEL { 2.0 } else { 1.0 };
        let spring = cx.motion.follow().map(|s| Spring::new(s.omega * k, 1.0));
        // Clear of the edges, where everything fades. At the top the heading above it comes along.
        const EDGE: f32 = 24.0;
        if r.y < 60.0 {
            self.go(cx, w, 0.0, spring)
        } else if r.y - EDGE < self.scroll {
            self.go(cx, w, r.y - EDGE, spring)
        } else if r.bottom() + EDGE > self.scroll + self.area.h {
            // Of something longer than the view the beginning.
            self.go(cx, w, (r.bottom() + EDGE - self.area.h).min(r.y - EDGE), spring)
        } else {
            Ok(())
        }
    }
    fn limit(&self) -> f32 {
        (self.total - self.area.h).max(0.0)
    }
    /// Put the mark on the right edge where the scrolling has got to.
    fn mark(&self, k: f32, spring: Option<Spring>) -> Result<()> {
        let h = (self.area.h * self.area.h / self.total.max(1.0)).max(24.0);
        let y = (self.area.h - h) * self.scroll / self.limit().max(1.0);
        self.thumb.SetSize(Vector2 { X: (3.0 * k).round(), Y: h * k })?;
        glide(&self.thumb, ((self.area.w - 4.0) * k).round(), y * k, spring)
    }
    fn go(&mut self, cx: &Cx, w: &What, to: f32, spring: Option<Spring>) -> Result<()> {
        let to = to.clamp(0.0, self.limit());
        if to == self.scroll {
            return Ok(());
        }
        if self.verses.is_some() {
            self.stride(cx, w, to, Some(spring))?;
        } else {
            self.scroll = to;
            self.paint(cx, w, false, None)?;
            let to = (to * cx.scale).round();
            self.roll.go(Instant::now(), to, spring);
            glide(&self.scroller, 0.0, -to, spring)?;
        }
        if let Some(s) = &mut self.speech {
            s.go(cx, self.scroll)?;
        }
        // Show for a moment where we are.
        self.mark(cx.scale, spring)?;
        let a = cx.gfx.compositor.CreateScalarKeyFrameAnimation()?;
        for (t, v) in [(0.1, 1.0), (0.6, 1.0), (1.0, 0.0)] {
            a.InsertKeyFrame(t, v)?;
        }
        a.SetDuration(smooth_compose::glass::span(Duration::from_millis(900)))?;
        self.thumb.StartAnimation(h!("Opacity"), &a)
    }
    /// Begin where the page before this one had got to.
    fn resume(&mut self, cx: &Cx, w: &What, at: f32) -> Result<()> {
        self.scroll = at.clamp(0.0, self.limit());
        self.paint(cx, w, false, None)?;
        self.roll.set((self.scroll * cx.scale).round());
        glide(&self.scroller, 0.0, -self.roll.target(), None)?;
        if let Some(s) = &mut self.speech {
            s.go(cx, self.scroll)?;
        }
        self.mark(cx.scale, None)
    }
}

/// How far the row somebody looks at has moved within its list: the first one that is still there. At the very top one stays at the top.
fn stays(old: &[(u64, f32)], new: &[(u64, f32)], scroll: f32) -> f32 {
    if scroll <= 1.0 || old.is_empty() || new.is_empty() || old == new {
        return 0.0;
    }
    let at: HashMap<u64, f32> = new.iter().copied().collect();
    old.iter().filter(|r| r.1 >= scroll).chain(old.iter().rev().filter(|r| r.1 < scroll)).find_map(|(id, y)| Some(at.get(id)? - y)).unwrap_or(0.0)
}
/// Between the words stands what stood there before.
fn same_page(a: &Sheet, b: &Sheet) -> bool {
    a.stands == b.stands
}

/// Put the caret where it belongs. While its field is on its way, it goes along; `by` as for the page. `late`: a new
/// field appears first. `ride`: how it goes along with the glass while somebody types.
#[allow(clippy::too_many_arguments)]
fn caret(
    cx: &Cx,
    kids: &VisualCollection,
    slot: &mut Option<Caret>,
    typing: &mut Option<Field>,
    (to, wait): (Option<Rect>, u16),
    by: (f32, f32),
    on: Option<Spring>,
    ride: Option<([Animated; 2], Spring)>,
    late: Option<Manner>,
) -> Result<()> {
    let Some(r) = to.map(|r| px(r, cx.scale)) else {
        *typing = None;
        return slot.take().map_or(Ok(()), |c| kids.Remove(&c.visual));
    };
    let same = std::mem::replace(typing, cx.st.field) == cx.st.field;
    let was = slot.as_ref().filter(|_| same).map(|c| c.visual.Offset()).transpose()?;
    if slot.is_none() {
        *slot = Some(Caret::new(cx.gfx, cx.pal().accent)?);
        kids.InsertAtTop(&slot.as_ref().unwrap().visual)?;
    }
    let c = slot.as_ref().unwrap();
    let after = late.map_or(Duration::ZERO, |m| m.leave).max(crate::ui::wait(wait, true));
    c.place(r, if was.is_none() && !cx.motion.reduced { after } else { Duration::ZERO })?;
    if let Some((way, on)) = ride {
        let now = Instant::now();
        for (a, (to, name)) in way.iter().zip([(r.x.round(), h!("Offset.X")), (r.y.round(), h!("Offset.Y"))]) {
            let (x, speed) = a.at(now);
            steer(&c.visual, name, &Animated::launch(now, to + x, speed, to, Some(on)), now)?;
        }
        return Ok(());
    }
    // To the side it goes only with a page that gets wider: a letter more is there at once.
    match was.map(|w| (if by.0 == 0.0 { 0.0 } else { r.x.round() - w.X - by.0 }, r.y.round() - w.Y - by.1)) {
        Some((dx, dy)) if dx.abs().max(dy.abs()) >= 1.0 => c.along(dx, dy, on),
        _ => Ok(()),
    }
}

/// The light behind what is pointed at. It glides to a neighbour that is alike. Anywhere else it goes out here while
/// another one comes on there, so it never jumps, however quick the hand is.
struct Ground {
    visual: ContainerVisual,
    all: [Frame; 3],
    /// Which of them it is, and where that was last.
    on: Cell<(usize, Option<Rect>)>,
}
impl Ground {
    fn new(cx: &Cx) -> Result<Ground> {
        let visual = cx.gfx.compositor.CreateContainerVisual()?;
        let make = || Frame::new(cx.gfx, 0.0, cx.pal().glow);
        let all = [make()?, make()?, make()?];
        for f in &all {
            visual.Children()?.InsertAtTop(&f.visual)?;
        }
        Ok(Ground { visual, all, on: Cell::new((0, None)) })
    }
    fn now(&self) -> &Frame {
        &self.all[self.on.get().0]
    }
    fn at(&self) -> Option<Rect> {
        self.now().at()
    }
    /// `on`: how it glides there, if it does.
    fn go(&self, r: Rect, radius: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let (i, last) = self.on.get();
        // Back where it has just gone out it turns around.
        let stays = if self.at().is_some() { on.is_some() || last == Some(r) } else { last == Some(r) };
        if !stays {
            self.now().hide(time)?;
        }
        self.on.set((if stays { i } else { (i + 1) % self.all.len() }, Some(r)));
        self.now().go(r, radius, on, time)
    }
    fn hide(&self, time: Duration) -> Result<()> {
        self.now().hide(time)
    }
    fn shift(&self, dx: f32, dy: f32) -> Result<()> {
        let (i, last) = self.on.get();
        self.on.set((i, last.map(|r| r.offset(dx, dy))));
        self.now().shift(dx, dy)
    }
}

/// A sprite on screen. The outer part glides to its place, and shrinks and fades when it comes or goes. In it, a
/// picture has one that grows under the pointer, and in there the picture itself, which gives way and hops.
struct Live {
    sprite: Sprite,
    slide: Slide,
    pic: Option<Layer>,
    dot: Option<Frame>,
    /// The line the dot has turned into.
    line: Option<Progress>,
    /// An icon of the notification area, and the picture it has on every screen.
    small: Option<Shown>,
    /// The mark of Start. The picture is empty then, and only holds it.
    block: Option<Block>,
    packet: Option<Packet>,
    /// What grows under the pointer, or rises, and whether it has.
    answer: Option<ContainerVisual>,
    raised: bool,
}
impl Live {
    /// The dot under an icon is the one of `s` from now on. While its app says how far it is, a line grows out of it, and draws together
    /// into it again.
    fn dot(&mut self, cx: &Cx, s: &Sprite, fresh: bool, gone: &mut Gone) -> Result<()> {
        let (Drawn::Dot(col, load), Some(d)) = (&s.draw, &self.dot) else { return Ok(()) };
        let r = px(s.r, cx.scale);
        // Where it lies on its slide, whose middle is that of the dot.
        let at = rect(r.x - (s.r.cx() * cx.scale).round() + (DOT * cx.scale).round(), 0.0, r.w, r.h);
        let time = cx.motion.content_in();
        if self.sprite.draw != s.draw || fresh {
            let quiet = if load.is_some() { col.alpha(0.0) } else { *col };
            d.color(quiet, if fresh { Duration::ZERO } else { time })?;
        }
        let was = d.at().map_or(0.0, |r| r.w);
        d.go(at, r.h / 2.0, cx.motion.follow(), Duration::ZERO)?;
        let Some(load) = load else {
            if let Some(l) = self.line.take() {
                l.leave(r.w / l.size().0, cx.motion.follow(), time)?;
                gone.push((self.slide.visual.clone(), l.visual.cast()?, Instant::now() + time + LATE));
            }
            return Ok(());
        };
        if self.line.as_ref().is_some_and(|l| l.size() != (r.w, r.h)) {
            // Icons of another size.
            if let Some(l) = self.line.take() {
                self.slide.visual.Children()?.Remove(&l.visual)?;
            }
        }
        let new = self.line.is_none();
        if new {
            let l = Progress::new(cx.gfx, (r.w, r.h))?;
            l.visual.SetOffset(Vector3 { X: at.x, Y: 0.0, Z: 0.0 })?;
            self.slide.visual.Children()?.InsertAtTop(&l.visual)?;
            self.line = Some(l);
        }
        // What fills glides slower than what moves: a report every quarter of a second is one long movement.
        let on = if new { cx.motion.follow() } else { cx.motion.pour() };
        self.line.as_ref().unwrap().show(&crate::progress::look(&cx.pal(), *load), was / r.w, on, time)
    }
}
/// On its way out of the row: where the middle of it goes, half its width, and until when it can be seen.
struct Parting {
    slide: Slide,
    to: f32,
    half: f32,
    until: Instant,
}
/// Where a dot lies on its slide: there is room for it to get longer.
const DOT: f32 = 24.0;

/// What can happen to a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Poke {
    Down,
    Up,
    /// So many units high.
    Hop(f32),
    Dip,
}
/// How far a hop goes when something opens, and when it only comes to the front.
pub const LEAP: f32 = 15.0;
pub const STEP: f32 = 6.0;

/// A button on its own layer, seen only while what it belongs to is pointed at or has the keyboard. The layer is made
/// when it is first seen: a long list has many of them.
struct Hidden {
    is: Reveal,
    r: Rect,
    off: bool,
    layer: Option<(ContainerVisual, Frame)>,
    seen: bool,
}
#[derive(Default)]
struct Buttons(Vec<Hidden>, Vec<Resting>, Vec<SpriteVisual>);
/// A word that makes room for them.
struct Resting {
    is: Yield,
    layer: Layer,
    seen: bool,
}
impl Resting {
    fn paint(&self, cx: &Cx) -> Result<()> {
        self.layer.paint(self.is.r.w, self.is.r.h, cx.scale, |p| p.text(&self.is.text, p.area(), self.is.style))
    }
}
impl Buttons {
    /// Those that are the same stay as they are. Returns what is over.
    fn update(&mut self, cx: &Cx, host: &ContainerVisual, out: &Out, edges: Option<&Veil>) -> Result<Vec<ContainerVisual>> {
        let mut old = std::mem::take(&mut self.0);
        for is in &out.reveals {
            let Some(s) = out.spots.get(is.at) else { continue };
            self.0.push(match old.iter().position(|h| h.is == *is && h.r == s.r) {
                Some(i) => old.swap_remove(i),
                // One that only looks different takes the place of the one before without a blink.
                None => {
                    let seen = old.iter().any(|h| h.seen && (h.is.at, h.r) == (is.at, s.r));
                    let mut new = Hidden { is: *is, r: s.r, off: s.off, layer: None, seen: false };
                    if seen {
                        new.seen = true;
                        new.make(cx, host, edges)?.SetOpacity(1.0)?;
                    }
                    new
                }
            });
        }
        let mut words = std::mem::take(&mut self.1);
        // A word that counted, or one that is going to, makes room for the one that comes: those are the same place.
        let counted = words.iter().any(|w| w.is.of == COUNT) != out.yields.iter().any(|y| y.of == COUNT) && !words.is_empty();
        for is in &out.yields {
            let mut w = match words.iter().position(|w| w.is.of == is.of) {
                Some(i) => words.swap_remove(i),
                None => {
                    let layer = cx.gfx.layer()?;
                    host.Children()?.InsertAtTop(&layer.visual)?;
                    if counted {
                        layer.visual.SetOpacity(0.0)?;
                        fade(&layer.visual, Some(0.0), 1.0, cx.motion.word_in(), cx.motion.word_gap())?;
                    }
                    Resting { is: Yield { r: Rect::default(), ..is.clone() }, layer, seen: true }
                }
            };
            if w.is != *is {
                let r = px(is.r, cx.scale);
                w.layer.visual.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
                w.is = is.clone();
                w.paint(cx)?;
            }
            self.1.push(w);
        }
        let (go, over): (Vec<_>, Vec<_>) = words.into_iter().partition(|w| counted || w.is.of == COUNT);
        over.iter().try_for_each(|w| host.Children()?.Remove(&w.layer.visual))?;
        self.2.extend(go.into_iter().map(|w| w.layer.visual.clone()));
        Ok(old.into_iter().filter_map(|h| Some(h.layer?.0)).collect())
    }
    /// `on`: where the pointer and the keyboard are. `edges`: how what scrolls fades at its ends.
    fn show(&mut self, cx: &Cx, host: &ContainerVisual, on: [Option<usize>; 2], edges: Option<&Veil>) -> Result<()> {
        let time = cx.motion.content_in().mul_f32(0.6);
        // On one of them, all that belong to the same are to be seen.
        let of = on.map(|i| i.map(|i| self.0.iter().find(|h| h.is.at == i).map_or(i, |h| h.is.of)));
        for w in &mut self.1 {
            let seen = !of.contains(&Some(w.is.of));
            if std::mem::replace(&mut w.seen, seen) != seen {
                fade(&w.layer.visual, None, seen as u8 as f32, time, Duration::ZERO)?;
            }
        }
        for h in &mut self.0 {
            let seen = h.is.look == Look::On || of.contains(&Some(h.is.of));
            if seen && h.layer.is_none() {
                h.make(cx, host, edges)?;
            }
            let was = std::mem::replace(&mut h.seen, seen);
            let Some((visual, disc)) = &h.layer else { continue };
            if was != seen {
                fade(visual, None, if seen { 1.0 } else { 0.0 }, time, Duration::ZERO)?;
            }
            if on[0] == Some(h.is.at) && !h.off {
                let r = px(h.r, cx.scale);
                disc.go(rect(0.0, 0.0, r.w, r.h), soft(h.r.h) * cx.scale, None, time)?;
            } else {
                disc.hide(time)?;
            }
        }
        Ok(())
    }
}
impl Hidden {
    fn make(&mut self, cx: &Cx, host: &ContainerVisual, edges: Option<&Veil>) -> Result<&ContainerVisual> {
        let k = cx.scale;
        let a = px(self.r, k);
        let visual = cx.gfx.compositor.CreateContainerVisual()?;
        visual.SetOffset(Vector3 { X: a.x, Y: a.y, Z: 0.0 })?;
        visual.SetSize(Vector2 { X: a.w, Y: a.h })?;
        visual.SetOpacity(0.0)?;
        let disc = Frame::new(cx.gfx, 0.0, cx.pal().track)?;
        let glyph = cx.gfx.layer()?;
        let (col, much) = self.is.look.paint(&cx.pal());
        glyph.paint(self.r.w, self.r.h, k, |p| p.icon(self.is.glyph, p.area(), CROSS, col))?;
        glyph.visual.SetOpacity(much)?;
        if let Some(v) = edges {
            v.over(&glyph, a.y)?;
        }
        visual.Children()?.InsertAtTop(&disc.visual)?;
        visual.Children()?.InsertAtTop(&glyph.visual)?;
        host.Children()?.InsertAtTop(&visual)?;
        Ok(&self.layer.insert((visual, disc)).0)
    }
}

/// One content of the glass. Another panel is a new page fading in; another list under the
/// same chrome keeps this page and cross-fades only the list.
/// What is still to be painted of a page whose glass has set out, see `Surface::fill_in`.
#[derive(Clone, Copy, PartialEq)]
enum Due {
    Nothing,
    All,
    /// The clock, or strips of its list and what lies on them. Whether the page can be seen already.
    Rest(bool),
}

pub struct Page {
    /// All of it, as it comes and goes.
    pane: ContainerVisual,
    /// What is on it, as long as nothing else takes its place.
    root: ContainerVisual,
    above: ContainerVisual,
    chrome: Layer,
    size: Rect,
    body: Option<Body>,
    /// What was copied, card by card. It takes the place of a scrolled part.
    row: Option<Row>,
    hover: Option<Ground>,
    /// Behind the place whose panel is open, and which that is.
    open: Option<Frame>,
    opened: Option<usize>,
    ring: Option<Frame>,
    /// The ground of the chosen window, under all that is painted.
    mark: Option<Frame>,
    focus: Option<Frame>,
    hidden: Buttons,
    /// Its number, and since when it has been sinking.
    butter: Option<(u32, butter::Butter, Option<Instant>)>,
    /// Where the pointer is, and the keyboard.
    on: [Option<Place>; 2],
    caret: Option<Caret>,
    typing: Option<Field>,
    /// The icons of the notification area, and what is said of the sound. They lie on the page as if they were painted there,
    /// under the light of the pointer.
    small: Option<ContainerVisual>,
    says: Says,
    /// What lies under the covers: words, buttons, the timeline.
    stage: ContainerVisual,
    covers: Covers,
    timeline: Option<(Line, Timeline)>,
    fold: Option<Fold>,
    /// What moves the parts of it when it changes; the bar has its own ways.
    flow: Option<Flow>,
    /// When the last change set out.
    since: Instant,
    wave: Option<(Rect, Color, Wave)>,
    /// The same on a panel, on its own way.
    sways: Option<(Rect, Color, Slide, Wave)>,
    /// The picture under all of it, see `Ui::backdrop`.
    behind: Option<(Backdrop, Slide, Layer)>,
    /// What moves over that, and whether it is all that is seen.
    canvas: Option<(Slide, Canvas, bool)>,
    marquee: Option<(Rect, String, Marquee)>,
    /// Where the song ends and the wave begins. The wave rides on it, and the words fade out before it.
    end: Option<End>,
    sprites: HashMap<String, Live>,
    parting: Vec<Parting>,
    faces: Faces,
    fan: Fans,
    peek: Peeks,
    gauge: Option<(Gauge, parts::Gauge)>,
    /// What changes on it moves part by part: `views::staged`.
    staged: bool,
    dials: Dials,
    level: Option<Level>,
    pub swing: Swings,
    arrows: Arrows,
    whirl: Whirls,
    clock: Clocks,
    /// What hangs on the pointer, see `pins.rs`.
    lifted: Option<Lifted>,
    pub showcase: Showcase,
    /// A picture that comes from another widget, and where on this page it is.
    given: Option<(String, f32)>,
    /// It lies on the left edge of the glass, wherever that is, and not where it will be in the end.
    left: bool,
    gone: Gone,
    parted: Vec<(Canvas, Instant)>,
    /// Start is open, and its mark says so. The way it has opened is the one it will close.
    turned: bool,
    way: StartMotion,
    /// It is held down.
    pressed: bool,
    /// Follows the pointer, so it is not told where to be.
    pub held: Option<String>,
    due: Due,
    /// How long what comes with the next change waits, for something that passes in front of it.
    pub holds: Duration,
    pub out: Out,
}

/// Live window pictures are drawn above our visuals, so a gliding ring would pass behind them.
fn ring_spring(follow: Option<Spring>, has_thumbs: bool) -> Option<Spring> {
    follow.filter(|_| !has_thumbs)
}

impl Page {
    fn new(cx: &Cx, glass: &Glass) -> Result<Page> {
        let c = &cx.gfx.compositor;
        let (pane, root, above) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        pane.Children()?.InsertAtTop(&root)?;
        let chrome = cx.gfx.layer()?;
        root.Children()?.InsertAtTop(&chrome.visual)?;
        let stage = c.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&stage)?;
        let covers = Covers::new(cx, &root)?;
        glass.content.Children()?.InsertAtTop(&pane)?;
        glass.above.Children()?.InsertAtTop(&above)?;
        Ok(Page {
            pane,
            root,
            level: None,
            above,
            chrome,
            size: Rect::default(),
            body: None,
            row: None,
            hover: None,
            open: None,
            opened: None,
            ring: None,
            mark: None,
            focus: None,
            hidden: Buttons::default(),
            butter: None,
            on: [None; 2],
            caret: None,
            typing: None,
            small: None,
            says: Says::default(),
            stage,
            covers,
            timeline: None,
            fold: None,
            flow: None,
            since: cx.now,
            wave: None,
            sways: None,
            behind: None,
            canvas: None,
            marquee: None,
            end: None,
            sprites: HashMap::new(),
            parting: vec![],
            gauge: None,
            staged: false,
            faces: Faces::default(),
            fan: Fans::default(),
            peek: Peeks::default(),
            dials: Dials::default(),
            swing: Swings::default(),
            arrows: Arrows::default(),
            whirl: Whirls::default(),
            clock: Clocks::default(),
            lifted: None,
            showcase: Showcase::default(),
            given: None,
            left: false,
            gone: vec![],
            parted: vec![],
            turned: false,
            way: StartMotion::default(),
            pressed: false,
            held: None,
            due: Due::Nothing,
            holds: Duration::ZERO,
            out: Out::default(),
        })
    }

    fn drop_part(&self, v: &impl Interface) {
        // Some lie in a part of the page that comes and goes as one.
        if let Ok(v) = v.cast::<Visual>() {
            let _ = v.Parent().and_then(|p| p.Children()).and_then(|c| c.Remove(&v));
        }
    }

    /// Hold on to the left edge of the glass as it moves, or to the place in it that rests.
    fn pin(&self, glass: &Glass, left: bool) -> Result<()> {
        [&self.pane, &self.above].into_iter().try_for_each(|v| if left { glass.pin_left(v, self.size.w, self.size.h) } else { glass.pin(v, self.size.w, self.size.h) })
    }
    /// Something is new that no rehearsal knows of. All of it is painted the next time, even if it seems to be the same.
    fn forget(&self) {
        self.chrome.forget();
        self.body.iter().flat_map(|b| b.strips.values()).for_each(|l| l.forget());
    }
    /// Bring the page to what `w` shows now. `swap`: it shows something else than before. Then what stays glides to its new
    /// place, and a new list starts at its top. `on`: how the glass is about to move.
    /// `sparing`: nobody sees it yet, so some of it is left for `rest`.
    #[allow(clippy::too_many_arguments)]
    fn change(&mut self, cx: &Cx, glass: &Glass, w: &What, at: Rect, swap: bool, on: Option<Spring>, sparing: bool) -> Result<()> {
        let k = cx.scale;
        let (p, was, first) = (px(at, k), self.size, self.flow.is_none());
        let sized = (p.w, p.h) != (was.w, was.h);
        // With the glass if that moves, but never with a swing: there are words on it.
        let mut manner = views::manner(cx.motion, w);
        if swap && (p.w - was.w).abs() > ANOTHER * k {
            (manner.gap, manner.leave) = (manner.gap.max(manner.leave.mul_f32(0.1)), manner.leave.mul_f32(0.7));
        }
        manner.gap = manner.gap.max(std::mem::take(&mut self.holds));
        // In the bar all is on one spring with the neighbours, which hardly swings.
        let row = matches!(w, What::Island(_));
        let on = if sized { on.map(|s| if row { s } else { Spring::new(s.omega, s.zeta.max(1.0)) }) } else { on.and(manner.glide) };
        let mut flow = match self.flow.take() {
            Some(f) => f,
            None => Flow::new(cx, &self.root, None)?,
        };
        let mut out = Out::default();
        let told = cx.gfx.rehearse(at.w, at.h, k, rect(0.0, 0.0, at.w, at.h), |p| {
            let mut ui = Ui::staged(p, cx.st, cx.ctx);
            views::draw(&mut ui, w);
            out = ui.done();
        })?;
        let toward = |a: i32, b: i32| if swap { (a - b).signum() } else { 0 };
        let dir = (toward(out.place.0, self.out.place.0), toward(out.place.1, self.out.place.1));
        let by = if first { (0.0, 0.0) } else { ((p.w - was.w) * glass.anchor().0, (p.h - was.h) * glass.anchor().1) };
        // What was there may lie to the left of a page that gets narrower, or above it.
        let (left, top) = (by.0.min(0.0), by.1.min(0.0));
        let view = rect(left, top, p.w.max(by.0 + was.w) - left, p.h.max(by.1 + was.h) - top);
        let mut turn = Turn::new(cx, &mut out, manner, on, view, f32::MAX);
        // One thing moves. If that is the glass, or the light behind what is chosen, the page only changes its light.
        let dir = if sized || flow.glides(&turn) { (0, 0) } else { dir };
        (turn.swap, turn.first, turn.dir, turn.waits) = (swap, first, dir, row && swap && !first);
        turn.typing(self.out.brisk);
        let (brisk, edge, leaving) = (turn.brisk, turn.edge, turn.leaving());
        let need = flow.need(&turn, by, Instant::now());
        let mut old = vec![];
        if need == Need::Both {
            old = pictures([(&self.chrome, 0.0)].into_iter())?;
            self.chrome.afresh();
        }
        paint_new(cx, &self.chrome, Some(told), (at.w, at.h), |p| {
            let mut ui = Ui::staged(p, cx.st, cx.ctx);
            views::draw(&mut ui, w);
            out = ui.done();
        })?;
        let (mut ready, mut ends) = (None, false);
        // Another list in another place does not take over the view on this one: that would travel across the page.
        let other = out.body.is_some() && out.list != self.out.list;
        let over = if other { self.body.take() } else { None };
        if let Some(b) = out.body {
            // A list where none was appears together with the rest.
            let new = self.body.is_none();
            if new {
                self.body = Some(Body::new(cx, &self.root, b.0, b.1, true)?);
            }
            let was = self.body.as_mut().unwrap();
            // Whoever read the end of a conversation goes on doing so.
            ends = !swap && !first && was.speech.is_some() && was.at_end();
            was.sparing = sparing;
            was.stays = if swap || first { 0.0 } else { stays(&self.out.stands, &out.stands, was.scroll) };
            let mut r = was.prepare(cx, w, b, out.begin, swap, first, dir, by == (0.0, 0.0), manner, on)?;
            was.sparing = false;
            r.turn.brisk |= new && brisk;
            r.turn.waits = new && swap && !first;
            ready = Some(r);
        }

        // All is painted. From here on every movement begins at the same moment. In the bar that is the one at which the
        // neighbours have set out.
        let now = if row { cx.now } else { Instant::now() };
        self.since = now;
        if sized {
            self.size = p;
            self.pin(glass, false)?;
            if let Some(f) = &self.hover {
                f.shift(by.0, by.1)?;
            }
            for f in [&self.ring, &self.focus, &self.open].into_iter().flatten() {
                f.shift(by.0, by.1)?;
            }
        }
        let late = swap && !turn.brisk && on.is_some();
        let new = if need == Need::Both { pictures([(&self.chrome, 0.0)].into_iter())? } else { vec![] };
        if !first {
            flow.board(by, on, now);
        }
        flow.turn(cx, turn, need, by, now, &old, &new, vec![self.chrome.visual.cast()?])?;
        let ride = flow.riding(now).filter(|_| brisk);
        self.flow = Some(flow);
        self.out = out;
        let over = if ready.is_none() { self.body.take() } else { over };
        if let Some(mut b) = over {
            let (light, time) = if on.is_none() { (0.0, Duration::ZERO) } else { leaving };
            if by != (0.0, 0.0) {
                let (x, y) = (b.place[0].value(now) + by.0, b.place[1].value(now) + by.1);
                glide(&b.clip, x, y, None)?;
            }
            b.caret = None;
            fade_along(&b.clip, edge.then_some(light), 0.0, time, Duration::ZERO, SOFT)?;
            self.gone.push((self.root.clone(), b.clip.cast()?, Instant::now() + time + LATE));
        }
        if let Some(r) = ready {
            // One that has taken the place of another appears where it is.
            let b = self.body.as_mut().unwrap();
            b.show_all(cx, r, if other { (0.0, 0.0) } else { by }, now, &mut self.gone)?;
            if ends && b.scroll != b.limit() {
                b.follow(cx, w)?;
            }
        }
        self.backdrop(cx, by, on, now, first)?;
        self.show(cx, by, on, now, first)?;
        self.sway(cx, by, on, now, first)?;
        self.faces.update(cx, &self.root, &self.out.faces, by, on, now, first, None, &mut self.gone)?;
        self.fan.update(cx, &self.root, self.out.fan, by, on, now, &mut self.gone)?;
        self.peek.update(cx, &self.root, self.out.peek, by, on, now, &mut self.gone)?;
        self.gauge(cx, by, on, now, first)?;
        self.dials.update(cx, &self.root, &self.chrome.visual.cast()?, &self.out.dials, by, on, now, first, late.then_some(manner), &mut self.gone)?;
        self.knobs(cx)?;
        let how = if swap { How::Swap } else { self.how() };
        cards::update(&mut self.row, cx, &self.root, self.out.cards, by, on, now, first, how, &mut self.gone)?;
        level::update(&mut self.level, cx, self.out.level.as_ref(), &self.pane, &self.root, by, on, now, first, &mut self.gone)?;
        if self.says.any() || !self.out.says.is_empty() {
            let host = self.small(cx)?.clone();
            self.says.update(cx, &host, &self.out.says, by, on, now, first, &mut self.gone)?;
        }
        self.swing.update(cx, &self.root, self.out.swing, by, on, now, &mut self.gone)?;
        self.arrows.update(cx, &self.root, &self.out.arrows, by, on, now, &mut self.gone)?;
        self.whirl.update(cx, &self.root, &self.out.whirls, by, on, now, &mut self.gone)?;
        // A large clock takes as long as all the rest, and comes to light by and by.
        let clock = self.out.clock.is_some() && !self.clock.is_there() && (sparing || late);
        if !clock {
            self.clock.update(cx, &self.root, self.out.clock.as_ref(), by, on, now, first, &mut self.gone)?;
        }
        if clock || self.body.as_ref().is_some_and(|b| b.lacks(k) || b.owes()) {
            self.due = Due::Rest(!first);
        }
        self.showcase.update(cx, &self.root, (self.out.scene, self.out.rail, self.out.perch), by, on, now, &mut self.gone)?;
        self.stands(cx, by, on, now, first)?;
        let first = self.ring.is_none();
        self.ring(cx)?;
        if let (Some(f), Some((way, on)), Some((r, q))) = (self.ring.as_ref().filter(|_| first), ride, self.out.ring) {
            let r = px(r, k);
            f.go(r.offset(way[0].value(now), way[1].value(now)), q * k, None, Duration::ZERO)?;
            f.go(r, q * k, Some(on), Duration::ZERO)?;
        }
        for v in self.hidden.update(cx, &self.root, &self.out, None)? {
            self.drop_part(&v);
        }
        self.butter(cx)?;
        self.unhide(cx)?;
        if let Some(f) = self.ring.as_ref().filter(|_| first && late) {
            fade(&f.visual, Some(0.0), 1.0, manner.enter, manner.gap)?;
        }
        let kids = self.root.Children()?;
        caret(cx, &kids, &mut self.caret, &mut self.typing, (self.out.caret, self.out.caret_late), by, on, ride, late.then_some(manner))?;
        if swap {
            // Places have new numbers: no frame may stay on the place it had.
            self.hover(cx, None)?;
            self.focus(cx, w, None)?;
        }
        Ok(())
    }

    /// One thing of what `change` has left.
    fn rest(&mut self, cx: &Cx, w: &What, seen: bool) -> Result<()> {
        self.due = Due::Nothing;
        if self.out.clock.is_some() && !self.clock.is_there() {
            self.clock.update(cx, &self.root, self.out.clock.as_ref(), (0.0, 0.0), None, Instant::now(), !seen, &mut self.gone)?;
        } else if let Some(b) = &mut self.body {
            b.rest(cx, w, &mut self.gone)?;
        }
        if self.body.as_ref().is_some_and(|b| b.lacks(cx.scale) || b.owes()) {
            self.due = Due::Rest(seen);
        }
        Ok(())
    }
    /// Pictures that stand in the row between what moves part by part. They go along with it.
    fn stands(&mut self, cx: &Cx, by: (f32, f32), on: Option<Spring>, now: Instant, first: bool) -> Result<()> {
        if self.out.sprites.is_empty() && self.sprites.is_empty() {
            return Ok(());
        }
        for l in self.sprites.values().filter(|_| by != (0.0, 0.0)) {
            let (x, y) = l.slide.target();
            l.slide.ride((x + by.0, y + by.1), by, on, now)?;
        }
        let w = self.size.w;
        self.sprites(cx, Some((if first { 0.0 } else { w }, w, on)), None)
    }

    /// How the row of cards gets to what it is to show.
    fn how(&self) -> How {
        if self.out.settled {
            How::Settled
        } else {
            How::Brisk
        }
    }
    /// Nothing but the cards is to be looked after. `false`: what is around them has changed as well.
    fn refresh_row(&mut self, cx: &Cx, w: &What) -> Result<bool> {
        if *w != What::Clips || self.chrome.stale() || self.out.steady != Some(views::clips::steady(cx.st)) {
            return Ok(false);
        }
        self.out.settled = cx.st.settled;
        let how = self.how();
        let Some(row) = &mut self.row else { return Ok(false) };
        let was = row.spots.len();
        row.refresh(cx, how, &mut self.gone)?;
        if row.spots.len() != was {
            self.hover(cx, self.on[0])?;
        }
        Ok(true)
    }
    /// The row of cards, and where what is over in it goes.
    pub fn row<R>(&mut self, f: impl FnOnce(&mut Row, &mut Gone) -> R) -> Option<R> {
        self.row.as_mut().map(|r| f(r, &mut self.gone))
    }
    pub fn cards(&self) -> Option<&Row> {
        self.row.as_ref()
    }

    /// The picture under the page. Another one takes its place, or the same with more or less light.
    fn backdrop(&mut self, cx: &Cx, by: (f32, f32), on: Option<Spring>, now: Instant, first: bool) -> Result<()> {
        let k = cx.scale;
        if let (Some((was, slide, _)), Some(b)) = (&self.behind, &self.out.behind) {
            if was == b {
                return slide.ride((b.r.x * k, b.r.y * k), by, on, now);
            }
        }
        let old = self.behind.take();
        if let Some((was, slide, _)) = &old {
            slide.ride((was.r.x * k, was.r.y * k), by, on, now)?;
        }
        let Some(b) = self.out.behind.clone() else {
            // Something this large would be a flash if it went as quickly as a word.
            let (Some((_, was, _)), time) = (old, cx.motion.content_in()) else { return Ok(()) };
            fade_along(&was.visual, None, 0.0, time, Duration::ZERO, SOFT)?;
            self.gone.push((self.root.clone(), was.visual.cast()?, Instant::now() + time + LATE));
            return Ok(());
        };
        let (slide, layer) = (Slide::new(cx.gfx)?, cx.gfx.layer()?);
        layer.paint(b.r.w, b.r.h, k, |p| b.paint(p, rect(0.0, 0.0, b.r.w, b.r.h)))?;
        slide.visual.Children()?.InsertAtTop(&layer.visual)?;
        slide.go(b.r.x * k + by.0, b.r.y * k + by.1, None, now)?;
        slide.go(b.r.x * k, b.r.y * k, on, now)?;
        let (kids, time) = (self.root.Children()?, cx.motion.content_in());
        match &old {
            // The new one comes over the old one, which stays until then: together they never get darker.
            Some((_, was, _)) => {
                kids.InsertAbove(&slide.visual, &was.visual)?;
                fade_along(&slide.visual, Some(0.0), 1.0, time, Duration::ZERO, SOFT)?;
                fade(&was.visual, None, 0.0, time / 3, time)?;
                self.gone.push((self.root.clone(), was.visual.cast()?, Instant::now() + time * 4 / 3 + LATE));
            }
            None => {
                kids.InsertAtBottom(&slide.visual)?;
                if !first {
                    come_after(cx, &slide.visual, Duration::ZERO)?;
                }
            }
        }
        self.behind = Some((b, slide, layer));
        Ok(())
    }
    /// What somebody has put over Start, where it moves, and what they cut.
    fn show(&mut self, cx: &Cx, by: (f32, f32), on: Option<Spring>, now: Instant, first: bool) -> Result<()> {
        let time = cx.motion.content_in();
        let Some(s) = self.out.show.clone() else {
            let Some((slide, c, over)) = self.canvas.take() else { return Ok(()) };
            if let Some((_, still, _)) = self.behind.as_ref().filter(|_| over) {
                fade(&still.visual, None, 1.0, time / 2, Duration::ZERO)?;
            }
            slide.ride((0.0, 0.0), by, on, now)?;
            for v in [slide.visual.cast::<Visual>()?, c.head().cast()?] {
                fade_along(&v, None, 0.0, time, Duration::ZERO, SOFT)?;
                self.gone.push((self.root.clone(), v, Instant::now() + time + LATE));
            }
            // The film goes on until nobody sees it any more.
            self.parted.push((c, Instant::now() + time + LATE));
            return Ok(());
        };
        let new = self.canvas.is_none();
        if new {
            let (slide, c) = (Slide::new(cx.gfx)?, Canvas::new(cx, s.bench.is_some())?);
            slide.visual.Children()?.InsertAtTop(&c.visual)?;
            let kids = self.root.Children()?;
            match &self.behind {
                Some((_, still, _)) => kids.InsertAbove(&slide.visual, &still.visual)?,
                None => kids.InsertAtBottom(&slide.visual)?,
            }
            kids.InsertAtTop(c.head())?;
            if !first && s.bench.is_some() {
                come_after(cx, &slide.visual, Duration::ZERO)?;
            }
            self.canvas = Some((slide, c, false));
        }
        let Some((slide, c, over)) = &mut self.canvas else { return Ok(()) };
        slide.ride((0.0, 0.0), if new { (0.0, 0.0) } else { by }, on, now)?;
        let shown = c.update(cx, &s, new)?;
        if let Some((_, still, _)) = self.behind.as_ref().filter(|_| shown && !*over) {
            // Under all of it: together they never get darker.
            fade(&still.visual, None, 0.0, time, time)?;
        }
        *over = shown;
        Ok(())
    }
    /// What is being cut on this page.
    pub fn canvas(&mut self) -> Option<&mut Canvas> {
        self.canvas.as_mut().map(|c| &mut c.1)
    }
    /// The wave on a panel. In the bar it has the end of the title to ride on, see `parts`.
    fn sway(&mut self, cx: &Cx, by: (f32, f32), on: Option<Spring>, now: Instant, first: bool) -> Result<()> {
        let Some((r, c)) = self.out.wave else {
            let Some((was, _, slide, _)) = self.sways.take() else { return Ok(()) };
            slide.ride((was.x + by.0, was.y + by.1), by, None, now)?;
            return leave(cx, &slide.visual, &mut self.gone);
        };
        let r = px(r, cx.scale);
        if let Some((at, col, slide, w)) = self.sways.as_mut().filter(|s| (s.0.w, s.0.h) == (r.w, r.h)) {
            slide.ride((r.x, r.y), by, on, now)?;
            if *col != c {
                w.color(c, cx.motion.content_in())?;
            }
            (*at, *col) = (r, c);
            return Ok(());
        }
        if let Some((.., old, _)) = self.sways.take() {
            self.drop_part(&old.visual);
        }
        let (slide, w) = (Slide::new(cx.gfx)?, Wave::new(cx.gfx, rect(0.0, 0.0, r.w, r.h), c)?);
        slide.visual.Children()?.InsertAtTop(&w.visual)?;
        slide.go(r.x, r.y, None, now)?;
        self.root.Children()?.InsertAtTop(&slide.visual)?;
        if !first {
            come_after(cx, &slide.visual, cx.motion.content_out())?;
        }
        self.sways = Some((r, c, slide, w));
        Ok(())
    }
    /// The ring that fills as something gets done. It goes along with what is beside it.
    fn gauge(&mut self, cx: &Cx, by: (f32, f32), on: Option<Spring>, now: Instant, first: bool) -> Result<()> {
        let Some(d) = self.out.gauge else {
            let Some((was, d)) = self.gauge.take() else { return Ok(()) };
            // It goes where it was, beside the words it belongs to, however the widget changes its size.
            let r = px(was.r, cx.scale);
            d.slide.ride((r.x + by.0, r.y + by.1), by, None, now)?;
            return leave(cx, &d.slide.visual, &mut self.gone);
        };
        let r = px(d.r, cx.scale);
        match &self.gauge {
            Some((was, p)) => {
                p.slide.ride((r.x, r.y), by, on, now)?;
                p.go(d.value, cx.motion.room(), now)?;
                if (was.track, was.fill) != (d.track, d.fill) {
                    p.color(d.track, d.fill, cx.motion.content_in())?;
                }
                self.gauge.as_mut().unwrap().0 = d;
            }
            None => {
                let p = parts::Gauge::new(cx.gfx, r.w, d.line * cx.scale, d.value, d.track, d.fill)?;
                p.slide.go(r.x, r.y, None, now)?;
                self.root.Children()?.InsertAtTop(&p.slide.visual)?;
                if !first {
                    come_after(cx, &p.slide.visual, cx.motion.content_out())?;
                }
                self.gauge = Some((d, p));
            }
        }
        Ok(())
    }

    /// `at`: the glass' target in units of the interface. `swap`: another page of the same thing.
    /// `ride`: how the glass is about to move, and with it what is in it.
    fn paint(&mut self, cx: &Cx, glass: &Glass, w: &What, at: Rect, swap: bool, ride: Option<Spring>) -> Result<()> {
        #[cfg(test)]
        if BROKEN.with_borrow(|b| b.as_ref() == Some(w)) {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        }
        let sparing = std::mem::replace(&mut self.due, Due::Nothing) == Due::All;
        self.staged = views::staged(cx.st, &cx.ctx, w);
        if self.staged {
            return self.change(cx, glass, w, at, swap, ride, sparing);
        }
        let k = cx.scale;
        let p = px(at, k);
        let (was, row) = (self.size, matches!(w, What::Island(_)));
        if (p.w, p.h) != (was.w, was.h) {
            self.size = p;
            self.left |= row && was.w > 0.0;
            self.pin(glass, self.left)?;
            // These are as large as the page.
            if let Some(f) = self.hover.as_ref().filter(|_| row) {
                // On the whole widget it gets wider together with it.
                let whole = self.on[0].and_then(|p| self.spot(p)).filter(|s| (px(s.r, k).w - was.w).abs() <= 1.0).and_then(Spot::lit);
                if let Some(((_, q), r)) = whole.zip(f.at()) {
                    f.go(rect(r.x, r.y, p.w - 2.0 * r.x, p.h - 2.0 * r.y), q * k, ride, Duration::ZERO)?;
                }
            } else if let Some(f) = self.hover.take() {
                self.drop_part(&f.visual);
            }
            for f in [self.ring.take(), self.focus.take()].into_iter().flatten() {
                self.drop_part(&f.visual);
            }
        }
        let mut out = Out::default();
        let mut draw = |p: &mut Painter| {
            let mut ui = Ui::new(p, cx.st, cx.ctx);
            views::draw(&mut ui, w);
            out = ui.out;
        };
        // The widgets hear a lot that makes no difference to them. A panel is seldom told anything that is not for it.
        let told = if row || matches!(w, What::Switch | What::Overview) { Some(cx.gfx.rehearse(at.w, at.h, k, rect(0.0, 0.0, at.w, at.h), &mut draw)?) } else { None };
        paint_new(cx, &self.chrome, told, (at.w, at.h), draw)?;
        // Only a rehearsal has them, and here nothing asks for them.
        out.parts.clear();
        self.out = out;
        if let (Some(m), true) = (&self.out.morph, self.fold.is_none()) {
            self.fold = Some(Fold::new(cx, &self.stage, m)?);
        }
        let mut song = None;
        if let Some((r, _)) = self.out.wave {
            let r = px(r, k);
            let end = match self.end.take() {
                Some(e) => {
                    song = Some((e.slide.target().0 + r.w, r.right(), e.slide.at(cx.now).0 + r.w));
                    e.slide.go(r.x, r.y, ride, cx.now)?;
                    e
                }
                None => {
                    let e = End::new(cx.gfx)?;
                    e.slide.go(r.x, r.y, None, cx.now)?;
                    self.fold.as_ref().map_or(&self.stage, |f| &f.rest).Children()?.InsertAtTop(&e.slide.visual)?;
                    e
                }
            };
            self.end = Some(end);
        }
        let mut wait = self.covers.passing(cx, &self.out.sprites);
        let passes = self.marquee.as_ref().is_some_and(|m| self.out.marquee.as_ref().is_none_or(|n| m.1 != n.1));
        match self.out.morph.as_ref().zip(self.end.as_ref()) {
            Some((m, end)) => {
                wait = self.fold.as_mut().unwrap().update(cx, end, self.out.wave.map_or(Rect::default(), |w| w.0), &self.stage, (at.w, at.h), m, wait, passes, &mut self.gone)?;
            }
            None => {
                if let Some(f) = self.fold.take() {
                    // The wave and the title that lay in it go with it.
                    (self.wave, self.marquee, self.end) = (None, None, None);
                    f.remove(&self.stage);
                }
            }
        }
        self.parts(cx, was, wait)?;
        self.line(cx)?;
        self.covers.update(cx, &self.out.sprites, was.w == 0.0, song.map_or(0.0, |(_, to, now)| now - to), &mut self.gone)?;
        self.covers.over(cx, self.out.lift.as_deref())?;
        for v in self.hidden.update(cx, &self.root, &self.out, None)? {
            self.drop_part(&v);
        }
        self.sprites(cx, row.then(|| (was.w, glass.shape(cx.now).rect.w, ride)), song)?;
        self.unhide(cx)?;
        self.since = cx.now;
        self.out.level = views::level::of(cx.st, cx.ctx, w, (at.w, at.h));
        level::update(&mut self.level, cx, self.out.level.as_ref(), &self.pane, &self.root, (0.0, 0.0), ride, cx.now, was.w == 0.0, &mut self.gone)
    }
    /// The volume of the app that is turned: it comes, goes or says another number. Nothing else is painted.
    pub fn loud(&mut self, cx: &Cx, w: &What) -> Result<()> {
        let (k, now) = (cx.scale, Instant::now());
        self.out.level = views::level::of(cx.st, cx.ctx, w, (self.size.w / k, self.size.h / k));
        level::update(&mut self.level, cx, self.out.level.as_ref(), &self.pane, &self.root, (0.0, 0.0), None, now, false, &mut self.gone)
    }

    /// A second has gone by: the timer says so, and nothing else is painted.
    pub fn second(&mut self, cx: &Cx) -> Result<()> {
        if let Some(r) = self.out.talk {
            self.chrome.touch(r, cx.scale, |p| views::company::time(p, cx.st, r))?;
        }
        let Some(hand) = self.out.hand else { return Ok(()) };
        for s in self.out.spots.iter_mut().filter(|s| s.chip == Some(Thing::Timer) && matches!(s.act, crate::state::Act::Toggle(_))) {
            s.detail = views::bar::says(cx.st, Thing::Timer).map_or(String::new(), |t| t.1);
        }
        self.chrome.touch(hand.dial(), cx.scale, |p| hand.draw_dial(p, cx.st))?;
        hand.digits().map_or(Ok(()), |r| self.chrome.touch(r, cx.scale, |p| hand.draw_digits(p, cx.st)))
    }
    /// Whether only how loud or how bright something is can be new.
    fn steady(&self, cx: &Cx, w: &What) -> bool {
        self.out.steady.is_some() && self.out.steady == views::quick::steady(cx.st, w)
    }
    /// The sound or the brightness has another value. Nothing is painted but numbers that have not been there for a while.
    fn levels(&mut self, cx: &Cx, w: &What) -> Result<()> {
        let level = |s: &Held, f| views::quick::level(cx.st, cx.ctx, s, f);
        for s in &mut self.out.spots {
            let Act::Slide(x) = &s.act else { continue };
            let Some(d) = self.out.dials.iter_mut().find(|d| d.slide == *x) else { continue };
            if let Some((v, _)) = level(x, d.form) {
                (s.value, d.value) = (v, v);
            }
        }
        for s in &mut self.out.spots {
            if let Some(d) = views::bar::tells(cx.st, w, &s.act) {
                s.tip = s.tip.take().map(|_| format!("{}: {d}", s.label));
                s.detail = d;
            }
        }
        self.says.again(cx.st)?;
        if let (Some(p), Some(l)) = (self.out.level.as_mut().filter(|p| !p.alone), &mut self.level) {
            p.loud = Some(views::level::sound(cx.st));
            l.show(cx, p, false, &mut self.gone)?;
        }
        self.dials.set(cx, level)
    }
    /// Somebody in the call has begun to speak, or stopped. Nothing is painted.
    pub fn speaks(&mut self, cx: &Cx) -> Result<()> {
        self.faces.speaks(cx)?;
        self.body.as_mut().map_or(Ok(()), |b| b.faces.speaks(cx))
    }
    /// The call has got louder or quieter. Nothing is painted.
    pub fn hears(&mut self, cx: &Cx) -> Result<()> {
        self.swing.hears(cx)
    }
    /// In a scene nothing can be heard, and yet its song plays.
    pub fn hums(&self, to: &smooth_compose::parts::Hum) -> Result<()> {
        self.wave.iter().map(|w| &w.2).chain(self.sways.iter().map(|s| &s.3)).try_for_each(|w| w.hums(to))
    }
    /// The apps in the mixer are louder or quieter. Nothing is painted.
    pub fn glow(&mut self, cx: &Cx) -> Result<()> {
        self.body.as_mut().map_or(Ok(()), |b| b.lights.glow(cx))
    }
    /// The timeline that can always be seen.
    fn line(&mut self, cx: &Cx) -> Result<()> {
        let (k, area) = (cx.scale, (self.size.w, self.size.h));
        let Some(l) = self.out.timeline else {
            if let Some((_, t)) = self.timeline.take() {
                self.drop_part(&t.visual);
            }
            return Ok(());
        };
        match &mut self.timeline {
            Some((was, t)) => {
                let time = cx.motion.content_in();
                t.resize(area.0, area.1)?;
                if was.r != l.r {
                    // Another shape of picture before it, or more room after it.
                    t.lay(px(l.r, k), l.value, cx.motion.room(), cx.motion.content_out())?;
                    was.value = l.value;
                }
                if (was.fill, was.track) != (l.fill, l.track) {
                    t.color(l.track, l.fill, time)?;
                }
                if was.still != l.still {
                    t.rest(l.still, time)?;
                }
                *was = Line { value: was.value, ..l };
                self.along(cx, l.value)
            }
            none => {
                let t = Timeline::new(cx.gfx, area, px(l.r, k), l.value, l.track, l.fill)?;
                t.rest(l.still, Duration::ZERO)?;
                self.stage.Children()?.InsertAtBottom(&t.visual)?;
                *none = Some((l, t));
                Ok(())
            }
        }
    }
    fn along(&mut self, cx: &Cx, v: f32) -> Result<()> {
        let Some((l, t)) = &mut self.timeline else { return Ok(()) };
        let far = (l.value - v).abs() * l.r.w;
        l.value = v;
        // A second is less than a pixel. Another song, or another place in it, is a way to go.
        t.go(v, cx.motion.room().filter(|_| far > 2.0))
    }
    /// Light passes along what is done, once.
    pub fn shine(&self) -> Result<()> {
        match &self.timeline {
            Some((l, t)) if !l.still => t.shine(),
            _ => Ok(()),
        }
    }

    /// The frame around what is chosen.
    fn ring(&mut self, cx: &Cx) -> Result<()> {
        let k = cx.scale;
        match self.out.ring {
            Some((r, q)) => {
                if self.ring.is_none() {
                    let f = Frame::new(cx.gfx, (2.0 * k).round(), cx.pal().chosen)?;
                    self.root.Children()?.InsertAtTop(&f.visual)?;
                    self.ring = Some(f);
                }
                let spring = ring_spring(cx.motion.ring(), !self.out.thumbs.is_empty());
                self.ring.as_ref().unwrap().go(px(r, k), q * k, spring, Duration::ZERO)
            }
            None => {
                if let Some(f) = self.ring.take() {
                    self.drop_part(&f.visual);
                }
                Ok(())
            }
        }
    }
    /// The ground under what is chosen. Nothing waits for it: what is on it has its new colours already.
    fn lay_mark(&mut self, cx: &Cx) -> Result<()> {
        let k = cx.scale;
        let Some((r, q)) = self.out.mark else {
            self.unmark();
            return Ok(());
        };
        if self.mark.is_none() {
            let f = Frame::new(cx.gfx, 0.0, cx.pal().chosen)?;
            self.root.Children()?.InsertAtBottom(&f.visual)?;
            self.mark = Some(f);
        }
        self.mark.as_ref().unwrap().go(px(r, k), q * k, cx.motion.mark(), Duration::ZERO)
    }
    /// The next time it is there at once, wherever that is.
    pub fn unmark(&mut self) {
        if let Some(f) = self.mark.take() {
            self.drop_part(&f.visual);
        }
    }
    fn parts(&mut self, cx: &Cx, was: Rect, wait: Duration) -> Result<()> {
        let k = cx.scale;
        let giving_way = self.fold.as_ref().map_or_else(|| self.root.Children(), |f| f.rest.Children())?;
        self.ring(cx)?;
        self.lay_mark(cx)?;
        match self.out.wave {
            Some((r, c)) => {
                let r = px(r, k);
                let (r, end) = (rect(0.0, 0.0, r.w, r.h), self.end.as_ref().unwrap());
                match &mut self.wave {
                    Some((at, col, w)) if *at == r => {
                        if *col != c {
                            *col = c;
                            // It gives way to words in its place.
                            w.color(c, if c.a == 0.0 { cx.motion.content_out() } else { cx.motion.content_in() })?;
                        }
                    }
                    _ => {
                        if let Some(w) = self.wave.take() {
                            self.drop_part(&w.2.visual);
                        }
                        let w = Wave::new(cx.gfx, r, c)?;
                        end.aside.Children()?.InsertAtTop(&w.visual)?;
                        self.wave = Some((r, c, w));
                    }
                }
            }
            None => {
                if let Some(w) = self.wave.take() {
                    self.drop_part(&w.2.visual);
                }
            }
        }
        match self.out.marquee.clone() {
            Some((r, t, s)) => {
                let r = px(r, k);
                if let Some(end) = self.end.as_ref().filter(|_| self.marquee.as_ref().is_none_or(|m| m.0 != r || m.1 != t)) {
                    let m = Marquee::new(cx.gfx, end, r, end.slide.target().0 - r.right(), k, &t, s)?;
                    giving_way.InsertAtTop(&m.visual)?;
                    if was.w > 0.0 {
                        come_after(cx, &m.visual, wait)?;
                    }
                    if let Some(old) = self.marquee.replace((r, t, m)) {
                        leave(cx, &old.2.visual, &mut self.gone)?;
                    }
                }
            }
            None => {
                if let Some(m) = self.marquee.take() {
                    leave(cx, &m.2.visual, &mut self.gone)?;
                }
            }
        }
        Ok(())
    }

    /// Nothing that has gone is still held here.
    #[cfg(test)]
    pub fn rests(&self) -> bool {
        self.butter.is_none() && self.gone.iter().all(|g| g.2 > Instant::now())
    }
    /// How far the download is that comes, and the word beside it.
    fn butter(&mut self, cx: &Cx) -> Result<()> {
        for v in std::mem::take(&mut self.hidden.2) {
            let time = cx.motion.word_out();
            fade(&v, None, 0.0, time, Duration::ZERO)?;
            self.gone.push((self.root.clone(), v.cast()?, cx.now + time + LATE));
        }
        let is = self.out.butter;
        if let Some((_, b, over)) = self.butter.take_if(|(nr, b, _)| is.is_none_or(|i| i.nr != *nr || (i.r.w, i.r.h) != b.size())) {
            // At its end it goes by itself.
            let until = if let Some(o) = over.filter(|_| is.is_none()) {
                o + butter::OVER
            } else {
                b.leave(cx.motion.content_out())?;
                cx.now + cx.motion.content_out()
            };
            self.gone.push((self.root.clone(), b.visual.cast()?, until + LATE));
        }
        let Some(i) = is else { return Ok(()) };
        if self.butter.is_none() {
            let b = butter::Butter::new(cx.gfx, (i.r.w, i.r.h), cx.scale)?;
            self.root.Children()?.InsertAtTop(&b.visual)?;
            self.butter = Some((i.nr, b, None));
        }
        let (_, b, over) = self.butter.as_mut().unwrap();
        let at = px(i.r, cx.scale);
        b.visual.SetOffset(Vector3 { X: at.x, Y: at.y, Z: 0.0 })?;
        if over.is_some() {
            return Ok(());
        }
        b.show(&i.way, i.surge, i.known, i.held, cx.pal().dark, !cx.motion.reduced, cx.now, cx.motion.content_in())?;
        if i.over {
            *over = Some(cx.now);
            b.end()?;
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn said(&self) -> Option<&str> {
        self.hidden.1.last().map(|w| &*w.is.text)
    }
    /// Another number, and nothing else.
    pub fn count(&mut self, cx: &Cx) -> Result<()> {
        let (Some(text), Some(w)) = (views::arrivals::count(cx.st), self.hidden.1.iter_mut().find(|w| w.is.of == COUNT)) else { return Ok(()) };
        if w.is.text != text {
            w.is.text = text;
            w.paint(cx)?;
        }
        Ok(())
    }
    /// Show the buttons that belong to what is pointed at.
    fn unhide(&mut self, cx: &Cx) -> Result<()> {
        let on = self.on;
        let at = |body: bool| {
            on.map(|p| match p? {
                Place::Chrome(i) => (!body).then_some(i),
                Place::Body(i) => body.then_some(i),
            })
        };
        self.hidden.show(cx, &self.root, at(false), None)?;
        match &mut self.body {
            Some(b) => {
                b.tiles.point(cx, at(true))?;
                b.hidden.show(cx, &b.scroller, at(true), b.flow.veil())
            }
            None => Ok(()),
        }
    }
    fn buttons(&self, p: Place) -> Option<&Hidden> {
        let (all, i) = match p {
            Place::Chrome(i) => (&self.hidden, i),
            Place::Body(i) => (&self.body.as_ref()?.hidden, i),
        };
        all.0.iter().find(|h| h.is.at == i)
    }

    /// Match the sprites on screen with the ones the view declared: move, change, add, remove.
    /// `row`: they lie in the bar, which was so wide, is so wide right now, and moves like that. `song`: the end of the one
    /// before them, from where to where, and where it is right now.
    fn sprites(&mut self, cx: &Cx, row: Option<(f32, f32, Option<Spring>)>, song: Option<(f32, f32, f32)>) -> Result<()> {
        let k = cx.scale;
        let list = std::mem::take(&mut self.out.sprites);
        let first = row.map_or(self.sprites.is_empty(), |r| r.0 == 0.0);
        let mut old = std::mem::take(&mut self.sprites);
        let ride = row.map_or(cx.motion.follow(), |r| r.2);
        // From where to where the row goes, and where in it something new has to begin.
        let (mut going, mut coming) = (vec![], vec![]);
        if let Some((was, live, _)) = row {
            (going, coming) = (vec![(0.0, 0.0), (was, self.size.w)], vec![(0.0, 0.0), (self.size.w, live)]);
            if let Some((from, to, now)) = song {
                going.push((from, to));
                coming.push((to, now));
            }
            for s in list.iter().filter(|s| (s.magnify || s.draw.inside()) && self.held.as_ref() != Some(&s.key)) {
                let Some(l) = old.get(&s.key) else { continue };
                let (r, half) = (px(s.r, k), px(s.r, k).w / 2.0);
                going.push((l.slide.target().0 + half, r.cx()));
                coming.push((r.cx(), l.slide.at(cx.now).0 + half));
            }
            going.sort_by(|a, b| a.0.total_cmp(&b.0));
            coming.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let given = self.given.take();
        for s in list.iter().filter(|s| !matches!(s.draw, Drawn::Cover(_))) {
            let kids = match &s.draw {
                Drawn::Small(..) => self.small(cx)?,
                d if d.inside() => &self.stage,
                _ => &self.above,
            }
            .Children()?;
            let r = if matches!(s.draw, Drawn::Small(..)) { Room::new(s.r, k).px } else { px(s.r, k) };
            let was = old.remove(&s.key);
            let fresh = was.is_none();
            let mut live = match was {
                Some(l) => l,
                None => Live { sprite: s.clone(), slide: Slide::new(cx.gfx)?, pic: None, dot: None, line: None, small: None, block: None, packet: None, answer: None, raised: false },
            };
            // Where its slide goes, and how wide that is.
            let (x, w) = if matches!(s.draw, Drawn::Dot(..)) { ((s.r.cx() * k).round() - (DOT * k).round(), (DOT * k).round() * 2.0) } else { (r.x, r.w) };
            let y = r.y;
            match &s.draw {
                Drawn::Dot(..) => {
                    if live.dot.is_none() {
                        let f = Frame::new(cx.gfx, 0.0, cx.pal().faint)?;
                        live.slide.visual.Children()?.InsertAtTop(&f.visual)?;
                        kids.InsertAtBottom(&live.slide.visual)?;
                        live.dot = Some(f);
                    }
                    live.dot(cx, s, fresh, &mut self.gone)?;
                }
                Drawn::Small(b, _) => {
                    if live.small.is_none() {
                        let v = Shown::new(cx.gfx)?;
                        live.slide.visual.Children()?.InsertAtTop(&v.visual)?;
                        kids.InsertAtTop(&live.slide.visual)?;
                        live.small = Some(v);
                    }
                    let v = live.small.as_mut().unwrap();
                    v.lay(cx.gfx, &s.key, Room::new(s.r, k))?;
                    v.picture(b)?;
                }
                _ => {
                    let changed = !live.sprite.looks_like(s) || live.sprite.r.w != s.r.w;
                    if live.pic.is_none() {
                        let l = cx.gfx.layer()?;
                        let inner: ContainerVisual = if s.magnify {
                            let v = cx.gfx.compositor.CreateContainerVisual()?;
                            live.slide.visual.Children()?.InsertAtTop(&v)?;
                            live.answer = Some(v.clone());
                            v
                        } else {
                            live.slide.visual.clone()
                        };
                        inner.SetSize(Vector2 { X: r.w, Y: r.h })?;
                        inner.Children()?.InsertAtTop(&l.visual)?;
                        if s.draw.inside() { kids.InsertAtBottom(&live.slide.visual) } else { kids.InsertAtTop(&live.slide.visual) }?;
                        if s.magnify {
                            let dock = cx.st.cfg.bar.dock();
                            inner.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: if dock { r.h / 2.0 } else { self.ground(cx, r.h) }, Z: 0.0 })?;
                            if cx.st.cfg.bar.magnify && !cx.motion.reduced {
                                let (reach, most) = (if dock { 46.0 } else { 92.0 }, growth(cx.st, cx.motion.reduced, s.r.h));
                                cx.lens.attach(&inner.cast()?, &live.slide.visual.cast()?, &self.above.cast()?, reach * k, most)?;
                            }
                        }
                        // It stands on the edge of the screen.
                        l.visual.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: self.ground(cx, r.h), Z: 0.0 })?;
                        if s.draw == Drawn::Mark {
                            l.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
                            let b = Block::new(cx.gfx, self.way, self.turned)?;
                            l.visual.Children()?.InsertAtTop(b.visual())?;
                            live.block = Some(b);
                        }
                        if matches!(s.draw, Drawn::Packet(_)) {
                            l.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
                            let b = Packet::new(cx.gfx)?;
                            l.visual.Children()?.InsertAtTop(&b.visual)?;
                            live.packet = Some(b);
                        }
                        if matches!(s.draw, Drawn::Places(_)) {
                            // With soft edges the compositor draws two triangles, and in one see-through colour the line between
                            // them shows. The edge of this picture is empty, so it needs none.
                            l.visual.SetBorderMode(CompositionBorderMode::Hard)?;
                        }
                        live.pic = Some(l);
                    }
                    let l = live.pic.as_ref().unwrap();
                    // Twice the pixels where the picture may grow.
                    let more = if s.magnify { 2 } else { 1 };
                    if let Some(b) = &mut live.block {
                        b.dress(cx, rect(0.0, 0.0, r.w, r.h), cx.st.cfg.search.button, air(cx.st, cx.motion.reduced, s.r.w), more, None)?;
                    } else if let (Some(b), Drawn::Packet(sign)) = (&mut live.packet, &s.draw) {
                        b.dress(cx, rect(0.0, 0.0, r.w, r.h), *sign)?;
                    } else if fresh || changed || l.stale() {
                        l.paint(s.r.w, s.r.h, k * more as f32, |p| {
                            let a = p.area();
                            draw_sprite(p, &cx.pal(), s, a)
                        })?;
                        l.stretch()?;
                        l.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
                    }
                }
            }
            let given = given.as_ref().filter(|g| fresh && g.0 == s.key).map(|g| g.1);
            if fresh {
                live.slide.visual.SetCenterPoint(Vector3 { X: w / 2.0, Y: r.h / 2.0, Z: 0.0 })?;
                let from = match song {
                    _ if given.is_some() => given.unwrap_or(x),
                    _ if first => x,
                    // What comes after the song stays after it, and the edge of the glass uncovers it.
                    Some((_, to, now)) if s.draw.inside() => x + now - to,
                    _ => carried(&coming, x + w / 2.0) - w / 2.0,
                };
                live.slide.go(from, y, None, cx.now)?;
                let v = &live.slide.visual;
                if given.is_some() {
                    // It was there all the time.
                } else if !first && s.draw.inside() {
                    // A second player where there was none comes once the covers have made room for it.
                    let alone = matches!(s.draw, Drawn::Other(..)) && !old.values().any(|o| matches!(o.sprite.draw, Drawn::Other(..)));
                    come_after(cx, v, if alone { cx.motion.making_room() / 3 } else { Duration::ZERO })?;
                } else if !first {
                    // It grows into its place as fast as the others make room.
                    go(v, h!("Opacity"), ride.map(|_| 0.0), 1.0, ride, Duration::ZERO)?;
                    scale(v, ride.map(|_| 0.0), 1.0, ride, Duration::ZERO)?;
                }
            }
            if self.held.as_deref() != Some(&s.key) {
                live.slide.go(x, y, ride.filter(|_| !(fresh && first)), cx.now)?;
            }
            live.sprite = s.clone();
            self.sprites.insert(s.key.clone(), live);
        }
        // What is on its way out goes on doing so between the others, wherever they go.
        for p in &mut self.parting {
            p.to = carried(&going, p.to);
            p.slide.go(p.to - p.half, p.slide.target().1, ride, cx.now)?;
        }
        for (_, l) in old {
            let half = l.slide.visual.CenterPoint()?.X;
            let (x, y) = l.slide.target();
            let to = carried(&going, x + half);
            let v = &l.slide.visual;
            l.slide.go(to - half, y, ride, cx.now)?;
            if l.sprite.draw.inside() {
                leave(cx, v, &mut self.gone)?;
                continue;
            }
            go(v, h!("Opacity"), None, 0.0, ride, Duration::ZERO)?;
            scale(v, None, 0.0, ride, Duration::ZERO)?;
            self.parting.push(Parting { slide: l.slide, to, half, until: Instant::now() + if ride.is_some() { cx.motion.making_room() } else { Duration::ZERO } });
        }
        self.out.sprites = list;
        self.raise(cx)
    }
    /// Programs are further than they were, and that is all that is new on this page: numbers for the compositor, and words for
    /// those who cannot see them.
    pub fn far_along(&mut self, cx: &Cx) -> Result<()> {
        let tasks = cx.st.tasks_on(cx.ctx.monitor);
        let of = |id: &str| tasks.iter().find(|t| t.id == id);
        for s in &mut self.out.sprites {
            let Some(t) = s.key.strip_prefix("dot:").and_then(of) else { continue };
            let now = views::bar::dot(cx.st, &cx.pal(), t, s.r.cx(), s.r.y);
            let Some(live) = self.sprites.get_mut(&s.key).filter(|l| l.sprite.draw != now.draw) else { continue };
            live.dot(cx, &now, false, &mut self.gone)?;
            (live.sprite, *s) = (now.clone(), now);
        }
        for s in &mut self.out.spots {
            if let Act::App(id) = &s.act {
                if let Some(t) = of(id) {
                    s.label = views::bar::app_said(cx.st, t);
                }
            }
        }
        Ok(())
    }
    /// What the icons of the notification area lie on, and what is said of the sound.
    fn small(&mut self, cx: &Cx) -> Result<&ContainerVisual> {
        if self.small.is_none() {
            let v = cx.gfx.compositor.CreateContainerVisual()?;
            self.root.Children()?.InsertAbove(&v, &self.chrome.visual)?;
            self.small = Some(v);
        }
        Ok(self.small.as_ref().unwrap())
    }
    /// Icons of the notification area have another picture, or say something else, and all of them are where they were.
    /// Whether that was all there is to do.
    fn flick(&mut self, st: &State) -> Result<bool> {
        for s in &mut self.out.sprites {
            let (Drawn::Small(b, i), Some(live)) = (&mut s.draw, self.sprites.get_mut(&s.key)) else { return Ok(false) };
            let (Some(now), Some(f)) = (st.icon(&format!("tray:{i}")), &live.small) else { return Ok(false) };
            f.picture(&now)?;
            *b = now;
            live.sprite.draw = s.draw.clone();
        }
        for s in &mut self.out.spots {
            if let Act::Tray(i) = s.act {
                let tip = views::quick::tray_label(st, i);
                (s.label, s.tip) = (tip.clone(), Some(tip));
            }
        }
        Ok(true)
    }
    /// Put a held sprite under the pointer.
    pub fn carry(&self, key: &str, x: f32, k: f32) -> Result<()> {
        if let Some(l) = self.sprites.get(key) {
            l.slide.go(((x - l.sprite.r.w / 2.0) * k).round(), (l.sprite.r.y * k).round(), None, Instant::now())?;
        }
        Ok(())
    }

    /// The side of a picture that is towards the edge of the screen.
    fn ground(&self, cx: &Cx, h: f32) -> f32 {
        if cx.st.cfg.bar.edge == Edge::Bottom {
            h
        } else {
            0.0
        }
    }
    /// Where on the page a picture is right now, in pixels.
    pub fn picture_at(&self, key: &str, now: Instant) -> Option<f32> {
        self.sprites.get(key).map(|l| l.slide.at(now).0)
    }
    /// A picture is somewhere else from now on, on the page of another widget.
    pub fn give_away(&mut self, key: &str) {
        if let Some(l) = self.sprites.remove(key) {
            self.drop_part(&l.slide.visual);
        }
    }
    /// It came from there: when it is shown for the first time it is as large as ever, and `x` is where it sets out.
    pub fn take_over(&mut self, key: &str, x: f32) {
        self.given = Some((key.into(), x));
    }
    /// Let a picture feel what happened to it.
    pub fn poke(&mut self, cx: &Cx, key: &str, p: Poke) -> Result<()> {
        if key == START {
            // Its pixels are never squeezed: it has a picture for that.
            self.pressed = p == Poke::Down;
            return self.light(cx);
        }
        if self.covers.press(cx, key, p == Poke::Down)? {
            return Ok(());
        }
        let sprite = self.sprites.get(key).and_then(|l| l.pic.as_ref());
        let Some(l) = sprite.or_else(|| self.fold.as_ref()?.face(key)) else { return Ok(()) };
        let up = if cx.st.cfg.bar.edge == Edge::Bottom { cx.scale } else { -cx.scale };
        let v: Visual = l.visual.cast()?;
        match p {
            _ if cx.motion.reduced => Ok(()),
            Poke::Down => scale(&v, None, 0.8, cx.motion.feedback(), Duration::ZERO),
            Poke::Up => scale(&v, None, 1.0, cx.motion.bounce(), Duration::ZERO),
            Poke::Hop(_) if cx.motion.hop().is_zero() => scale(&v, None, 1.0, cx.motion.bounce(), Duration::ZERO),
            // A smaller hop takes less time.
            Poke::Hop(high) if cx.st.cfg.bar.dock() => play::hop(&v, high.min(DOCK_LEAP) * up, cx.motion.hop().mul_f32(0.7)),
            Poke::Hop(high) => play::hop(&v, high * up, cx.motion.hop().mul_f32((high / LEAP).sqrt().min(1.0))),
            Poke::Dip => play::dip(&v, 7.0 * up, cx.motion.bounce()),
        }
    }
    /// The pictures come out one after another, starting at the pointer. `x` is where that is on the page.
    pub fn emerge(&self, cx: &Cx, x: f32, after: Duration) -> Result<()> {
        let down = if cx.st.cfg.bar.edge == Edge::Bottom { 30.0 } else { -30.0 } * cx.scale;
        for l in self.sprites.values().filter(|l| l.sprite.magnify) {
            let Some(p) = &l.pic else { continue };
            let far = (l.sprite.r.cx() - x).abs();
            let after = after + cx.motion.wave(far * 2.2);
            let on = cx.motion.emerge((1.0 - far / 400.0).max(0.0));
            go(&p.visual, h!("Offset.Y"), on.map(|_| down), 0.0, on, after)?;
            scale(&p.visual, on.map(|_| 0.3), 1.0, on, after)?;
        }
        Ok(())
    }
    /// What stands for a new version, if it is on this page.
    pub fn packet(&mut self) -> Option<&mut Packet> {
        self.sprites.get_mut(crate::views::bar::PACKET)?.packet.as_mut()
    }
    /// Something passes under the pictures here, and each rises a little when it is there: `when` for a place on the page.
    pub fn gives_way(&self, cx: &Cx, when: impl Fn(f32) -> Duration) -> Result<()> {
        for (key, l) in &self.sprites {
            if let Some(p) = l.pic.as_ref().filter(|_| key != views::bar::PACKET) {
                talk::lift(&p.visual.cast()?, 2.2 * cx.scale, cx.motion.frame(280), when(px(l.sprite.r, cx.scale).cx()))?;
            }
        }
        Ok(())
    }
    /// The mark of Start, if it is on this page: its square, in pixels.
    pub fn mark(&self, cx: &Cx) -> Option<Rect> {
        self.sprites.get(START).map(|l| px(l.sprite.r, cx.scale))
    }
    /// The bar comes, and the pictures on it come to light one by one. `wake`: when, and from where, for a place on the page.
    /// `first`: the mark falls into its place then, before all others.
    pub fn arrive(&mut self, cx: &Cx, first: Option<Duration>, (on, light): (Option<Spring>, Duration), wake: impl Fn(Rect) -> (Duration, (f32, f32))) -> Result<()> {
        let (time, calm) = (cx.motion.landing(), cx.motion.style == Style::Calm);
        for (key, l) in &mut self.sprites {
            if let Some(first) = first.filter(|_| key == START) {
                if let Some(p) = &l.pic {
                    play::fall(&p.visual.cast()?, (if calm { 12.0 } else { 30.0 } * cx.scale).round(), time, first, calm)?;
                }
                if let Some(b) = l.block.as_mut().filter(|_| !calm) {
                    b.land(&cx.motion, first + time)?;
                }
                continue;
            }
            let (after, (dx, dy)) = wake(px(l.sprite.r, cx.scale));
            let v: Visual = match &l.pic {
                Some(p) => p.visual.cast()?,
                None => l.slide.visual.cast()?,
            };
            fade_along(&v, Some(0.0), 1.0, light, after, GENTLE)?;
            if l.pic.is_some() {
                for (name, from) in [(h!("Offset.X"), dx), (h!("Offset.Y"), dy)] {
                    if from != 0.0 {
                        go(&v, name, on.map(|_| from), 0.0, on, after)?;
                    }
                }
            }
        }
        Ok(())
    }
    /// They are to be there now, wherever they are on their way.
    pub fn hurry(&mut self, time: Duration) -> Result<()> {
        for l in self.sprites.values_mut() {
            if let Some(p) = &l.pic {
                fade(&p.visual, None, 1.0, time, Duration::ZERO)?;
                [h!("Offset.X"), h!("Offset.Y")].into_iter().try_for_each(|n| put(&p.visual, n, 0.0))?;
            } else {
                fade(&l.slide.visual, None, 1.0, time, Duration::ZERO)?;
            }
            if let Some(b) = &mut l.block {
                b.rest()?;
            }
        }
        Ok(())
    }
    /// And goes: all pictures but the mark, which leaves last, over the edge.
    pub fn depart(&self, time: Duration) -> Result<()> {
        for (key, l) in &self.sprites {
            if key != START {
                fade(&l.slide.visual, None, 0.0, time.mul_f32(0.3), Duration::ZERO)?;
            } else if let Some(p) = &l.pic {
                fade(&p.visual, None, 0.0, time.mul_f32(0.4), time.mul_f32(0.6))?;
            }
        }
        Ok(())
    }
    /// The icon that is pointed at rises a little, unless it grows. The mark of Start has an answer of its own.
    fn raise(&mut self, cx: &Cx) -> Result<()> {
        let grows = cx.st.cfg.bar.magnify && !cx.motion.reduced;
        let who = self.on[0].filter(|_| !grows).and_then(|p| self.spot(p)).filter(|s| s.bare).and_then(|s| s.pic.clone());
        let up = (LIFT * cx.scale).round() * if cx.st.cfg.bar.edge == Edge::Bottom { -1.0 } else { 1.0 };
        for (key, l) in &mut self.sprites {
            let on = who.as_ref() == Some(key) && l.sprite.draw != Drawn::Mark;
            let Some(v) = l.answer.as_ref().filter(|_| l.raised != on) else { continue };
            l.raised = on;
            go(v, h!("Offset.Y"), None, if on { up } else { 0.0 }, cx.motion.feedback(), Duration::ZERO)?;
        }
        Ok(())
    }
    /// While Start is open its mark looks another way, and it gets there as it was told to in the settings. That says
    /// something, so without motion it is there at once.
    pub fn turn(&mut self, cx: &Cx, on: bool) -> Result<()> {
        self.turned = on;
        self.light(cx)
    }
    /// What the mark of Start has to say: that it is open, pointed at, held down.
    fn light(&mut self, cx: &Cx) -> Result<()> {
        let over = self.on[0].and_then(|p| self.spot(p)).is_some_and(|s| s.pic.as_deref() == Some(START));
        let is = (self.turned, over, self.pressed && over);
        if let Some(b) = self.sprites.get_mut(START).and_then(|l| l.block.as_mut()) {
            b.to(cx, cx.st.cfg.search.button, is)?;
            self.way = b.way;
        }
        Ok(())
    }
    /// The page takes the place of another one, and Start stays as open as it was.
    fn takes_over(&mut self, from: &Page) {
        (self.turned, self.way) = (from.turned, from.way);
    }

    /// A place gives way under the finger and lights up from there; `None` when it is let go.
    pub fn press(&mut self, cx: &Cx, p: Place, at: Option<(f32, f32)>) -> Result<()> {
        let k = cx.scale;
        if let (Place::Chrome(_), Some((r, q))) = (p, self.spot(p).filter(|s| s.bare).and_then(Spot::lit)) {
            // The icon gives way by itself. A quiet tile says where, for as long as it is held.
            let time = cx.motion.content_in().mul_f32(0.6);
            return match at {
                Some(_) => self.behind(cx)?.go(px(r, k), q * k, None, time),
                None => self.hover.as_ref().map_or(Ok(()), |f| f.hide(time)),
            };
        }
        if let (Place::Body(i), Some(row)) = (p, &self.row) {
            return row.press(cx, i, at.is_some());
        }
        let frame = match p {
            _ if self.buttons(p).is_some() => self.buttons(p).and_then(|h| Some(&h.layer.as_ref()?.1)),
            Place::Chrome(_) => self.hover.as_ref().map(Ground::now),
            Place::Body(_) => self.body.as_ref().map(|b| b.hover.now()),
        };
        if let Some(f) = frame {
            let (by, on) = if at.is_some() { (2.0 * k, cx.motion.feedback()) } else { (0.0, cx.motion.bounce()) };
            f.squeeze(by, on)?;
        }
        let time = cx.motion.bloom();
        let Some(((x, y), (r, q))) = at.zip(self.spot(p).and_then(Spot::lit)).filter(|_| !time.is_zero()) else { return Ok(()) };
        let c = cx.pal().glow;
        let light = c.alpha((c.a * 3.2).min(0.5));
        // Above what is painted, below what moves.
        let (host, above, x, y): (_, Visual, _, _) = match (p, &self.body) {
            (Place::Body(_), Some(b)) => (b.scroller.clone(), b.hover.visual.cast()?, x - b.area.x, y - b.area.y + b.scroll),
            _ => (self.root.clone(), self.chrome.visual.cast()?, x, y),
        };
        let v = play::bloom(cx.gfx, px(r, k), q * k, (x * k, y * k), light, time)?;
        host.Children()?.InsertAbove(&v, &above)?;
        self.gone.push((host, v.cast()?, Instant::now() + time));
        Ok(())
    }

    /// The song has gone on. Only the line moves; nothing is painted.
    pub fn progress(&mut self, cx: &Cx, v: f32) -> Result<()> {
        if let Some(s) = self.out.spots.iter_mut().find(|s| s.role == Role::Slider) {
            s.value = v;
        }
        self.along(cx, v)?;
        self.fold.as_mut().map_or(Ok(()), |f| f.progress(cx, v))
    }
    /// Another line of the song in the panel. `go`: the page goes there too.
    pub fn sing(&mut self, cx: &Cx, go: bool) -> Result<()> {
        self.body.as_mut().map_or(Ok(()), |b| b.sing(cx, &What::Player, go))
    }
    /// Another line of the song in the bar. Only its letters are painted. `false`: the name of the song gives way to it, or comes
    /// back, and a long one is more than words. So all of it has to be painted.
    pub fn say(&mut self, cx: &Cx, words: Vec<Word>) -> Result<bool> {
        let (Some(m), Some(f), Some(end)) = (&mut self.out.morph, &mut self.fold, &self.end) else { return Ok(true) };
        if m.words == words {
            return Ok(true);
        }
        let sung = |w: &[Word]| w.iter().any(|w| w.verse.is_some());
        if sung(&m.words) != sung(&words) {
            return Ok(false);
        }
        m.words = words;
        f.say(cx, end, m, &mut self.gone).map(|()| true)
    }
    /// More of an answer in the chat. `false`: all of it has to be painted.
    pub fn write(&mut self, cx: &Cx, w: &What) -> Result<bool> {
        self.body.as_mut().map_or(Ok(false), |b| b.write(cx, w))
    }
    /// Something else is marked in it.
    pub fn mark_up(&mut self, cx: &Cx) -> Result<()> {
        self.body.as_mut().and_then(|b| b.speech.as_mut()).map_or(Ok(()), |s| s.mark(cx))
    }
    /// How many layers its words are on, and how many of those have just come.
    #[cfg(test)]
    pub fn speech_layers(&self) -> (usize, usize) {
        self.body.as_ref().and_then(|b| b.speech.as_ref()).map_or((0, 0), |s| s.layers())
    }
    /// How far a conversation is scrolled, and whether that is its end.
    pub fn standing(&self) -> Option<(f32, bool)> {
        self.body.as_ref().filter(|b| b.speech.is_some()).map(|b| (b.scroll, b.at_end()))
    }
    /// The point of it that is at this one of the page, even outside of the view.
    pub fn in_speech(&self, x: f32, y: f32, anywhere: bool) -> Option<(f32, f32)> {
        let b = self.body.as_ref().filter(|b| b.speech.is_some() && (anywhere || b.area.contains(x, y)))?;
        Some((x - b.area.x, y - b.area.y + b.scroll))
    }
    /// What the music in the bar really says: its words, and the title that passes.
    #[cfg(test)]
    pub fn says(&self) -> (Vec<(String, Option<usize>)>, Option<String>) {
        let words = self.fold.iter().flat_map(|f| f.says()).map(|(t, v)| (t.into(), v)).collect();
        (words, self.marquee.as_ref().map(|m| m.1.clone()))
    }
    pub fn has_wave(&self) -> bool {
        self.wave.is_some() || self.sways.is_some()
    }

    /// What is at a point of the page. Later spots lie on top of earlier ones.
    pub fn hit(&self, x: f32, y: f32) -> Option<Place> {
        if let Some(r) = self.row.as_ref().filter(|r| r.area().contains(x, y)) {
            return r.hit(x, y).map(Place::Body);
        }
        if let Some(b) = self.body.as_ref().filter(|b| b.area.contains(x, y)) {
            let (bx, by) = (x - b.area.x, y - b.area.y + b.scroll);
            return b.out.spots.iter().rposition(|s| s.r.contains(bx, by)).map(Place::Body);
        }
        self.out.spots.iter().rposition(|s| s.r.contains(x, y)).map(Place::Chrome)
    }
    pub fn spot(&self, p: Place) -> Option<&Spot> {
        match p {
            Place::Chrome(i) => self.out.spots.get(i),
            Place::Body(i) => match &self.row {
                Some(r) => r.spots.get(i),
                None => self.body.as_ref()?.out.spots.get(i),
            },
        }
    }
    /// Where a spot is on the page, scrolling included.
    pub fn place(&self, p: Place) -> Option<Rect> {
        let r = self.spot(p)?.r;
        Some(match (p, &self.body, &self.row) {
            (Place::Body(_), _, Some(row)) => row.on_page(r),
            (Place::Body(_), Some(b), _) => r.offset(b.area.x, b.area.y - b.scroll),
            _ => r,
        })
    }
    /// Do something with the gallery of the themes, if it is here.
    pub fn gallery<R>(&mut self, f: impl FnOnce(&mut Gallery, Option<&Veil>) -> R) -> Option<R> {
        let b = self.body.as_mut()?;
        Some(f(b.gallery.as_mut()?, b.flow.veil()))
    }
    #[cfg(test)]
    pub fn block(&self) -> &Block {
        self.sprites[START].block.as_ref().unwrap()
    }
    /// The mark of Start, if it is on this page.
    pub fn mascot(&self) -> Option<&ContainerVisual> {
        Some(self.sprites.get(START)?.block.as_ref()?.visual())
    }
    /// Where the list is on the page, and how far it is scrolled.
    pub fn list(&self) -> Option<(Rect, f32)> {
        self.body.as_ref().map(|b| (b.area, b.scroll))
    }
    /// Take something off the page, with its middle at a point of that.
    pub fn lift(&mut self, cx: &Cx, key: &smooth_core::folders::Key, at: (f32, f32)) -> Result<()> {
        self.leave_pin(cx, Duration::ZERO)?;
        self.lifted = Some(Lifted::new(cx, &self.root, key, at)?);
        Ok(())
    }
    pub fn carry_pin(&self, cx: &Cx, at: (f32, f32)) -> Result<()> {
        self.lifted.as_ref().map_or(Ok(()), |l| l.to(cx, at))
    }
    pub fn land_pin(&self, cx: &Cx, at: (f32, f32), size: f32) -> Result<()> {
        self.lifted.as_ref().map_or(Ok(()), |l| l.land(cx, at, size))
    }
    /// It goes after so long: until then what lies under it has come.
    pub fn leave_pin(&mut self, cx: &Cx, wait: Duration) -> Result<()> {
        let wait = if cx.motion.reduced { Duration::ZERO } else { wait };
        self.lifted.take().map_or(Ok(()), |l| l.leave(wait, cx.motion.content_out(), &mut self.gone))
    }
    /// How far the list is scrolled.
    pub fn scrolled(&self) -> f32 {
        self.body.as_ref().map_or(0.0, |b| b.scroll)
    }
    /// See `Out::stands`.
    #[cfg(test)]
    pub fn rows(&self) -> Vec<(u64, f32)> {
        self.out.stands.clone()
    }
    /// How far anything on it is from where it comes to rest.
    #[cfg(test)]
    pub fn astray(&self) -> f32 {
        let now = Instant::now();
        self.flow.iter().chain(self.body.as_ref().map(|b| &b.flow)).map(|f| f.astray(now)).fold(0.0, f32::max)
    }
    /// Where the chosen one of the list is on the page.
    pub fn chosen(&self) -> Option<Rect> {
        if let Some(r) = &self.row {
            // The cards come first, and the chosen one says so.
            return r.spots.iter().find(|s| matches!(s.role, Role::Radio(true))).map(|s| r.on_page(s.r));
        }
        self.body.as_ref().and_then(|b| Some(b.out.ring?.0.offset(b.area.x, b.area.y - b.scroll)))
    }
    /// Whether something in the scrolled part can be seen.
    pub fn in_view(&self, r: Rect) -> bool {
        if let Some(row) = &self.row {
            return r.right() > row.area().x + 2.0 && r.x < row.area().right() - 2.0;
        }
        self.body.as_ref().is_none_or(|b| r.bottom() > b.area.y + 2.0 && r.y < b.area.bottom() - 2.0)
    }
    /// All places in reading order: what is above the scrolled part, the part itself, the rest.
    pub fn order(&self) -> Vec<Place> {
        let chrome = (0..self.out.spots.len()).map(Place::Chrome);
        let Some((y, n)) = self.row.as_ref().map(|r| (r.area().y, r.spots.len())).or_else(|| self.body.as_ref().map(|b| (b.area.y, b.out.spots.len()))) else { return chrome.collect() };
        let (top, bottom): (Vec<_>, Vec<_>) = chrome.partition(|p| matches!(p, Place::Chrome(i) if self.out.spots[*i].r.y < y));
        top.into_iter().chain((0..n).map(Place::Body)).chain(bottom).collect()
    }
    /// The place of a field's text on the page and the size of its letters.
    pub fn edit(&self, f: Field) -> Option<(Rect, f32)> {
        let find = |o: &Out| o.edits.iter().find(|e| e.0 == f).map(|e| (e.1, e.2));
        find(&self.out).or_else(|| {
            let b = self.body.as_ref()?;
            find(&b.out).map(|(r, s)| (r.offset(b.area.x, b.area.y - b.scroll), s))
        })
    }
    /// The caret on the page, for input methods.
    pub fn caret(&self) -> Option<Rect> {
        self.out.caret.or_else(|| {
            let b = self.body.as_ref()?;
            b.out.caret.map(|r| r.offset(b.area.x, b.area.y - b.scroll))
        })
    }

    /// The light on the page itself, made when it is first wanted.
    fn behind(&mut self, cx: &Cx) -> Result<&Ground> {
        if self.hover.is_none() {
            let f = Ground::new(cx)?;
            // On a block that is filled it could not be seen from below.
            let under = self.dials.over().map_or_else(|| self.ground_on(), |d| d.cast())?;
            self.root.Children()?.InsertAbove(&f.visual, &under)?;
            self.hover = Some(f);
        }
        Ok(self.hover.as_ref().unwrap())
    }
    /// What is painted: the lights lie on that.
    fn ground_on(&self) -> Result<Visual> {
        self.small.as_ref().map_or_else(|| self.chrome.visual.cast(), |s| s.cast())
    }
    /// Light the place that this has opened from, for as long as it is open. It is the light of the pointer: that is not laid
    /// on top of it, and takes its place once the panel has gone. `x`: where on the page it came from.
    fn opened(&mut self, cx: &Cx, w: Option<(&What, f32)>) -> Result<()> {
        let who = w.and_then(|(w, x)| {
            let all = || self.out.spots.iter().enumerate().filter(|(_, s)| !s.bare && s.lit().is_some() && s.opens(w));
            // Asked for with the keyboard it belongs to none of them in particular, and least to something that passes.
            all().find(|(_, s)| s.r.x <= x && x <= s.r.right()).or_else(|| all().rfind(|(_, s)| s.chip.is_none())).map(|(i, _)| i)
        });
        let time = cx.motion.content_in().mul_f32(0.6);
        match who.and_then(|i| self.out.spots[i].lit()) {
            Some((r, q)) => {
                if self.open.is_none() {
                    let f = Frame::new(cx.gfx, 0.0, cx.pal().glow)?;
                    self.root.Children()?.InsertAbove(&f.visual, &self.ground_on()?)?;
                    self.open = Some(f);
                }
                self.open.as_ref().unwrap().go(px(r, cx.scale), q * cx.scale, cx.motion.room(), time)?;
            }
            None => self.open.as_ref().map_or(Ok(()), |f| f.hide(time))?,
        }
        if std::mem::replace(&mut self.opened, who) != who {
            self.hover(cx, self.on[0])?;
        }
        Ok(())
    }
    pub fn hover(&mut self, cx: &Cx, p: Option<Place>) -> Result<()> {
        let k = cx.scale;
        self.on[0] = p;
        self.knobs(cx)?;
        self.light(cx)?;
        self.raise(cx)?;
        self.unhide(cx)?;
        // On such a button the place it belongs to stays lit.
        let lit = p.map(|p| match (p, self.buttons(p)) {
            (Place::Chrome(_), Some(h)) => Place::Chrome(h.is.of),
            (Place::Body(_), Some(h)) => Place::Body(h.is.of),
            _ => p,
        });
        let glow = lit.filter(|p| self.opened.is_none_or(|i| *p != Place::Chrome(i))).and_then(|p| self.spot(p).filter(|s| !s.bare).and_then(Spot::lit).map(|(r, q)| (p, r, q)));
        let (time, spring) = (cx.motion.content_in().mul_f32(0.6), cx.motion.feedback());
        // Between a widget and its own buttons it draws together and opens up again.
        let one = self.out.morph.is_some();
        // Within a list the highlight slides, across the page it does not.
        let near = |f: &Ground, r: Rect| {
            spring.filter(|_| {
                one || f.at().is_some_and(|a| {
                    (a.w - r.w).abs() <= 1.0 && (a.h - r.h).abs() <= 1.0 && (a.cx() - r.cx()).abs().min((a.cy() - r.cy()).abs()) < 1.0 && (a.cx() - r.cx()).hypot(a.cy() - r.cy()) < r.w.max(r.h) * 1.6
                })
            })
        };
        let line = p.and_then(|p| self.spot(p)).is_some_and(|s| s.role == Role::Slider);
        let pic = p.and_then(|p| self.spot(p)?.pic.clone());
        if let Some(f) = &mut self.fold {
            f.near(cx, line)?;
            if let Some(m) = &self.out.morph {
                f.light(cx, m, pic.as_deref())?;
            }
        }
        self.covers.song(cx, pic.as_deref())?;
        if let Some(row) = &mut self.row {
            row.point(cx, p.and_then(|p| if let Place::Body(i) = p { Some(i) } else { None }))?;
        }
        if let Some((_, t)) = &self.timeline {
            t.near(px(rect(0.0, 0.0, 0.0, if line { LINE.1 } else { LINE.0 }), k).h, spring, cx.motion.content_out())?;
        }
        if let Some(v) = self.body.as_mut().and_then(|b| b.verses.as_mut()) {
            v.point(
                cx,
                p.and_then(|p| match p {
                    Place::Body(i) => Some(i),
                    _ => None,
                }),
            )?;
        }
        let mut done = [false; 2];
        match glow {
            Some((Place::Chrome(_), r, q)) => {
                let f = self.behind(cx)?;
                let r = px(r, k);
                f.go(r, q * k, near(f, r), time)?;
                done[0] = true;
            }
            Some((Place::Body(_), r, q)) => {
                if let Some(b) = &self.body {
                    let r = px(r, k);
                    b.hover.go(r, q * k, near(&b.hover, r), time)?;
                    done[1] = true;
                }
            }
            None => {}
        }
        if let Some(f) = self.hover.as_ref().filter(|_| !done[0]) {
            f.hide(time)?;
        }
        if let Some(b) = self.body.as_ref().filter(|_| !done[1]) {
            b.hover.hide(time)?;
        }
        Ok(())
    }

    /// A fine line has its knob while somebody is on it.
    fn knobs(&mut self, cx: &Cx) -> Result<()> {
        let at = self.on.map(|p| match &self.spot(p?)?.act {
            Act::Slide(s) => Some(s.clone()),
            _ => None,
        });
        self.dials.point(cx, at.each_ref().map(Option::as_ref))
    }

    /// The frame that shows where the keyboard is.
    pub fn focus(&mut self, cx: &Cx, w: &What, p: Option<Place>) -> Result<()> {
        self.on[1] = p;
        self.knobs(cx)?;
        self.unhide(cx)?;
        if let Some(f) = &self.focus {
            f.hide(Duration::ZERO)?;
        }
        if let Some(f) = self.body.as_ref().and_then(|b| b.focus.as_ref()) {
            f.hide(Duration::ZERO)?;
        }
        if let Some(row) = &mut self.row {
            row.focus(cx, p.and_then(|p| if let Place::Body(i) = p { Some(i) } else { None }), &mut self.gone)?;
        }
        let Some((p, r, q)) = p.and_then(|p| self.spot(p).map(|s| (p, s.ground.unwrap_or(s.r), s.glow.or_else(|| dial::corner(&self.out, s)).unwrap_or(10.0)))) else { return Ok(()) };
        let k = cx.scale;
        let make = || Frame::new(cx.gfx, (2.0 * k).round(), cx.pal().text);
        match p {
            Place::Chrome(_) => {
                if self.focus.is_none() {
                    let f = make()?;
                    self.root.Children()?.InsertAtTop(&f.visual)?;
                    self.focus = Some(f);
                }
                self.focus.as_ref().unwrap().go(px(r, k), q * k, None, Duration::ZERO)
            }
            Place::Body(_) => {
                let Some(b) = &mut self.body else { return Ok(()) };
                if b.focus.is_none() {
                    let f = make()?;
                    b.scroller.Children()?.InsertAtTop(&f.visual)?;
                    b.focus = Some(f);
                }
                b.focus.as_ref().unwrap().go(px(r, k), q * k, None, Duration::ZERO)?;
                b.show(cx, w, r)
            }
        }
    }

    /// Bring what is selected in the scrolled part into view, or what has just been unfolded there.
    pub fn reveal(&mut self, cx: &Cx, w: &What) -> Result<()> {
        if let Some(r) = &mut self.row {
            return r.show(cx, cx.st.selected, &mut self.gone);
        }
        match self.body.as_mut().and_then(|b| Some((b.out.opened.or(b.out.ring.map(|r| r.0))?, b))) {
            Some((r, b)) => b.show(cx, w, r),
            None => Ok(()),
        }
    }
    /// How much of the scrolled part can be seen at once.
    pub fn view(&self) -> f32 {
        self.body.as_ref().map_or(0.0, |b| b.area.h)
    }
    /// All of it can be seen, so there is nothing to scroll.
    pub fn fits(&self) -> bool {
        self.body.as_ref().is_none_or(|b| b.limit() <= 0.5)
    }
    /// Returns whether there was anything to scroll. The pointer may be anywhere on the page.
    pub fn scroll(&mut self, cx: &Cx, w: &What, by: f32) -> Result<bool> {
        let spring = cx.motion.follow().map(|s| Spring::new(s.omega, 1.0));
        match self.body.as_mut().filter(|b| b.limit() > 0.0) {
            Some(b) => b.go(cx, w, b.scroll + by, spring).map(|_| true),
            None => Ok(false),
        }
    }

    fn leave(&self, time: Duration) -> Result<()> {
        fade(&self.pane, None, 0.0, time, Duration::ZERO)?;
        fade(&self.above, None, 0.0, time, Duration::ZERO)
    }
    /// Leave together with the glass that closes around it.
    fn shrink(&self, (ax, ay): (f32, f32), time: Duration) -> Result<()> {
        for v in [&self.pane, &self.above] {
            v.SetCenterPoint(Vector3 { X: self.size.w * ax, Y: self.size.h * ay, Z: 0.0 })?;
            sway(v, 0.0, FOLDED, time)?;
        }
        Ok(())
    }
    /// Into the glass, over all that is there.
    fn lay(&self, glass: &Glass) -> Result<()> {
        glass.content.Children()?.InsertAtTop(&self.pane)?;
        glass.above.Children()?.InsertAtTop(&self.above)?;
        self.pin(glass, self.left)
    }
    fn remove(&self, glass: &Glass) {
        let _ = glass.content.Children().and_then(|c| c.Remove(&self.pane));
        let _ = glass.above.Children().and_then(|c| c.Remove(&self.above));
    }
    fn tick(&mut self, now: Instant) -> Option<Instant> {
        // Touching the compositor without need would wake this thread again, forever.
        self.gone.retain(|(host, v, t)| {
            if now >= *t {
                let _ = host.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        self.parting.retain(|p| {
            if now >= p.until {
                let v = &p.slide.visual;
                let _ = v.Parent().and_then(|p| p.Children()).and_then(|c| c.Remove(v));
            }
            now < p.until
        });
        let flow = self.flow.as_mut().and_then(|f| f.tick(now));
        let list = self.body.as_mut().and_then(|b| b.flow.tick(now));
        let swing = self.swing.tick(now);
        let scene = self.showcase.tick(now);
        self.gone.iter().map(|g| g.2).chain(flow).chain(list).chain(swing).chain(scene).chain(self.parting.iter().map(|p| p.until)).min()
    }
}

#[cfg(test)]
thread_local! {
    /// This cannot be painted, as when the graphics device is lost.
    pub static BROKEN: std::cell::RefCell<Option<What>> = const { std::cell::RefCell::new(None) };
}

pub struct Surface {
    pub what: What,
    key: views::Key,
    /// The list under the chrome changed since anyone asked: places have new numbers.
    pub swapped: bool,
    pub glass: Glass,
    pub page: Page,
    old: Vec<(Page, Instant)>,
    /// The page is turning into the same one in other colours.
    melting: Option<Melting>,
    /// Where it is or is heading, in units of the interface.
    pub rect: Rect,
    /// The icon it came out of and goes back into, if any.
    pub origin: Option<Door>,
    /// The line before a widget of the dock, and whether it is to be seen.
    line: Option<(ContainerVisual, bool)>,
    /// What it says of the sound, if it is a widget.
    heard: Option<u64>,
}

/// The page that goes, and what shows it together with the one that comes: what is in the glass, and what is above it.
struct Melting {
    was: Page,
    inside: Melt,
    above: Option<Melt>,
}

#[cfg(test)]
thread_local!(pub static TIPS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
/// How often a tip has come, or was made anew where it is.
#[cfg(test)]
fn made(what: &What) {
    if matches!(what, What::Tip(_) | What::Packet) {
        TIPS.set(TIPS.get() + 1);
    }
}

impl Surface {
    /// `anchor`: the point that stays while the glass grows.
    pub fn new(cx: &Cx, style: &GlassStyle, overlay: (f32, f32), what: &What, r: Rect, anchor: (f32, f32)) -> Result<Box<Surface>> {
        let mut s = Self::empty(cx, style, overlay, what, r, anchor)?;
        while s.is_behind() {
            s.fill_in(cx)?;
        }
        Ok(s)
    }
    /// The same without what is on it, for one that is about to `unfold`. It is some 30 KB, and goes from one list to the next
    /// with every refresh.
    pub fn empty(cx: &Cx, style: &GlassStyle, overlay: (f32, f32), what: &What, r: Rect, anchor: (f32, f32)) -> Result<Box<Surface>> {
        #[cfg(test)]
        made(what);
        let glass = Glass::new(cx.gfx, overlay)?;
        if matches!(what, What::Menu(_)) {
            glass.over()?;
        }
        glass.style(style, &cx.pal(), Duration::ZERO)?;
        glass.set_anchor(anchor.0, anchor.1)?;
        let mut s = Box::new(Surface {
            what: what.clone(),
            key: views::key_on(cx.st, &cx.ctx, what),
            swapped: false,
            page: Page::new(cx, &glass)?,
            glass,
            old: vec![],
            melting: None,
            rect: r,
            origin: None,
            line: None,
            heard: None,
        });
        s.glass.move_to(s.shape(cx, r), None)?;
        s.page.due = Due::All;
        Ok(s)
    }
    /// What is on a panel cannot be seen for the first pictures of its way. So the glass sets out at once, and this is painted in
    /// the turns after: first the page, with all there is to know about it, and then what takes long on it, one thing in each.
    pub fn is_behind(&self) -> bool {
        self.page.due != Due::Nothing
    }
    pub fn fill_in(&mut self, cx: &Cx) -> Result<()> {
        match self.page.due {
            Due::Nothing => Ok(()),
            Due::All => self.page.paint(cx, &self.glass, &self.what, self.rect, false, None),
            Due::Rest(seen) => self.page.rest(cx, &self.what, seen),
        }
    }
    fn shape(&self, cx: &Cx, r: Rect) -> Shape {
        Shape { rect: px(r, cx.scale), radius: views::radius(&cx.pal(), &self.what, r.h) * cx.scale }
    }
    /// Show `what` at `r`. Paints only when `dirty` touches what is shown.
    pub fn update(&mut self, cx: &Cx, what: &What, r: Rect, dirty: u32, spring: Option<Spring>) -> Result<()> {
        if dirty == views::topic::ALL {
            self.page.forget();
        }
        let key = views::key_on(cx.st, &cx.ctx, what);
        let mut change = views::change(&self.key, &key);
        let dirty = if self.hears(cx, what, dirty) { dirty } else { dirty & !views::topic::SOUND };
        let other = self.what != *what;
        let rows = [&self.what, what].map(|w| matches!(w, What::Island(_)));
        if change == views::Change::InPlace && other && !views::flows(&self.what, what) {
            change = views::Change::Page;
        }
        // Another step, tab or page of the same thing: its parts find their new places.
        let staged = views::staged(cx.st, &cx.ctx, what);
        let flows = staged && self.page.staged && views::related(&self.what, what);
        // An open island closes: what was in it stays until the glass is small, or one would see it empty.
        let shuts = matches!(what, What::Island(_)) && !matches!(self.what, What::Island(_));
        let was_on = std::mem::replace(&mut self.what, what.clone());
        let sized = (px(r, cx.scale).w, px(r, cx.scale).h) != (self.page.size.w, self.page.size.h);
        let (mut spring, mut painted) = (spring, Ok(()));
        if sized || other || change != views::Change::InPlace {
            self.melted()?;
        }
        if flows {
            let swap = other || change != views::Change::InPlace;
            // The panel moves as its parts do, so that all of it comes to rest together.
            if (swap || sized) && rows != [true; 2] {
                spring = spring.and(views::manner(cx.motion, what).glide);
            }
            if !swap && !sized && dirty & views::topics(what) != 0 && self.page.refresh_row(cx, what)? {
                self.rect = r;
                return Ok(());
            }
            // Under a finger this comes with every frame.
            if !swap && !sized && dirty & views::topics(what) == views::topic::SOUND && self.page.steady(cx, what) {
                self.rect = r;
                return self.page.levels(cx, what);
            }
            if swap || sized || dirty & views::topics(what) != 0 {
                self.key = key;
                self.swapped |= swap;
                painted = self.page.paint(cx, &self.glass, what, r, swap, spring);
                self.rect = r;
                return painted.and(self.glass.move_at(self.shape(cx, r), spring, self.page.since));
            }
            if dirty & views::topic::POSITION != 0 {
                self.page.second(cx)?;
            }
        } else if change == views::Change::Page {
            self.key = key;
            #[cfg(test)]
            made(what);
            let ring = self.page.ring.as_ref().and_then(|f| f.at());
            let mut next = Page::new(cx, &self.glass)?;
            next.left = rows == [true; 2];
            next.takes_over(&self.page);
            let (mut out, into) = (if shuts { cx.motion.folding() } else { cx.motion.content_out() }, cx.motion.content_in());
            // One turns into the other without a gap between them, see below. Whatever else opens is not seen at first.
            let at_once = rows[1] || views::full(&was_on, what) || matches!(what, What::Windows(_) | What::Switch);
            if !at_once && !into.is_zero() && !out.is_zero() {
                next.due = Due::All;
            }
            let mut fill = || -> Result<()> {
                // The selection frame crosses over from the old page.
                if let Some(at) = ring {
                    let f = Frame::new(cx.gfx, (2.0 * cx.scale).round(), cx.pal().chosen)?;
                    f.go(at, 12.0 * cx.scale, None, Duration::ZERO)?;
                    next.root.Children()?.InsertAtTop(&f.visual)?;
                    next.size = px(r, cx.scale);
                    self.glass.pin(&next.pane, next.size.w, next.size.h)?;
                    self.glass.pin(&next.above, next.size.w, next.size.h)?;
                    next.ring = Some(f);
                }
                if next.due == Due::All {
                    return Ok(());
                }
                next.paint(cx, &self.glass, what, r, false, None)
            };
            if let Err(e) = fill() {
                // Half a page must not stay behind.
                next.remove(&self.glass);
                self.rect = r;
                let _ = self.glass.move_at(self.shape(cx, r), spring, cx.now);
                return Err(e);
            }
            // The same widget in another size, or the windows of the next app: much of it is the same, so one turns into the
            // other without a gap between them.
            let mut after = out.mul_f32(0.5);
            let windows = !self.page.out.thumbs.is_empty() && !next.out.thumbs.is_empty();
            // Somebody else has the place of the music now: what was there goes first.
            let full = views::full(&was_on, what);
            // Between two pages that are full to the edges one would see an empty glass for a moment.
            if rows == [true; 2] && !other && staged == self.page.staged || windows || full || *what == What::Switch {
                (out, after) = (into, Duration::ZERO);
            }
            let enter = || -> Result<()> {
                let ((ax, ay), to) = (self.glass.anchor(), px(r, cx.scale));
                for v in [&next.pane, &next.above].into_iter().filter(|_| !into.is_zero()) {
                    fade(v, Some(0.0), 1.0, into, after)?;
                    // It opens up together with the glass.
                    v.SetCenterPoint(Vector3 { X: to.w * ax, Y: to.h * ay, Z: 0.0 })?;
                    // In the bar nothing opens: another size there would only blur the letters until it is over.
                    // And the live pictures only know their own size.
                    if rows != [true; 2] && *what != What::Switch && next.out.thumbs.is_empty() {
                        zoom(v, Some(0.95), 1.0, into * 3)?;
                    }
                }
                Ok(())
            };
            // The pages change places even if they do not move: one of them would stay for good.
            let entered = enter();
            let was = std::mem::replace(&mut self.page, next);
            let leave = || -> Result<()> {
                if rows == [true; 2] && !was.left {
                    was.pin(&self.glass, true)?;
                } else if was.left && !rows[1] {
                    // The glass opens up around it.
                    was.pin(&self.glass, false)?;
                }
                if shuts && !out.is_zero() {
                    was.shrink(self.glass.anchor(), out)
                } else {
                    was.leave(out)
                }
            };
            painted = entered.and(leave());
            self.old.push((was, Instant::now() + out));
        } else if sized || other || dirty & views::topics(what) != 0 {
            painted = self.page.paint(cx, &self.glass, what, r, false, spring);
        }
        // It takes its place in any case, or it would lie over the others until it is painted.
        self.rect = r;
        painted.and(self.glass.move_at(self.shape(cx, r), spring, cx.now))
    }
    pub fn again(&mut self, cx: &Cx, news: u32) -> Result<()> {
        if news == views::topic::ALL {
            self.page.forget();
        }
        let what = self.what.clone();
        let news = if self.hears(cx, &what, news) { news } else { news & !views::topic::SOUND } & views::topics(&what);
        if news == 0 {
            return Ok(());
        }
        if news == views::topic::SOUND && self.page.steady(cx, &what) {
            return self.page.levels(cx, &what);
        }
        if news == views::topic::TRAY {
            // The icons are the same ones as before, and that is all this widget asks for.
            if what == What::Island(Island::Trumpet) || what == What::Island(Island::Tray) && self.page.flick(cx.st)? {
                return Ok(());
            }
        }
        self.page.paint(cx, &self.glass, &what, self.rect, false, None)
    }
    /// Whether the sound is news here. On the bar it is not as long as it says the same number.
    fn hears(&mut self, cx: &Cx, what: &What, news: u32) -> bool {
        if !matches!(what, What::Island(_)) {
            self.heard = None;
            return true;
        }
        if news & views::topic::SOUND == 0 {
            return true;
        }
        let now = Some(views::bar::heard(cx.st));
        std::mem::replace(&mut self.heard, now) != now
    }
    fn seed(cx: &Cx, r: Rect) -> Shape {
        Shape { rect: px(r, cx.scale), radius: (r.w.min(r.h) / 2.0).min(11.0) * cx.scale }
    }
    /// Grow out of where it came from.
    pub fn unfold(&self, cx: &Cx, from: Door) -> Result<()> {
        let m = cx.motion;
        for v in [&self.page.pane, &self.page.above] {
            fade(v, Some(0.0), 1.0, m.content_in(), m.content_out().mul_f32(0.5))?;
        }
        self.glass.unfold(Self::seed(cx, from.seed), self.shape(cx, self.rect), m.unfold(), m.content_out())
    }
    /// Come where it is, as it lies on something: first the glass, and what is on it right after, or
    /// one would read both at once.
    pub fn appear(&self, time: Duration) -> Result<()> {
        for v in [&self.page.pane, &self.page.above] {
            fade(v, Some(0.0), 1.0, time.mul_f32(0.7), time.mul_f32(0.3))?;
        }
        self.glass.light(time.mul_f32(0.45))
    }
    /// Go back to where it came from.
    pub fn fold(&self, cx: &Cx) -> Result<bool> {
        let Some(from) = self.origin.filter(|_| !cx.motion.reduced) else { return Ok(false) };
        self.glass.fold((from.at.0 * cx.scale, from.at.1 * cx.scale), cx.motion.halt(), cx.motion.folding())?;
        Ok(true)
    }
    /// Light what the panel that is open now came from, if that is in here.
    pub fn opened(&mut self, cx: &Cx, p: Option<&Panel>) -> Result<()> {
        let x = -self.rect.x;
        let p = p.filter(|_| matches!(self.what, What::Island(_))).map(|p| (&p.what, p.from.cx() + x));
        self.page.opened(cx, p)
    }
    /// With a line before it, or without: what is joined has none.
    pub fn divide(&mut self, cx: &Cx, on: bool) -> Result<()> {
        if self.line.as_ref().map_or(!on, |l| l.1 == on) {
            return Ok(());
        }
        let first = self.line.is_none();
        if first {
            let (c, r) = (&cx.gfx.compositor, views::bar::line(self.rect.h));
            let (host, line) = (c.CreateContainerVisual()?, c.CreateSpriteVisual()?);
            line.SetBrush(&c.CreateColorBrushWithColor(smooth_compose::glass::ui_color(cx.pal().line))?)?;
            let r = px(r, cx.scale);
            line.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
            line.SetSize(Vector2 { X: r.w.max(1.0), Y: r.h })?;
            host.Children()?.InsertAtTop(&line)?;
            self.glass.pin_left(&host, self.rect.w * cx.scale, self.rect.h * cx.scale)?;
            self.glass.above.Children()?.InsertAtBottom(&host)?;
            self.line = Some((host, on));
        }
        let Some((v, was)) = &mut self.line else { return Ok(()) };
        *was = on;
        fade(v, first.then_some(0.0), on as u8 as f32, cx.motion.popover(), Duration::ZERO)
    }
    /// The bar comes: one thing after the other, as in `Page::arrive`.
    pub fn arrive(&mut self, cx: &Cx, first: Option<Duration>, pace: (Option<Spring>, Duration), wake: impl Fn(Rect) -> (Duration, (f32, f32))) -> Result<()> {
        if let Some((v, true)) = &self.line {
            let r = px(views::bar::line(self.rect.h), cx.scale);
            fade_along(v, Some(0.0), 1.0, pace.1, wake(r).0, GENTLE)?;
        }
        self.page.arrive(cx, first, pace, wake)
    }
    pub fn hurry(&mut self, time: Duration) -> Result<()> {
        self.glass.hurry(time)?;
        if let Some((v, true)) = &self.line {
            fade(v, None, 1.0, time, Duration::ZERO)?;
        }
        self.page.hurry(time)
    }
    pub fn depart(&self, time: Duration) -> Result<()> {
        if let Some((v, true)) = &self.line {
            fade(v, None, 0.0, time.mul_f32(0.3), Duration::ZERO)?;
        }
        self.page.depart(time)
    }
    /// Colours or sizes changed: start over. In `time` the old colours turn into the new ones, with zero at once.
    /// Paint it as it is going to be and throw that away: what took long about it is known from then on.
    pub fn rehearse(&mut self, cx: &Cx) -> Result<()> {
        let mut next = Page::new(cx, &self.glass)?;
        let done = next.paint(cx, &self.glass, &self.what, self.rect, false, None);
        next.remove(&self.glass);
        done
    }
    pub fn redo(&mut self, cx: &Cx, style: &GlassStyle, time: Duration) -> Result<()> {
        self.melted()?;
        let time = if self.glass.visible() { time } else { Duration::ZERO };
        if let Some((v, on)) = self.line.take() {
            self.glass.above.Children()?.Remove(&v)?;
            self.divide(cx, on)?;
            // Where nothing is to be seen of the change, it was there all the time.
            if let Some((v, true)) = self.line.as_ref().filter(|_| time.is_zero()) {
                fade(v, None, 1.0, Duration::ZERO, Duration::ZERO)?;
            }
        }
        self.glass.style(style, &cx.pal(), time)?;
        for (p, _) in self.old.drain(..) {
            p.remove(&self.glass);
        }
        let mut next = Page::new(cx, &self.glass)?;
        next.takes_over(&self.page);
        // The theme may bring another layout. The panel only gets its new place later, but the page has its size at once.
        let (mut r, mut apart) = (self.rect, false);
        if let What::Quick(_) = &self.what {
            (r.w, r.h) = views::size(cx.st, &cx.gfx.shared, cx.ctx, &self.what);
            let key = views::key_on(cx.st, &cx.ctx, &self.what);
            apart = views::change(&self.key, &key) != views::Change::InPlace;
            self.key = key;
        }
        let mut filled = next.paint(cx, &self.glass, &self.what, r, false, None);
        if let (Ok(()), Some(b), Some(old)) = (&filled, &mut next.body, &self.page.body) {
            filled = b.resume(cx, &self.what, old.scroll);
        }
        // Better the old page than half of a new one.
        filled.inspect_err(|_| next.remove(&self.glass))?;
        let was = std::mem::replace(&mut self.page, next);
        was.remove(&self.glass);
        if time.is_zero() {
            return Ok(());
        }
        self.page.remove(&self.glass);
        // Whatever cannot be shown on its way is shown at its end.
        self.melt(cx, was, apart, time).or_else(|_| self.page.lay(&self.glass))
    }
    fn melt(&mut self, cx: &Cx, mut was: Page, apart: bool, time: Duration) -> Result<()> {
        let (c, page, glass) = (&cx.gfx.compositor, &self.page, &self.glass);
        // With another layout one page is higher than the other. Both stay on the edge that rests.
        let all = [&was.size, &page.size];
        let size = (all[0].w.max(all[1].w), all[0].h.max(all[1].h));
        let (ax, ay) = if page.left { (0.0, glass.anchor().1) } else { glass.anchor() };
        let at = all.map(|s| (((size.0 - s.w) * ax).round(), ((size.1 - s.h) * ay).round()));
        // Icons rise out of the bar, and a frame may lie around something at the edge.
        let make = |old: &ContainerVisual, new: &ContainerVisual, host: &ContainerVisual, over: f32| -> Result<Melt> {
            let m = Melt::new(c, old, new, size, at, apart, (over * cx.scale).round(), time, TURN)?;
            if page.left {
                glass.pin_left(&m.host, size.0, size.1)?;
            } else {
                glass.pin(&m.host, size.0, size.1)?;
            }
            host.Children()?.InsertAtTop(&m.host)?;
            Ok(m)
        };
        let inside = make(&was.pane, &page.pane, &glass.content, 8.0)?;
        let empty = [&was.above, &page.above].into_iter().all(|v| v.Children().and_then(|k| k.Count()).is_ok_and(|n| n == 0));
        let above = if empty { None } else { make(&was.above, &page.above, &glass.above, 48.0).ok() };
        if above.is_none() {
            glass.above.Children()?.InsertAtTop(&page.above)?;
        }
        was.dials.hold(cx)?;
        self.page.dials.hold(cx)?;
        self.melting = Some(Melting { was, inside, above });
        Ok(())
    }
    /// Whether it is on its way from one set of colours to another.
    #[cfg(test)]
    pub fn turns(&self) -> bool {
        self.melting.is_some()
    }
    /// The new colours are there: the page takes its place, as if it had been in it all along.
    fn melted(&mut self) -> Result<()> {
        let Some(m) = self.melting.take() else { return Ok(()) };
        for (m, host) in [(Some(&m.inside), &self.glass.content), (m.above.as_ref(), &self.glass.above)] {
            if let Some(m) = m {
                m.free()?;
                host.Children()?.Remove(&m.host)?;
            }
        }
        m.was.remove(&self.glass);
        self.page.dials.free()?;
        self.page.remove(&self.glass);
        self.page.lay(&self.glass)
    }
    /// The large clock looks where the pointer is.
    pub fn point_clock(&mut self, cx: &Cx, at: Option<(f32, f32)>) -> Result<()> {
        let at = at.and_then(|(x, y)| self.local(x, y));
        self.page.clock.point(&cx.motion, at, Instant::now())
    }
    /// A point of the overlay as a point of the page, if it is on this glass.
    pub fn local(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        self.rect.contains(x, y).then_some((x - self.rect.x, y - self.rect.y))
    }
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let glass = &self.glass;
        self.old.retain(|(p, t)| {
            if now >= *t {
                p.remove(glass);
            }
            now < *t
        });
        let turned = self.melting.as_mut().map(|m| m.above.iter_mut().fold(m.inside.until(now), |t, m| t.max(m.until(now))));
        let turned = turned.filter(|t| {
            if now >= *t {
                let _ = self.melted();
            }
            now < *t
        });
        let a = self.glass.tick(now).ok().flatten();
        let b = self.page.tick(now).into_iter().chain(turned).min();
        self.old.iter().map(|o| o.1).chain(a).chain(b).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::butter::{room, Reach, Strip};
    use smooth_core::config::BarStyle;
    /// Whoever has scrolled goes on seeing the same row, whatever comes or goes above it.
    #[test]
    fn a_list_grows_around_what_is_read() {
        let rows = |ids: &[u64]| ids.iter().enumerate().map(|(i, id)| (*id, i as f32 * 60.0)).collect::<Vec<_>>();
        let old = rows(&[9, 8, 7, 6, 5]);
        // At the top one sees what is new, and what comes below moves nothing.
        assert_eq!(stays(&old, &rows(&[10, 9, 8, 7, 6, 5]), 0.0), 0.0);
        assert_eq!(stays(&old, &rows(&[9, 8, 7, 6, 5, 4, 3]), 130.0), 0.0);
        assert_eq!(stays(&old, &rows(&[11, 10, 9, 8, 7, 6, 5]), 130.0), 120.0);
        assert_eq!(stays(&old, &rows(&[9, 7, 6, 5]), 130.0), -60.0);
        // The one that was looked at is gone: the next one counts, and at the end the one before.
        assert_eq!(stays(&old, &rows(&[10, 9, 8, 7, 5]), 170.0), 0.0);
        assert_eq!(stays(&old, &rows(&[10, 9, 8]), 170.0), 60.0);
        assert_eq!((stays(&old, &rows(&[1, 2]), 170.0), stays(&[], &old, 170.0)), (0.0, 0.0));
    }
    /// At every size of the icons and on every screen: whatever the block of butter does, it stays on the screen and clear of
    /// the icon beside it, also when both are as large as they get.
    #[test]
    fn the_mark_of_start_has_room_for_what_it_does() {
        let mut st = crate::render::demo(true, None, None);
        for (style, edge, magnify) in [BarStyle::Dock, BarStyle::Islands].into_iter().flat_map(|s| [Edge::Bottom, Edge::Top].map(|e| (s, e))).flat_map(|(s, e)| [(s, e, true), (s, e, false)]) {
            (st.cfg.bar.style, st.cfg.bar.edge, st.cfg.bar.magnify) = (style, edge, magnify);
            for (icon, scale) in (16..=32).step_by(2).flat_map(|i| [1.0, 1.25, 1.5, 1.75, 2.0].map(|s| (i as f32, s))) {
                st.cfg.bar.icon_size = icon;
                let (a, g) = (air(&st, false, icon), growth(&st, false, icon));
                let (n, k) = crate::logo::block((icon * scale).round());
                let px = |v: f32| (v * scale / k as f32).floor().clamp(0.0, 1e4) as i32;
                let reach = Reach { up: px(a.up), down: px(a.down), side: px(a.side) }.within(Reach::free(n));
                for way in StartMotion::ALL {
                    for f in &Strip::new(n, *way, reach, false).frames {
                        let [l, u, r, d] = f.over(room(n)).map(|v| (v * k as i32) as f32 / scale);
                        let name = format!("{style:?} {edge:?} {magnify} {icon} at {scale}: {way:?}");
                        // The one beside it begins as far from the middle between them as this one may end.
                        let half = views::bar::slot(&st) / 2.0;
                        let other = half - icon / 2.0 * (1.0 + (g - 1.0) * 0.72);
                        assert!(half - (icon / 2.0 + l.max(r)) * g > -other.max(0.0) - 0.75, "{name}: touches its neighbour");
                        let strip = layout::strip(&st) / 2.0;
                        let (up, down) = match (style, edge) {
                            (BarStyle::Dock, _) => (strip - 1.0 - (icon / 2.0 + u) * g, strip + 1.0 - (icon / 2.0 + d) * g),
                            (_, Edge::Bottom) => (0.0, (views::bar::H - icon) / 2.0 + layout::MARGIN - d * g),
                            _ => ((views::bar::H - icon) / 2.0 + layout::MARGIN - u * g, 0.0),
                        };
                        assert!(up >= -0.01 && down >= -0.01, "{name}: cut off, {up} {down}");
                    }
                }
            }
        }
    }
    #[test]
    fn a_column_begins_with_each_of_the_heavy_things() {
        let screens = [rect(260.0, 10.0, 160.0, 90.0), rect(100.0, 30.0, 160.0, 90.0), rect(420.0, 0.0, 90.0, 160.0), rect(265.0, 100.0, 160.0, 60.0)];
        assert_eq!(cuts(&screens, (0.0, 480.0)), [260.0, 420.0], "one below another goes with it");
        assert!(cuts(&screens, (480.0, 480.0)).is_empty() && cuts(&screens[..1], (0.0, 480.0)).is_empty() && cuts(&[], (0.0, 480.0)).is_empty());
    }
    #[test]
    fn a_strip_painted_in_columns_looks_the_same() {
        let _queue = crate::bench::stage();
        let gfx = Gfx::new().unwrap();
        let mut st = crate::render::demo(true, None, None);
        crate::render::desk(&mut st);
        let ctx = Ctx { docked: false, apps: 9, monitor: 1, w: 2560.0, h: 1380.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        for k in [1.0f32, 1.25] {
            let (w, h) = (620.0f32, 480.0f32);
            let px = ((w * k) as u32, (h * k) as u32);
            let heavy = std::cell::RefCell::new(vec![]);
            let body = |p: &mut Painter| {
                p.inner(rect(0.0, 0.0, w, 2000.0), |p| {
                    let mut ui = Ui::staged(p, &st, ctx);
                    views::body(&mut ui, &What::Settings(crate::state::Page::Bar));
                    heavy.replace(ui.done().heavy);
                })
            };
            let whole = gfx.offscreen(px.0, px.1, k, body).unwrap();
            let at = cuts(&heavy.borrow(), (0.0, h));
            assert_eq!(at.len(), 2, "a column for each of the three screens");
            let edges: Vec<f32> = [0.0].into_iter().chain(at).chain([w]).collect();
            for e in edges.windows(2) {
                // As a layer does it that is only touched there.
                let (from, to) = ((e[0] * k).floor() as u32, ((e[1] * k).ceil() as u32).min(px.0));
                let column = gfx.offscreen(px.0, px.1, k, |p| {
                    p.clip(rect(from as f32 / k, 0.0, (to - from) as f32 / k, h));
                    body(p);
                    p.unclip();
                });
                let column = column.unwrap();
                for y in 0..px.1 {
                    let line = |v: &[u8]| v[((y * px.0 + from) * 4) as usize..((y * px.0 + to) * 4) as usize].to_vec();
                    let off = line(&whole).iter().zip(line(&column)).map(|(a, b)| a.abs_diff(b)).max();
                    assert!(off.is_some_and(|v| v <= 1), "from {from} to {to} in line {y} at {k}: {off:?} apart");
                }
                assert!(column.iter().any(|v| *v > 0));
            }
        }
    }
    #[test]
    fn strips_meet_without_sharing_a_pixel() {
        for screen in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 3.0] {
            for size in [0.88, 1.0, 1.14, 1.3] {
                let k: f32 = screen * size;
                for i in 0..20 {
                    let (y, h) = strip(i, 1e5, k);
                    let next = strip(i + 1, 1e5, k).0;
                    assert_eq!((y * k).round() + (h * k).ceil(), (next * k).round(), "strip {i} at {k}");
                    assert!(((y * k) - (y * k).round()).abs() < 0.01);
                }
            }
        }
    }

    #[test]
    fn ring_skips_glide_when_live_thumbnails_are_present() {
        let s = Some(Spring::new(18.0, 0.9));
        assert_eq!(ring_spring(s, false), s);
        assert_eq!(ring_spring(s, true), None);
        assert_eq!(ring_spring(None, false), None);
        assert_eq!(ring_spring(None, true), None);
    }
}
