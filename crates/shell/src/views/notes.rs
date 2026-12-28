//! The notifications that wait. They open from the bell beside the clock, which is there for as long as there are any.
use crate::logo::Still;
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::rect;

const W: f32 = 372.0;
const SIDE: f32 = 22.0;
const TOP: f32 = 16.0;
const HEAD: f32 = 32.0;
const UNDER: f32 = 6.0;
const NOTE: f32 = 52.0;
/// More of them are scrolled.
const MOST: f32 = 8.5;
const REST: f32 = 150.0;
const ROW: f32 = 40.0;
/// How far the light of a row reaches past its words.
const REACH: f32 = 8.0;

/// A new version of the program has a row of its own, over the others.
fn news(st: &State) -> f32 {
    if st.update.newer().is_some() {
        ROW
    } else {
        0.0
    }
}
fn end(st: &State) -> f32 {
    if st.notes_denied {
        ROW
    } else {
        0.0
    }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let list = if st.notes.is_empty() { REST } else { (st.notes.len() as f32).min(MOST) * NOTE };
    (W.min(ctx.w - 24.0), (TOP + HEAD + UNDER + news(st) + list + end(st) + TOP - 4.0).min(ctx.h - 24.0))
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(SIDE, 0.0);
    a.cut_top(TOP);
    a.cut_bottom(TOP - 4.0);
    let mut head = a.cut_top(HEAD);
    a.cut_top(UNDER);
    if !st.notes.is_empty() {
        super::home::link(ui, head.right(), head.y, head.h, tr("Clear everything"), Act::NotesClear);
        head.cut_right(ui.p.measure(tr("Clear everything"), 12.0, 400).ceil() + 14.0);
    }
    ui.title(tr("Notifications"), head);
    if let Some(r) = st.update.newer() {
        let mut q = a.cut_top(ROW);
        let text = tr("Update to {}").replace("{}", &r.version.to_string());
        ui.spot(rect(q.x - REACH, q.y + 2.0, q.w + REACH * 2.0, q.h - 4.0), &text, 12.0, Act::Open(What::Update));
        ui.part("update", q, |ui| {
            ui.p.icon(g::DOWNLOAD, q.cut_left(30.0), 14.0, c.accent);
            q.cut_left(12.0);
            ui.text(&text, q, 13.0, 600, c.text);
        });
    }
    if st.notes_denied {
        // Why nothing comes, and what to do about it.
        let mut r = a.cut_bottom(ROW);
        let what = tr("Open the Windows settings");
        super::home::link(ui, r.right(), r.y, r.h, what, Act::Url("ms-settings:privacy-notifications".into()));
        r.cut_right(ui.p.measure(what, 12.0, 400).ceil() + 14.0);
        ui.part("denied", r, |ui| ui.para(tr("Windows is not sharing notifications"), r.center(r.w, 34.0), 12.0, c.dim));
    }
    let list = rect(a.x - REACH, a.y, a.w + REACH * 2.0, a.h);
    if st.notes.is_empty() {
        ui.rest(list, Still::Whole, tr("All quiet"), tr("You have no notifications"));
    } else {
        ui.out.body = Some((list, st.notes.len() as f32 * NOTE));
    }
}
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(REACH, 0.0);
    for n in st.notes.iter() {
        let mut r = a.cut_top(NOTE);
        ui.begin(("note", n.id), r);
        ui.spot(rect(r.x - REACH, r.y + 1.0, r.w + REACH * 2.0, r.h - 2.0), &format!("{}: {}. {}", n.app, n.title, n.body), 14.0, Act::NoteOpen(n.id));
        ui.sender(n, r.cut_left(30.0).center(30.0, 30.0));
        r.cut_left(12.0);
        super::home::cross(ui, r.right(), r.y + 33.0, tr("Dismiss"), Act::NoteDismiss(n.id));
        let (above, below) = (rect(r.x, r.y + 6.0, r.w, 18.0), rect(r.x, r.y + 24.0, r.w - 24.0, 17.0));
        // It gets older all the time.
        let age = super::home::ago(st, n.at);
        let w = ui.p.measure(&age, 11.5, 400).ceil();
        ui.begin("age", rect(above.right() - 56.0, above.y, 56.0, above.h));
        ui.live();
        ui.right(&age, above, 11.5, 400, c.faint);
        ui.end();
        ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(above.x, above.y, above.w - w - 8.0, above.h), 13.0, 600, c.text);
        let body = if n.body.is_empty() { n.app.clone() } else { n.body.replace('\n', " ") };
        ui.text(&body, below, 12.5, 400, c.dim);
        ui.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_is_as_tall_as_what_waits_and_then_it_scrolls() {
        let ctx = |h| Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true };
        let mut st = crate::render::demo(true, None, None);
        let one = st.notes[0].clone();
        let tall = |st: &mut State, n: usize| {
            st.notes = vec![one.clone(); n];
            size(st, ctx(1000.0)).1
        };
        assert_eq!(tall(&mut st, 3) - tall(&mut st, 2), NOTE);
        assert_eq!(tall(&mut st, 40), tall(&mut st, 90));
        assert!(tall(&mut st, 0) > 150.0, "something is there to be seen");
        st.notes = vec![one.clone(); 40];
        assert_eq!(size(&st, ctx(300.0)).1, 276.0);
    }
}
