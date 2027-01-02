//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use crate::views::welcome::{Body, ASIDE};
use smooth_compose::painter::Shared;
use smooth_core::arrange::{fit, Want};
use smooth_core::centre::Room;
use smooth_core::config::{Edge, Island, Width};
use smooth_core::join::RHYTHM;
use smooth_core::layout::{fit_apps, grow, row, Item, Placed};
use smooth_core::zones::{self, Zone};
use smooth_core::{rect, Rect};
use std::cell::Cell;
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar, and how tall the dock is.
pub fn strip(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        bar::pill_h(st) + DOCK_PAD * 2.0
    } else {
        bar::PILL_H + MARGIN * 2.0 - 4.0
    }
}
/// Around the islands in the dock.
pub const DOCK_PAD: f32 = 1.0;
/// Beside the first and the last widget. What is lit in them is then as far from the end of the dock as from its long sides,
/// so its corners and those of the dock have one centre.
const DOCK_SIDE: f32 = 1.0;
pub const DOCK_ROUND: f32 = 14.0;
/// Between the music at rest and the edge of the screen.
fn off_edge(st: &State, ctx: Ctx) -> f32 {
    match (st.cfg.bar.dock(), ctx.docked) {
        (true, true) => DOCK_PAD,
        (true, false) => MARGIN + DOCK_PAD,
        _ => MARGIN,
    }
}
/// Between two groups of the bar where the middle has to give way: what is between two islands is not enough to see that they
/// are not of one group.
const BETWEEN: f32 = 16.0;
/// The same between two pieces of the dock.
const APART: f32 = 10.0;
fn between(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        APART + 2.0 * DOCK_SIDE
    } else {
        BETWEEN
    }
}
fn gap(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        0.0
    } else {
        GAP
    }
}
/// The block under the islands, and how round it is. At the edge it reaches over three sides of the screen, so that
/// neither its rim nor a swing shows there.
///
/// Spread over the screen it is in up to three pieces, and this is the one with the apps. See `wings` for the others.
pub fn dock(st: &State, ctx: Ctx, row: &[(Island, Rect)]) -> Option<(Rect, f32)> {
    if !st.cfg.bar.dock() {
        return None;
    }
    let body = Body::here(st, ctx);
    let piece = piece(st, ctx, row, main(st, ctx)).or_else(|| body.map(|_| across(st, ctx, ctx.w / 2.0, ctx.w / 2.0)))?;
    if ctx.docked {
        let (h, over) = (strip(st), OVER);
        return Some((rect(-over, if st.cfg.bar.edge == Edge::Bottom { ctx.h - h } else { -over }, ctx.w + 2.0 * over, h + over), 0.0));
    }
    let Some(b) = body else { return Some((piece, DOCK_ROUND)) };
    // The welcome grows out of the middle of it, and needs that much of it. Spread over the screen it is one piece for that long.
    let (far, off) = (ctx.w / 2.0 - b.w / 2.0 - ASIDE, MARGIN);
    let (a, b) = if st.bar(ctx.monitor).spread() { (off, ctx.w - off) } else { (piece.x.min(far).max(off), piece.right().max(ctx.w - far).min(ctx.w - off)) };
    Some((rect(a, piece.y, b - a, piece.h), DOCK_ROUND))
}
/// Where the bar is while it is something else, as wide as that: in the middle of where it was, or at the same side of the screen.
pub fn guise(st: &State, ctx: Ctx, row: &[(Island, Rect)], (w, h): (f32, f32)) -> Rect {
    let all = || row.iter().filter(|p| p.0 != Island::Tools).map(|p| p.1).reduce(|a, b| rect(a.x.min(b.x), a.y, a.right().max(b.right()) - a.x.min(b.x), a.h));
    let base = piece(st, ctx, row, main(st, ctx)).or_else(all).unwrap_or(across(st, ctx, ctx.w / 2.0, ctx.w / 2.0));
    let y = row.first().map_or(base.y, |p| p.1.y);
    let x = match main(st, ctx) {
        Zone::Left => base.x + DOCK_SIDE,
        Zone::Right => base.right() - DOCK_SIDE - w,
        Zone::Centre => base.cx() - w / 2.0,
    };
    rect(x.min(ctx.w - MARGIN - w).max(MARGIN), y, w, h)
}
/// Between the picture somebody draws on and its tools, and what is left free below them: what one of them is called is read there.
pub const BELOW: f32 = 12.0;
pub const WORDS: f32 = 40.0;
/// What the bar leaves of the screen.
pub fn free(st: &State, ctx: Ctx) -> Rect {
    let tall = strip(st) + if ctx.docked { 0.0 } else { MARGIN };
    rect(0.0, if st.cfg.bar.edge == Edge::Top { tall } else { 0.0 }, ctx.w, ctx.h - tall)
}
/// The tools, right below the picture, and never beyond the screen or on the bar. `pic`: all that can be seen of it.
pub fn below(st: &State, ctx: Ctx, pic: Rect, (w, h): (f32, f32)) -> Rect {
    let free = free(st, ctx);
    rect((pic.cx() - w / 2.0).min(ctx.w - MARGIN - w).max(MARGIN), (pic.bottom() + BELOW).min(free.bottom() - MARGIN - h).max(free.y), w, h)
}
/// The ground of the dock under that.
pub fn under(st: &State, ctx: Ctx, r: Rect) -> Rect {
    across(st, ctx, r.x - DOCK_SIDE, r.right() + DOCK_SIDE)
}
/// How far what lies along the edge reaches over it.
const OVER: f32 = 16.0;
/// The group the block belongs to.
pub fn main(st: &State, ctx: Ctx) -> Zone {
    st.bar(ctx.monitor).zone(Island::Apps)
}
/// The other pieces of the dock, those without the apps. Along the edge they are one with it, and lie where they would come out.
pub fn wings(st: &State, ctx: Ctx, row: &[(Island, Rect)]) -> Vec<(Zone, Rect)> {
    if !st.cfg.bar.dock() || !st.bar(ctx.monitor).spread() || Body::here(st, ctx).is_some() {
        return vec![];
    }
    let main = main(st, ctx);
    Zone::ALL.into_iter().filter(|z| *z != main).filter_map(|z| Some((z, piece(st, ctx, row, z)?))).collect()
}
/// What lies under the widgets of a group.
fn piece(st: &State, ctx: Ctx, row: &[(Island, Rect)], z: Zone) -> Option<Rect> {
    let bar = st.bar(ctx.monitor);
    let mine = || row.iter().filter(|p| p.0 != Island::Tools && bar.zone(p.0) == z);
    let (a, b) = mine().fold((f32::MAX, f32::MIN), |e, p| (e.0.min(p.1.x), e.1.max(p.1.right())));
    mine().next().map(|_| across(st, ctx, a - DOCK_SIDE, b + DOCK_SIDE))
}
/// What lies under all that is between these two.
fn across(st: &State, ctx: Ctx, a: f32, b: f32) -> Rect {
    let (h, bottom) = (strip(st), st.cfg.bar.edge == Edge::Bottom);
    let (off, over) = if ctx.docked { (0.0, OVER) } else { (MARGIN, 0.0) };
    rect(a, if bottom { ctx.h - off - h } else { off - over }, b - a, h + over)
}
/// The clock and what stands with it while the bar is away: a dock of its own, only as wide as they are. `r`: where they are.
pub fn lone(st: &State, ctx: Ctx, r: Rect) -> (Rect, f32) {
    let (h, bottom) = (strip(st), st.cfg.bar.edge == Edge::Bottom);
    // At the edge it comes out from under it.
    let (off, over) = if ctx.docked { (0.0, 16.0) } else { (MARGIN, 0.0) };
    (rect(r.x - DOCK_SIDE, if bottom { ctx.h - off - h } else { off - over }, r.w + 2.0 * DOCK_SIDE, h + over), DOCK_ROUND)
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    smooth_compose::tally::add(smooth_compose::tally::What::Layout, 1);
    // Nobody starts an app while arranging, but whoever arranges wants to see all widgets.
    let few = if st.arranges(ctx.monitor) { 1 } else { 4 };
    let with = |parcel, few| {
        let mut c = *ctx;
        let v = in_a_row(st, sh, &mut c, grown, parcel, few, false);
        (v, c)
    };
    let (mut v, mut c) = with(None, few);
    if st.parcel_on(ctx.monitor) {
        // The parcel says its name where that costs nobody anything. Otherwise it is small, and rather than an app losing its place
        // a widget gets smaller, but none leaves.
        let same = |w: &Ctx| w.apps == c.apps && Island::ALL.iter().all(|i| w.width(*i) == c.width(*i));
        let wide = Some(with(Some(Width::Wide), few)).filter(|w| !st.quiet() && same(&w.1));
        let small = || Some(with(Some(Width::Compact), c.apps)).filter(|w| w.0.len() > v.len());
        (v, c) = wide.or_else(small).unwrap_or_else(|| with(Some(Width::Compact), few));
    }
    let parcel = v.iter().find(|i| i.0 == Island::Parcel).map(|i| i.1.cx()).filter(|_| grown.is_none());
    if let (Some(x), Some(now)) = (st.arrivals.still, parcel) {
        // Somebody is at the parcel. Whatever comes or goes beside it, the bar does not pull it away from under the pointer: on one that
        // is spread its group stays, otherwise all of it.
        let bar = st.bar(ctx.monitor);
        let mut mine: Vec<&mut Rect> = v.iter_mut().filter(|i| bar.zone(i.0) == bar.zone(Island::Parcel)).map(|i| &mut i.1).collect();
        let (first, last) = (mine.first().map_or(0.0, |r| r.x), mine.last().map_or(0.0, |r| r.right()));
        let by = (x - now).round().min(ctx.w - MARGIN - DOCK_SIDE - last).max(MARGIN + DOCK_SIDE - first);
        mine.iter_mut().for_each(|r| r.x += by);
    }
    if grown.is_none() && crate::views::toolbox::more(st, ctx.monitor) > 0.0 {
        still(st, sh, *ctx, &mut v, few);
    }
    *ctx = c;
    v
}
/// The tools have come out beside their button, or the picture of a screenshot has. That and the apps stay where they were before, to the pixel, and only what is on the
/// other side of the tools goes aside; as far as the screen has room for it.
fn still(st: &State, sh: &Shared, mut ctx: Ctx, v: &mut [(Island, Rect)], few: usize) {
    let of = |v: &[(Island, Rect)]| v.iter().find(|i| i.0 == Island::Toolbox).map(|i| i.1);
    let was = of(&in_a_row(st, sh, &mut ctx, None, None, few, true));
    let (Some(was), Some(now)) = (was, of(v)) else { return };
    let bar = st.bar(ctx.monitor);
    let by = if crate::views::toolbox::before(st, ctx.monitor) { was.right() - now.right() } else { was.x - now.x };
    let z = bar.zone(Island::Toolbox);
    // The next group is as good as the end of the screen.
    let wall = v
        .iter()
        .filter(|i| i.0 != Island::Tools && Zone::ALL.iter().position(|a| *a == bar.zone(i.0)) > Zone::ALL.iter().position(|a| *a == z))
        .map(|i| i.1.x - between(st))
        .fold(ctx.w - MARGIN - DOCK_SIDE, f32::min);
    let mut mine: Vec<&mut Rect> = v.iter_mut().filter(|i| i.0 != Island::Tools && bar.zone(i.0) == z).map(|i| &mut i.1).collect();
    let last = mine.last().map_or(0.0, |r| r.right());
    let by = by.min((wall - last).max(0.0));
    mine.iter_mut().for_each(|r| r.x += by);
}
/// `parcel`: how wide that is, if there is one. `few`: so many apps have their place whatever becomes of the widgets.
fn in_a_row(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>, parcel: Option<Width>, few: usize, folded: bool) -> Vec<(Island, Rect)> {
    let bar = st.bar(ctx.monitor);
    let mut order = bar.order.clone();
    if parcel.is_some() {
        order.insert(bar.parcel_at(), Island::Parcel);
    }
    let mid = order.iter().position(|i| *i == Island::Music).unwrap_or(0);
    // A code that came with a mail stands in its widget, if that has a place here at all.
    let mail = Cell::new(ctx.code_by_mail(st));
    let as_wide = |i: Island, w: Width, room: Room| {
        let mut c = *ctx;
        (c.widths[i as usize], c.room, c.mail) = (w, room, mail.get());
        bar::size(st, sh, c, i).0 - if i == Island::Toolbox && folded { crate::views::toolbox::more(st, c.monitor) } else { 0.0 }
    };
    let want = |i: &Island, room: Room| {
        if let (Island::Parcel, Some(w)) = (*i, parcel) {
            return Want { kind: *i, sizes: vec![(w, as_wide(*i, w, room))] };
        }
        if *i == Island::Music && st.controls_on(ctx.monitor).is_some() {
            // Under the pointer it stays what it is.
            return Want { kind: *i, sizes: vec![(ctx.width(*i), as_wide(*i, ctx.width(*i), room))] };
        }
        if *i == Island::Music && st.guest_on(ctx.monitor).is_some() {
            // It says what it has to say, or on a full bar the short of it.
            return Want { kind: *i, sizes: [Width::Normal, Width::Compact].map(|w| (w, as_wide(*i, w, room))).to_vec() };
        }
        let all = st.cfg.widths(*i);
        let chosen = all.iter().position(|w| *w == bar.width(*i)).unwrap_or(0);
        Want { kind: *i, sizes: all[..=chosen].iter().rev().map(|w| (*w, as_wide(*i, *w, room))).collect() }
    };
    // Keep the user's position in the order even when all favourite apps are closed.
    // Neither the tray nor the music nor a call is there with nothing in it, unless a panel stands in its place.
    let there = |w: &Want| !matches!(w.kind, Island::Tray | Island::Music | Island::Discord | Island::Keyboard) || w.sizes[0].1 > 0.0 || grown.is_some_and(|g| g.0 == w.kind);
    let wants = |room: Room| -> Vec<Want> { order.iter().filter(|i| **i != Island::Apps).map(|i| want(i, room)).filter(|w| there(w)).collect() };
    // The apps take what the others leave. Too tight: apps matter more than the widgets.
    let n = st.tasks_on(ctx.monitor).len();
    let least = bar::ends(st) * 2.0 + if st.start_apart(ctx.monitor) { 0.0 } else { bar::slot(st) };
    let spread = bar.spread();
    // Between two groups there is more than between two widgets.
    let more = (Zone::ALL.iter().filter(|z| spread && bar.group(**z).next().is_some()).count().max(1) - 1) as f32 * (between(st) - gap(st));
    let room = |others: f32| ctx.w - (MARGIN + DOCK_SIDE) * 2.0 - more - others;
    let apps = |others: f32| fit_apps(n, bar::slot(st), least, room(others));
    let fits = |others: f32| room(others) >= least && apps(others) >= n.min(few);
    let sum = |v: &[(Island, Width, f32)]| v.iter().map(|f| f.2 + gap(st)).sum::<f32>();
    let mut fitted = fit(&wants(Room::Off), gap(st), fits);
    let there = |v: &[(Island, Width, f32)]| v.iter().any(|f| f.0 == Island::Mail);
    mail.set(mail.get() && there(&fitted));
    let mut much = Room::Full;
    if !bar::beside(st, Ctx { mail: mail.get(), ..*ctx }).is_empty() {
        // What goes on beside the clock takes what is free, and gets shorter before it costs a widget its size or an app its
        // place. Only the last of it is worth that.
        let alone = apps(sum(&fitted));
        let with = |room: Room| -> Vec<(Island, Width, f32)> { fitted.iter().map(|f| if f.0 == Island::Status { (f.0, f.1, as_wide(f.0, f.1, room)) } else { *f }).collect() };
        match Room::DOWN.into_iter().map(|r| (r, with(r))).find(|(_, v)| fits(sum(v)) && apps(sum(v)) == alone) {
            Some((r, v)) => (much, fitted) = (r, v),
            None => {
                (much, fitted) = (Room::One, fit(&wants(Room::One), gap(st), fits));
                if mail.get() && !there(&fitted) {
                    // That was one too many, so the clock says it after all.
                    mail.set(false);
                    fitted = fit(&wants(Room::One), gap(st), fits);
                }
            }
        }
    }
    let mail = mail.get();
    ctx.mail = mail;
    ctx.apps = apps(sum(&fitted));
    ctx.room = much;
    ctx.widths = Default::default();
    for (i, w, _) in &fitted {
        ctx.widths[*i as usize] = *w;
    }
    let of = |i: &Island| match i {
        Island::Apps => Some(bar::size(st, sh, *ctx, *i).0).filter(|w| *w > 0.0),
        _ => fitted.iter().find(|f| f.0 == *i).map(|f| f.2),
    };
    let items: Vec<_> = order.iter().filter_map(|i| Some(Item { kind: *i, w: of(i)? })).collect();
    // Those that are joined come closer, unless their buttons are between them.
    let still = !st.arranges(ctx.monitor);
    let nearer = |a: Island, b: Island| if bar.together(a, b) { gap(st) + if still { closer(st, *ctx, a, b) } else { 0.0 } } else { 0.0 };
    let mut placed = if spread {
        let items: Vec<_> = items.iter().map(|i| (bar.zone(i.kind), *i)).collect();
        let margin = MARGIN + if st.cfg.bar.dock() { DOCK_SIDE } else { 0.0 };
        zones::spread(&items, ctx.w, margin, between(st), |a, b| gap(st) - nearer(a, b))
    } else {
        let mut placed = row(&items, ctx.w, gap(st));
        let nearer: Vec<f32> = placed.windows(2).map(|p| nearer(p[0].kind, p[1].kind)).collect();
        let mut by = (nearer.iter().sum::<f32>() / 2.0).round();
        for (i, p) in placed.iter_mut().enumerate() {
            by -= i.checked_sub(1).map_or(0.0, |i| nearer[i]);
            p.x += by;
        }
        placed
    };
    ctx.lines = 0;
    // Between two groups there is room enough, and no line.
    for p in placed.windows(2).filter(|p| still && st.cfg.bar.dock() && !bar.together(p[0].kind, p[1].kind) && bar.zone(p[0].kind) == bar.zone(p[1].kind)) {
        ctx.lines |= 1 << p[1].kind as u32;
    }
    ctx.runs = 0;
    for i in runs(st, *ctx, &placed.iter().map(|p| p.kind).collect::<Vec<_>>(), grown.map(|g| g.0), false).into_iter().flat_map(|r| r.who) {
        ctx.runs |= 1 << i as u32;
    }
    if let Some((i, s)) = grown.filter(|_| spread) {
        let row: Vec<_> = placed.iter().map(|p| (bar.zone(p.kind), *p)).collect();
        placed = zones::grow(&row, i, s.0, ctx.w, GAP, MARGIN);
    } else if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from it.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let (off, tall) = (off_edge(st, *ctx), bar::pill_h(st));
    let line = if bottom { ctx.h - off - tall / 2.0 } else { off + tall / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Music { tall } else { bar::island_h(st) };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ => rest,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    let mut out: Vec<_> = placed.into_iter().map(place).collect();
    if grown.is_none() && st.arranges(ctx.monitor) {
        out.push((Island::Tools, tools(st, sh, *ctx)));
    }
    out
}
/// The buttons for arranging float over the middle of the bar and take no room from it.
fn tools(st: &State, sh: &Shared, ctx: Ctx) -> Rect {
    let (w, h) = (bar::size(st, sh, ctx, Island::Tools).0.min(ctx.w - 2.0 * MARGIN), bar::TOOLS);
    let off = off_edge(st, ctx) + bar::pill_h(st) + if st.cfg.bar.dock() { DOCK_PAD } else { 0.0 } + 10.0;
    rect(((ctx.w - w) / 2.0).round(), if st.cfg.bar.edge == Edge::Bottom { ctx.h - off - h } else { off }, w, h)
}

/// How much closer two that are joined come: there is `RHYTHM` between what is in them, as if they had been made for it.
fn closer(st: &State, ctx: Ctx, a: Island, b: Island) -> f32 {
    (bar::air(st, ctx, a).1 + bar::air(st, ctx, b).0 - RHYTHM).max(0.0)
}

/// Widgets that lie on one ground of their own.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub who: Vec<Island>,
    /// It is open for these as well, which are still in the hand.
    pub room: Vec<Island>,
}
impl Run {
    /// Where the ground is: `at` says where its widgets are.
    pub fn place(&self, at: impl Fn(Island) -> Option<Rect>) -> Option<Rect> {
        let all = || self.who.iter().chain(&self.room).filter_map(|i| at(*i));
        let first = all().next()?;
        let edges = all().fold((first.x, first.right(), first), |(a, b, tall), r| (a.min(r.x), b.max(r.right()), if r.h > tall.h { r } else { tall }));
        Some(rect(edges.0, edges.2.y, edges.1 - edges.0, edges.2.h))
    }
}
/// Which of the widgets in `row`, all there are to be seen, lie on a ground together. The dock is a ground already, but
/// not while its widgets sway, nor when these are `out` without it. The one that is `grown` is a panel now.
pub fn runs(st: &State, ctx: Ctx, row: &[Island], grown: Option<Island>, out: bool) -> Vec<Run> {
    let (bar, dock) = (st.bar(ctx.monitor), st.cfg.bar.dock());
    if dock && out {
        // One for each group.
        let of = |z: Zone| row.iter().copied().filter(|i| bar.zone(*i) == z).collect::<Vec<_>>();
        return Zone::ALL.map(of).into_iter().filter(|w| !w.is_empty()).map(|who| Run { who, room: vec![] }).collect();
    }
    if dock && !st.arranges(ctx.monitor) {
        return vec![];
    }
    // What is in the hand is not one with the others yet, however much it looks as if it soon will be.
    let hand = st.held.filter(|_| st.joining.is_some()).map(|h| st.row_on(ctx.monitor).mates(h)).unwrap_or_default();
    let mut all: Vec<Vec<Island>> = vec![];
    for i in row.iter().copied().filter(|i| Some(*i) != grown) {
        match all.last_mut() {
            Some(r) if bar.together(r[0], i) => r.push(i),
            _ => all.push(vec![i]),
        }
    }
    let mut out = vec![];
    for r in all.into_iter().filter(|r| r.len() > 1) {
        let (room, who): (Vec<_>, Vec<_>) = r.into_iter().partition(|i| hand.contains(i));
        if room.len() > 1 {
            out.push(Run { who: room.clone(), room: vec![] });
        }
        if !who.is_empty() {
            out.push(Run { who, room });
        }
    }
    out
}

/// While the bar is away, `out` is there alone: in the middle, and without the gaps of those that are not. What stands at a side
/// comes out there.
pub fn gather(st: &State, ctx: Ctx, places: &mut [(Island, Rect)], out: &[Island]) {
    let bar = st.bar(ctx.monitor);
    for z in Zone::ALL {
        let of: Vec<Island> = out.iter().copied().filter(|i| bar.zone(*i) == z).collect();
        let side = MARGIN + if st.cfg.bar.dock() { DOCK_SIDE } else { 0.0 };
        gather_at(st, places, &of, |w| match z {
            Zone::Left => side,
            Zone::Centre => ((ctx.w - w) / 2.0).round(),
            Zone::Right => ctx.w - side - w,
        });
    }
}
fn gather_at(st: &State, places: &mut [(Island, Rect)], out: &[Island], at_width: impl Fn(f32) -> f32) {
    let mine: Vec<usize> = (0..places.len()).filter(|n| out.contains(&places[*n].0)).collect();
    let mut at: Vec<f32> = vec![0.0; mine.len()];
    for n in 1..mine.len() {
        let (a, b) = (places[mine[n - 1]], places[mine[n]]);
        at[n] = at[n - 1] + if mine[n] == mine[n - 1] + 1 { b.1.x - a.1.x } else { a.1.w + gap(st) };
    }
    let Some(last) = mine.last().zip(at.last()).map(|(n, x)| x + places[*n].1.w) else { return };
    let from = at_width(last);
    mine.into_iter().zip(at).for_each(|(n, x)| places[n].1.x = from + x);
}

/// Keep the whole row clear.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify && !st.cfg.bar.dock() { 16.0 } else { 10.0 };
    let inset = off_edge(st, ctx) + bar::pill_h(st) + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - off_edge(st, ctx) - bar::pill_h(st);
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(off_edge(st, ctx) + bar::pill_h(st) - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// Where a panel comes from and goes back to. Nothing of it is ever beyond that, so it never lies on the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    /// The glass it starts as.
    pub seed: Rect,
    /// The point it goes back towards.
    pub at: (f32, f32),
}
/// `bar`: the dock and the islands. `from`: the icon the panel `r` belongs to.
pub fn door(edge: Edge, bar: impl Iterator<Item = Rect>, from: Rect, r: Rect) -> Door {
    const SEED: f32 = 10.0;
    let h = from.h.min(SEED);
    match edge {
        Edge::Bottom => {
            let line = bar.map(|b| b.y).fold(f32::MAX, f32::min).max(r.bottom());
            let seed = if from.bottom() > line { rect(from.x, line - h, from.w, h) } else { from };
            Door { seed, at: (from.cx(), from.cy().min(line)) }
        }
        Edge::Top => {
            let line = bar.map(|b| b.bottom()).fold(0.0, f32::max).min(r.y);
            let seed = if from.y < line { rect(from.x, line, from.w, h) } else { from };
            Door { seed, at: (from.cx(), from.cy().max(line)) }
        }
    }
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let strip = off_edge(st, ctx) + bar::pill_h(st) + 4.0;
    if if bottom { y > ctx.h - strip } else { y < strip } {
        return above(st, ctx, rect(x, if bottom { ctx.h - strip } else { strip }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A list of size `s` to the left of the sign `from` that leads to it, so that this can still be seen and clicked. `under`: below the
/// line of that sign, or else level with it. It stays on the `panel` with the lines, below its first one, as long as there is room.
pub fn beside(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), under: bool, panel: Rect) -> Rect {
    let bar = off_edge(st, ctx) + bar::pill_h(st) + 18.0;
    let (first, last) = if st.cfg.bar.edge == Edge::Bottom { (MARGIN, ctx.h - bar) } else { (bar, ctx.h - MARGIN) };
    let y = if under { from.bottom() + 12.0 } else { (from.cy() - s.1 / 2.0).round() };
    let top = panel.y + crate::views::trumpet::UNDER;
    let y = y.min(panel.bottom() - 10.0 - s.1).max(top);
    rect((from.x - 3.0 - s.0).max(MARGIN), y.clamp(first, (last - s.1).max(first)), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        (Ctx { docked: false, apps: 0, monitor: 0, w, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        // A program can give the same number to all of its icons, one window each: one pin shows them all.
        let one = bar::size(&st, &sh, ctx, Island::Tray).0;
        st.tray.push(st.tray[0].clone());
        assert!(bar::size(&st, &sh, ctx, Island::Tray).0 > one);
        st.tray.pop();
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    /// The button is under the pointer, and the apps are where the hand knows them to be.
    #[test]
    fn the_tools_come_out_and_the_button_stays() {
        use smooth_core::zones::Ready;
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1706.7, 960.0)] {
            for ready in Ready::ALL {
                let (mut ctx, mut st) = screen(w, h);
                st.cfg.bar.order = vec![Island::Apps, Island::Cpu, Island::Toolbox, Island::System, Island::Status];
                st.cfg.bar.row.ready(ready);
                let was = islands(&st, &sh, &mut ctx, None);
                st.toolbox.open = Some(0);
                let now = islands(&st, &sh, &mut ctx, None);
                let at = |v: &[(Island, Rect)], i| v.iter().find(|p| p.0 == i).unwrap().1;
                let before = crate::views::toolbox::before(&st, 0);
                let (a, b) = (at(&was, Island::Toolbox), at(&now, Island::Toolbox));
                assert_eq!(b.w - a.w, crate::views::toolbox::more(&st, 0));
                assert!(b.w > a.w);
                for (i, r) in &was {
                    let left = r.x < a.x;
                    let stays = *i != Island::Toolbox && left != before || st.bar(0).zone(*i) != st.bar(0).zone(Island::Toolbox);
                    let by = if stays {
                        0.0
                    } else if *i == Island::Toolbox {
                        if before {
                            b.w - a.w
                        } else {
                            0.0
                        }
                    } else {
                        a.w - b.w
                    };
                    let by = if *i != Island::Toolbox && !before { -by } else { by };
                    let to = at(&now, *i).x;
                    assert!((to - r.x - if before { -by.abs() } else { by }).abs() < 0.001, "{i:?} went from {} to {to}, {ready:?} on {w}", r.x);
                }
                assert!(now.iter().all(|i| i.1.x >= MARGIN && i.1.right() <= w - MARGIN));
            }
        }
    }
    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Music, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Status));
                assert_eq!(v.iter().any(|i| i.0 == Island::Music), grown.is_some_and(|g| g.0 == Island::Music), "nothing plays");
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        let centred = (from.cx() - r.w / 2.0).clamp(MARGIN, (w - r.w - MARGIN).max(MARGIN));
                        assert_eq!(r.x, centred, "over what it belongs to, as far as the screen lets it: {r:?}");
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    /// Whatever is open, wherever the bar is: from its first moment to its last a panel stays off the bar.
    #[test]
    fn panels_never_touch_the_bar_on_their_way() {
        use smooth_compose::glass::FOLDED;
        use smooth_core::config::BarStyle;
        let (sh, m) = (shared(), smooth_motion::Motion::default());
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0)] {
            for (style, edge, docked) in [(BarStyle::Dock, Edge::Bottom, false), (BarStyle::Dock, Edge::Top, true), (BarStyle::Islands, Edge::Bottom, false), (BarStyle::Islands, Edge::Top, false)] {
                let (mut ctx, mut st) = screen(w, h);
                (st.cfg.bar.style, st.cfg.bar.edge, ctx.docked) = (style, edge, docked);
                let row = islands(&st, &sh, &mut ctx, None);
                let bar: Vec<Rect> = row.iter().map(|i| i.1).chain(dock(&st, ctx, &row).map(|d| d.0)).collect();
                let clear = |y0: f32, y1: f32| bar.iter().all(|b| if edge == Edge::Bottom { y1 <= b.y + 0.01 } else { y0 >= b.bottom() - 0.01 });
                for (_, from) in &row {
                    for size in [(300.0, 370.0), (640.0, 740.0), (230.0, 160.0)] {
                        for r in [above(&st, ctx, *from, size, 10.0), popover(&st, ctx, *from, size)].into_iter().filter(|r| clear(r.y, r.bottom())) {
                            let d = door(edge, bar.iter().copied(), *from, r);
                            assert_eq!(d.at.0, from.cx());
                            for i in 0..=100 {
                                // Closing: all of it shrinks towards one point.
                                let p = smooth_motion::Stage::WHOLE.at(i as f32 / 100.0);
                                let y = |y: f32| d.at.1 + (y - d.at.1) * (1.0 - (1.0 - FOLDED) * p);
                                assert!(clear(y(r.y), y(r.bottom())), "{r:?} {d:?} at {p}");
                                // Opening: the edge next to the bar and the height each run on the spring.
                                let on = |a: f32, b: f32| m.unfold().unwrap().sample(a, 0.0, b, i as f32 / 100.0).0;
                                let tall = on(d.seed.h, r.h);
                                let (y0, y1) = match edge {
                                    Edge::Bottom => (on(d.seed.bottom(), r.bottom()) - tall, on(d.seed.bottom(), r.bottom())),
                                    Edge::Top => (on(d.seed.y, r.y), on(d.seed.y, r.y) + tall),
                                };
                                assert!(clear(y0, y1), "{r:?} {d:?} opening, {i}");
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn a_panel_in_the_middle_goes_towards_what_opened_it() {
        let r = rect(400.0, 200.0, 800.0, 500.0);
        let bar = || [rect(300.0, 1030.0, 900.0, 42.0)].into_iter();
        let button = rect(700.0, 300.0, 30.0, 30.0);
        assert_eq!(door(Edge::Bottom, bar(), button, r), Door { seed: button, at: (715.0, 315.0) });
        let icon = rect(700.0, 1035.0, 30.0, 30.0);
        assert_eq!(door(Edge::Bottom, bar(), icon, r), Door { seed: rect(700.0, 1020.0, 30.0, 10.0), at: (715.0, 1030.0) });
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - off_edge(&st, ctx) - bar::pill_h(&st) - 10.0);
        }
    }
    #[test]
    fn the_dock_holds_its_islands_and_joins_the_edge() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1440.0, 2560.0), (1366.0, 768.0), (800.0, 600.0)] {
            for (edge, docked) in [(Edge::Bottom, false), (Edge::Bottom, true), (Edge::Top, false), (Edge::Top, true)] {
                let (mut ctx, mut st) = screen(w, h);
                (st.cfg.bar.edge, ctx.docked) = (edge, docked);
                let v = islands(&st, &sh, &mut ctx, None);
                let (d, round) = dock(&st, ctx, &v).unwrap();
                assert!(v.iter().all(|(_, r)| r.x >= d.x && r.right() <= d.right() && r.y >= d.y && r.bottom() <= d.bottom()), "{v:?} {d:?}");
                assert!(v.windows(2).all(|p| (p[1].1.x - p[0].1.right()).abs() < 1.0));
                if docked {
                    assert!(d.x < 0.0 && d.right() > w && round == 0.0);
                    assert_eq!(if edge == Edge::Bottom { h - d.y } else { d.bottom() }, strip(&st));
                } else {
                    assert!(d.x >= MARGIN && d.right() <= w - MARGIN && d.y >= MARGIN && d.bottom() <= h - MARGIN, "{d:?} on {w}x{h}");
                }
            }
        }
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.style = smooth_core::config::BarStyle::Islands;
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!(dock(&st, ctx, &v), None);
    }
    #[test]
    fn the_button_for_the_desktop_is_one_of_the_row() {
        let sh = shared();
        for style in [smooth_core::config::BarStyle::Dock, smooth_core::config::BarStyle::Islands] {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.style = style;
            st.cfg.bar.order.push(Island::ShowDesktop);
            let v = islands(&st, &sh, &mut ctx, None);
            let (i, r) = v[v.len() - 1];
            assert_eq!(i, Island::ShowDesktop);
            assert!(r.w >= bar::island_h(&st) && r.w < 60.0, "{r:?}");
            // The row with it is as centred as without it.
            assert!((v[0].1.x - (ctx.w - r.right())).abs() < 2.0, "{v:?}");
        }
    }
    #[test]
    fn the_parcel_is_the_last_and_costs_nobody_a_place() {
        let sh = shared();
        for style in [smooth_core::config::BarStyle::Dock, smooth_core::config::BarStyle::Islands] {
            let mut st = crate::render::demo(true, None, None);
            st.cfg.bar.style = style;
            st.cfg.bar.order = Island::ALL.to_vec();
            st.cfg.bar.order.retain(|i| *i != Island::ShowDesktop);
            st.cfg.bar.order.push(Island::ShowDesktop);
            let lay = |st: &State, w: f32| {
                let mut ctx = screen(w, 1080.0).0;
                let v = islands(st, &sh, &mut ctx, None);
                (v, ctx.apps)
            };
            let widths = [2560.0, 1920.0, 1366.0, 1080.0, 800.0];
            let before = widths.map(|w| lay(&st, w));
            st.arrivals.shelf.put("C:\\x\\a.pdf".into(), 1, None, smooth_core::arrivals::Face::Kind, None, std::time::Instant::now());
            assert_eq!(lay(&st, 1920.0), before[1], "it is in the bar of one screen only");
            st.arrivals.on = Some(0);
            for (w, was) in widths.into_iter().zip(before) {
                let (v, apps) = lay(&st, w);
                assert_eq!(v[v.len() - 1 - (v[v.len() - 1].0 == Island::ShowDesktop) as usize].0, Island::Parcel, "on {w}");
                assert!(v[0].1.x >= MARGIN && v[v.len() - 1].1.right() <= w - MARGIN, "{v:?} on {w}");
                let r = v.iter().find(|i| i.0 == Island::Parcel).unwrap().1;
                assert!(r.w == crate::views::arrivals::wide(false) || r.w == crate::views::arrivals::wide(true), "{r:?}");
                println!("{style:?} {w}: {} apps before, {apps} with it, it is {} wide", was.1, r.w);
                assert!(apps >= was.1 || w < 1900.0 && apps + 2 >= was.1);
            }
            // Spread over the screen it comes in where nothing goes aside for it.
            for ready in [zones::Ready::Windows, zones::Ready::Spread] {
                st.arrivals.on = Some(0);
                st.cfg.bar.order = vec![Island::Apps, Island::Music, Island::System, Island::Status, Island::ShowDesktop];
                st.cfg.bar.ready(ready);
                let v = lay(&st, 2560.0).0;
                st.arrivals.on = None;
                let bare = lay(&st, 2560.0).0;
                assert_eq!(v.iter().filter(|i| i.0 != Island::Parcel).copied().collect::<Vec<_>>(), bare, "{ready:?}");
                let at = v.iter().position(|i| i.0 == Island::Parcel).unwrap();
                assert!(v[at].1.right() < v[at + 1].1.x + 0.5 && v[at].1.x > v[at - 1].1.right() + 50.0, "{v:?}");
            }
            st.arrivals.on = Some(0);
            st.cfg.bar.ready(zones::Ready::Centre);
            st.cfg.bar.order = vec![Island::Apps, Island::Status];
            assert_eq!(lay(&st, 2560.0).0.last().unwrap().1.w, crate::views::arrivals::wide(false), "there is room for its name");
            // The list is open while something beside it goes: the parcel stays where it is, and all of the bar on the screen.
            let at = lay(&st, 2560.0).0.last().unwrap().1;
            st.arrivals.still = Some(at.cx() + 180.0);
            let v = lay(&st, 2560.0).0;
            assert!((v.last().unwrap().1.x - at.x - 180.0).abs() <= 1.0);
            st.arrivals.still = Some(5000.0);
            assert!(lay(&st, 2560.0).0.last().unwrap().1.right() <= 2560.0 - MARGIN);
            st.arrivals.still = None;
            st.cfg.alerts.do_not_disturb = true;
            let v = lay(&st, 2560.0).0;
            assert_eq!(v.iter().find(|i| i.0 == Island::Parcel).unwrap().1.w, crate::views::arrivals::wide(true), "quietly");
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn the_music_is_there_while_there_is_some() {
        let sh = shared();
        let mut st = crate::render::demo(true, None, None);
        let there = |st: &State| islands(st, &sh, &mut screen(1920.0, 1080.0).0, None).iter().any(|i| i.0 == Island::Music);
        // Nothing plays: a button, or nothing at all. Not before Windows has said that nothing does, or it would come and go with the bar.
        let mut quiet = crate::render::demo(true, None, None);
        (quiet.track, quiet.lists) = (None, false);
        assert!(!there(&quiet));
        quiet.heard_out = true;
        assert!(there(&quiet));
        let wide = |st: &State| islands(st, &sh, &mut screen(1920.0, 1080.0).0, None).iter().find(|i| i.0 == Island::Music).map_or(0.0, |i| i.1.w);
        let whole = wide(&quiet);
        quiet.cfg.bar.resize(Island::Music, Width::Compact);
        assert!(wide(&quiet) < whole / 2.0 && wide(&quiet) > 30.0);
        quiet.cfg.music.idle = smooth_core::config::Idle::Nothing;
        assert!(!there(&quiet));
        assert!(there(&st));
        // A pause is not the end.
        st.track.as_mut().unwrap().playing = false;
        assert!(there(&st));
        st.track = None;
        assert!(!there(&st));
        // Whoever arranges can still take hold of it.
        st.arranging = Some(0);
        assert!(there(&st));
        st.arranging = None;
        crate::render::pick(&mut st, "dock-pins").unwrap();
        assert!(st.track.is_none() && there(&st), "playlists to begin with");
    }
    #[test]
    fn what_goes_on_costs_no_widget_its_size_and_no_app_its_place() {
        let sh = shared();
        for (w, h) in [(3840.0, 2160.0), (1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for (now, n) in [("rest", 0), ("timer", 1), ("timer-code", 2), ("timer-code-message-event", 2)] {
                let mut st = crate::render::demo(true, None, None);
                crate::render::pick(&mut st, "dock-rest").unwrap();
                let mut calm = screen(w, h).0;
                islands(&st, &sh, &mut calm, None);
                crate::render::pick(&mut st, &format!("dock-rest-{now}")).unwrap();
                let mut ctx = screen(w, h).0;
                let v = islands(&st, &sh, &mut ctx, None);
                let shown = bar::shown(&st, ctx).len();
                // A timer that runs is always there, whatever else has the only place.
                let most = ctx.room.most().max(if now.starts_with("timer") { 2 } else { 0 });
                assert_eq!(shown, n.min(most), "{now} on {w}");
                assert!(v.iter().all(|(_, r)| r.x >= MARGIN && r.right() <= w - MARGIN), "{now} on {w}: {v:?}");
                // Only the last of it may cost something.
                if ctx.room > Room::One {
                    assert_eq!((ctx.widths, ctx.apps), (calm.widths, calm.apps), "{now} on {w}");
                }
            }
        }
    }
    #[test]
    fn the_music_keeps_its_size_under_the_pointer() {
        let sh = shared();
        let mut st = busy(Island::ALL, Width::Wide);
        let mut ctx = screen(1080.0, 1920.0).0;
        let find = |v: Vec<(Island, Rect)>| v.into_iter().find(|i| i.0 == Island::Music).unwrap().1.w;
        let w = find(islands(&st, &sh, &mut ctx, None));
        let was = ctx.width(Island::Music);
        assert_ne!(was, Width::Wide);
        st.controls = Some(crate::state::Controls { monitor: 0, w, at: 1.0 });
        let now = find(islands(&st, &sh, &mut ctx, None));
        assert_eq!((ctx.width(Island::Music), now), (was, w.max(smooth_core::controls::LEAST)));
    }
    /// A day on which every widget has something to show.
    fn busy(order: &[Island], w: Width) -> State {
        let mut st = crate::render::demo(true, None, None);
        st.code = None;
        st.cfg.bar.order = order.to_vec();
        crate::render::call(&mut st, "muted", 64);
        for i in Island::ALL {
            st.cfg.bar.resize(*i, w);
        }
        st.cfg.repair();
        st
    }
    #[test]
    fn what_is_joined_is_one_everywhere() {
        let sh = shared();
        for w in Width::ALL {
            for (width, height) in [(3840.0, 2160.0), (1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0)] {
                for style in smooth_core::config::BarStyle::ALL {
                    for playing in [true, false] {
                        for arranging in [None, Some(0)] {
                            let mut st = busy(&[Island::Memory, Island::Apps, Island::Music, Island::System, Island::Status], *w);
                            st.cfg.bar.join(Island::Status, Island::Start, true);
                            st.cfg.bar.join(Island::Music, Island::Status, true);
                            st.cfg.bar.join(Island::System, Island::Memory, true);
                            (st.cfg.bar.style, st.arranging) = (*style, arranging);
                            if !playing {
                                (st.track, st.cover) = (None, None);
                            }
                            let mut ctx = screen(width, height).0;
                            let v = islands(&st, &sh, &mut ctx, None);
                            let what = format!("{w:?} {width} {style:?} {playing} {arranging:?}: {v:?}");
                            assert!(v.iter().all(|(_, r)| r.x >= MARGIN && r.right() <= width - MARGIN), "{what}");
                            let start = v.iter().position(|i| i.0 == Island::Start).unwrap();
                            assert_eq!(v[start + 1].0, Island::Status, "{what}");
                            for p in v.windows(2).filter(|p| p[1].0 != Island::Tools) {
                                let (a, b) = (p[0], p[1]);
                                let between = b.1.x - a.1.right();
                                if !st.cfg.bar.together(a.0, b.0) {
                                    assert!(between >= gap(&st) - 1.0, "{what}");
                                } else if arranging.is_none() {
                                    // The same from what one shows to what the next one shows, whoever is missing between them.
                                    let see = between + bar::air(&st, ctx, a.0).1 + bar::air(&st, ctx, b.0).0;
                                    assert!((see - RHYTHM).abs() <= 1.0 || see > RHYTHM && between.abs() < 0.5, "{see} {what}");
                                    assert!(!ctx.line(b.0), "{what}");
                                }
                                if arranging.is_none() && st.cfg.bar.dock() {
                                    assert_eq!(ctx.line(b.0), !st.cfg.bar.together(a.0, b.0), "{what}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn whatever_is_chosen_fits_every_screen() {
        let sh = shared();
        for w in Width::ALL {
            let mut st = busy(Island::ALL, *w);
            for (width, height) in [(3840.0, 2160.0), (1920.0, 1080.0), (1440.0, 2560.0), (1366.0, 768.0), (1080.0, 1920.0), (800.0, 600.0)] {
                for style in smooth_core::config::BarStyle::ALL {
                    for edge in Edge::ALL {
                        for arranging in [None, Some(0)] {
                            (st.cfg.bar.style, st.cfg.bar.edge, st.arranging) = (*style, *edge, arranging);
                            let mut ctx = screen(width, height).0;
                            let v = islands(&st, &sh, &mut ctx, None);
                            let what = format!("{w:?} {width} {style:?} {edge:?} {arranging:?}: {v:?}");
                            assert!(v.iter().all(|(_, r)| r.x >= MARGIN && r.right() <= width - MARGIN && r.y >= 0.0 && r.bottom() <= height), "{what}");
                            let (tools, row): (Vec<(Island, Rect)>, Vec<_>) = v.iter().copied().partition(|i| i.0 == Island::Tools);
                            assert!(row.windows(2).all(|p| p[0].1.right() <= p[1].1.x + 0.5), "{what}");
                            assert_eq!(tools.len(), arranging.is_some() as usize, "{what}");
                            // Over the bar or under it, never on it.
                            assert!(tools.iter().all(|t| row.iter().all(|i| t.1.bottom() < i.1.y || t.1.y > i.1.bottom())), "{what}");
                            assert!([Island::Music, Island::Status, Island::Apps].iter().all(|m| v.iter().any(|i| i.0 == *m)), "{what}");
                        }
                    }
                }
            }
        }
    }
    /// Left, centre and right: on every screen, in every style, with few widgets and with all there are.
    #[test]
    fn the_groups_stand_where_they_belong() {
        use smooth_core::zones::Ready;
        let sh = shared();
        let few = [Island::Apps, Island::Music, Island::System, Island::Status];
        for (order, w) in [(&few[..], Width::Normal), (Island::ALL, Width::Normal), (Island::ALL, Width::Wide)] {
            let mut st = busy(order, w);
            for ready in [Ready::Windows, Ready::Spread] {
                st.cfg.bar.ready(ready);
                for (width, height) in [(3840.0, 2160.0), (3440.0, 1440.0), (2560.0, 1440.0), (1920.0, 1080.0), (1280.0, 720.0), (1080.0, 1920.0), (800.0, 600.0)] {
                    for style in smooth_core::config::BarStyle::ALL {
                        for arranging in [None, Some(0)] {
                            (st.cfg.bar.style, st.arranging) = (*style, arranging);
                            let mut ctx = screen(width, height).0;
                            let v = islands(&st, &sh, &mut ctx, None);
                            let what = format!("{ready:?} {w:?} {width} {style:?} {arranging:?}: {v:?}");
                            let row: Vec<_> = v.iter().copied().filter(|i| i.0 != Island::Tools).collect();
                            assert!([Island::Music, Island::Status, Island::Apps].iter().all(|m| row.iter().any(|i| i.0 == *m)), "{what}");
                            let side = MARGIN + if st.cfg.bar.dock() { DOCK_SIDE } else { 0.0 };
                            let of = |z: Zone| {
                                let all = || row.iter().filter(|i| st.cfg.bar.zone(i.0) == z).map(|i| i.1);
                                all().next().map(|f| (f.x, all().next_back().unwrap().right()))
                            };
                            let [l, c, r] = Zone::ALL.map(of);
                            assert!(l.is_none_or(|l| (l.0 - side).abs() < 0.6), "{what}");
                            assert!(r.is_none_or(|r| (width - r.1 - side).abs() < 0.6), "{what}");
                            assert!(row.windows(2).all(|p| p[0].1.right() <= p[1].1.x + 0.5) && row[0].1.x >= side - 0.5 && row[row.len() - 1].1.right() <= width - side + 0.5, "{what}");
                            let (c0, c1) = c.unwrap();
                            let near = l.map_or(f32::MAX, |l| c0 - l.1).min(r.map_or(f32::MAX, |r| r.0 - c1));
                            assert!(near >= between(&st) - 0.6, "{near} {what}");
                            // In the true middle, unless a neighbour is as near as it may be.
                            assert!((c0 + c1 - width).abs() <= 1.5 || near <= between(&st) + 0.6, "{near} {what}");
                            // Each piece holds its own, and none lies on another.
                            let mut all: Vec<Rect> = wings(&st, ctx, &v).into_iter().map(|w| w.1).chain(dock(&st, ctx, &v).map(|d| d.0)).collect();
                            all.sort_by(|a, b| a.x.total_cmp(&b.x));
                            if st.cfg.bar.dock() {
                                assert_eq!(all.len(), [l, c, r].iter().flatten().count(), "{what}");
                                assert!(all.windows(2).all(|p| p[1].x - p[0].right() >= APART - 0.6), "{all:?} {what}");
                                assert!(all.iter().all(|d| d.x >= MARGIN - 0.1 && d.right() <= width - MARGIN + 0.1), "{all:?}");
                                assert!(row.iter().all(|i| all.iter().any(|d| d.x <= i.1.x && i.1.right() <= d.right())), "{what}");
                            } else {
                                assert!(all.is_empty());
                            }
                            // Along the edge it is one strip.
                            ctx.docked = true;
                            assert!(!st.cfg.bar.dock() || dock(&st, ctx, &v).is_some_and(|d| d.0.x < 0.0 && d.0.right() > width));
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn a_panel_grows_out_of_a_widget_at_the_side() {
        let sh = shared();
        for width in [3440.0, 1920.0, 1080.0] {
            let mut st = busy(&[Island::Apps, Island::Music, Island::System, Island::Status], Width::Normal);
            st.cfg.bar.style = smooth_core::config::BarStyle::Islands;
            st.cfg.bar.ready(smooth_core::zones::Ready::Spread);
            let rest = islands(&st, &sh, &mut screen(width, 1080.0).0, None);
            for (who, s) in [(Island::Status, (384.0, 500.0)), (Island::System, (380.0, 420.0)), (Island::Music, (456.0, 700.0))] {
                let v = islands(&st, &sh, &mut screen(width, 1080.0).0, Some((who, s)));
                assert!(v.windows(2).all(|p| p[0].1.right() + GAP - 0.5 <= p[1].1.x), "{who:?} {width}: {v:?}");
                assert!(v.iter().all(|i| i.1.x >= MARGIN - 0.5 && i.1.right() <= width - MARGIN + 0.5), "{who:?} {width}: {v:?}");
                let (was, now) = (rest.iter().find(|i| i.0 == who).unwrap().1, v.iter().find(|i| i.0 == who).unwrap().1);
                assert_eq!((now.w, now.h), s);
                assert!(if who == Island::Music { (was.cx() - now.cx()).abs() < 1.5 || width < 1200.0 } else { (was.right() - now.right()).abs() < 1.0 }, "{who:?}: {was:?} {now:?}");
            }
        }
    }
    #[test]
    fn what_comes_out_alone_comes_out_at_its_side() {
        let sh = shared();
        let mut st = busy(&[Island::Apps, Island::Music, Island::System, Island::Status], Width::Normal);
        let out = [Island::System, Island::Status];
        let at = |st: &mut State, f: fn(&mut State)| {
            f(st);
            let mut ctx = screen(1920.0, 1080.0).0;
            let mut v = islands(st, &sh, &mut ctx, None);
            gather(st, ctx, &mut v, &out);
            out.map(|i| v.iter().find(|p| p.0 == i).unwrap().1)
        };
        let [a, b] = at(&mut st, |_| {});
        assert!((a.x + b.right() - 1920.0).abs() < 1.5);
        let [a, b] = at(&mut st, |st| st.cfg.bar.ready(smooth_core::zones::Ready::Windows));
        assert_eq!((b.right(), a.right()), (1911.0, b.x));
        // One in the middle and one at the left.
        let [a, b] = at(&mut st, |st| {
            st.cfg.bar.stand(Island::System, Zone::Centre);
            st.cfg.bar.stand(Island::Status, Zone::Left);
        });
        assert!((a.cx() - 960.0).abs() < 1.0 && b.x == 9.0, "{a:?} {b:?}");
        assert_eq!(runs(&st, screen(1920.0, 1080.0).0, &[Island::Status, Island::System], None, true).len(), 2);
    }
    #[test]
    fn a_chosen_size_comes_back_with_the_room() {
        let sh = shared();
        let st = busy(&[Island::Memory, Island::Cpu, Island::Apps, Island::Music, Island::Status], Width::Wide);
        let at = |w: f32| {
            let mut ctx = screen(w, 1080.0).0;
            islands(&st, &sh, &mut ctx, None);
            [Island::Memory, Island::Cpu, Island::Status, Island::Music].map(|i| ctx.width(i))
        };
        assert_eq!(at(2560.0), [Width::Wide; 4]);
        assert!(at(1080.0).iter().any(|w| *w != Width::Wide));
        assert_eq!(at(2560.0), [Width::Wide; 4]);
    }
    #[test]
    fn each_size_is_wider_than_the_one_before() {
        let sh = shared();
        for names in [false, true] {
            let mut st = busy(&[], Width::Normal);
            let track = st.track.take();
            crate::render::pick(&mut st, "mailbar").unwrap();
            st.track = track;
            // Without it, its widget is only its sign.
            st.trumpet.running = true;
            st.cfg.ai.detail = if names { smooth_core::config::Detail::Names } else { Default::default() };
            for arranging in [None, Some(0)] {
                st.arranging = arranging;
                for i in Island::ALL {
                    let w: Vec<f32> = st
                        .cfg
                        .widths(*i)
                        .iter()
                        .map(|w| {
                            let mut ctx = screen(1920.0, 1080.0).0;
                            ctx.widths[*i as usize] = *w;
                            bar::size(&st, &sh, ctx, *i).0
                        })
                        .collect();
                    assert!(w.windows(2).all(|p| p[0] + 10.0 < p[1]), "{i:?} {w:?}");
                }
            }
        }
    }
    #[test]
    fn the_buttons_for_arranging_stay_inside_their_widget() {
        let sh = shared();
        for w in Width::ALL {
            let mut st = busy(Island::ALL, *w);
            st.arranging = Some(0);
            let mut ctx = screen(3840.0, 1080.0).0;
            for (i, r) in islands(&st, &sh, &mut ctx, None) {
                let (off, size) = bar::buttons(&st, ctx, i, r.w, r.h);
                assert_eq!((off.is_some(), size.is_some()), (!i.fixed(), st.cfg.widths(i).len() > 1), "{i:?}");
                for b in off.iter().chain(&size) {
                    assert!(b.x >= 4.0 && b.y >= 4.0 && b.right() <= r.w - 4.0 && b.bottom() <= r.h - 4.0, "{i:?} {b:?} in {r:?}");
                }
                // What it shows keeps clear of both.
                let (from, to) = (off.map_or(0.0, |b| b.right()), size.map_or(r.w, |b| b.x));
                assert!(to - from > 26.0, "{i:?} {from} {to}");
            }
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
