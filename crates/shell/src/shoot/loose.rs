// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A picture that floats with its buttons, for a scene in the notes: put together as `floats` does it, from the same pieces, but nobody
//! can touch it. All of it is in pixels of what it lies on.
use super::floats::*;
use smooth_compose::float::{self, Face, Lift, Node, Skin};
use smooth_compose::gfx::Layer;
use smooth_compose::table::run;
use smooth_compose::Gfx;
use smooth_core::{rect, Rect};
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};

/// What it lies on: a screen, and where its corner is.
struct On {
    node: Node,
    from: (f32, f32),
    hung: Vec<(Part, SpriteVisual)>,
}
pub struct Loose {
    all: Vec<On>,
    face: Face,
    _skin: Skin,
    lift: Lift,
    tools: Tools,
    k: f32,
    pinned: bool,
    /// Where it is, or is on its way to.
    pub at: Rect,
}
impl Loose {
    pub fn new(gfx: &Rc<Gfx>, k: f32, (px, size): (&[u8], (u32, u32)), at: Rect, on: &[(&ContainerVisual, (f32, f32))]) -> Result<Loose> {
        let round = (3.0 * k * 2.0).floor() / 2.0;
        let skin = Skin::new(gfx, k, (round, (at.h * 0.25 - round).clamp(0.0, Skin::DEEP * k).floor()))?;
        let (face, lift) = (Face::new(gfx)?, Lift::new(gfx, &skin)?);
        face.show(size, px)?;
        face.wear(&skin)?;
        let mut all = vec![];
        for (host, from) in on {
            let node = Node::new(gfx, &face, &skin)?;
            node.at((at.cx() - from.0, at.cy() - from.1))?;
            node.lies(rect(-at.w / 2.0, -at.h / 2.0, at.w, at.h))?;
            host.Children()?.InsertAtTop(&node.outer)?;
            all.push(On { node, from: *from, hung: vec![] });
        }
        Ok(Loose { all, face, _skin: skin, lift, tools: Tools::new(gfx, k)?, k, pinned: false, at })
    }
    /// How wide the row under it is once it has all of its buttons, and how much room there is below the picture and beside it.
    pub fn row(&self) -> f32 {
        row_wide(&self.tools.widths, ROW.len(), self.k)
    }
    pub fn below(&self) -> f32 {
        (MARGIN + GAP + TALL) * self.k
    }
    pub fn beside(&self) -> f32 {
        MARGIN * self.k
    }
    /// The same picture in other pixels.
    pub fn show(&self, px: &[u8], size: (u32, u32)) -> Result<()> {
        self.face.show(size, px)
    }
    pub fn goes(&mut self, to: Rect, time: Duration) -> Result<()> {
        self.at = to;
        self.all.iter().try_for_each(|o| {
            o.node.fly((to.cx() - o.from.0, to.cy() - o.from.1), time)?;
            o.node.grow(rect(-to.w / 2.0, -to.h / 2.0, to.w, to.h), time)
        })
    }
    /// It goes with a hand, whose way this is, across and down.
    pub fn carried(&mut self, by: (f32, f32), (x, y): (&[f32], &[f32]), time: Duration) -> Result<()> {
        let (cx, cy) = (self.at.cx(), self.at.cy());
        self.at = self.at.offset(by.0, by.1);
        self.all.iter().try_for_each(|o| {
            let along = |p: &[f32], c: f32| p.iter().map(|v| c + v - p[0]).collect::<Vec<_>>();
            run(&o.node.outer, h!("Offset.X"), &along(x, cx - o.from.0), time, Duration::ZERO)?;
            run(&o.node.outer, h!("Offset.Y"), &along(y, cy - o.from.1), time, Duration::ZERO)
        })
    }
    pub fn sway(&self, degrees: f32, time: Duration) -> Result<()> {
        self.all.iter().try_for_each(|o| o.node.sway(degrees, time))
    }
    pub fn lifted(&self, on: bool, time: Duration) -> Result<()> {
        self.all.iter().try_for_each(|o| if on { o.node.lifted(&self.lift, time) } else { o.node.lowered(time) })
    }
    pub fn part(&self, p: Part) -> Rect {
        let (r, k, w) = (self.at, self.k, &self.tools.widths);
        let (round, out, corner) = (ROUND * k, OUT * k, CORNER * k);
        let n = ROW.len() - !self.pinned as usize;
        let row = rect((r.cx() - row_wide(w, n, k) / 2.0).round(), (r.bottom() + GAP * k).round(), row_wide(w, n, k), TALL * k);
        match p {
            Part::Picture => r,
            Part::Close => rect(r.right() + out - round, r.y - out, round, round),
            Part::Pin => rect(r.x - out, r.y - out, round, round),
            Part::Corner => rect(r.right() + 5.0 * k - corner, r.bottom() + 5.0 * k - corner, corner, corner),
            Part::Row => row,
            p => {
                let n = ROW.iter().position(|q| *q == p).unwrap_or(0);
                rect(row.x + row_from(w, n, k), row.y + (TALL - BUTTON) / 2.0 * k, w[n] * k, BUTTON * k)
            }
        }
    }
    /// Its buttons come, after that long. Pinned it has one more.
    pub fn offers(&mut self, pinned: bool, time: Duration, late: Duration) -> Result<()> {
        self.pinned = pinned;
        let n = ROW.len() - !pinned as usize;
        let t = &self.tools;
        let mut parts: Vec<(Part, &Layer, (f32, f32))> = vec![(Part::Corner, &t.corner, (1.0, 1.0)), (Part::Row, &t.plate[pinned as usize], (0.5, 1.0))];
        parts.extend(ROW[..n].iter().zip(&t.row).map(|(p, l)| (*p, &l[0], (0.5, 1.0))));
        parts.extend([(Part::Pin, &t.pin[pinned as usize][0], (0.0, 0.0)), (Part::Close, &t.close[0], (1.0, 0.0))]);
        let r = self.at;
        for i in 0..self.all.len() {
            let mut hung = vec![];
            for (p, l, (rx, ry)) in &parts {
                let q = self.part(*p);
                let off = ((q.x - r.x - rx * r.w).round(), (q.y - r.y - ry * r.h).round());
                hung.push((*p, self.all[i].node.hangs(&self.all[i].node.tools, l, (*rx, *ry), off)?));
            }
            let o = &mut self.all[i];
            for (_, v) in std::mem::replace(&mut o.hung, hung) {
                o.node.tools.Children()?.Remove(&v)?;
            }
            float::fade_late(&o.node.tools, 1.0, time, late)?;
        }
        Ok(())
    }
    pub fn rests(&self, time: Duration) -> Result<()> {
        self.all.iter().try_for_each(|o| float::fade(&o.node.tools, 0.0, time))
    }
    /// The pointer is on this button of the row, or on none of them.
    pub fn lights(&self, on: Option<Part>) -> Result<()> {
        for (p, v) in self.all.iter().flat_map(|o| &o.hung) {
            if let Some(n) = ROW.iter().position(|q| q == p) {
                v.SetBrush(self.tools.row[n][(on == Some(*p)) as usize].brush())?;
            }
        }
        Ok(())
    }
    /// Made before it is needed, so that nothing has to be made in the middle of a movement.
    pub fn seen(&self, on: bool) -> Result<()> {
        self.all.iter().try_for_each(|o| o.node.outer.SetOpacity(on as u8 as f32))
    }
    /// It lies on whatever has come there meanwhile.
    pub fn on_top(&self) -> Result<()> {
        self.all.iter().try_for_each(|o| {
            let kids = o.node.outer.Parent()?.Children()?;
            kids.Remove(&o.node.outer)?;
            kids.InsertAtTop(&o.node.outer)
        })
    }
}
