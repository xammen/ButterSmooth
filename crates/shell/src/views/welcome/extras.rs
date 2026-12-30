// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The mail, with a code that comes out of its letter, and BetterTrumpet, with a volume for each app. Both can be played with, and
//! nothing gets louder by it.
use super::*;
use crate::trumpet;

/// The middle of each half, and how far from the top what is in them begins.
const ASIDE: f32 = 158.0;
const TOP: f32 = 66.0;

pub(super) fn draw(ui: &mut Ui, on: &On) {
    let t = ui.st.tour.unwrap_or_default();
    letter(ui, on, t.copied);
    ui.arriving(70, |ui| party(ui, on, t));
}
/// What it is, and the button under that.
fn about(ui: &mut Ui, on: &On, x: f32, says: &str, label: &str, glyph: Option<char>, act: Act) {
    let r = on.at(x - 145.0, 176.0, 290.0, 20.0);
    ui.part(("heading", says), r, |ui| on.middle(ui, says, r, (15.0, 600), ui.c.text));
    let w = on.wide(ui, label, glyph.is_some());
    let q = on.at(x, 204.0, 0.0, 0.0);
    on.button(ui, q.x - w / 2.0, q.y, label, glyph, act);
}
fn letter(ui: &mut Ui, on: &On, copied: bool) {
    let z = on.z;
    // It comes out from behind the envelope.
    let slip = on.at(-ASIDE - 42.0, if copied { TOP + 1.0 } else { TOP + 39.0 }, 84.0, 46.0);
    ui.plate("slip", slip, 4.0 * z, logo::PAPER);
    let (code, below) = (rect(slip.x, slip.y + 2.0 * z, slip.w, 22.0 * z), rect(slip.x, slip.y + 23.0 * z, slip.w, 14.0 * z));
    if copied {
        ui.part("code", code, |ui| ui.center("482 913", code, 15.0 * z, 650, logo::INK));
        ui.arriving(260, |ui| {
            ui.part("copied", below, |ui| {
                let says = tr("Copied");
                let size = on.fits(ui, says, below.w - 24.0 * z, 11.0, 600);
                let w = ui.p.measure(says, size, 600);
                let q = rect(below.cx() - (w + 16.0 * z) / 2.0, below.y, w + 18.0 * z, below.h);
                ui.p.icon(g::CHECK, rect(q.x, q.y, 12.0 * z, q.h), 10.5 * z, logo::DONE);
                ui.text(says, rect(q.x + 16.0 * z, q.y, w + 2.0, q.h), size, 600, logo::DONE);
            });
        });
    }
    let r = on.at(-ASIDE - 50.0, TOP + 36.0, 100.0, 66.0);
    ui.part("envelope", r, |ui| logo::envelope(ui.p, r));
    let s = ui.spot(on.at(-ASIDE - 50.0, TOP, 100.0, 102.0), tr("Your mail and your codes"), 0.0, Act::Tour(Go::Code));
    s.glow = None;
    // Whoever is here again has one already.
    let theirs = ui.st.tour.is_some_and(|t| t.again) && !ui.st.cfg.mail.accounts.is_empty();
    about(ui, on, -ASIDE, tr("Your mail and your codes"), if theirs { tr("Open your mails") } else { tr("Add a mailbox") }, None, Act::Tour(Go::Mailbox));
}
fn party(ui: &mut Ui, on: &On, t: Tour) {
    let st = ui.st;
    let name = smooth_core::trumpet::NAME;
    let r = on.at(ASIDE - 112.0, TOP + 10.0, 93.0, 93.0);
    ui.part("popper", r, |ui| logo::fired(ui.p, r, ui.c.solid));
    ui.spot(r, name, 0.0, Act::Tour(Go::Fire)).glow = None;
    if t.fired {
        let mut apps = st.tasks.iter().filter(|t| t.pinned).map(|t| t.id.clone());
        for (n, shift) in [0.0, 14.0, 5.0].into_iter().enumerate() {
            let (r, v) = (on.at(ASIDE - 4.0 + shift, TOP + 36.0 * n as f32, 132.0, 31.0), t.levels[n]);
            let app = apps.next();
            ui.arriving(55 * n as u16, |ui| fader(ui, on, n, r, v, app));
        }
    }
    if trumpet::installed(st).is_some() {
        let has = st.cfg.bar.row.has(Island::Trumpet);
        about(ui, on, ASIDE, name, if has { tr("Remove from the bar") } else { tr("Put it on the bar") }, None, Act::Tour(Go::Put(Island::Trumpet, !has)));
    } else {
        about(ui, on, ASIDE, name, tr("See the website"), Some(g::LINK), Act::Tour(Go::Site));
        let r = on.at(ASIDE - 145.0, 243.0, 290.0, 18.0);
        ui.part("apart", r, |ui| on.middle(ui, tr("An app of its own, free"), r, (12.0, 400), ui.c.dim));
    }
}
/// How loud one app is.
fn fader(ui: &mut Ui, on: &On, n: usize, r: Rect, v: f32, app: Option<String>) {
    let (c, z) = (ui.c, on.z);
    on.tile(ui, ("fader", n), r, 10.0);
    let mut q = r.inset(10.0 * z, 0.0);
    let side = (20.0 * z).round();
    let icon = q.cut_left(side);
    q.cut_left(9.0 * z);
    ui.part(("app", n), rect(r.x, r.y, icon.right() - r.x, r.h), |ui| {
        let at = rect(icon.x, (r.cy() - side / 2.0).round(), side, side);
        match app {
            Some(id) => ui.picture(&IconRef::App(id), at),
            None => ui.p.icon([g::MUSIC, g::GLOBE, g::GAMEPAD][n % 3], at, 14.0 * z, c.text),
        }
    });
    let bar = rect(q.x, (r.cy() - 2.5 * z).round(), q.w, (5.0 * z).round());
    ui.begin(("level", n), rect(q.x, r.y, q.w, r.h));
    ui.live();
    ui.p.fill(bar, bar.h / 2.0, c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(bar.h), bar.h), bar.h / 2.0, c.level);
    ui.end();
    let label = tr("Volume");
    let s = ui.spot(rect(q.x - 5.0 * z, r.y, q.w + 10.0 * z, r.h), label, 0.0, Act::Slide(Slide::Tour(n)));
    (s.role, s.glow, s.value, s.run) = (Role::Slider, None, v, Some(bar));
}
