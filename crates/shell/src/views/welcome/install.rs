// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The one question a download has, and what is left of it afterwards. The block, its paper and the ball that is made of that are above
//! the panel, see `overlay/table.rs`.
use super::*;

pub(super) fn draw(ui: &mut Ui, on: &On) {
    let t = ui.st.tour.unwrap_or_default();
    if ui.st.adrift || t.file == Leftover::None {
        return;
    }
    let (z, c, there) = (on.z, ui.c, t.file == Leftover::There);
    let y = on.at(0.0, 66.0, 0.0, 0.0).y;
    let (name, label) = ("ButterSmooth.exe", tr("To the recycle bin"));
    let after = if there { on.wide(ui, label, false) } else { (ui.p.measure(tr("One moment"), 13.0 * z, 400) + 4.0).ceil() };
    let wide = ui.p.measure(name, 13.0 * z, 500).ceil() + 2.0;
    let x = ((on.b.w - 25.0 * z - wide - 14.0 * z - after) / 2.0).round();
    let r = rect(x, y, 25.0 * z + wide, (34.0 * z).round());
    ui.arriving(380, |ui| {
        ui.part("file", r, |ui| {
            let mut q = r;
            ui.p.icon(g::FOLDER, q.cut_left(17.0 * z), 16.0 * z, c.dim);
            q.cut_left(8.0 * z);
            ui.text(name, q, 13.0 * z, 500, c.text);
        });
        let x = r.right() + 14.0 * z;
        if there {
            on.button(ui, x, y, label, None, Act::Tour(Go::Bin));
        } else {
            let q = rect(x, y, after, r.h);
            ui.part("going", q, |ui| ui.text(tr("One moment"), q, 13.0 * z, 400, c.dim));
        }
    });
}
