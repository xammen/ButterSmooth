// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The faces of the clock: the chosen one alive in the middle, the ones before and after it beside that, and all of them small.
use super::*;
use crate::views::{home, layouts};
use smooth_compose::{Bitmap, Gfx, Painter};
use smooth_core::color::Palette;
use smooth_core::config::Face;
use smooth_core::moment::Moment;
use std::cell::RefCell;
use std::rc::Rc;

/// Every face is a picture that is painted once: fourteen clocks are a lot of work, and all of them are to move at once. They are
/// made one by one while the step before is looked at, see `prepare`.
struct Kept {
    face: Face,
    small: bool,
    size: (u32, u32),
    minute: i64,
    pal: Palette,
    picture: Rc<Bitmap>,
}
thread_local!(static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(vec![]) });

fn paint(ui: &mut Ui, face: Face, small: bool, r: Rect, z: f32) {
    if small {
        return layouts::small_clock(ui, face, r, Moment::new(ui.st.now, 0));
    }
    home::still(ui, face, r, CORNER * z);
    ui.p.fill(r.inset(-1.0, -1.0), CORNER * z, ui.c.solid.alpha(0.72));
}
/// The one that was made, or what it would be of.
fn show(ui: &mut Ui, face: Face, small: bool, r: Rect, z: f32) {
    let k = ui.p.scale;
    let (size, minute, pal) = (((r.w * k).round() as u32, (r.h * k).round() as u32), ui.st.now / 60, ui.st.pal);
    let is = |q: &&Kept| (q.face, q.small, q.size, q.minute) == (face, small, size, minute) && q.pal == pal;
    match KEPT.with_borrow(|all| all.iter().find(is).map(|q| q.picture.clone())) {
        Some(b) => ui.p.pixels(&b, r, 1),
        None => paint(ui, face, small, r, z),
    }
}
/// Make one that is missing. Says whether there may be more.
pub fn prepare(gfx: &Rc<Gfx>, st: &State, ctx: Ctx, scale: f32) -> bool {
    let b = Body::of(st, ctx, smooth_core::tour::Moment::Clock);
    let (z, mid, all) = (b.z, b.face(), crate::clock::offered());
    let (large, tile) = ((mid.w * 0.8).round(), b.row(all.len(), SMALL, 6.0, -96.0, all.len())[0].inset(4.0 * z, 3.0 * z));
    let sizes = [(true, (tile.w, tile.h)), (false, (large, (mid.h * 0.8).round()))];
    let (minute, pal) = (st.now / 60, st.pal);
    KEPT.with_borrow_mut(|kept| {
        kept.retain(|q| q.minute == minute && q.pal == pal);
        for (small, (w, h)) in sizes {
            let size = ((w * scale).round() as u32, (h * scale).round() as u32);
            let Some(face) = all.iter().copied().find(|f| !kept.iter().any(|q| (q.face, q.small, q.size) == (*f, small, size))) else { continue };
            let draw = |p: &mut Painter| paint(&mut Ui::new(p, st, ctx), face, small, rect(0.0, 0.0, w, h), z);
            let Ok(px) = gfx.offscreen(size.0, size.1, scale, draw) else { return false };
            kept.push(Kept { face, small, size, minute, pal, picture: Bitmap::new(size.0, size.1, px) });
            return true;
        }
        false
    })
}
pub fn forget() {
    KEPT.with_borrow_mut(|k| *k = vec![]);
}

const SMALL: (f32, f32) = (56.0, 42.0);
const CORNER: f32 = 18.0;
const STEP: f32 = 236.0;

pub(super) fn draw(ui: &mut Ui, on: &On) {
    let (st, z) = (ui.st, on.z);
    let all = crate::clock::offered();
    let now = all.iter().position(|f| *f == st.cfg.home.face).unwrap_or(0);
    let wear = |f: Face| Act::Set(Rc::new(move |c: &mut smooth_core::config::Config| c.home.face = f));
    let mid = on.b.face();
    ui.strip("faces", now as i64, (STEP * z, 0.0), |ui| {
        for (side, i) in [(-1.0, now.checked_sub(1)), (1.0, Some(now + 1).filter(|i| *i < all.len()))] {
            let Some(i) = i else { continue };
            // A little smaller, and not much of it there.
            let r = mid.offset(side * STEP * z, 0.0).center((mid.w * 0.8).round(), (mid.h * 0.8).round());
            ui.part(("face", i), r, |ui| {
                show(ui, all[i], false, r, z);
            });
            ui.spot(r, layouts::face_name(all[i]), CORNER * z, wear(all[i])).glow = None;
        }
    });
    home::sample(ui, all[now], mid, CORNER * z);
    let small = on.b.row(all.len(), SMALL, 6.0, -96.0, all.len());
    let home = rect(small[0].x, small[0].y, small[all.len() - 1].right() - small[0].x, small[0].h);
    ui.light("chosen", home, small[now], 11.0 * z, ui.c.track);
    for (i, (f, r)) in all.iter().copied().zip(small).enumerate() {
        ui.arriving(9 * i as u16, |ui| {
            ui.part(("small", i), r, |ui| show(ui, f, true, r.inset(4.0 * z, 3.0 * z), z));
        });
        ui.spot(r, layouts::face_name(f), 11.0 * z, wear(f)).role = Role::Radio(i == now);
    }
}
