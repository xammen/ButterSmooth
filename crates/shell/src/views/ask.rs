// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the package from the Microsoft Store asks before anything of Windows changes: a card over the taskbar as it is. What an answer does is
//! `asking.rs`.
use crate::logo;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::asking::{Place, Question, Stay};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PAD: f32 = 20.0;
const HEAD: f32 = 26.0;
const GAP: f32 = 16.0;
const FOOT: f32 = 36.0;
/// A small screen for each answer, at least so wide.
const SCREEN: (f32, f32) = (218.0, 122.0);
/// On a small screen they are lower, down to this, so that all of the card has room over the taskbar.
const LOWEST: f32 = 76.0;
/// Between the card and the upper end of the screen.
const ROOM: f32 = 8.0;
const BETWEEN: f32 = 14.0;
const ROW: f32 = 58.0;
/// One of the keys, and what it opens then.
const KEY: f32 = 50.0;
const SAYS: f32 = 13.0;
const SUB: f32 = 12.5;

pub fn title(st: &State) -> &'static str {
    match st.asked.map(|a| a.question) {
        Some(Question::Which) => tr("ButterSmooth is already running"),
        _ => tr("May ButterSmooth take the place of your taskbar?"),
    }
}
/// What it means, in a sentence or two.
fn says(a: Asked) -> &'static str {
    match a.question {
        Question::May => tr("It also shows the volume then. You can change all of this in the settings at any time."),
        Question::Which if a.brings => tr("That is the version you downloaded yourself. If you use this one from the Microsoft Store, the other one closes, and your settings come along."),
        Question::Which => tr("That is the version you downloaded yourself. If you use this one from the Microsoft Store, the other one closes."),
    }
}
const PLACES: [Place; 2] = [Place::Instead, Place::Beside];
fn sub(p: Place) -> &'static str {
    match p {
        Place::Instead => tr("The taskbar comes back as soon as you quit"),
        Place::Beside => tr("Your taskbar stays, and the bar is at the top"),
    }
}
fn tall(sh: &Shared, t: &str, size: f32, w: f32) -> f32 {
    sh.measure(t, size, 400, Some(w)).1.ceil()
}
/// How wide all of it is: the question stands on one line.
fn wide(st: &State, sh: &Shared) -> f32 {
    (2.0 * SCREEN.0 + BETWEEN).max(sh.measure(title(st), 19.0, 600, None).0.ceil() + 2.0)
}
fn subs(sh: &Shared, w: f32) -> f32 {
    PLACES.iter().map(|p| tall(sh, sub(*p), SUB, w)).fold(0.0, f32::max)
}
/// All of it but the screens.
fn rest(st: &State, sh: &Shared, a: Asked) -> f32 {
    let w = wide(st, sh);
    let head = PAD + HEAD + 6.0 + tall(sh, says(a), SAYS, w) + GAP;
    let more = match a.question {
        Question::May => 2.0 * KEY + GAP + 10.0 + subs(sh, (w - BETWEEN) / 2.0) + 10.0 + FOOT + GAP + if a.offers { ROW + GAP } else { 0.0 },
        Question::Which => 0.0,
    };
    head + more + FOOT + PAD - 4.0
}
/// How high a screen is drawn: above the taskbar all of the card has to have room.
fn high(st: &State, sh: &Shared, ctx: Ctx, a: Asked) -> f32 {
    (ctx.h - crate::asking::OVER - ROOM - rest(st, sh, a)).clamp(LOWEST, SCREEN.1).floor()
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let w = wide(st, sh);
    let Some(a) = st.asked else { return (w, HEAD) };
    let screens = if a.question == Question::May { high(st, sh, ctx, a) } else { 0.0 };
    ((w + 2.0 * PAD).min(ctx.w - 24.0), rest(st, sh, a) + screens)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(ask) = st.asked else { return };
    let mut a = ui.p.area().inset(PAD, PAD);
    ui.text(title(st), a.cut_top(HEAD), 19.0, 600, c.text);
    a.cut_top(6.0);
    let half = (a.w - BETWEEN) / 2.0;
    let h = tall(ui.p.shared(), says(ask), SAYS, a.w);
    ui.para(says(ask), a.cut_top(h), SAYS, c.dim);
    a.cut_top(GAP);
    let w = |ui: &Ui, t: &str| (ui.p.measure(t, 13.0, 600) + 32.0).ceil();
    if ask.question == Question::Which {
        let mut r = a.cut_top(FOOT);
        let (this, that) = (tr("Use this one"), tr("Keep the other one"));
        ui.button(r.cut_right(w(ui, this).max(118.0)), None, this, Kind::Primary, Act::Answer(Answer::This));
        r.cut_right(4.0);
        ui.button(r.cut_right(w(ui, that)), None, that, Kind::Quiet, Act::Answer(Answer::Leave));
        return;
    }
    let mut both = a.cut_top(2.0 * KEY);
    ui.card(both);
    ui.plate("between keys", rect(both.x + 16.0, both.y + KEY, both.w - 32.0, 1.0), 0.0, c.line);
    let Stay { win, tab } = ask.stay;
    let rows = [(tr("Windows key"), tr("Opens Start and search"), win, Stay { win: !win, tab }), ("Alt+Tab", tr("Shows your windows as pictures"), tab, Stay { win, tab: !tab })];
    for (t, s, stays, to) in rows {
        let r = both.cut_top(KEY);
        let q = r.inset(16.0, 0.0);
        ui.text(t, rect(q.x, r.cy() - 19.0, q.w - 60.0, 20.0), 13.5, 600, c.text);
        ui.text(s, rect(q.x, r.cy() + 1.0, q.w - 60.0, 18.0), SUB, 400, c.dim);
        ui.toggle(r, 16.0, CARD, !stays, t, Act::Answer(Answer::Keys(to)));
    }
    a.cut_top(GAP);
    let high = high(st, ui.p.shared(), ui.ctx, ask);
    let mut both = a.cut_top(high + 10.0 + subs(ui.p.shared(), half) + 10.0 + FOOT);
    for p in PLACES {
        let mut r = both.cut_left(half);
        both.cut_left(BETWEEN);
        screen(ui, r.cut_top(high), p);
        let mut b = r;
        let foot = b.cut_bottom(FOOT);
        ui.para(sub(p), rect(b.x, b.y + 10.0, b.w, b.h - 20.0), SUB, c.dim);
        let (label, kind) = match p {
            Place::Instead => (tr("Yes, take its place"), Kind::Primary),
            Place::Beside => (tr("No, stay beside it"), Kind::Normal),
        };
        ui.button(foot, None, label, kind, Act::Answer(Answer::There(p))).detail = sub(p).into();
    }
    a.cut_top(GAP);
    if ask.offers {
        let r = a.cut_top(ROW);
        ui.card(r);
        let q = r.inset(16.0, 0.0);
        let (t, s) = (tr("Bring your settings along"), tr("From the ButterSmooth you downloaded yourself"));
        ui.text(t, rect(q.x, r.cy() - 19.0, q.w - 60.0, 20.0), 13.5, 600, c.text);
        ui.text(s, rect(q.x, r.cy() + 1.0, q.w - 60.0, 18.0), SUB, 400, c.dim);
        ui.toggle(r, 16.0, CARD, ask.brings, t, Act::Answer(Answer::Bring));
        a.cut_top(GAP);
    }
    let not = tr("Not now");
    let mut r = a.cut_top(FOOT);
    ui.button(r.cut_right(w(ui, not)), None, not, Kind::Quiet, Act::Answer(Answer::Leave)).detail = tr("ButterSmooth closes, and nothing changes").into();
}

/// What the screen looks like after that answer.
fn screen(ui: &mut Ui, r: Rect, place: Place) {
    let (st, c) = (ui.st, ui.c);
    match &st.wallpaper {
        Some(b) => ui.p.image(b, r, CARD, 1.0),
        None => ui.p.fill_gradient(r, CARD, &[(0.0, st.accent.mix(c.solid, 0.35)), (1.0, st.accent.mix(c.solid, 0.8))], false),
    }
    ui.p.stroke(r, CARD, 1.0, c.line);
    let bend = std::mem::replace(&mut ui.p.bend, 0.0);
    let wide = 132.0;
    let bar = |y: f32| rect((r.cx() - wide / 2.0).round(), y, wide, 22.0);
    let ours = match place {
        Place::Instead => bar(r.bottom() - 6.0 - 22.0),
        Place::Beside => bar(r.y + 6.0),
    };
    if place == Place::Beside {
        // That of Windows: from one side to the other, with its four panes.
        let t = rect(r.x + 1.0, r.bottom() - 17.0, r.w - 2.0, 16.0);
        ui.p.within(r.inset(1.0, 1.0), CARD - 1.0);
        ui.p.fill(t, 0.0, c.solid.alpha(0.86));
        ui.p.out();
        let x = r.cx() - 26.0;
        for (dx, dy) in [(0.0, 0.0), (4.5, 0.0), (0.0, 4.5), (4.5, 4.5)] {
            ui.p.fill(rect(x + dx, t.cy() - 4.25 + dy, 4.0, 4.0), 0.6, c.text.alpha(0.7));
        }
        for n in 0..3 {
            ui.p.fill(rect(x + 16.0 + n as f32 * 13.0, t.cy() - 4.0, 8.0, 8.0), 2.0, c.text.alpha(0.28));
        }
    }
    ui.p.fill(ours, 8.0, c.solid.alpha(1.0));
    ui.p.stroke(ours, 8.0, 1.0, c.rim);
    let mut q = ours.inset(6.0, 0.0);
    logo::icon(ui.p, q.cut_left(14.0).center(14.0, 14.0));
    for _ in 0..4 {
        q.cut_left(6.0);
        ui.p.fill(q.cut_left(10.0).center(10.0, 10.0), 3.0, c.text.alpha(0.3));
    }
    ui.p.fill(q.cut_right(24.0).center(24.0, 4.0), 2.0, c.text.alpha(0.45));
    ui.p.bend = bend;
}

#[cfg(test)]
mod tests {
    use super::*;
    /// On a small screen all of it has room between the upper end and the taskbar, whatever it says.
    #[test]
    fn the_card_fits_over_the_taskbar() {
        if !crate::bench::aside(module_path!(), "the_card_fits_over_the_taskbar") {
            return;
        }
        crate::reel::on_stage();
        let gfx = smooth_compose::Gfx::new().unwrap();
        for lang in ["en", "fr", "de", "es", "it", "pl", "pt", "ru", "zh-cn"] {
            smooth_core::i18n::set_language(lang);
            for (w, h) in [(1093.0, 614.0), (1280.0, 720.0), (1366.0, 768.0), (1920.0, 1080.0)] {
                let ctx = Ctx { docked: false, apps: 0, monitor: 1, w, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
                for offers in [false, true] {
                    let mut st = crate::render::demo(true, None, None);
                    st.asked = Some(Asked { question: Question::May, offers, brings: offers, stay: Default::default() });
                    let s = size(&st, &gfx.shared, ctx);
                    println!("{lang} {w}x{h} {offers}: {s:?}");
                    assert!(s.1 <= h - crate::asking::OVER && s.0 < w, "{lang} {w}x{h} {offers}: {s:?}");
                }
            }
        }
    }
}
