// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The hungriest programs, each with a small cross that closes it.
use crate::state::*;
use crate::ui::*;
use smooth_core::closing::{Phase, Row, Rows, Step, Why};
use smooth_core::i18n::{colon, tr};
use smooth_core::{rect, Rect};

const ROW: f32 = 42.0;
/// The cross and the space it can be hit in.
const END: f32 = 30.0;
pub const HEIGHT: f32 = 34.0 + ROW * Rows::MOST as f32;

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    let s = if p < 9.95 { format!("{p:.1}") } else { format!("{p:.0}") };
    smooth_core::i18n::percent(if smooth_core::i18n::decimal_comma() { s.replace('.', ",") } else { s })
}
/// Why there is no cross.
pub fn reason(w: Why) -> &'static str {
    match w {
        Why::Windows => tr("Part of Windows, which needs it"),
        Why::Ours => tr("This is ButterSmooth itself"),
        Why::Shared => tr("Shows pages inside other programs: close those instead"),
        Why::Account => tr("Runs for Windows or for another user"),
        Why::Rights => tr("Has more rights than ButterSmooth, as an administrator does"),
        Why::Guarded => tr("Protects this PC, or is protected by Windows"),
        Why::Unknown => tr("Windows does not say enough about it to close it safely"),
    }
}
fn with(text: &'static str, name: &str) -> String {
    text.replace("{}", name)
}

pub fn draw(ui: &mut Ui, mut a: Rect, memory: bool) {
    ui.text(if memory { tr("Takes the most memory") } else { tr("Uses the processor the most") }, a.cut_top(28.0), 12.5, 600, ui.c.dim);
    a.cut_top(6.0);
    ui.out.body = Some((a, a.h));
}

pub fn rows(ui: &mut Ui, memory: bool) {
    let st = ui.st;
    let mut a = ui.p.area();
    // First what every row has, so that a cross keeps its number whatever the rows above it offer.
    let mut more = vec![];
    for row in &st.top.list {
        let r = a.cut_top(ROW);
        ui.begin((&row.program.exe, std::mem::discriminant(&row.phase)), r);
        // The numbers change all the time.
        ui.live();
        self::row(ui, r, row, memory, &mut more);
        ui.end();
    }
    for (r, label, glow, act) in more {
        ui.spot(r, &label, glow, act).tip = Some(label.clone());
    }
}

fn row(ui: &mut Ui, whole: Rect, row: &Row, memory: bool, more: &mut Vec<(Rect, String, f32, Act)>) {
    let (st, c) = (ui.st, ui.c);
    let (p, exe) = (&row.program, &row.program.exe);
    let name = st.app_name(exe);
    let act = |s: Step| Act::Program(s, exe.clone());
    let gone = matches!(row.phase, Phase::Gone(..));
    let mut r = whole;
    let icon = r.cut_left(26.0).center(24.0, 24.0);
    match st.icon(exe).filter(|_| gone) {
        Some(b) => ui.p.image_fit(&b, icon, 0.4),
        None => ui.picture(&IconRef::App(exe.clone()), icon),
    }
    r.cut_left(10.0);
    let end = r.cut_right(END).center(END, END);
    r.cut_right(4.0);
    let two = |ui: &Ui, r: Rect, below: &str| {
        ui.text(&name, rect(r.x, r.cy() - 17.0, r.w, 18.0), 13.0, 400, c.text);
        ui.text(below, rect(r.x, r.cy() + 1.0, r.w, 16.0), 11.0, 400, c.dim);
    };
    let one = |ui: &Ui, mut r: Rect, right: &str, strong: bool| {
        let w = ui.p.measure(right, 12.5, 600).max(62.0) + 4.0;
        ui.right(right, r.cut_right(w), 12.5, if strong { 600 } else { 400 }, if strong { c.text } else { c.dim });
        r.cut_right(6.0);
        ui.text(&name, r, 13.0, 400, if strong { c.text } else { c.dim });
    };
    let button = |ui: &Ui, r: &mut Rect, text: &str, color, fill| {
        let w = ui.p.measure(text, 12.5, 600) + 24.0;
        let b = r.cut_right(w).center(w, END);
        r.cut_right(8.0);
        ui.p.fill(b, 14.0, fill);
        ui.center(text, b, 12.5, 600, color);
        b
    };
    let usage = if memory { bytes(p.memory) } else { share(p.cpu) };
    // What the row says about itself when there is nothing to press at its end.
    let quiet = |ui: &mut Ui, says: String, tip: Option<String>| {
        let s = ui.spot(whole, &name, 10.0, Act::None);
        (s.off, s.glow, s.detail, s.tip) = (true, None, says, tip);
    };
    let cross = |ui: &mut Ui, label: String| {
        ui.p.icon(g::CLOSE, end, 11.0, c.dim);
        ui.spot(end, &label, soft(END), act(Step::Close)).tip = Some(label.clone());
    };
    match row.phase {
        Phase::Rest => {
            one(ui, r, &usage, true);
            match p.no {
                _ if row.closable() && !st.top.early => cross(ui, format!("{} {name}", tr("Close"))),
                Some(w) => quiet(ui, format!("{usage}, {}", reason(w)), Some(reason(w).into())),
                None => quiet(ui, usage, None),
            }
        }
        Phase::Asked(_) | Phase::Answered(_) | Phase::Ending(_) => {
            one(ui, r, tr("Closing…"), false);
            quiet(ui, tr("Closing…").into(), None);
        }
        Phase::Question => {
            let b = button(ui, &mut r, tr("Show"), c.text, c.track);
            two(ui, r, tr("Is waiting for your answer"));
            cross(ui, with(tr("Close {} without answering"), &name));
            more.push((b, format!("{} {name}", tr("Show")), 14.0, act(Step::Show)));
        }
        Phase::Offered(_) => {
            let text = tr("Force quit");
            let b = button(ui, &mut r, text, c.bad, c.bad.alpha(0.14));
            two(ui, r, if p.hosts { tr("Work and tasks in it will be lost") } else { tr("Unsaved work will be lost") });
            ui.p.icon(g::BACK, end, 12.0, c.dim);
            let back = with(tr("Leave {} open"), &name);
            ui.spot(end, &back, soft(END), act(Step::Leave)).tip = Some(back.clone());
            if row.window != 0 {
                more.push((r.inset(-6.0, 3.0), with(tr("{} is still open and may have a question: show it"), &name), 10.0, act(Step::Show)));
            }
            let lost = if p.hosts { tr("unsaved work and everything running in it will be lost") } else { tr("unsaved work will be lost") };
            more.push((b, format!("{text} {name}{}{lost}", colon()), 14.0, act(Step::Force)));
        }
        Phase::Refused(_) => {
            two(ui, r, tr("Windows did not allow it"));
            quiet(ui, tr("Windows did not allow it").into(), None);
        }
        Phase::Gone(_, freed) => {
            let says = match freed.filter(|_| memory) {
                Some(b) => tr("{} freed").replace("{}", &bytes(b)),
                None => tr("Closed").into(),
            };
            one(ui, r, &says, false);
            quiet(ui, says, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    use smooth_core::closing::Program;
    use windows::Win32::System::WinRT::*;

    /// The places of the list, with one row for each phase.
    fn spots(phases: &[Phase]) -> Vec<Spot> {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 });
        let program = |i| Program { exe: format!(r"C:\Apps\{i}.exe"), ids: vec![Default::default()], ..Default::default() };
        st.top.list = phases.iter().enumerate().map(|(i, p)| Row { program: program(i), phase: *p, window: 1, took: 0 }).collect();
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _ = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) };
        let _queue = unsafe { CreateDispatcherQueueController(options) }.unwrap();
        let mut out = vec![];
        let ctx = Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let draw = |p: &mut smooth_compose::Painter| {
            let mut ui = Ui::new(p, &st, ctx);
            rows(&mut ui, true);
            out = ui.out.spots;
        };
        Gfx::new().unwrap().offscreen(364, 252, 1.0, draw).unwrap();
        out
    }

    #[test]
    fn a_cross_keeps_its_number_and_force_is_never_where_it_was() {
        let rest = [Phase::Rest; 6];
        let all = [Phase::Asked(0), Phase::Offered(0), Phase::Question, Phase::Gone(0, Some(1)), Phase::Refused(0), Phase::Rest];
        let (before, after) = (spots(&rest), spots(&all));
        assert_eq!(before.len(), 6);
        for (i, cross) in before.iter().enumerate() {
            assert!(matches!(&cross.act, Act::Program(Step::Close, e) if e.ends_with(&format!("{i}.exe"))));
            assert!(cross.r.w >= 28.0 && cross.r.h >= 28.0 && cross.tip.is_some());
            assert!(after[i].r.y >= i as f32 * ROW && after[i].r.bottom() <= (i + 1) as f32 * ROW, "the place at the end of row {i}");
        }
        for s in &after {
            let c = before[(s.r.cy() / ROW) as usize].r.center_point();
            assert!(!s.label.is_empty());
            match &s.act {
                Act::Program(Step::Force, _) => assert!(!s.r.contains(c.0, c.1) && s.label.contains("will be lost")),
                Act::None => assert!(s.off),
                _ => {}
            }
        }
        assert_eq!(after.iter().filter(|s| matches!(s.act, Act::Program(Step::Force, _))).count(), 1);
    }
}
