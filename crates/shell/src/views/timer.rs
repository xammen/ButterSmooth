// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The timer: what is left of the one that runs, and what comes after it, or how long another one could be. It opens from the
//! panel of the clock, and from its place beside the clock, where it can be seen for as long as it runs.
use crate::state::*;
use crate::ui::*;
use smooth_core::date::{countdown, minutes};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const W: f32 = 324.0;
/// With the lengths to choose from beside what they are for, which is a long word in some languages.
const CHOICE: f32 = 356.0;
const SIDE: f32 = 22.0;
const TOP: f32 = 16.0;
/// The time that is left, the buttons, and what comes next.
const RUNS: f32 = 60.0;
const KEYS: f32 = 34.0;
const NEXT: f32 = 26.0;
const BEGIN: f32 = 36.0;
/// So many minutes a session can have at one click, besides the usual length.
const LENGTHS: [i64; 4] = [15, 25, 45, 60];

/// The lengths to choose from. The usual one is always among them.
fn lengths(usual: i64) -> Vec<i64> {
    let mut v = LENGTHS.to_vec();
    if !v.contains(&usual) {
        // It takes the place of the one that is most like it.
        let i = (0..v.len()).min_by_key(|i| (v[*i] - usual).abs()).unwrap_or(0);
        v[i] = usual;
        v.sort();
    }
    v
}
/// What waits after the session: the next event of today, or else the first thing to do. And when that is.
fn next(st: &State) -> Option<(String, String)> {
    let today = st.today();
    let event = || st.agenda(today).into_iter().find(|e| e.1 - e.0 < 86400 && minutes(e.0) != 0 && e.0 > st.now).map(|e| (e.2, st.clock(minutes(e.0))));
    let to_do = || st.todo_on(today).into_iter().map(|i| &st.todos[i]).find(|t| !t.done).map(|t| (t.text.clone(), String::new()));
    event().or_else(|| st.cfg.home.todo.then(to_do).flatten())
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let h = match &st.timer {
        Some(_) => 4.0 + RUNS + 14.0 + KEYS + if next(st).is_some() { 8.0 + NEXT } else { 4.0 },
        None => BEGIN,
    };
    let w = if st.timer.is_some() { W } else { CHOICE };
    (w.min(ctx.w - 24.0), h + TOP * 2.0)
}
pub fn draw(ui: &mut Ui) {
    let a = ui.p.area().inset(SIDE, TOP);
    if ui.st.timer.is_some() {
        session(ui, a);
    } else {
        begin(ui, a);
    }
}
/// How long a session shall be: a click begins it.
fn begin(ui: &mut Ui, mut r: Rect) {
    let (c, usual) = (ui.c, ui.st.cfg.home.focus_minutes);
    let all = lengths(usual);
    let unit = ui.p.measure(tr("min"), 12.0, 400).ceil();
    let end = r.cut_right(unit);
    r.cut_right(4.0);
    let keys = r.cut_right(all.len() as f32 * 38.0);
    ui.part("begin", r, |ui| {
        let mut r = r;
        ui.p.icon(g::FOCUS, r.cut_left(18.0), 15.0, c.dim);
        r.cut_left(8.0);
        ui.text(tr("Focus"), r, 13.0, 600, c.text);
    });
    for (min, at) in all.iter().zip(keys.columns(all.len(), 0.0)) {
        let at = at.center(34.0, 28.0);
        let own = *min == usual;
        ui.part(("length", min), at, |ui| ui.center(&min.to_string(), at, 13.0, if own { 600 } else { 400 }, if own { c.accent } else { c.text }));
        ui.spot(at, &format!("{} {min} {}", tr("Focus"), tr("min")), soft(28.0), Act::FocusFor(*min));
    }
    ui.part("unit", end, |ui| ui.text(tr("min"), end, 12.0, 400, c.dim));
}
/// The timer that runs: the time that is left, what to do about it, and what comes next.
fn session(ui: &mut Ui, mut r: Rect) {
    const SIZE: f32 = 34.0;
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.timer else { return };
    let still = t.paused.is_some();
    r.cut_top(4.0);
    let mut row = r.cut_top(RUNS);
    let ring = row.cut_left(RUNS);
    row.cut_left(16.0);
    let time = rect(row.x, row.y - 1.0, ui.p.measure(&countdown(t.total), SIZE, 600).ceil() + 4.0, 40.0);
    Hand { ring: (ring.cx(), ring.cy(), 27.5, 5.0), sign: 20.0, time: Some((time, SIZE)) }.show(ui);
    let name = if t.focus { tr("Focus") } else { tr("Timer") };
    let on = if still { tr("Paused").into() } else { tr("until {}").replace("{}", &st.clock(minutes(t.till))) };
    let words = rect(row.x, row.y + 40.0, row.w, 18.0);
    ui.part(("what", still, t.till), words, |ui| ui.text(&format!("{name} · {on}"), words, 12.5, 400, c.dim));
    r.cut_top(14.0);
    let (glyph, label) = if still { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
    let more = format!("+5 {}", tr("min"));
    let keys = r.cut_top(KEYS).columns(3, 8.0);
    ui.button(keys[0], Some(glyph), label, Kind::Normal, Act::TimerPause);
    ui.button(keys[1], None, &more, Kind::Normal, Act::TimerMore(300));
    ui.button(keys[2], Some(g::STOP), tr("Stop"), Kind::Normal, Act::TimerStop);
    if let Some((what, when)) = next(st) {
        r.cut_top(8.0);
        let row = r.cut_top(NEXT);
        ui.part("next", row, |ui| {
            let mut r = row;
            let w = ui.p.measure(tr("Up next"), 12.5, 400).ceil() + 10.0;
            ui.text(tr("Up next"), r.cut_left(w), 12.5, 400, c.dim);
            let w = ui.p.measure(&when, 12.5, 400).ceil() + 1.0;
            ui.right(&when, r.cut_right(w), 12.5, 400, c.dim);
            r.cut_right(8.0);
            ui.text(&what, r, 12.5, 600, c.text);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_usual_length_is_always_on_offer() {
        assert_eq!(lengths(25), LENGTHS);
        assert_eq!(lengths(90), [15, 25, 45, 90]);
        assert_eq!(lengths(5), [5, 25, 45, 60]);
        assert_eq!(lengths(30), [15, 30, 45, 60]);
    }
    #[test]
    fn what_comes_next_is_the_next_event_and_then_what_is_to_do() {
        let ctx = Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h: 1000.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, "timer").unwrap();
        assert!(!next(&st).unwrap().1.is_empty(), "an event has a time");
        (st.events, st.own) = (vec![], vec![]);
        let first = st.todo_on(st.today()).into_iter().map(|i| &st.todos[i]).find(|t| !t.done).unwrap().text.clone();
        assert_eq!(next(&st), Some((first, String::new())));
        let with = size(&st, ctx).1;
        st.todos.clear();
        assert_eq!(next(&st), None);
        assert!(size(&st, ctx).1 < with);
        // It is over: another one can be begun.
        st.timer = None;
        assert_eq!(size(&st, ctx).1, BEGIN + TOP * 2.0);
    }
}
