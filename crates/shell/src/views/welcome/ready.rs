// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The last page: the keys, the start with Windows, and the other screens.
use super::*;
use smooth_core::config::{AltTab, Config};
use smooth_core::tour::{self, Choice};
use std::rc::Rc;

pub(super) fn draw(ui: &mut Ui, on: &On) {
    let (st, z) = (ui.st, on.z);
    let t = st.tour.unwrap_or_default();
    let boot = if t.again { st.autostart } else { t.boot };
    let several = st.plugs.len() > 1;
    let n = 3 + several as usize;
    let wide = ((on.b.w / z - 40.0 - (n - 1) as f32 * 8.0) / n as f32).floor();
    let cells = on.b.row(n, (wide, 118.0), 8.0, -176.0, n);
    let (win, tab) = (st.cfg.general.win_key, st.cfg.general.alt_tab == AltTab::Bar);
    for (n, r) in cells.into_iter().enumerate() {
        let name = [tr("Windows key"), "Alt + Tab", tr("Start with Windows"), if st.plugs.len() > 2 { tr("The other screens") } else { tr("The other screen") }][n];
        ui.arriving(20 * n as u16, |ui| {
            on.tile(ui, n, r, TILE);
            let l = rect(r.x + 6.0 * z, r.y + 58.0 * z, r.w - 12.0 * z, 18.0 * z);
            ui.part(("name", n), l, |ui| on.middle(ui, name, l, (13.0, 600), ui.c.text));
            let top = rect(r.x, r.y + 13.0 * z, r.w, 38.0 * z);
            match n {
                0 => {
                    keys(ui, on, top, &[""], win);
                    if win {
                        ui.spot(top.center(44.0 * z, 38.0 * z), tr("Start"), 8.0 * z, Act::Open(What::Start)).glow = None;
                    }
                    toggle(ui, on, r, name, win, Act::Set(Rc::new(|c: &mut Config| c.general.win_key ^= true)));
                }
                1 => {
                    keys(ui, on, top, &["Alt", "Tab"], tab);
                    toggle(ui, on, r, name, tab, Act::Set(Rc::new(move |c: &mut Config| c.general.alt_tab = if tab { AltTab::Windows } else { AltTab::Bar })));
                }
                2 => {
                    ui.part("power", top, |ui| ui.p.icon(g::PLAY, top, 21.0 * z, ui.c.accent));
                    // A download is not entered there: Windows would look for it in vain one day.
                    if st.adrift && !st.autostart {
                        small(ui, on, r, if st.installing { tr("One moment") } else { tr("Install") }, name, Act::Tour(Go::Install));
                    } else {
                        toggle(ui, on, r, name, boot, Act::Tour(Go::Boot));
                    }
                }
                _ => others(ui, on, r, top, name),
            }
        });
    }
}
/// Keys as they are on a keyboard, lighter than the ground they lie on.
fn keys(ui: &mut Ui, on: &On, r: Rect, caps: &[&str], lit: bool) {
    let (c, z) = (ui.c, on.z);
    let gap = 5.0 * z;
    let w = 44.0 * z;
    let all = w * caps.len() as f32 + gap * (caps.len() - 1) as f32;
    let much = if lit { 1.0 } else { 0.4 };
    ui.part(("keys", caps.len()), rect(r.cx() - all / 2.0, r.y, all, r.h), |ui| {
        for (i, says) in caps.iter().enumerate() {
            let q = rect(r.cx() - all / 2.0 + i as f32 * (w + gap), r.y, w, r.h);
            let ground = c.solid.alpha(1.0);
            ui.p.fill(q, 8.0 * z, ground.mix(c.text, 0.42 * much).alpha(1.0));
            let face = Rect { h: q.h - 5.0 * z, ..q };
            ui.p.fill(face, 8.0 * z, ground.mix(c.text, 0.92 * much).alpha(1.0));
            if !says.is_empty() {
                ui.center(says, face, 13.0 * z, 600, ground);
                continue;
            }
            let (s, d) = (7.6 * z, 9.4 * z);
            for (x, y) in [(0.0, 0.0), (d, 0.0), (0.0, d), (d, d)] {
                ui.p.fill(rect(face.cx() - 8.5 * z + x, face.cy() - 8.5 * z + y, s, s), 1.1 * z, ground);
            }
        }
    });
}
fn toggle(ui: &mut Ui, on: &On, r: Rect, name: &str, lit: bool, act: Act) {
    let (c, z) = (ui.c, on.z);
    let t = rect((r.cx() - 20.0 * z).round(), (r.y + 83.0 * z).round(), 40.0 * z, 24.0 * z);
    ui.plate(("switch", name), t, t.h / 2.0, if lit { c.chosen } else { c.track });
    let k = 16.0 * z;
    let x = if lit { t.right() - 4.0 * z - k } else { t.x + 4.0 * z };
    ui.plate(("knob", name), rect(x, t.cy() - k / 2.0, k, k), k / 2.0, if lit { c.on_chosen } else { c.dim });
    let s = ui.spot(Rect { h: r.h - 55.0 * z, y: r.y + 55.0 * z, ..r }, name, TILE * z, act);
    (s.role, s.glow) = (Role::Toggle(lit), None);
}
/// A button at the foot of a tile.
fn small(ui: &mut Ui, on: &On, r: Rect, label: &str, about: &str, act: Act) {
    let (c, z) = (ui.c, on.z);
    let w = (ui.p.measure(label, 12.5 * z, 600) + 26.0 * z).ceil().min(r.w - 16.0 * z);
    let q = rect((r.cx() - w / 2.0).round(), (r.y + 81.0 * z).round(), w, 28.0 * z);
    ui.part(("button", about), q, |ui| {
        ui.p.fill(q, 9.0 * z, c.track);
        on.middle(ui, label, q.inset(8.0 * z, 0.0), (12.5, 600), c.text);
    });
    ui.spot(q, label, 9.0 * z, act).detail = about.into();
}
/// Each click gives them another bar, and a small one shows how much of it there is.
fn others(ui: &mut Ui, on: &On, r: Rect, top: Rect, name: &str) {
    let (st, c, z) = (ui.st, ui.c, on.z);
    let now = tour::others(&st.cfg.bar, &st.plugs);
    let (label, wide, next) = match now {
        Some(Choice::Same) => (tr("The same"), 44.0, Choice::Light),
        Some(Choice::Light) => (tr("Lighter"), 22.0, Choice::Nothing),
        Some(Choice::Nothing) => (tr("Nothing"), 0.0, Choice::Same),
        None => (tr("Its own"), 33.0, Choice::Same),
    };
    let s = top.center(62.0 * z, 38.0 * z);
    let ground = c.solid.alpha(1.0);
    ui.plate("screen", s, 6.0 * z, ground.mix(c.text, 0.16).alpha(1.0));
    ui.part("screen", s, |ui| {
        ui.p.stroke(s.inset(0.75 * z, 0.75 * z), 5.25 * z, 1.5 * z, ground.mix(c.text, 0.6).alpha(1.0));
    });
    ui.plate("bar", rect(s.cx() - wide * z / 2.0, s.bottom() - 10.0 * z, wide * z, 5.0 * z), 2.0 * z, if wide > 0.0 { c.chosen } else { c.chosen.alpha(0.0) });
    small(ui, on, r, label, name, Act::Tour(Go::Others(next)));
}
