// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The windows of Alt+Tab as pictures, in the middle of the screen. Like the row in the bar it is painted before anybody asks for it and kept
//! out of sight, and it comes and goes with that row. See `views::overview`, and `compose::thumbs::wall` for the live pictures.
use super::*;
use crate::views::overview;
use smooth_compose::painter::Painter;
use smooth_compose::thumbs::Piece;

/// So many live pictures are made at a time: that is some two milliseconds.
const PICTURES: usize = 4;
/// How long they are kept for a Tab that may follow Alt, and after they were seen: whoever lets go wants to see the window first.
const FOLLOWS: Duration = Duration::from_millis(2500);
const GONE: Duration = Duration::from_millis(400);

/// The page under the pictures stays as it is while the choice moves; only the title, the mark and two lights change.
pub struct Centre {
    pub s: Box<Surface>,
    /// It lies on the page and holds the title and the mark.
    top: ContainerVisual,
    line: Layer,
    ring: Frame,
    pieces: Vec<Piece>,
    chosen: Option<isize>,
    /// What the title says, as the number of its rehearsal, and on which device.
    says: Option<(u64, u64)>,
    pub on: bool,
}

impl Overlay {
    /// The panel for these windows, painted and in its place, seen or not.
    pub(super) fn centre(&mut self, st: &State, motion: Motion, dirty: u32) -> Result<()> {
        let plan = overview::plan(st, self.ctx);
        let bar = if self.side == Side::Here { layout::strip(st) + layout::MARGIN } else { 0.0 };
        let r = overview::place(plan.size, self.ctx, bar, st.cfg.bar.edge == Edge::Top);
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let k = self.scale;
        match &mut self.centre {
            Some(c) => c.s.update(&cx, &What::Overview, r, dirty, None)?,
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
                self.centre = Some(Centre { s, top, line, ring, pieces: vec![], chosen: None, says: None, on: false });
            }
        }
        let c = self.centre.as_mut().unwrap();
        let at = px(r, k);
        c.top.SetOffset(Vector3 { X: at.x, Y: at.y, Z: 0.0 })?;
        c.ring.color(st.pal.chosen, Duration::ZERO)?;
        if let Some((q, round)) = overview::mark(&plan, st.selected, r, k) {
            c.ring.go(q.offset(-at.x, -at.y), round, None, Duration::ZERO)?;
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
        c.line.visual.SetOffset(Vector3 { X: q.x, Y: q.y, Z: 0.0 })?;
        c.pieces = overview::pieces(st, &plan, r, k);
        self.thumbs.hang(c.pieces.clone(), PICTURES);
        self.wall_grows = true;
        Ok(())
    }
    /// They are kept for a while, in case Tab follows.
    pub(super) fn wait_for_tab(&mut self) {
        self.wall_at = Some(Instant::now() + FOLLOWS);
    }
    /// Show it or not, and which one is chosen.
    pub(super) fn reveal(&mut self, st: &State, on: bool) -> Result<()> {
        let Some(c) = &mut self.centre else { return Ok(()) };
        if on {
            c.chosen = st.switch.get(st.selected).copied();
            self.thumbs.choose(c.chosen);
            self.wall_at = None;
        }
        if std::mem::replace(&mut c.on, on) == on {
            return Ok(());
        }
        if !on {
            self.thumbs.lower();
            self.wall_at = Some(Instant::now() + GONE);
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
        if self.wall_grows {
            Some(now)
        } else {
            self.wall_at
        }
    }
    /// What the pictures were made with is lost.
    pub(super) fn hang_again(&mut self) {
        if let Some(c) = self.centre.as_ref().filter(|c| c.on) {
            self.thumbs.hang(c.pieces.clone(), PICTURES);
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
