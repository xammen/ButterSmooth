// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Nine kinds of butter. The bar and the panel are the picture of the one that is chosen. The blocks are `overlay/actor.rs`.
use super::*;

pub(super) fn draw(ui: &mut Ui, on: &On) {
    let (c, z) = (ui.c, on.z);
    let now = crate::gallery::now(&ui.st.cfg.look);
    let (a, b) = (on.b.theme(0), on.b.theme(ALL.len() - 1));
    ui.light("chosen", rect(a.x, a.y, b.right() - a.x, a.h), on.b.theme(now), TILE * z, c.card);
    for (i, t) in ALL.iter().enumerate() {
        let (r, name, held) = (on.b.theme(i), tr(t.name), i == now);
        let l = rect(r.x - 2.0 * z, r.bottom() - 25.0 * z, r.w + 4.0 * z, 18.0 * z);
        ui.arriving(14 * i as u16, |ui| {
            ui.part(("name", i), l, |ui| on.middle(ui, name, l, (12.5, if held { 600 } else { 500 }), if held { c.text } else { c.dim }));
        });
        ui.spot(r, name, TILE * z, Act::Wear(i)).role = Role::Radio(held);
    }
}
