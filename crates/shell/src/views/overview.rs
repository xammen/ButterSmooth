// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Alt+Tab in the middle of the screen: the windows as pictures, the last used ones the largest, and one title at the foot that is always in
//! the same place. The live pictures are the window manager's and lie on top of this; what is painted here can be seen until one is there,
//! and where there is none. What changes with the choice is not on this page: see `overlay/switch.rs`.
use super::switcher;
use crate::layout::MARGIN;
use crate::state::*;
use crate::surface::px;
use crate::ui::*;
use smooth_compose::painter::Painter;
use smooth_compose::thumbs::Piece;
use smooth_core::i18n::tr;
use smooth_core::overview::{self, Plan, ROUND};
use smooth_core::{outer, rect, Rect};

/// The corners of the panel fit around those of the pictures.
pub const PANEL: f32 = outer(ROUND, overview::PAD);
/// How bright the pictures are that are not chosen, and those of windows that are minimised.
const REST: f32 = 0.8;
const AWAY: f32 = 0.4;
/// The mark around the chosen one, and how far its outer edge is from that.
pub const RING: f32 = 3.0;
const OFF: f32 = 5.0;

pub fn plan(st: &State, ctx: Ctx) -> Plan {
    let of = |h: &isize| st.shapes.iter().find(|s| s.0 == *h).map(|s| s.1).or_else(|| switcher::window(st, *h).map(|w| w.0.size)).unwrap_or_default();
    overview::plan(&st.switch.iter().map(of).collect::<Vec<_>>(), (ctx.w, ctx.h))
}
/// In the middle of what the bar leaves. `bar`: how much it takes.
pub fn place(size: (f32, f32), ctx: Ctx, bar: f32, top: bool) -> Rect {
    let y = ((ctx.h - bar - size.1) / 2.0).max(MARGIN) + if top { bar } else { 0.0 };
    rect(((ctx.w - size.0) / 2.0).round(), y.round(), size.0, size.1)
}
/// Around the chosen picture as it lies on the pixels, or one side would be closer to it than the other.
pub fn mark(p: &Plan, i: usize, at: Rect, k: f32) -> Option<(Rect, f32)> {
    let off = (OFF * k).round();
    p.pictures.get(i).map(|r| (px(r.offset(at.x, at.y), k).inset(-off, -off), outer(ROUND * k, off)))
}
/// The sign of its program where nothing else is to be seen.
fn middle(r: Rect) -> Rect {
    let side = (r.h * 0.5).min(r.w * 0.7).min(48.0).round();
    r.center(side, side)
}
fn corner(r: Rect) -> Rect {
    let side = (r.h * 0.2).clamp(14.0, 26.0).min(r.w * 0.5).round();
    let off = if side > 18.0 { 6.0 } else { 4.0 };
    rect(r.x + off, r.bottom() - off - side, side, side)
}
/// What the window manager is to show, in pixels. `at`: where the panel is.
pub fn pieces(st: &State, p: &Plan, at: Rect, k: f32) -> Vec<Piece> {
    let one = |(h, r): (&isize, &Rect)| {
        let minimized = switcher::window(st, *h).is_some_and(|w| w.0.minimized);
        let r = r.offset(at.x, at.y);
        let sign = st.owner.get(h).and_then(|o| st.icon(o)).map(|b| (b, px(if minimized { middle(r) } else { corner(r) }, k)));
        Piece { source: *h, at: px(r, k), radius: ROUND * k, rest: if minimized { AWAY } else { REST }, minimized, badge: sign }
    };
    st.switch.iter().zip(&p.pictures).map(one).collect()
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    if st.switch.is_empty() {
        let none = if st.switch_here() { tr("No windows on this screen") } else { tr("No windows") };
        return ui.center(none, ui.p.area(), 13.5, 400, c.dim);
    }
    for (i, (h, r)) in st.switch.iter().zip(plan(st, ui.ctx).pictures).enumerate() {
        // A little smaller, or it would look out from under the live picture.
        ui.p.fill(r.inset(1.0, 1.0), ROUND, c.card);
        ui.picture(&IconRef::App(st.owner.get(h).cloned().unwrap_or_default()), middle(r));
        let s = ui.spot(r, &switcher::spoken(st, ui.ctx.monitor, *h), ROUND, Act::Window(*h));
        (s.role, s.glow) = (Role::Radio(i == st.selected), None);
    }
}
/// The title of the chosen one, and what else there is to know about it.
pub fn line(p: &mut Painter, st: &State, ctx: Ctx) {
    let ui = Ui::new(p, st, ctx);
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    let Some(h) = st.switch.get(st.selected).copied() else { return };
    ui.picture(&IconRef::App(st.owner.get(&h).cloned().unwrap_or_default()), rect(a.x, a.y, 20.0, a.h).center(20.0, 20.0));
    let mut words = rect(a.x + 30.0, a.y, a.w - 30.0, a.h);
    let title = switcher::title(st, h);
    if let Some(s) = switcher::state(st, ui.ctx.monitor, h) {
        let w = ui.p.measure(&s, 13.0, 400).ceil() + 1.0;
        // Right after the title, which gives way to it.
        let at = (ui.p.measure(&title, 14.0, 600).ceil() + 1.0).min(words.w - w - 12.0);
        ui.text(&s, rect(words.x + at + 12.0, a.y, w, a.h), 13.0, 400, c.dim);
        words.w = at;
    }
    ui.text(&title, words, 14.0, 600, c.text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_platform::wins::Win;

    fn state_with(n: usize) -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        for i in 0..n as isize {
            let size = [(1920.0, 1040.0), (900.0, 1000.0), (400.0, 640.0), (0.0, 0.0), (2560.0, 700.0)][i as usize % 5];
            let (title, minimized) = (format!("Chapter {i}"), i % 4 == 2);
            st.wins.push(Win { hwnd: i + 1, title, aumid: String::new(), exe: String::new(), pid: 1, minimized, monitor: 1, size });
            st.switch.push(i + 1);
        }
        st
    }
    #[test]
    fn it_fits_any_screen_and_lies_on_its_pixels() {
        // Wide, small, upright and very wide, each as large as Windows makes things there.
        for (w, h, k) in [(1920.0, 1080.0, 1.0), (1366.0, 768.0, 1.25), (1080.0, 1920.0, 1.25), (3840.0, 2160.0, 1.5), (3440.0, 1440.0, 1.0)] {
            let ctx = Ctx { docked: false, apps: 0, monitor: 1, w: w / k, h: h / k, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true };
            for (n, top) in [(1, false), (2, true), (8, false), (30, true), (80, false)] {
                let st = state_with(n);
                let (p, bar) = (plan(&st, ctx), 60.0);
                let r = place(p.size, ctx, bar, top);
                let (from, to) = if top { (bar, ctx.h) } else { (0.0, ctx.h - bar) };
                assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= from && r.bottom() <= to, "{n} on {w} x {h}: {r:?}");
                let all = px(r, k);
                let whole = |r: Rect| [r.x, r.y, r.w, r.h].iter().all(|v| v.fract() == 0.0);
                let inside = |r: Rect| r.x >= all.x && r.y >= all.y && r.right() <= all.right() && r.bottom() <= all.bottom();
                let pieces = pieces(&st, &p, r, k);
                assert_eq!(pieces.len(), n);
                for (i, piece) in pieces.iter().enumerate() {
                    let ring = mark(&p, i, r, k).unwrap().0;
                    assert!(whole(piece.at) && whole(ring) && inside(ring), "{n} on {w} x {h}: {ring:?} in {all:?}");
                    let gaps = [piece.at.x - ring.x, piece.at.y - ring.y, ring.right() - piece.at.right(), ring.bottom() - piece.at.bottom()];
                    assert!(gaps.iter().all(|g| *g == gaps[0]), "as far away on every side");
                    assert!(
                        pieces.iter().enumerate().all(|(j, o)| i == j || ring.right() <= o.at.x || ring.x >= o.at.right() || ring.bottom() <= o.at.y || ring.y >= o.at.bottom()),
                        "it touches no other"
                    );
                }
            }
        }
    }
}
