// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The screens in the settings of the bar, drawn where they stand, each with its own bar. One of them is chosen, and what is
//! below is about that one.
use super::settings::List;
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use std::rc::Rc;

/// As high as they get together, and the gap between two of them.
const HIGH: f32 = 176.0;
const GAP: f32 = 6.0;
const ROUND: f32 = 9.0;
/// By itself, in the notes of a version.
pub const SIZE: (f32, f32) = (860.0, 292.0);
/// Around the one that is chosen.
const RING: f32 = 2.0;

/// What a screen is called: the main one, or by where it stands beside that. Two on the same side are counted.
pub fn name(st: &State, monitor: isize) -> String {
    let all = &st.displays;
    let Some(main) = all.iter().find(|m| m.id == st.main).or(all.first()) else { return tr("Main screen").into() };
    let called = |m: &smooth_platform::util::Monitor| {
        let (dx, dy) = ((2 * m.x + m.w - 2 * main.x - main.w) as f32, (2 * m.y + m.h - 2 * main.y - main.h) as f32);
        // Only one of them stands upright: nobody has to look twice for that.
        let upright = |m: &smooth_platform::util::Monitor| m.h > m.w;
        match m {
            m if m.id == main.id => tr("Main screen"),
            m if upright(m) && all.iter().filter(|o| upright(o)).count() == 1 => tr("Upright screen"),
            _ if dx.abs() >= dy.abs() && dx < 0.0 => tr("Left screen"),
            _ if dx.abs() >= dy.abs() => tr("Right screen"),
            _ if dy < 0.0 => tr("Upper screen"),
            _ => tr("Lower screen"),
        }
    };
    let Some(me) = all.iter().find(|m| m.id == monitor) else { return tr("Main screen").into() };
    let mut alike: Vec<_> = all.iter().filter(|m| called(m) == called(me)).collect();
    alike.sort_by_key(|m| (m.x, m.y));
    match alike.iter().position(|m| m.id == me.id).filter(|_| alike.len() > 1) {
        Some(n) => format!("{} {}", called(me), n + 1),
        None => called(me).into(),
    }
}

pub(super) fn screens(l: &mut List) {
    drawing(l);
    l.gap(12.0);
    let (st, plugs) = (l.ui.st, &l.ui.st.plugs);
    let bar = &st.cfg.bar;
    let m = st.on_desk();
    let (other, on, name) = (st.other_screen(m), bar.on(plugs, m), name(st, m));
    // Each of these is one change to the whole.
    let does = |f: fn(&mut smooth_core::config::Bar, &[smooth_core::screens::Plug], isize)| {
        let plugs = plugs.clone();
        Act::Set(Rc::new(move |c| f(&mut c.bar, &plugs, m)))
    };
    if other {
        let act = if on { does(|b, p, m| b.switch(p, m, false)) } else { does(|b, p, m| b.switch(p, m, true)) };
        l.switch(&name, if on { "" } else { tr("No bar on this screen") }, on, act);
        if !on {
            return;
        }
        let follows = bar.follows(plugs, m);
        l.choose(tr("Widgets"), "", &[(tr("Like the main screen").into(), follows, does(|b, p, m| b.follow(p, m))), (tr("Its own").into(), !follows, does(|b, p, m| b.part_from(p, m)))]);
    } else {
        let n = plugs.iter().filter(|p| bar.follows(plugs, p.monitor)).count();
        l.says(&name, if n > 0 { tr("What you change here also changes on the screens that are like it") } else { tr("It always has a bar") });
    }
    // Those that show something else.
    let differs = |p: &&smooth_core::screens::Plug| p.monitor != m && st.row_on(p.monitor) != st.row_on(m);
    let to: Vec<_> = plugs.iter().filter(differs).map(|p| p.monitor).collect();
    let copy = |to: isize| {
        let plugs = plugs.clone();
        Act::Set(Rc::new(move |c| c.bar.copy(&plugs, m, to)))
    };
    if let [to] = to[..] {
        l.button(tr("Copy this bar to"), "", &self::name(st, to), copy(to));
    } else if !to.is_empty() {
        l.choose(tr("Copy this bar to"), "", &to.iter().map(|t| (self::name(st, *t), false, copy(*t))).collect::<Vec<_>>());
    }
    if !other && plugs.iter().any(|p| !p.main && !bar.light(plugs, p.monitor)) {
        l.button(tr("Lighten the other screens"), tr("They keep your apps and the clock"), tr("Lighten"), does(|b, p, _| b.lighten(p)));
    }
}

fn drawing(l: &mut List) {
    let r = l.a.cut_top(HIGH);
    if !l.dry {
        draw(l.ui, r, For::Choosing);
    }
}
/// Only the screens, and nobody can choose one.
pub fn alone(ui: &mut Ui) {
    let r = ui.p.area().inset(14.0, 14.0);
    draw(ui, r, For::Looking);
}
/// A click on one that is not the main one gives it another bar.
pub fn to_turn(ui: &mut Ui, r: Rect) {
    draw(ui, r, For::Turning);
}
/// What the drawing is there for.
#[derive(Clone, Copy, PartialEq)]
enum For {
    Looking,
    Choosing,
    Turning,
}
fn draw(ui: &mut Ui, r: Rect, what: For) {
    let st = ui.st;
    let all = &st.displays;
    let (x, y) = all.iter().fold((i32::MAX, i32::MAX), |a, m| (a.0.min(m.x), a.1.min(m.y)));
    let (w, h) = all.iter().fold((1, 1), |a, m| (a.0.max(m.x + m.w - x), a.1.max(m.y + m.h - y)));
    let k = ((r.w - 2.0 * GAP) / w as f32).min((r.h - 2.0 * GAP) / h as f32);
    let from = (r.cx() - w as f32 * k / 2.0, r.cy() - h as f32 * k / 2.0);
    let place = |m: &smooth_platform::util::Monitor| rect(from.0 + (m.x - x) as f32 * k, from.1 + (m.y - y) as f32 * k, m.w as f32 * k, m.h as f32 * k).inset(GAP / 2.0, GAP / 2.0);
    let (c, chosen) = (ui.c, if what == For::Turning { st.main } else { st.on_desk() });
    if let Some(m) = all.iter().find(|m| m.id == chosen).filter(|_| what != For::Looking) {
        ui.light("chosen screen", r, place(m).inset(-RING, -RING), ROUND + RING, c.chosen);
    }
    for m in all {
        let (q, on) = (place(m), st.cfg.bar.on(&st.plugs, m.id));
        let name = name(st, m.id);
        // One without a bar is only the screen, without what is on it.
        ui.part(("screen", m.id, on), q, |ui| {
            ui.p.fill(q, ROUND, c.solid.alpha(1.0));
            match &st.wallpaper {
                Some(b) => ui.p.image(b, q, ROUND, if on { 1.0 } else { 0.3 }),
                None => ui.p.fill_gradient(q, ROUND, &[(0.0, c.track), (1.0, c.card)], false),
            }
        });
        if on {
            ui.out.heavy.push(q);
            ui.within(("bar of", m.id), |ui| super::small::on_screen(ui, m, q));
        }
        if what == For::Looking || what == For::Turning && m.id == st.main {
            continue;
        }
        let s = ui.spot(q, &name, ROUND, if what == For::Turning { Act::Tour(Go::Turn(m.id)) } else { Act::Desk(m.id) });
        s.role = if what == For::Turning { Role::Button } else { Role::Radio(m.id == chosen) };
        s.tip = Some(name);
        s.detail = match (on, st.cfg.bar.follows(&st.plugs, m.id)) {
            (false, _) => tr("No bar on this screen").into(),
            (_, true) => tr("Like the main screen").into(),
            _ => String::new(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn they_are_called_by_where_they_stand() {
        let mut st = crate::render::demo(true, None, None);
        let one = |id, x, y, w, h| smooth_platform::util::Monitor { id, name: String::new(), x, y, w, h, scale: 1.0, primary: id == 1 };
        let names = |st: &State| st.displays.iter().map(|m| name(st, m.id)).collect::<Vec<_>>();
        st.displays = vec![one(1, 0, 0, 2560, 1440), one(2, -2560, -419, 2560, 1440), one(3, 2560, -729, 1440, 2560)];
        assert_eq!(names(&st), ["Main screen", "Left screen", "Upright screen"]);
        st.displays = vec![one(1, 0, 0, 1920, 1080), one(2, 3840, 0, 1920, 1080), one(3, 1920, 0, 1920, 1080), one(4, 100, -1080, 1920, 1080), one(5, 0, 1080, 1920, 1080)];
        assert_eq!(names(&st), ["Main screen", "Right screen 2", "Right screen 1", "Upper screen", "Lower screen"]);
        assert_eq!(name(&st, 77), "Main screen");
    }
}
