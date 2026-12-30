// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The very first opening on this screen: the block falls on the taskbar of Windows and melts, the butter runs to both sides,
//! sets, and is the bar. `core/pour.rs` works out the pictures, `compose/pour.rs` moves them, and here they meet the real bar: it
//! lies under the butter before that goes, and what lies on it comes with the notes in `core/score.rs`.
use super::table::APART;
use super::*;
use smooth_compose::glass::{fade_along, put};
use smooth_compose::pour::{Pour, Seen, Sheet};
use smooth_core::butter::{self, first};
use smooth_core::i18n::tr;
use smooth_core::pour::{Bed, BARE, CLEARS, ROWS};
use smooth_core::score::{PARTS, START as LAST};
use smooth_motion::GENTLE;

/// How many units one of its pixels is, about, and how large the block is.
const CELL: f32 = 3.0;
const BLOCK: f32 = 110.0;
/// It stands so far above the edge: a little into the taskbar. From there it falls and sinks this far.
const FOOT: f32 = 38.0;
const FAR: f32 = 190.0;
const DOWN: f32 = 104.0;
const FALLEN: f32 = 0.62;
const SINKS: (f32, f32) = (1.18, 2.24);
/// The name and the line under it.
/// They have gone when the panel of the welcome rises. Where that begins with the name, this one stays until it is there: the
/// compositor has a clock of its own, so nobody can say beforehand when that is.
const NAME: Seen = (2.0, 2.7, 5.6, 5.95);
const STAYS: Seen = (2.0, 2.7, 6.95, 7.1);
const LINE: Seen = (2.7, 3.3, 5.5, 5.85);
const PIXEL: f32 = 4.0;
/// Both have a dark edge, or nobody could read them on a light wallpaper. Room for that around them.
const EDGE: f32 = 4.0;
const AROUND: [(f32, f32); 8] = [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)];

/// Where it all is, in pixels, and how coarse the pictures are for that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub bed: Bed,
    all: Rect,
    left: Rect,
    right: Rect,
}
impl Place {
    /// `all`: the bar, `low`: where the screen ends.
    fn new(all: Rect, radius: f32, low: f32, k: f32) -> Option<Place> {
        let mid = all.cx().round();
        let (wl, wr) = (mid - all.x, all.right() - mid);
        let half = (all.w / 2.0 / (CELL * k)).round() as usize;
        let high = (all.h / (CELL * k)).round() as usize;
        if !(20..=2048).contains(&half) || !(6..=24).contains(&high) {
            return None;
        }
        let y = all.h / high as f32;
        let gap = ((low - all.bottom()) / y - 0.01).ceil().max(0.0) as usize;
        let bed = Bed { half, high, gap, corner: ((radius / y).round() as usize).min(high / 2) };
        let tall = ROWS as f32 * y;
        let top = all.bottom() + gap as f32 * y - tall;
        Some(Place { bed, all, left: rect(all.x, top, wl, tall), right: rect(mid, top, wr, tall) })
    }
    fn mid(&self) -> f32 {
        self.right.x
    }
    /// How far out something is, from 0 in the middle to 1.
    fn out(&self, x: f32) -> f32 {
        ((x - self.mid()).abs() / self.right.w.max(1.0)).min(1.0)
    }
}
/// The butter there has cooled down, see `core/pour.rs`.
fn cooled(out: f32) -> f32 {
    3.86 + 0.62 * out
}
fn secs(t: f32) -> Duration {
    Duration::from_secs_f32(t.max(0.0))
}

/// It is on this screen now.
pub(super) struct Pouring {
    pour: Pour,
    /// The way out of it, in pixels.
    pub pill: Rect,
    /// The name, where the welcome begins with it.
    name: Option<Visual>,
    lit: bool,
}

impl Overlay {
    /// The bar as the butter is going to be, if it can be done here.
    pub fn bed(&self, st: &State) -> Option<Place> {
        if st.cfg.bar.edge != Edge::Bottom || self.side != Side::Here || self.waits.is_none() || st.bar(self.m.id).spread() {
            return None;
        }
        let k = self.scale;
        let (all, radius) = match self.dock {
            Some(r) if st.cfg.bar.dock() => (px(r, k), self.block.target().radius),
            _ => {
                let glass = || self.bar.iter().filter(|b| self.shows(b.0)).map(|b| b.1.glass.target());
                let all = glass().map(|g| g.rect).reduce(|a, b| rect(a.x.min(b.x), a.y.min(b.y), a.right().max(b.right()) - a.x.min(b.x), a.h.max(b.h)))?;
                (all, glass().next()?.radius)
            }
        };
        Place::new(all, radius, self.m.h as f32, k)
    }
    /// All of it, in one go. `at`: when each picture of `sheet` is shown, and where it lies.
    pub fn pour(&mut self, st: &State, motion: Motion, place: Place, sheet: &Bitmap, at: &[(f32, usize, usize)]) -> Result<()> {
        let k = self.scale;
        let (low, mid) = (self.m.h as f32, place.mid());
        let mut p = Pour::new(&self.gfx)?;
        p.butter(&Sheet { picture: sheet, size: (place.bed.half, ROWS), at, clears: CLEARS }, place.left, place.right)?;
        // The block.
        let (n, mut zoom) = crate::logo::block(BLOCK * k);
        let room = butter::room(n);
        let frames = first::frames(n);
        // As a strip it has to fit into one picture.
        while zoom > 1 && (n + 2 * room) * zoom as i32 * frames.len() as i32 > 16_000 {
            zoom -= 1;
        }
        let (side, margin) = (((n + 2 * room) * zoom as i32) as f32, (room * zoom as i32) as f32);
        let corner = ((mid - side / 2.0).round(), (low - FOOT * k - side + margin).round());
        let turns: Vec<Duration> = frames.iter().map(|f| Duration::from_millis(f.0 as u64)).collect();
        let grids: Vec<butter::Grid> = frames.into_iter().map(|f| f.1).collect();
        p.block(side, &turns, corner, (FAR * k).round(), FALLEN, (DOWN * k).round(), SINKS, |p| crate::logo::sheet(p, true, &grids, zoom))?;
        // What is said above it.
        let ink = rgb(0x2b2720);
        // Where the page has it, if that is the first one.
        let page = st.adrift.then(|| crate::views::welcome::name_at(st, self.ctx, place.all.y / k - if self.dock.is_some() { 0.0 } else { APART }));
        let (pixel, up) = page.unwrap_or((PIXEL, low / k - 172.0));
        let (w, h) = crate::logo::word_size(pixel, k);
        let edge = (EDGE * k).round();
        let name = rect((mid - w * k / 2.0).round() - edge, (up * k).round() - edge, w * k + 2.0 * edge, h * k + 2.0 * edge);
        let word = p.words(name, k, -(6.0 * k).round(), if page.is_some() { STAYS } else { NAME }, |p| {
            let r = rect(edge / k, edge / k, w, h);
            // Half a pixel of the letters, on whole ones of the screen.
            let by = (pixel / 2.0 * k).round() / k;
            for (x, y) in AROUND {
                crate::logo::word(p, r.offset(x * by, y * by), pixel, ink);
            }
            crate::logo::word(p, r, pixel, rgb(0xfffbe6));
        })?;
        let line = rect((mid - 200.0 * k).round(), ((up + 50.0) * k).round(), (400.0 * k).round(), (26.0 * k).round());
        p.words(line, k, 0.0, LINE, |p| {
            let style = |color| TextStyle { size: 17.0, weight: 600, color, align: Align::Center, wrap: false };
            for (x, y) in AROUND {
                p.text(tr("Smooth as butter."), p.area().offset(x, y), style(ink.alpha(0.55)));
            }
            p.text(tr("Smooth as butter."), p.area(), style(rgb(0xfffbe6)));
        })?;
        // And the way out.
        let (skip, key) = (tr("Skip"), tr("Esc"));
        let sh = self.gfx.shared.clone();
        let (a, b) = (sh.measure(skip, 13.0, 500, None).0.ceil() + 1.0, sh.measure(key, 12.0, 400, None).0.ceil() + 1.0);
        const PAD: f32 = 14.0;
        let w = PAD + a + 10.0 + b + PAD;
        let right = place.all.right().min(self.m.w as f32 - 20.0 * k);
        let pill = rect((right - w * k).round(), (low - 138.0 * k).round(), (w * k).round(), (34.0 * k).round());
        let seen = (0.02, 0.2, 5.5, 5.85);
        let one = |color, size, weight| TextStyle { size, weight, color, align: Align::Left, wrap: false };
        p.button(
            pill,
            k,
            seen,
            |p| {
                p.fill(p.area(), 12.0, rgb(0x0b0b0c).alpha(0.86));
                p.stroke(p.area().inset(0.5, 0.5), 11.5, 1.0, Color::WHITE.alpha(0.1));
                let r = p.area();
                p.text(skip, rect(PAD, 0.0, a, r.h), one(Color::WHITE.alpha(0.92), 13.0, 500));
                p.text(key, rect(PAD + a + 10.0, 0.0, b, r.h), one(Color::WHITE.alpha(0.5), 12.0, 400));
            },
            |p| p.fill(p.area(), 12.0, Color::WHITE.alpha(0.1)),
        )?;
        self.panels.Children()?.InsertAtTop(&p.air)?;
        if st.cfg.bar.dock() {
            // What lies on the bar comes while the butter is still there, on top of it.
            self.panels.Parent()?.Children()?.InsertAbove(&p.butter, &self.slab)?;
        } else {
            self.panels.Parent()?.Children()?.InsertAbove(&p.butter, &self.bars)?;
        }
        self.pouring = Some(Pouring { pour: p, pill, name: page.map(|_| word), lit: false });
        self.under(st, motion, place)?;
        self.mask(st);
        Ok(())
    }
    /// The real bar: its ground is there as soon as the butter hides it, and the rest comes with the notes.
    fn under(&mut self, st: &State, motion: Motion, place: Place) -> Result<()> {
        let k = self.scale;
        let now = Duration::ZERO;
        (self.coming, self.waits, self.tall) = (Default::default(), None, 0.0);
        let dock = st.cfg.bar.dock();
        fade(&self.bars, None, 1.0, now, now)?;
        let shown: Vec<Island> = self.bar.iter().map(|b| b.0).filter(|i| self.shows(*i)).collect();
        let hides = Duration::from_millis(300);
        if dock {
            fade(&self.slab, Some(0.0), 1.0, hides, secs(BARE))?;
        } else {
            let joined = |i: Island| self.grounds.iter().any(|g| g.run.who.contains(&i));
            let single = self.bar.iter().filter(|b| shown.contains(&b.0) && !joined(b.0)).map(|b| &b.1.glass);
            for g in single.chain(self.grounds.iter().map(|g| &g.glass)) {
                g.matter(false, now, now)?;
                g.matter(true, hides, secs(BARE))?;
            }
        }
        let gfx = self.gfx.clone();
        let cx = Cx { gfx: &gfx, st, motion, ctx: self.ctx, scale: k, lens: &self.lens, now: Instant::now() };
        // One note for each part of the bar, from one end to the other.
        let mut order: Vec<(f32, Island)> = self.bar.iter().filter(|b| shown.contains(&b.0)).map(|b| (b.1.glass.target().rect.cx(), b.0)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let note = |i: Island| {
            let (n, at) = (order.len().max(PARTS.len()), order.iter().position(|o| o.1 == i).unwrap_or(0));
            PARTS[(at * PARTS.len() / n).min(PARTS.len() - 1)]
        };
        let (on, light) = (Some(Spring::new(11.4, 0.62)), Duration::from_millis(170));
        let up = (13.0 * k).round();
        for (i, s) in self.bar.iter_mut().filter(|b| shown.contains(&b.0)) {
            let (r, note) = (s.glass.target().rect, note(*i));
            let at = |x: f32| secs(note.max(if dock { cooled(place.out(x)) } else { CLEARS.0 }));
            let pictures = s.page.mark(&cx).is_some() || *i == Island::Apps;
            s.glass.uncover((0.0, up), on, at(r.cx()), light, !pictures)?;
            if pictures {
                let first = secs(LAST).saturating_sub(motion.landing());
                s.arrive(&cx, Some(first), (on, light), |p| (at(r.x + p.cx()), (0.0, up)))?;
            }
        }
        self.rising = Some(cx.now + secs(LAST + 0.5));
        Ok(())
    }
    /// The panel comes. Says whether it has the name that is in the air, in the same place.
    pub(super) fn hands_over(&self, motion: Motion) -> Result<bool> {
        let Some(v) = self.pouring.as_ref().and_then(|p| p.name.as_ref()) else { return Ok(false) };
        fade(v, None, 0.0, motion.frame(140), motion.frame(260)).map(|_| true)
    }
    pub fn pours(&self) -> bool {
        self.pouring.is_some()
    }
    /// Whether that is on the way out of it.
    pub fn on_skip(&self, x: f32, y: f32) -> bool {
        self.pouring.as_ref().is_some_and(|p| p.pill.contains(x * self.scale, y * self.scale))
    }
    pub fn point_skip(&mut self, on: bool, motion: Motion) {
        if let Some(p) = self.pouring.as_mut().filter(|p| p.lit != on) {
            p.lit = on;
            let _ = p.pour.point(on, motion.popover());
        }
    }
    /// Somebody has seen enough: the bar is there at once, wherever the butter was.
    pub fn stop_pouring(&mut self, time: Duration) -> Result<()> {
        let Some(p) = &self.pouring else { return Ok(()) };
        p.pour.leave(time)?;
        // It is ahead of the butter, or one would see through both.
        let soon = time.mul_f32(0.6);
        fade_along(&self.slab, None, 1.0, soon, Duration::ZERO, GENTLE)?;
        self.rising = None;
        for g in &self.grounds {
            g.glass.hurry(soon)?;
        }
        self.bar.iter_mut().try_for_each(|(_, s)| s.hurry(time))
    }
    /// Nothing of it is wanted any more.
    pub fn poured(&mut self, st: &State) {
        if let Some(p) = self.pouring.take() {
            let _ = p.pour.remove();
            let _ = put(&self.slab, h!("Opacity"), 1.0);
            self.mask(st);
        }
    }
    /// The bar as one piece, in pixels.
    #[cfg(test)]
    pub fn bar_rect(&self) -> Rect {
        self.dock.map_or(Rect::default(), |r| px(r, self.scale))
    }
    #[cfg(test)]
    pub fn pill(&self) -> Option<Rect> {
        self.pouring.as_ref().map(|p| p.pill)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::pour::OVER;
    /// The pictures lie over the bar to the pixel, whatever size the screen has.
    #[test]
    fn the_butter_lies_exactly_where_the_bar_is() {
        for (w, high, gap, k) in [(1180.0, 42.0, 8.0, 1.0), (1475.0, 53.0, 10.0, 1.25), (1771.0, 63.0, 12.0, 1.5), (2561.0, 84.0, 16.0, 2.0), (2560.0, 44.0, 0.0, 1.0), (5120.0, 48.0, 0.0, 1.0)] {
            let low = 1440.0;
            let all = rect(((3440.0 - w) / 2.0f32).round(), low - gap - high, w, high);
            let p = Place::new(all, if gap > 0.0 { 15.0 * k } else { 0.0 }, low, k).unwrap();
            assert_eq!((p.left.x, p.left.right(), p.right.right()), (all.x, p.right.x, all.right()));
            assert_eq!(p.right.x.fract(), 0.0, "both halves meet on a whole pixel");
            let y = p.right.h / ROWS as f32;
            let foot = p.right.y + (ROWS - p.bed.gap) as f32 * y;
            assert!((foot - all.bottom()).abs() < 0.01 && (foot - p.bed.high as f32 * y - all.y).abs() < 0.01, "{p:?}");
            // Down to the end of the screen there is no slit while it runs, and its pixels are square.
            assert!(p.right.bottom() >= low - 0.1 && p.right.bottom() < low + CELL * k + 1.0);
            let x = p.right.w / p.bed.half as f32;
            assert!((x / y - 1.0).abs() < 0.05, "{x} by {y}");
        }
        assert!(Place::new(rect(0.0, 0.0, 60.0, 42.0), 15.0, 1440.0, 1.0).is_none(), "too small for it");
    }
    /// It is over before the last note has died away, and nothing comes after that.
    #[test]
    fn everything_has_its_moment() {
        assert!(BARE + 0.3 < CLEARS.0, "the ground is whole before the butter goes");
        assert!(cooled(1.0) < CLEARS.0 && LAST < OVER);
        assert!([NAME, STAYS, LINE].iter().all(|s| s.0 < s.1 && s.1 < s.2 && s.2 < s.3 && s.3 <= OVER));
    }
}
