// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The choice of the small tiles in the control centre, as they look there. Only those are offered that this PC has a use for.
use super::quick;
use super::settings::{List, ROW_PAD};
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Tile, TILES};
use smooth_core::i18n::tr;
use smooth_core::rect;
use std::rc::Rc;

const HEAD: f32 = 44.0;
const HIGH: f32 = 62.0;
const GAP: f32 = 8.0;
const ACROSS: usize = 6;

fn offered(st: &State) -> Vec<Tile> {
    Tile::ALL.into_iter().filter(|t| quick::switch(st, true, *t).is_some()).collect()
}
/// How many of the places are taken by something that shows.
fn taken(st: &State) -> usize {
    quick::switches(st, true).len()
}

pub(super) fn choose(l: &mut List) {
    let (st, title) = (l.ui.st, tr("Small tiles in the control centre"));
    let all = offered(st);
    let rows = all.len().div_ceil(ACROSS) as f32;
    let Some(r) = l.slot(title, HEAD + rows * (HIGH + GAP) + ROW_PAD - GAP) else { return };
    let c = l.ui.c;
    let ui = &mut *l.ui;
    let (n, mut q) = (taken(st), r.inset(ROW_PAD, 0.0));
    let head = q.cut_top(HEAD);
    ui.part(("row", title), head, |ui| ui.text(title, head, 13.5, 400, c.text));
    let full = n >= TILES;
    let says = if full { tr("Take one out to make room for another").to_string() } else { format!("{n} / {TILES}") };
    ui.part("room", head, |ui| ui.right(&says, head, 12.0, 400, c.dim));
    ui.within(title, |ui| {
        for line in all.chunks(ACROSS) {
            for (t, r) in line.iter().copied().zip(q.cut_top(HIGH).columns(ACROSS, GAP)) {
                let Some(s) = quick::switch(st, c.dark, t) else { continue };
                let on = st.cfg.look.tiles.contains(&t);
                let shut = full && !on;
                let ink = match () {
                    _ if on => c.text,
                    _ if shut => c.faint,
                    _ => c.dim,
                };
                ui.plate(("tile", t), r, CARD, if on { c.track } else { c.track.alpha(0.0) });
                ui.part(("tile", t), r, |ui| {
                    if !on {
                        ui.p.stroke(r, CARD, 1.0, c.line);
                    }
                    ui.p.icon(s.glyph, rect(r.x, r.y + 9.0, r.w, 22.0), 16.0, ink);
                    ui.center(s.short, rect(r.x + 3.0, r.bottom() - 25.0, r.w - 6.0, 16.0), 11.0, 400, ink);
                });
                let act = Act::Set(Rc::new(move |c| {
                    let v = &mut c.look.tiles;
                    v.retain(|x| *x != t);
                    if !on {
                        v.push(t);
                    }
                }));
                let s = ui.spot(r, s.label, CARD, act);
                (s.role, s.detail) = (Role::Toggle(on), title.into());
                if shut {
                    (s.off, s.glow) = (true, None);
                }
            }
            q.cut_top(GAP);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_nobody_can_see_takes_no_place() {
        let mut st = crate::render::demo(true, None, None);
        st.links = Default::default();
        assert_eq!(taken(&st), TILES);
        assert!(!offered(&st).contains(&Tile::Vpn));
        // Chosen on a laptop with a VPN, looked at after it was taken out of Windows.
        st.cfg.look.tiles = vec![Tile::Vpn, Tile::Dark];
        assert_eq!(taken(&st), 1);
        st.links = crate::render::demo_links();
        assert!(taken(&st) == 2 && offered(&st).len() == Tile::ALL.len());
    }
}
