// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The list of finished downloads: the end of the bar grows over the parcel, and in it lies a line for each of the others. What is in
//! the parcel, and for how long, is not decided here.
//!
//! It is the bar itself that grows, to the eye: glass of the same kind, which begins with exactly the shape of the bar and lies over it.
//! Where it ends with the bar it is there in its stead, and the bar is cut off under it; beside that only what is above the bar is seen
//! of it. So body, rim and shadow are one outline. Where it leaves the bar in the middle, a small piece rounds the corner between them.
//! All of that hangs on the glass and not on the screen, so it stays one while both of them move. The welcome (`table.rs`) is grown in
//! the same way.
use super::*;
use smooth_core::arrivals::{line, lines, sheet, PAD, ROW};
use smooth_core::tips::Tip;

/// How round the corner is between the bar and what grows out of it.
pub(super) const JOINT: f32 = 12.0;
/// How far a round corner of glass goes along its side, for its radius: it begins softly.
const CORNER: f32 = 1.3;
/// How much nearer to the bar a line sets out, and how much later than the one before it.
const NEARER: f32 = 14.0;
const AFTER: Duration = Duration::from_millis(18);
/// The number of the line that is no download but the tip about them. Theirs begin at one.
const TIP: u64 = 0;
/// So far it cannot be told from the bar.
const FAR: f32 = 1.0e5;

pub(super) struct Fan {
    /// What it grows out of, and the clip that takes away its end.
    pub base: Visual,
    cut: bool,
    /// The parcel has an island of its own.
    own: bool,
    /// Whether each had no shadow to begin with, for the bar has one there or none at all.
    pub sheets: Vec<(Glass, bool)>,
    pub joints: Vec<ContainerVisual>,
    /// The lines, cut off along the sheet and at the bar.
    pub lines: Glass,
    /// Where all of it ends at the bar.
    pub cuts: Vec<InsetClip>,
    /// What can be seen of the lines, and how high they all are.
    area: Rect,
    all: f32,
    by: f32,
    /// When it is the bar again.
    until: Option<Instant>,
}
impl Fan {
    /// All of it at once, with one spring.
    pub fn go(&self, to: Shape, spring: Option<Spring>, now: Instant) -> Result<()> {
        self.sheets.iter().map(|s| &s.0).chain([&self.lines]).try_for_each(|g| g.move_at(to, spring, now))
    }
    /// The bar has no shadow of its own where this one begins.
    pub fn shades(&self, on: bool, time: Duration) -> Result<()> {
        self.sheets.iter().filter(|s| s.1).try_for_each(|s| s.0.shade(on, time))
    }
    pub fn remove(&self) {
        let roots = self.sheets.iter().map(|s| &s.0.root).chain(&self.joints).chain([&self.lines.root]);
        for v in roots {
            let _ = v.Parent().and_then(|p| p.Children()?.Remove(v));
        }
        self.free();
    }
    /// The bar is whole again.
    fn free(&self) {
        if self.cut {
            let _ = self.base.SetClip(None);
        }
    }
}
/// The lines, and the parcel under them.
#[derive(Clone, Copy)]
pub(super) struct List {
    lines: Rect,
    parcel: Rect,
}
impl List {
    pub fn on(&self, from: Rect) -> bool {
        [self.lines, self.parcel].iter().any(|r| r.contains(from.cx(), from.cy()))
    }
    /// What is said about one of them is beside the list: over it, it would be on the others.
    pub fn beside(&self, from: Rect, s: (f32, f32), high: f32) -> Rect {
        const GAP: f32 = 8.0;
        let all = self.lines;
        let x = if all.x - GAP - s.0 >= layout::MARGIN { all.x - GAP - s.0 } else { all.right() + GAP };
        // Nor on the bar.
        let (a, b) = if self.parcel.y > all.y { (layout::MARGIN, all.bottom() - GAP - s.1) } else { (all.y + GAP, high - s.1) };
        rect(x, (from.cy() - s.1 / 2.0).clamp(a.min(b), b.max(a)), s.0, s.1)
    }
}
/// What lies left of `x`, or right of it, and above `y` or below.
fn part(c: &Compositor, x: (f32, f32), y: (f32, f32)) -> Result<InsetClip> {
    // The visual has no size, so the other sides count from its corner as well.
    c.CreateInsetClipWithInsets(x.0, y.0, -x.1, -y.1)
}
/// What is above the bar, or below one at the top, `more` pixels into it. `along`: glass that ends where the bar does, which is `high`.
pub(super) fn beyond(c: &Compositor, along: &Glass, x: (f32, f32), high: f32, top: bool, more: f32) -> Result<InsetClip> {
    let clip = part(c, x, (-FAR, FAR))?;
    if top {
        along.tie(&clip, h!("TopInset"), &format!("g.py - g.h * g.ay + {}", high - more))?;
    } else {
        along.tie(&clip, h!("BottomInset"), &format!("-(g.py + g.h * (1 - g.ay) - {})", high - more))?;
    }
    Ok(clip)
}

impl Overlay {
    /// The nearest to the bar first.
    pub fn arrival_slots(&self) -> Vec<Slot> {
        self.arrived.iter().filter(|a| a.0 != TIP).map(|a| Slot::Arrival(a.0 as u16)).collect()
    }
    /// The list, as far as it can be seen. The tip is no list: clicks go through it to whatever is behind.
    pub fn arrivals_area(&self) -> Option<Rect> {
        self.fan.as_ref().filter(|f| f.until.is_none() && !self.arrived.iter().any(|a| a.0 == TIP)).map(|f| f.area)
    }
    /// How far it can be turned.
    pub fn arrivals_beyond(&self) -> f32 {
        self.fan.as_ref().map_or(0.0, |f| (f.all - f.area.h).max(0.0))
    }
    /// The line at a point. There is nothing between them.
    pub(super) fn hit_arrival(&self, x: f32, y: f32) -> Option<(Slot, (f32, f32))> {
        let area = self.arrivals_area().filter(|a| a.contains(x, y))?;
        let y = y.clamp(area.y, area.bottom());
        let (id, s) = self.arrived.iter().find(|a| a.1.rect.y <= y && y <= a.1.rect.bottom())?;
        Some((Slot::Arrival(*id as u16), (x - s.rect.x, y - s.rect.y)))
    }
    pub(super) fn arrivals_list(&self) -> Option<List> {
        Some(List { lines: self.arrivals_area()?, parcel: self.surface(Slot::Bar(Island::Parcel))?.rect })
    }
    /// The parcel lies on glass of its own, and the sheet is there in its stead.
    pub(super) fn arrivals_own(&self) -> bool {
        self.fan.as_ref().is_some_and(|f| f.own)
    }
    /// The parcel as a shape something can go into.
    fn parcel(&self, st: &State) -> Option<Shape> {
        let r = self.bar.iter().find(|b| b.0 == Island::Parcel)?.1.rect;
        let (r, round) = views::arrivals::ground(st, r);
        Some(Shape { rect: px(r, self.scale), radius: round * self.scale })
    }
    /// The glass under the parcel, and whether nothing else is on it.
    fn under_parcel(&self, st: &State) -> Option<(&Glass, bool)> {
        if let Some(g) = self.grounds.iter().find(|g| !g.leaving && g.run.who.contains(&Island::Parcel)) {
            return Some((&g.glass, false));
        }
        let own = &self.bar.iter().find(|b| b.0 == Island::Parcel)?.1;
        if !st.cfg.bar.dock() {
            return Some((&own.glass, true));
        }
        self.docks().into_iter().find(|d| d.1.contains(own.rect.cx(), own.rect.cy())).map(|d| (d.0, false))
    }

    pub(super) fn arrivals(&mut self, st: &State, motion: Motion, dirty: u32) -> Result<()> {
        let a = &st.arrivals;
        let mine = a.on == Some(self.m.id);
        let tip = st.tip == Some(Tip::Take);
        if self.fan.is_none() && self.arrived.is_empty() && !(mine && (a.open || tip || a.back.is_some())) {
            return Ok(());
        }
        let now = Instant::now();
        let k = self.scale;
        let top = st.cfg.bar.edge == Edge::Top;
        let place = self.bar.iter().find(|b| b.0 == Island::Parcel).map(|b| b.1.rect);
        let base = self.under_parcel(st).map(|(g, own)| (g.root.cast::<Visual>(), g.target(), own));
        // It lies on something else now, or on nothing: what is there cannot go on.
        let other = |f: &Fan| base.as_ref().is_none_or(|b| b.0.as_ref().ok() != Some(&f.base));
        let mut at_once = std::mem::take(&mut self.fan_again);
        if let Some(f) = self.fan.take_if(|f| place.is_none() || other(f)) {
            if place.is_none() {
                // The parcel has gone, so it goes as well.
                f.free();
                let time = motion.popover().mul_f32(0.6);
                for v in f.sheets.iter().map(|s| &s.0.root).chain(&f.joints).chain([&f.lines.root]) {
                    fade(v, None, 0.0, time, Duration::ZERO)?;
                }
                self.fans.push((f, now + time));
            } else {
                f.remove();
                at_once = true;
            }
            self.arrived.clear();
        }
        let want = match () {
            _ if mine && a.open => a.above(),
            _ if mine && tip => vec![TIP],
            _ => vec![],
        };
        if let (Some(place), Some((root, shape, own))) = (place, base) {
            // A panel is there because somebody has asked for it.
            let panels = self.bar.iter().any(|b| !matches!(b.1.what, What::Island(_))) || self.pop.is_some() || self.is_laid();
            let on = !want.is_empty() && !panels;
            if on || self.fan.is_some() {
                self.unfold(st, motion, (root?, shape, own), place, if on { want.len() } else { 0 }, top, at_once, now)?;
            }
            if self.fan.is_some() {
                self.lay_lines(st, motion, dirty, if on { &want } else { &[] }, top, now)?;
            }
        }
        if let Some((id, at)) = a.back.filter(|_| mine && !motion.reduced) {
            // Nobody took it, so it glides from the pointer into the parcel.
            let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: k, lens: &self.lens, now };
            let (w, h) = views::arrivals::HELD;
            let (x, y) = ((at.0 - self.m.x) as f32 / k, (at.1 - self.m.y) as f32 / k);
            let r = rect(x - w / 2.0, y - h * super::HANGS, w, h);
            let s = Surface::new(&cx, &self.style, (self.m.w as f32, self.m.h as f32), &What::Arrival(id), r, (0.0, 0.0))?;
            self.shelf.Children()?.InsertAtTop(&s.glass.root)?;
            s.glass.show()?;
            if let Some(to) = self.parcel(st) {
                s.glass.move_at(to, motion.retreat(), now)?;
            }
            s.glass.dim(motion.popover())?;
            fade(&s.glass.root, Some(1.0), 0.0, motion.popover().mul_f32(0.6), motion.popover().mul_f32(0.4))?;
            self.leaving.push((s, None));
        }
        Ok(())
    }

    /// The sheet over `n` lines, or back to the bar if there is none.
    #[allow(clippy::too_many_arguments)]
    fn unfold(&mut self, st: &State, motion: Motion, (root, base, own): (Visual, Shape, bool), place: Rect, n: usize, top: bool, at_once: bool, now: Instant) -> Result<()> {
        let k = self.scale;
        let flat = px(base.rect, 1.0 / k);
        let edge = if top { flat.bottom() } else { flat.y };
        let (all, seen) = lines(n, if top { self.ctx.h - edge } else { edge });
        let plan = sheet(flat, place, seen, top);
        let round = if base.radius > 1.0 { base.radius } else { layout::DOCK_ROUND * k };
        // Its sides are those of the bar to the pixel.
        let mut at = px(plan.at, k);
        let ends = (at.x, at.right());
        let (a, b) = (if plan.flush.0 { base.rect.x } else { ends.0 }, if plan.flush.1 { base.rect.right() } else { ends.1 });
        let up = px(rect(0.0, 0.0, 0.0, plan.at.h - flat.h), k).h;
        at = rect(a, if top { base.rect.y } else { base.rect.y - up }, b - a, base.rect.h + up);
        let to = Shape { rect: at, radius: round };
        let first = self.fan.is_none();
        if first {
            let from = Shape { rect: rect(a, base.rect.y, b - a, base.rect.h), radius: round };
            let f = self.grow(st, root, own, plan.flush, from, base.rect.h, top)?;
            self.shelf.Children()?.InsertAtTop(&f.lines.root)?;
            if let Some((_, s)) = self.bar.iter().find(|b| b.0 == Island::Parcel).filter(|_| own) {
                s.glass.matter(false, Duration::ZERO, Duration::ZERO)?;
            }
            self.fan = Some(f);
        }
        let Some(f) = &mut self.fan else { return Ok(()) };
        let spring = match n {
            _ if at_once => None,
            0 => motion.shut(),
            _ if first || f.until.is_some() => motion.unfold(),
            _ => motion.room(),
        };
        f.go(to, spring, now)?;
        f.shades(n > 0, motion.popover())?;
        if n > 0 {
            f.area = rect(plan.lines.0, if top { edge } else { edge - seen - PAD }, plan.lines.1 - plan.lines.0, seen + PAD);
            f.all = all + PAD;
        }
        f.until = (n == 0).then(|| now + spring.map_or(Duration::ZERO, |_| f.lines.left(now).max(motion.popover().mul_f32(0.5))));
        Ok(())
    }
    /// Everything it is made of, with the shape of the bar, which is `high` and ends where that does. Whoever calls this puts the lines
    /// where they belong.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn grow(&self, st: &State, base: Visual, own: bool, flush: (bool, bool), from: Shape, high: f32, top: bool) -> Result<Fan> {
        let c = &self.gfx.compositor;
        let style = if own { &self.style } else { &self.block_style };
        let anchor = (
            if flush.1 {
                1.0
            } else if flush.0 {
                0.0
            } else {
                0.5
            },
            if top { 0.0 } else { 1.0 },
        );
        let piece = |style: &GlassStyle| -> Result<Glass> {
            let g = Glass::new(&self.gfx, (self.m.w as f32, self.m.h as f32))?;
            g.style(style, &st.pal, Duration::ZERO)?;
            g.set_anchor(anchor.0, anchor.1)?;
            g.move_to(from, None)?;
            g.show()?;
            Ok(g)
        };
        let mid = (from.rect.x + from.rect.w / 2.0).round();
        let mut fan = Fan { base, cut: false, own, sheets: vec![], joints: vec![], lines: piece(&self.bare)?, cuts: vec![], area: Rect::default(), all: 0.0, by: 0.0, until: None };
        let host = fan.base.Parent()?.Children()?;
        if own {
            let g = piece(style)?;
            host.InsertBelow(&g.root, &fan.base)?;
            fan.sheets.push((g, false));
        } else {
            let (whole, none) = (flush == (true, true), flush == (false, false));
            let mut last: Visual = fan.base.clone();
            if !whole {
                // The side that leaves the bar in the middle.
                let g = piece(style)?;
                let x = if none {
                    (-FAR, FAR)
                } else if flush.1 {
                    (-FAR, mid)
                } else {
                    (mid, FAR)
                };
                // Over the rim of the bar, which goes on under it.
                let clip = beyond(c, &fan.lines, x, high, top, self.lap())?;
                g.root.SetClip(&clip)?;
                fan.cuts.push(clip);
                g.shade(false, Duration::ZERO)?;
                host.InsertAbove(&g.root, &last)?;
                last = g.root.cast()?;
                fan.sheets.push((g, true));
            }
            if !none {
                // The side that ends with it.
                let g = piece(style)?;
                if !whole {
                    let (its, others) = if flush.1 { ((mid, FAR), (-FAR, mid)) } else { ((-FAR, mid), (mid, FAR)) };
                    g.root.SetClip(&part(c, its, (-FAR, FAR))?)?;
                    fan.base.SetClip(&part(c, others, (-FAR, FAR))?)?;
                } else {
                    fan.base.SetClip(&part(c, (0.0, 0.0), (0.0, 0.0))?)?;
                }
                // What lies along the edge of the screen has no shadow there.
                g.shade(!self.ctx.docked, Duration::ZERO)?;
                fan.cut = true;
                host.InsertAbove(&g.root, &last)?;
                last = g.root.cast()?;
                fan.sheets.push((g, self.ctx.docked));
            }
            for left in [true, false].into_iter().filter(|l| if *l { !flush.0 } else { !flush.1 }) {
                let v = self.joint(st, &fan.lines, left, top, high, from.radius)?;
                host.InsertAbove(&v, &last)?;
                fan.joints.push(v);
            }
        }
        if high > 0.0 {
            // The lines come out from behind the edge of the bar.
            let clip = beyond(c, &fan.lines, (-FAR, FAR), high, top, 0.0)?;
            fan.lines.root.SetClip(&clip)?;
            fan.cuts.push(clip);
        }
        Ok(fan)
    }
    /// So many pixels of one piece lie on the next one. On its way everything is between two pixels, and that must not be seen.
    pub(super) fn lap(&self) -> f32 {
        (1.0 + self.scale).ceil()
    }
    /// The corner between the bar and one side of the sheet, as large as there is room for: as long as the sheet is so low that its own
    /// corner, which is `round`, reaches down to the bar, there is no side it could lie at.
    #[allow(clippy::too_many_arguments)]
    fn joint(&self, st: &State, along: &Glass, left: bool, top: bool, high: f32, round: f32) -> Result<ContainerVisual> {
        let (r, lap) = ((JOINT * self.scale).round(), self.lap());
        let n = (r + lap) as u32;
        let (body, rim) = (st.pal.solid, st.pal.rim.alpha(st.pal.rim.a * 0.85));
        let line = body.mix(rim.alpha(1.0), rim.a);
        let mut bgra = Vec::with_capacity((n * n * 4) as usize);
        for y in 0..n {
            for x in 0..n {
                // Counted from the middle of the circle that is cut out.
                let (x, y) = (if left { x } else { n - 1 - x }, if top { n - 1 - y } else { y });
                let far = (x as f32 + 0.5).hypot(y as f32 + 0.5) - r;
                let (there, inside) = ((far + 0.5).clamp(0.0, 1.0), (far - 0.5).clamp(0.0, 1.0));
                let c = line.mix(body, inside);
                bgra.extend([c.b, c.g, c.r, 1.0].map(|v| (v * there * 255.0).round() as u8));
            }
        }
        let layer = self.gfx.layer()?;
        layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &bgra))?;
        let v = self.gfx.compositor.CreateContainerVisual()?;
        v.Children()?.InsertAtTop(&layer.visual)?;
        // A little of it lies on the sheet and on the bar, however small it is.
        let x = if left { format!("g.px - g.w * g.ax - {r}") } else { format!("g.px + g.w * (1 - g.ax) - {lap}") };
        let y = if top { format!("g.py - g.h * g.ay + {}", high - lap) } else { format!("g.py + g.h * (1 - g.ay) - {}", high + r) };
        along.tie(&v, h!("Offset"), &format!("Vector3({x}, {y}, 0)"))?;
        v.SetCenterPoint(Vector3 { X: if left { r + lap } else { 0.0 }, Y: if top { 0.0 } else { r + lap }, Z: 0.0 })?;
        along.tie(&v, h!("Scale"), &format!("Vector3(1, 1, 1) * Clamp((g.h - {}) / {r}, 0, 1)", high + CORNER * round))?;
        Ok(v)
    }
    /// A line for each of them that can be seen.
    #[allow(clippy::too_many_arguments)]
    fn lay_lines(&mut self, st: &State, motion: Motion, dirty: u32, want: &[u64], top: bool, now: Instant) -> Result<()> {
        let k = self.scale;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: k, lens: &self.lens, now };
        let size = (self.m.w as f32, self.m.h as f32);
        let Some(f) = &mut self.fan else { return Ok(()) };
        let seen = f.area.h - PAD;
        let by = st.arrivals.turned.clamp(0.0, (f.all - f.area.h).max(0.0));
        let was = std::mem::replace(&mut f.by, by);
        let edge = if top { f.area.y } else { f.area.bottom() };
        let beside = (f.area.x, f.area.right());
        let at = |i: usize, by: f32| line(i, edge, beside, by, top);
        // One more on either side, which comes and goes behind the edge.
        let in_sight = |i: usize| (i as f32 + 2.0) * ROW > by && (i as f32 - 1.0) * ROW < by + seen;
        let list: Vec<(u64, usize)> = want.iter().copied().enumerate().filter(|(i, _)| in_sight(*i)).map(|(i, id)| (id, i)).collect();
        let away = if top { -1.0 } else { 1.0 };
        let fresh = self.arrived.is_empty();
        for i in (0..self.arrived.len()).rev().filter(|i| !list.iter().any(|w| w.0 == self.arrived[*i].0)).collect::<Vec<_>>() {
            let (id, s) = self.arrived.remove(i);
            if st.arrivals.held == Some(id) {
                // It hangs on the pointer now.
                f.lines.content.Children()?.Remove(&s.glass.root)?;
                continue;
            }
            if !motion.reduced && !want.is_empty() {
                let r = s.glass.target();
                let to = match want.iter().position(|w| *w == id) {
                    // Turned out of sight.
                    Some(n) => px(at(n, by), k),
                    // It is the parcel now, or is not there any more.
                    None if st.arrivals.newest() == Some(id) => r.rect.offset(0.0, away * ROW * k),
                    None => r.rect,
                };
                s.glass.move_at(Shape { rect: to, ..r }, motion.room(), now)?;
            }
            s.glass.dim(motion.popover().mul_f32(0.6))?;
            self.leaving.push((s, None));
        }
        for (id, i) in &list {
            let (what, r) = (What::Arrival(*id), at(*i, by));
            if let Some((_, s)) = self.arrived.iter_mut().find(|a| a.0 == *id) {
                s.update(&cx, &what, r, dirty, motion.room())?;
                continue;
            }
            let s = Surface::new(&cx, &self.bare, size, &what, r, (0.0, if top { 0.0 } else { 1.0 }))?;
            f.lines.content.Children()?.InsertAtTop(&s.glass.root)?;
            s.glass.show()?;
            if fresh {
                let after = AFTER * *i as u32;
                s.glass.uncover((0.0, away * NEARER * k), motion.unfold(), if motion.reduced { Duration::ZERO } else { after }, motion.popover().mul_f32(0.8), true)?;
            } else if was != by {
                s.glass.move_at(Shape { rect: px(at(*i, was), k), ..s.glass.target() }, None, now)?;
                s.glass.move_at(Shape { rect: px(r, k), ..s.glass.target() }, motion.room(), now)?;
            } else {
                // It was in the parcel until now.
                s.glass.uncover((0.0, away * ROW * k), motion.room(), Duration::ZERO, motion.popover().mul_f32(0.8), true)?;
            }
            self.arrived.push((*id, s));
        }
        self.arrived.sort_by_key(|a| list.iter().position(|w| w.0 == a.0));
        Ok(())
    }
    /// Once it is the bar again, the bar takes over.
    pub(super) fn tick_arrivals(&mut self, now: Instant) -> Option<Instant> {
        for (f, _) in self.fans.extract_if(.., |f| now >= f.1) {
            f.remove();
        }
        let left = self.fans.iter().map(|f| f.1).min();
        let Some(until) = self.fan.as_ref().and_then(|f| f.until) else { return left };
        if now < until {
            return Some(left.map_or(until, |l| l.min(until)));
        }
        let f = self.fan.take()?;
        if f.own {
            if let Some((_, s)) = self.bar.iter().find(|b| b.0 == Island::Parcel) {
                let _ = s.glass.matter(true, Duration::ZERO, Duration::ZERO);
            }
        }
        f.remove();
        left
    }
    /// Other colours, or other glass: what is there is made anew in the same shape.
    pub(super) fn restyle_arrivals(&mut self) {
        if let Some(f) = self.fan.take() {
            f.remove();
            self.arrived.clear();
            self.fan_again = true;
            if let Some((_, s)) = self.bar.iter().find(|b| b.0 == Island::Parcel).filter(|_| f.own) {
                let _ = s.glass.matter(true, Duration::ZERO, Duration::ZERO);
            }
        }
    }
}
