// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The windows of Alt+Tab as pictures, in the middle of the screen. Like the row in the bar it is painted before anybody asks for it and kept
//! out of sight, and it comes and goes with that row. See `views::overview`, and `compose::thumbs::wall` for the live pictures.
use super::*;
use crate::views::overview;
use smooth_compose::glass::run;
use smooth_compose::painter::Painter;
use smooth_compose::thumbs::{Cross, Moves, Piece};
use smooth_motion::Animated;
use windows::core::h;

/// So many live pictures are made at a time: that is some two milliseconds.
const PICTURES: usize = 4;
/// How long they are kept for a Tab that may follow Alt, and after they were seen: whoever lets go wants to see the window first.
const FOLLOWS: Duration = Duration::from_millis(2500);
const GONE: Duration = Duration::from_millis(400);

/// How long the choice has to rest on a window before those who go by keys see its cross. Whoever is only passing by sees none.
const RESTS: Duration = Duration::from_millis(350);
const CALM: Duration = Duration::from_millis(180);
/// When a picture that glides is as good as there, and the mark can come around it.
const ARRIVES: Duration = Duration::from_millis(190);

/// The page under the pictures stays as it is while the choice moves; only the title, the mark and two lights change.
pub struct Centre {
    pub s: Box<Surface>,
    /// It lies on the page and holds the title and the mark.
    top: ContainerVisual,
    line: Layer,
    ring: Frame,
    /// Whose picture the mark goes around, and where.
    ringed: Option<(isize, Rect)>,
    pieces: Vec<Piece>,
    chosen: Option<isize>,
    /// What the title says, as the number of its rehearsal, and on which device.
    says: Option<(u64, u64)>,
    pub on: bool,
    /// A cross for those who go by keys, and when it is to come.
    faint: Option<(Instant, Cross)>,
    /// Where the title goes.
    line_at: [Animated; 2],
    /// All the places it had since it was shown.
    held: Option<Rect>,
    /// The only window is going, and title and mark have gone with it.
    bare: bool,
    /// The panel is still fading.
    until: Option<Instant>,
    /// How long that takes: nothing where nothing is to move.
    time: Duration,
}

impl Overlay {
    /// The panel for these windows, painted and in its place, seen or not.
    pub(super) fn centre(&mut self, st: &State, motion: Motion, dirty: u32) -> Result<()> {
        let plan = overview::plan(st, self.ctx);
        let bar = if self.side == Side::Here { layout::strip(st) + layout::MARGIN } else { 0.0 };
        let r = overview::place(plan.size, self.ctx, bar, st.cfg.bar.edge == Edge::Top);
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let k = self.scale;
        // While somebody looks at it everything glides to its new place: the panel, the pictures, the mark and the title.
        let glide = self.centre.as_ref().filter(|c| c.on).and(motion.shut());
        let now = cx.now;
        match &mut self.centre {
            Some(c) => {
                if c.until.take().is_some() {
                    c.s.glass.hide()?;
                    c.top.SetIsVisible(false)?;
                }
                c.s.update(&cx, &What::Overview, r, dirty, glide)?
            }
            None => {
                let s = Surface::new(&cx, &self.style, (self.m.w as f32, self.m.h as f32), &What::Overview, r, (0.5, 0.5))?;
                s.glass.hide()?;
                let top = self.gfx.compositor.CreateContainerVisual()?;
                top.SetIsVisible(false)?;
                let (line, ring) = (self.gfx.layer()?, Frame::new(&self.gfx, (overview::RING * k).round(), st.pal.chosen)?);
                top.Children()?.InsertAtTop(&line.visual)?;
                top.Children()?.InsertAtTop(&ring.visual)?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                self.panels.Children()?.InsertAtTop(&top)?;
                self.centre = Some(Centre {
                    s,
                    top,
                    line,
                    ring,
                    ringed: None,
                    pieces: vec![],
                    chosen: None,
                    says: None,
                    on: false,
                    faint: None,
                    line_at: [Animated::new(0.0); 2],
                    held: None,
                    bare: false,
                    until: None,
                    time: CALM,
                });
            }
        }
        let c = self.centre.as_mut().unwrap();
        c.time = if motion.reduced { Duration::ZERO } else { CALM };
        c.held = c.held.filter(|_| c.on).map(|h| {
            let (x, y) = (h.x.min(r.x), h.y.min(r.y));
            rect(x, y, h.right().max(r.right()) - x, h.bottom().max(r.bottom()) - y)
        });
        c.held = c.held.or(Some(r));
        let at = px(r, k);
        c.pieces = overview::pieces(st, &plan, r, k);
        let moves = glide.map(|spring| Moves { spring, time: motion.folding() });
        self.thumbs.hang(c.pieces.clone(), PICTURES, moves);
        if st.closing.lifted {
            self.thumbs.lift();
        }
        if !c.on {
            self.thumbs.cut_cross((overview::CROSS * k).round(), |p, lit| overview::draw_cross(p, k, lit));
        }
        self.wall_grows = true;
        c.ring.color(st.pal.chosen, Duration::ZERO)?;
        let mark = st.switch.get(st.selected).copied().zip(overview::mark(&plan, st.selected, r, k));
        if let Some((h, (q, round))) = mark.filter(|m| c.ringed != Some((m.0, m.1 .0))) {
            c.ringed = Some((h, q));
            c.ring.go(q, round, None, Duration::ZERO)?;
            // It lies below the pictures, where only scraps of it would be seen while one of them passes over the others.
            let wait = if glide.is_some() && self.thumbs.moves(h, now) { ARRIVES } else { Duration::ZERO };
            c.ring.await_it(wait, motion.content_in())?;
        }
        let bare = st.closing.last.is_some();
        if std::mem::replace(&mut c.bare, bare) != bare {
            fade(&c.top, None, if bare { 0.0 } else { 1.0 }, if c.on { motion.folding() } else { Duration::ZERO }, Duration::ZERO)?;
        }
        let (l, ctx) = (plan.line, self.ctx);
        let say = |p: &mut Painter| overview::line(p, st, ctx);
        let told = self.gfx.rehearse(l.w, l.h, k, rect(0.0, 0.0, l.w, l.h), say)?;
        let says = Some((told, self.gfx.generation()));
        if c.says != says {
            c.line.paint(l.w, l.h, k, say)?;
            c.says = says;
        }
        let q = px(l, k);
        for ((name, a), to) in [h!("Offset.X"), h!("Offset.Y")].into_iter().zip(&mut c.line_at).zip([at.x + q.x, at.y + q.y]) {
            if a.target() != to || glide.is_none() {
                run(&self.gfx.compositor, &c.line.visual.cast()?, name, a, to, glide, now)?;
            }
        }
        Ok(())
    }
    /// The cross on the chosen picture. `here`: the pointer is on that picture, `lit`: on the cross itself.
    pub fn cross(&mut self, st: &State, motion: Motion, on: Option<isize>, here: bool, lit: bool) {
        let Some(c) = self.centre.as_ref().filter(|c| c.on) else { return };
        let k = self.scale;
        let on = on.filter(|_| self.thumbs.free() && st.closing.last.is_none()).and_then(|h| {
            let p = c.pieces.iter().find(|p| p.source == h)?;
            Some((h, overview::cross(rect(0.0, 0.0, p.at.w / k, p.at.h / k))?.0))
        });
        let on =
            on.map(|(source, r)| Cross { source, side: (overview::CROSS * k).round(), off: (r.y * k).round(), seen: if here || lit { 1.0 } else { overview::FAINT }, lit, time: motion.content_in() });
        let Some(c) = &mut self.centre else { return };
        // Where the pointer is not, the choice has to rest first.
        let waits = on.filter(|x| !(here || lit) && self.thumbs.crossed(x.source) == 0.0);
        if waits.is_none() || waits != c.faint.map(|f| f.1) {
            c.faint = waits.map(|x| (Instant::now() + RESTS, x));
        }
        self.thumbs.cross(on.filter(|_| waits.is_none()));
    }
    /// Where clicks are kept from what lies below.
    pub(super) fn widest(&self, r: Rect) -> Rect {
        self.centre.as_ref().and_then(|c| c.held).unwrap_or(r)
    }
    /// Whether there is a cross to be seen on the picture of this window.
    pub fn crossed(&self, h: isize) -> bool {
        self.thumbs.crossed(h) > 0.0
    }
    /// What the cross under the pointer does, beside it.
    pub fn cross_says(&mut self, s: Option<&str>, motion: Motion) {
        let at = s.zip(self.centre.as_ref().filter(|c| c.on)).and_then(|(s, c)| {
            let k = self.scale;
            let p = c.pieces.iter().find(|p| Some(p.source) == c.chosen)?;
            let (r, _) = overview::cross(rect(p.at.x / k, p.at.y / k, p.at.w / k, p.at.h / k))?;
            let (w, h) = overview::hint_size(&self.gfx.shared, s);
            // Before the cross, or after it where the screen ends.
            let x = if r.x - 6.0 - w >= layout::MARGIN { r.x - 6.0 - w } else { r.right() + 6.0 };
            Some(px(rect(x, r.y, w, h), k))
        });
        self.thumbs.hint(at, motion.content_in(), |p| overview::draw_hint(p, self.scale, s.unwrap_or_default()));
    }
    /// They are kept for a while, in case Tab follows.
    pub(super) fn wait_for_tab(&mut self) {
        self.wall_at = Some(Instant::now() + FOLLOWS);
    }
    /// Show it or not, and which one is chosen.
    pub(super) fn reveal(&mut self, st: &State, on: bool) -> Result<()> {
        let Some(c) = &mut self.centre else { return Ok(()) };
        if on {
            self.lifted = st.closing.lifted;
            c.chosen = st.switch.get(st.selected).copied();
            self.thumbs.choose(c.chosen);
            self.wall_at = None;
        }
        c.faint = c.faint.filter(|_| on);
        if std::mem::replace(&mut c.on, on) == on {
            return Ok(());
        }
        if on {
            fade(&c.top, None, if c.bare { 0.0 } else { 1.0 }, Duration::ZERO, Duration::ZERO)?;
        } else {
            self.thumbs.lower();
            self.wall_at = Some(Instant::now() + GONE);
        }
        if !on && st.closing.calm && !c.time.is_zero() {
            c.until = Some(Instant::now() + c.time);
            fade(&c.top, None, 0.0, c.time, Duration::ZERO)?;
            return c.s.glass.dim(c.time);
        }
        c.top.SetIsVisible(on)?;
        if on {
            c.s.glass.show()
        } else {
            c.s.glass.hide()
        }
    }
    /// The pictures that are still to be made, or to be let go of. Returns when to look again.
    pub(super) fn wall_tick(&mut self, now: Instant) -> Option<Instant> {
        if self.wall_at.is_some_and(|t| now >= t) {
            (self.wall_at, self.wall_grows) = (None, false);
            self.thumbs.take_down();
        }
        if self.wall_grows {
            self.wall_grows = self.thumbs.more(PICTURES);
        }
        let mut next = self.thumbs.wall_due(now);
        if let Some((c, (t, x))) = self.centre.as_mut().and_then(|c| c.faint.map(|f| (c, f))) {
            if now >= t {
                c.faint = None;
                self.thumbs.cross(Some(x));
            } else {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        if let Some((c, t)) = self.centre.as_mut().and_then(|c| c.until.map(|t| (c, t))) {
            if now >= t {
                c.until = None;
                let _ = c.s.glass.hide();
                let _ = c.top.SetIsVisible(false);
            } else {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        if self.wall_grows {
            Some(now)
        } else {
            self.wall_at.into_iter().chain(next).min()
        }
    }
    /// What the pictures were made with is lost.
    pub(super) fn hang_again(&mut self) {
        if let Some(c) = self.centre.as_ref().filter(|c| c.on) {
            self.thumbs.hang(c.pieces.clone(), PICTURES, None);
            if self.lifted {
                self.thumbs.lift();
            }
            self.thumbs.choose(c.chosen);
            self.wall_grows = true;
        }
    }
    /// Let go of the panel, unless somebody looks at it.
    pub(super) fn forget_centre(&mut self) {
        let Some(c) = self.centre.take_if(|c| !c.on) else { return };
        if let Ok(all) = self.panels.Children() {
            let _ = all.Remove(&c.s.glass.root);
            let _ = all.Remove(&c.top);
        }
        self.thumbs.clear_wall();
        (self.wall_at, self.wall_grows) = (None, false);
    }
    /// How many live pictures there are, and whether they can be seen.
    #[cfg(test)]
    pub fn hanging(&self) -> (usize, bool) {
        self.thumbs.hanging()
    }
}
