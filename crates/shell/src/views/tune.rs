// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The volume of the music in its panel: one quiet line above the foot, as in the mixer. It is only there if it does something,
//! and says what else gets louder with it.
use super::bar::glyph_of;
use crate::dial::{Dial, Form, Number, FINE};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const ROW: f32 = 34.0;
const SIGN: f32 = 30.0;
/// "100".
const NUMBER: f32 = 34.0;
/// The name of a browser or of a speaker has no more than that.
const NOTE: f32 = 132.0;

/// Between it and what stands below.
const AIR: f32 = 10.0;

/// How much higher a panel is with it.
pub fn high(st: &State) -> f32 {
    if st.tuned().is_some() {
        ROW + AIR
    } else {
        0.0
    }
}
/// The same where nothing stands below it.
pub fn last(st: &State) -> f32 {
    (high(st) - AIR).max(0.0)
}
/// `r`: as wide as what is above it, and `high`.
pub fn row(ui: &mut Ui, r: Rect) {
    let Some(t) = ui.st.tuned() else { return };
    let c = ui.c;
    let mut a = rect(r.x, r.y + (ROW - SIGN) / 2.0, r.w, SIGN);
    // The sign itself begins where the words do.
    let sign = a.cut_left(SIGN).offset(-7.0, 0.0);
    let number = a.cut_right(NUMBER);
    if let Some(n) = &t.note {
        let w = (ui.p.measure(n, 12.0, 400).ceil() + 1.0).min(NOTE).min(a.w * 0.45);
        let q = a.cut_left(w);
        ui.part(("goes along", n), q, |ui| ui.p.text_fading(n, q, Ui::style(12.0, 400, c.dim, Align::Left), 16.0));
        a.cut_left(12.0);
    }
    let d = Dial {
        sign: Some((glyph_of(t.loud), sign, 15.0)),
        number: Some(Number { r: number, size: 12.5, weight: 500, align: Align::Right }),
        quiet: t.loud.muted,
        // A face in the colour of its cover has its own.
        pal: Some(c),
        ..Dial::new(Slide::Music, Form::Fine, a, t.loud.volume)
    };
    let s = ui.dial(d, tr("Volume of the music"));
    (s.r, s.run, s.detail) = (rect(r.x, a.y, r.w, a.h), Some(a.inset(FINE.1 / 2.0, 0.0)), t.note.unwrap_or_default());
    let what = if t.loud.muted { tr("Unmute") } else { tr("Mute") };
    let s = ui.spot(sign, what, soft(SIGN), Act::MuteMusic);
    (s.role, s.tip) = (Role::Toggle(t.loud.muted), Some(what.into()));
}

#[cfg(test)]
mod tests {
    use super::super::{quick::steady, sleeve::tests::page};
    use super::*;

    /// The line is on every form of the panel if it does something, and on none if not. Only a value is not painted.
    #[test]
    fn the_line_is_there_if_it_does_something() {
        crate::reel::on_stage();
        let of = |s: &Spot| matches!(s.act, Act::Slide(Slide::Music) | Act::MuteMusic);
        for (view, players) in [
            ("player", &["own", "browser", "phone", "gone"][..]),
            ("web-queue", &["tab"]),
            ("web-offer-cover", &["browser"]),
            ("web-offer-plain", &["browser"]),
            ("spotify-queue", &["phone", "own", "gone"]),
            ("face-cover", &["own", "browser", "tab", "phone", "gone"]),
            ("face-colour", &["own", "browser", "tab", "phone", "gone"]),
            ("face-wave", &["own", "browser", "tab", "phone", "gone"]),
            ("lyrics-home", &["own", "browser"]),
        ] {
            for who in players {
                for h in [1080.0, 620.0] {
                    let name = format!("tune-{who}-{view}");
                    let (st, size, out, _) = page(&name, h);
                    let its: Vec<_> = out.spots.iter().filter(|s| of(s)).collect();
                    assert_eq!(its.len(), if *who == "gone" { 0 } else { 2 }, "{name}");
                    for s in &its {
                        assert!(!s.label.is_empty() && s.r.x >= 0.0 && s.r.right() <= size.0 && s.r.bottom() <= size.1, "{name}: {:?} in {size:?}", s.r);
                    }
                    if let Some(line) = its.iter().find(|s| s.role == Role::Slider) {
                        let run = line.run.unwrap();
                        assert!(run.w > 100.0, "{name}: {run:?}");
                        let over = |s: &&Spot| !of(s) && s.r.y < line.r.bottom() - 0.5 && line.r.y < s.r.bottom() - 0.5 && s.r.x < line.r.right() && line.r.x < s.r.right();
                        assert_eq!(out.spots.iter().filter(over).map(|s| (&s.label, s.r)).collect::<Vec<_>>(), [], "{name}: {:?}", line.r);
                        let near = |s: &&Spot| !of(s) && s.r.y >= line.r.bottom() - 0.5 && s.r.y < line.r.bottom() + AIR;
                        assert_eq!(out.spots.iter().filter(near).map(|s| (&s.label, s.r)).collect::<Vec<_>>(), [], "{name}: too near to {:?}", line.r);
                    }
                    let mut other = st;
                    let was = steady(&other, &What::Player);
                    assert!(was.is_some() && out.steady == was);
                    let mut says = |volume, muted| {
                        crate::tune::sample(&mut other, who, smooth_core::mixer::Loud { volume, muted }).unwrap();
                        steady(&other, &What::Player) != was
                    };
                    assert!(!says(0.9, false), "{name}: a value is painted");
                    assert_eq!(says(0.42, true), *who != "gone", "{name}");
                }
            }
        }
    }
}
