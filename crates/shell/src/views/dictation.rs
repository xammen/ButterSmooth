// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar while it dictates. The words and the wave are not painted here: `dictation::line` has them, and the compositor moves them.
use super::bar::{lit_round, tile};
use super::guise::{go, BUTTON, SIGN};
use super::signs;
use crate::dictation::{line, Face, Speak, Voice};
use crate::state::*;
use crate::ui::{Role, Ui};
use smooth_compose::painter::Shared;
use smooth_compose::voice;
use smooth_core::i18n::{percent, tr};
use smooth_core::{rect, Rect};

const SIDE: f32 = 16.0;
const GAP: f32 = 12.0;
/// After the button that ends it.
const END: f32 = 6.0;
/// What is told of the text when it could not go anywhere.
const SOME: f32 = 340.0;
const METER: f32 = 120.0;
const PART: f32 = 40.0;

/// Where the words begin, and the wave.
pub const WORDS: f32 = SIDE + voice::SIZE.0 + GAP - 14.0;
pub const WAVE: f32 = SIDE;

fn sentence(v: &Voice, f: Face) -> String {
    match f {
        Face::Offer => tr("Dictation works on this PC and sends nothing. It has to be downloaded first: {} MB.").replace("{}", &v.mb.to_string()),
        Face::Fetch => tr("Downloading dictation").into(),
        Face::Ready => tr("Dictation is ready.").into(),
        Face::Talk => String::new(),
        Face::Kept | Face::Say => v.why.clone(),
    }
}
/// The button at the end.
fn button(v: &Voice, f: Face) -> Option<(&'static str, Speak)> {
    let s = match f {
        Face::Offer => Speak::Fetch,
        Face::Fetch => Speak::Hide,
        Face::Ready => Speak::Begin,
        Face::Talk => Speak::Write,
        Face::Kept | Face::Say => v.then?,
    };
    let name = match s {
        Speak::Fetch if f == Face::Say => tr("Try again"),
        Speak::Fetch | Speak::Anew => tr("Download it"),
        Speak::Hide => tr("Hide"),
        Speak::Begin => tr("Dictate"),
        Speak::Write => tr("Write"),
        Speak::Copy => tr("Copy"),
        Speak::Allow => tr("Open the Windows settings"),
        Speak::Cancel | Speak::Delete => return None,
    };
    Some((name, s))
}
fn quoted(v: &Voice) -> String {
    tr("“{}”").replace("{}", v.text.trim())
}
fn long(sh: &Shared, s: &str, weight: u16) -> f32 {
    sh.measure(s, 13.0, weight, None).0.ceil() + 1.0
}
/// What stands before the cross.
fn body(v: &Voice, sh: &Shared, f: Face) -> f32 {
    match f {
        Face::Talk => WORDS + line::ROOM.0,
        Face::Fetch => SIDE + long(sh, &sentence(v, f), 400) + GAP + METER + PART,
        Face::Kept => SIDE + long(sh, &v.why, 600) + 7.0 + long(sh, &quoted(v), 400).min(SOME),
        _ => SIDE + long(sh, &sentence(v, f), 400),
    }
}
pub fn wide(st: &State, sh: &Shared, f: Face) -> f32 {
    let v = &st.voice;
    body(v, sh, f) + GAP + BUTTON + button(v, f).map_or(END, |b| GAP + go(sh, b.0) + END)
}

/// About what the compositor makes of it, in one picture that does not move.
fn portrait(ui: &mut Ui, v: &Voice, h: f32) {
    let c = ui.c;
    let warm = if c.dark { c.primary } else { c.accent };
    for i in (0..17).filter(|_| !v.over) {
        let e = ((i as f32 + 0.5) / 17.0 * std::f32::consts::PI).sin();
        let tall = 2.0 + if v.live { 17.0 * e * (0.35 + 0.65 * (i as f32 * 2.1).sin().abs()) } else { 0.0 };
        ui.p.fill(rect(WAVE + i as f32 * 4.2, (h - tall) / 2.0, 2.0, tall), 1.0, warm.alpha(warm.a * (0.45 + 0.55 * e)));
    }
    let sure: String = v.text.chars().take(v.sure).collect();
    let maybe: String = v.text.chars().skip(v.sure).collect();
    let r = rect(WORDS + 16.0, 0.0, line::ROOM.0 - 16.0, h);
    let w = ui.p.measure(&sure, line::SIZE, 400);
    ui.text(&sure, r, line::SIZE, 400, c.text);
    ui.text(&maybe, rect(r.x + w, r.y, r.w - w, r.h), line::SIZE, 400, c.text.alpha(c.text.a * 0.62));
}
pub fn draw(ui: &mut Ui, f: Face) {
    let (st, c, h, round) = (ui.st, ui.c, ui.p.area().h, lit_round(ui.st));
    let v = &st.voice;
    let end = body(v, ui.p.shared(), f);
    let words = rect(SIDE, 0.0, end - SIDE, h);
    match f {
        Face::Talk => {
            let r = rect(WAVE, 0.0, voice::SIZE.0, h);
            if v.over {
                // The microphone is closed, and there is no wave that could say otherwise.
                ui.part("closed", r, |ui| signs::MIC_OFF.draw(ui.p, r, SIGN + 1.0, c.dim));
            }
            if v.portrait {
                portrait(ui, v, h);
            }
            let is = if v.over { tr("The microphone is off") } else { tr("Listening") };
            let s = ui.spot(rect(WAVE, 0.0, end - WAVE, h), is, 0.0, Act::None);
            (s.role, s.glow, s.detail) = (Role::Text, None, v.text.clone());
            s.tip = v.over.then(|| is.into());
        }
        Face::Fetch => {
            let mut r = words;
            let part = v.part.unwrap_or(0.0);
            let much = r.cut_right(PART);
            let line = r.cut_right(METER).center(METER, 4.0);
            ui.part("what", r, |ui| ui.text(&sentence(v, f), r, 13.0, 400, c.text));
            ui.meter("part", line, part, c.primary, c.track, None);
            ui.part("much", much, |ui| ui.right(&percent((part * 100.0) as u32), much, 13.0, 400, c.dim));
        }
        Face::Kept => {
            let mut r = words;
            let why = r.cut_left(long(ui.p.shared(), &v.why, 600));
            ui.text(&v.why, why, 13.0, 600, c.text);
            r.cut_left(6.0);
            ui.text(&quoted(v), r, 13.0, 400, c.dim);
        }
        _ => ui.text(&sentence(v, f), words, 13.0, 400, c.text),
    }
    // Whoever cannot see the bar hears what it says.
    if f != Face::Talk {
        let text = if f == Face::Kept { format!("{} {}", v.why, quoted(v)) } else { sentence(v, f) };
        let s = ui.spot(words, &text, 0.0, Act::None);
        (s.role, s.glow) = (Role::Text, None);
    }
    let x = end + GAP;
    let r: Rect = tile(x, BUTTON, h);
    ui.part("cross", r, |ui| signs::CLOSE.draw(ui.p, r, SIGN, c.dim));
    let name = match f {
        Face::Fetch => tr("Stop"),
        Face::Talk | Face::Kept => tr("Cancel"),
        _ => tr("Close"),
    };
    let s = ui.spot(rect(x, 0.0, BUTTON, h), name, round, Act::Speak(Speak::Cancel));
    (s.ground, s.tip) = (Some(r), Some(name.into()));
    if let Some((name, act)) = button(v, f) {
        let x = x + BUTTON + GAP;
        let r = tile(x, go(ui.p.shared(), name), h);
        let busy = v.writes;
        ui.part("go", r, |ui| {
            ui.p.fill(r, round, if busy { c.primary.alpha(c.primary.a * 0.55) } else { c.primary });
            ui.center(name, r, 13.0, 600, c.on_primary);
        });
        let s = ui.spot(rect(x, 0.0, r.w + END, h), name, round, Act::Speak(act));
        (s.ground, s.off) = (Some(r), busy);
    }
}
