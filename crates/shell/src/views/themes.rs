// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The gallery of the themes, at the top of the page about the looks. The slides, the name and the light on the dots pass
//! by on their own, see `gallery.rs`; here is what lies still.
use super::settings::List;
use crate::gallery::{self, Stage};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::theme::ALL;

pub(super) fn gallery(l: &mut List) {
    l.a.cut_top(6.0);
    let Some(r) = l.slot("themes", gallery::PASS + gallery::FOOT) else { return };
    let (st, c) = (l.ui.st, l.ui.c);
    let (now, last) = (gallery::now(&st.cfg.look), ALL.len() - 1);
    l.ui.out.gallery = Some(Stage { r, now });
    l.ui.within("themes", |ui| {
        for (i, d) in gallery::dots(r).enumerate() {
            ui.part(("dot", i), d, |ui| ui.p.fill(d, d.h / 2.0, c.faint.alpha(c.faint.a * 0.5)));
        }
        let s = ui.spot(r, tr("Theme"), 0.0, Act::Slide(Slide::Theme));
        (s.role, s.glow, s.value) = (Role::Slider, None, now as f32 / last as f32);
        s.detail = tr(ALL[now].name).into();
        let mut arrow = |right: bool, label: &str, to: usize| {
            let a = gallery::arrow(r, right);
            ui.spot(a, label, a.w / 2.0, Act::Wear(to));
        };
        if now > 0 {
            arrow(false, tr("Previous theme"), now - 1);
        }
        if now < last {
            arrow(true, tr("Next theme"), now + 1);
        }
    });
}
