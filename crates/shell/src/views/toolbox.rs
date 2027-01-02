// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The button of the toolbox, and the tools that stand beside it while it is open.
use super::bar::{lit_round, tile, Flow, AIR, EDGE};
use super::signs::{self, Sign};
use crate::state::*;
use crate::toolbox::Tool;
use crate::ui::{Ctx, Role};
use smooth_core::config::Island;
use smooth_core::zones::Zone;
use smooth_core::{rect, Rect};

/// One tool, and how far it is to the next.
const TOOL: f32 = 34.0;
const GAP: f32 = 2.0;
const SIGN: f32 = 17.0;
/// As the other widgets with one sign.
const BUTTON: f32 = 16.0 + 2.0 * AIR;
/// One tool comes after the other.
const FIRST: u16 = 60;
const NEXT: u16 = 32;

fn sign(t: Tool) -> &'static Sign {
    match t {
        Tool::Shot => &signs::AREA,
        Tool::Read => &signs::TEXT,
        Tool::Dictate => &signs::MIC,
    }
}

fn tools(st: &State, monitor: isize) -> f32 {
    if st.unfolds(monitor) {
        Tool::ALL.len() as f32 * (TOOL + GAP)
    } else {
        0.0
    }
}
/// How much wider it is than its button alone. It is even, so nothing lands between two pixels when half of it goes to each side.
pub fn more(st: &State, monitor: isize) -> f32 {
    tools(st, monitor)
}
/// At the right end of the screen there is no room behind it: there the tools come out before the button, and that stays as well.
pub fn before(st: &State, monitor: isize) -> bool {
    st.bar(monitor).zone(Island::Toolbox) == Zone::Right
}

pub(super) fn draw(f: &mut Flow, st: &State, ctx: Ctx) {
    let open = st.unfolds(ctx.monitor);
    let (c, h) = (f.c, f.h);
    let all = BUTTON + more(st, ctx.monitor);
    let (before, wide) = (before(st, ctx.monitor), BUTTON + tools(st, ctx.monitor));
    // Where the button and its tools begin.
    let from = if before { all - wide } else { 0.0 };
    if let Some(ui) = &mut f.ui {
        let round = lit_round(st);
        if open {
            ui.plate("ground", tile(from + EDGE, wide - 2.0 * EDGE, h), round, c.card);
        }
        let menu = || Act::Open(What::Menu(Menu::Bar(Some(Island::Toolbox))));
        let button = |ui: &mut crate::ui::Ui| {
            let r = rect(if before { all - BUTTON } else { 0.0 }, 0.0, BUTTON, h);
            ui.part("box", r, |ui| signs::BOX.draw(ui.p, r, SIGN + 1.0, c.text));
            let name = super::settings::island_name(Island::Toolbox);
            let s = ui.spot(r, name, round, Act::Toolbox);
            (s.ground, s.role, s.alt) = (Some(tile(r.x + EDGE, r.w - 2.0 * EDGE, h)), Role::Fold(open), menu());
            // Open it says for itself what it is.
            s.tip = (!open).then(|| name.into());
        };
        if !before {
            button(ui);
        }
        for (n, t) in Tool::ALL.iter().enumerate().filter(|_| open) {
            let x = from + if before { EDGE } else { BUTTON - EDGE + GAP } + n as f32 * (TOOL + GAP);
            let r: Rect = tile(x, TOOL, h);
            let late = FIRST + NEXT * if before { Tool::ALL.len() - 1 - n } else { n } as u16;
            ui.arriving(late, |ui| ui.part(("tool", t), r, |ui| sign(*t).draw(ui.p, r, SIGN, c.dim)));
            let s = ui.spot(rect(x, 0.0, TOOL, h), t.name(), round, Act::Use(*t));
            (s.ground, s.alt, s.tip) = (Some(r), menu(), Some(t.name().into()));
        }
        if before {
            button(ui);
        }
    }
    f.gap(all);
}
