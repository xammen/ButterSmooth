// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar as the tools of a screenshot: what to take, how to touch it up, and what became of it.
use super::guise::Item;
use super::signs::{self, Sign};
use crate::shoot::{Aim, Pen, Said, Shooting, INKS};
use crate::state::*;
use crate::ui::Ui;
use smooth_compose::painter::Shared;
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::sketch::SIZES;

fn plain(sign: &'static Sign, name: &str, act: Shooting) -> Item {
    Item::Sign { sign, name: name.into(), on: None, off: false, act: Act::Shoot(act) }
}
pub fn pick(st: &State) -> Vec<Item> {
    let aim = |sign, name: &str, a| Item::Sign { sign, name: name.into(), on: Some(st.shoot.aim == a), off: false, act: Act::Shoot(Shooting::Aim(a)) };
    vec![
        aim(&signs::AREA, tr("Area or window"), Aim::Area),
        aim(&signs::SCREEN, tr("The whole screen"), Aim::Screen),
        aim(&signs::TEXT, tr("Text"), Aim::Text),
        aim(&signs::DROP, tr("Colour"), Aim::Color),
        Item::Line,
        plain(&signs::CLOSE, tr("Cancel"), Shooting::Cancel),
    ]
}
pub fn edit(st: &State) -> Vec<Item> {
    let pen = |sign, name: &str, p| Item::Sign { sign, name: name.into(), on: Some(st.shoot.pen == p), off: false, act: Act::Shoot(Shooting::Pen(p)) };
    let mut v = vec![
        pen(&signs::TAKE, tr("Select"), Pen::Take),
        Item::Line,
        pen(&signs::PEN, tr("Pen"), Pen::Free),
        pen(&signs::MARKER, tr("Highlighter"), Pen::Marker),
        pen(&signs::ARROW, tr("Arrow"), Pen::Arrow),
        pen(&signs::SQUARE, tr("Rectangle"), Pen::Box),
        pen(&signs::RING, tr("Circle"), Pen::Ring),
        pen(&signs::TEXT, tr("Text"), Pen::Text),
        Item::Line,
        pen(&signs::BLUR, tr("Blur"), Pen::Blur),
        pen(&signs::CROP, tr("Trim"), Pen::Crop),
        Item::Line,
    ];
    let off = !st.shoot.paints;
    let names = [tr("Red"), tr("Yellow"), tr("Blue"), tr("White")];
    v.extend((0..INKS.len()).map(|n| Item::Ink { n, name: names[n].into(), on: st.shoot.ink == n, off }));
    v.push(Item::Line);
    let names = [tr("Thin line"), tr("Medium line"), tr("Thick line")];
    v.extend((0..SIZES).map(|n| Item::Size { n, name: names[n].into(), on: st.shoot.size == n, off }));
    let when = |there: bool, sign, name: &str, act| Item::Sign { sign, name: name.into(), on: None, off: !there, act: Act::Shoot(act) };
    v.extend([
        Item::Line,
        when(st.shoot.undo, &signs::UNDO, tr("Undo the last one"), Shooting::Undo),
        when(st.shoot.redo, &signs::REDO, tr("Do it once more"), Shooting::Redo),
        when(st.shoot.held, &signs::BIN, tr("Delete this drawing"), Shooting::Delete),
        Item::Line,
        plain(&signs::READ, tr("Copy the text"), Shooting::Copy),
        plain(&signs::CLOSE, tr("Cancel"), Shooting::Cancel),
        Item::Go { name: tr("Keep it").into(), act: Act::Shoot(Shooting::Keep) },
    ]);
    v
}

/// The longest it may be, or a whole paragraph would be in the bar.
const MOST: f32 = 330.0;
const SIDE: f32 = 14.0;
const SWATCH: f32 = 18.0;

/// What it says: what matters, and the rest of it.
pub fn words(s: &Said) -> (String, String) {
    match s {
        Said::Text(t) => (tr("Text copied").into(), tr("“{}”").replace("{}", &t.split_whitespace().collect::<Vec<_>>().join(" "))),
        Said::NoText => (tr("No text here").into(), tr("Try it on a sentence.").into()),
        Said::Color(c) => (c.clone(), tr("Colour copied").into()),
        Said::Trouble(a, b) => (a.to_string(), b.to_string()),
    }
}
pub fn said_wide(st: &State, sh: &Shared) -> f32 {
    let Some(s) = &st.shoot.said else { return 60.0 };
    let (a, b) = words(s);
    let swatch = if matches!(s, Said::Color(_)) { SWATCH + 8.0 } else { 0.0 };
    let more = if b.is_empty() { 0.0 } else { 7.0 + sh.measure(&b, 13.0, 400, None).0.ceil().min(MOST) };
    swatch + sh.measure(&a, 13.0, 600, None).0.ceil() + more + 2.0 * SIDE + 1.0
}
pub fn said(ui: &mut Ui) {
    let Some(s) = ui.st.shoot.said.clone() else { return };
    let (a, b) = words(&s);
    let (mut r, c) = (ui.p.area().inset(SIDE, 0.0), ui.c);
    if let Some(col) = Some(&s).and_then(|s| if let Said::Color(x) = s { Color::parse(x) } else { None }) {
        let q = r.cut_left(SWATCH).center(SWATCH, SWATCH);
        ui.p.fill(q, 6.0, col);
        ui.p.stroke(q, 6.0, 1.0, c.line);
        r.cut_left(8.0);
    }
    let w = ui.p.measure(&a, 13.0, 600).ceil() + 1.0;
    ui.text(&a, r.cut_left(w), 13.0, 600, c.text);
    r.cut_left(6.0);
    ui.text(&b, rect(r.x, r.y, r.w, r.h), 13.0, 400, c.dim);
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Nobody can do what they cannot read to its end.
    #[test]
    #[ignore = "changes the language of all of this program"]
    fn what_did_not_work_is_said_in_full() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let all = [
            "Windows did not give one.",
            "Its program does not allow it.",
            "Another one covers it. Bring it to the front.",
            "Another program is keeping the clipboard to itself.",
            "Check the folder in the settings.",
            "Open the picture and keep it once more.",
            "Another program is using it. Try again in a moment.",
            "Windows had saved it. Empty the bin to be rid of it.",
            "It floats where it was, with what you drew.",
            "Its file has changed since, so it was left alone.",
            "Add text recognition to your language in its settings.",
        ];
        let mut long = vec![];
        for l in smooth_core::i18n::offered() {
            smooth_core::i18n::set_language(l.code);
            long.extend(all.iter().map(|t| (tr(t), sh.measure(tr(t), 13.0, 400, None).0)).filter(|x| x.1 > MOST));
        }
        assert!(long.is_empty(), "{long:#?}");
    }
}
