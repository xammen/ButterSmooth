// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How loud an app is, while the wheel turns over it: in the place of the music, or above the app if there is no music on this
//! bar. The bar never gets wider for it, or the app would run away from under the pointer.
use crate::level::Plan;
use crate::state::{State, What};
use crate::ui::{Ctx, Ui};
use smooth_core::config::Island;
use smooth_core::mixer::Loud;
use smooth_core::{rect, Rect};

/// On a glass of its own.
pub const SIZE: (f32, f32) = (224.0, 42.0);
/// With less than that the line would hardly be one.
const LEAST: f32 = 148.0;
/// Longer than that it says no more. In a wide widget it stands in the middle.
const MOST: f32 = 340.0;
const ICON: f32 = 24.0;
const THICK: f32 = 6.0;
/// "100" in the letters of the number.
const NUMBER: f32 = 27.0;

/// Is that wide enough to say it in the place of what is there?
pub fn fits(w: f32) -> bool {
    w >= LEAST
}
fn plan(l: &crate::state::Level, w: f32, h: f32) -> Plan {
    let r = rect(((w - w.min(MOST)) / 2.0).round(), 0.0, w.min(MOST), h);
    // As far from the round end as from above and below.
    let edge = ((h - ICON) / 2.0).round();
    let pic = rect(edge, edge, ICON, ICON);
    let number = rect(r.w - edge - 5.0 - NUMBER, 0.0, NUMBER, h);
    let line = rect(pic.right() + 12.0, ((h - THICK) / 2.0).round(), number.x - 9.0 - pic.right() - 12.0, THICK);
    // The two together stand in the middle.
    let note = l.note.as_ref().map(|n| (n.clone(), rect(line.x, line.y - 13.0, line.w, 15.0)));
    let line = if note.is_some() { line.offset(0.0, 6.0) } else { line };
    Plan { r, app: Some((l.app.clone(), pic)), note, line, number, loud: l.loud, alone: true }
}
/// In the place of the music on this screen, which is so large.
pub fn over(st: &State, ctx: Ctx, w: f32, h: f32) -> Option<Plan> {
    let l = st.level.as_ref().filter(|l| l.over && l.monitor == ctx.monitor && fits(w))?;
    Some(plan(l, w, h))
}
/// What a glass of its own shows.
pub fn on_glass(st: &State) -> Option<Plan> {
    let l = st.level.as_ref()?;
    Some(plan(l, SIZE.0, SIZE.1))
}
/// The one of this page, whichever it is.
pub fn of(st: &State, ctx: Ctx, w: &What, (wide, high): (f32, f32)) -> Option<Plan> {
    match w {
        What::Island(Island::Music) => over(st, ctx, wide, high),
        What::Level => on_glass(st),
        _ => None,
    }
}

/// Beside the sign of the sound: how loud all of it is.
const SHORT: f32 = 60.0;
pub const BESIDE: f32 = SHORT + 9.0 + NUMBER;
/// How loud all of it is.
pub fn sound(st: &State) -> Loud {
    Loud { volume: st.sound.volume, muted: st.sound.muted }
}
pub fn beside(ui: &mut Ui, r: Rect) {
    let line = rect(0.0, ((r.h - THICK) / 2.0).round(), SHORT, THICK);
    ui.out.level = Some(Plan { r, app: None, note: None, line, number: rect(r.w - NUMBER, 0.0, NUMBER, r.h), loud: Some(sound(ui.st)), alone: false });
}
