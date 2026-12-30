// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A report about something that went wrong, on the last page of the settings. What it does is in `shell/report.rs`.
use super::mail::Button;
use super::settings::{List, ROW_PAD};
use crate::report::{Done, Report, Reporting};

use crate::state::*;
use crate::ui::*;
use smooth_compose::rich::Voice;
use smooth_compose::Align;
use smooth_core::i18n::tr;
use smooth_core::rect;

/// How the words in the fields are written, and how the technical part is.
const SIZE: f32 = 13.5;
pub fn voice(size: f32) -> Voice {
    Voice { size, weight: 400, line: 20.0, align: Align::Left, mono: false }
}
const SMALL: Voice = Voice { size: 12.0, weight: 400, line: 18.0, align: Align::Left, mono: true };
/// A field has room for so many lines, and grows up to so many while somebody writes.
const MOST: usize = 9;

pub(super) fn draw(l: &mut List) {
    let Some(r) = l.ui.st.report.clone() else { return };
    let c = l.ui.c;
    let mut head = l.a.cut_top(36.0);
    if !l.dry {
        let w = l.ui.p.measure(tr("Back"), 13.0, 600) + 40.0;
        l.ui.button(head.cut_left(w).center(w, 32.0), Some(g::LEFT), tr("Back"), Kind::Quiet, Act::Report(Reporting::Leave));
        head.cut_left(8.0);
        l.ui.part("who", head, |ui| ui.text(r.title(), head, 14.0, 600, c.text));
    }
    l.gap(6.0);
    if r.answer.is_some() {
        return answer(l, &r);
    }
    let text = r.letter(l.ui.st);
    // Whoever writes knows from the beginning who is going to read it.
    let promise = tr("Nothing is sent until you confirm on the GitHub page. You need a GitHub account, and anyone can read the reports.");
    l.hint(g::SHIELD, c.dim, promise);
    l.gap(10.0);
    l.block("words", (ROW_PAD, 16.0), c.card, |l| {
        if r.crash.is_some() {
            l.hint(g::INFO, c.warn, tr("ButterSmooth closed by itself. What was on your screen helps the most, even one line."));
            l.gap(14.0);
        }
        field(l, tr("What happened?"), tr("The bar went away when I plugged in my screen"), Field::BugWhat, 2);
        l.gap(16.0);
        field(l, tr("What were you doing? You can leave this empty"), tr("Nothing special, a video was playing"), Field::BugDoing, 1);
    });
    l.gap(12.0);
    details(l, &r);
    l.gap(12.0);
    // Before the button, so that it is read before the click.
    if text.cut {
        let s = if r.done == Some(Done::Opened) {
            tr("The report was too long for a link, so it is on your clipboard. Paste it on the page with Ctrl+V.")
        } else {
            tr("This is too long for a link. It will be copied, and you paste it on the page with Ctrl+V.")
        };
        l.hint(g::STASH, c.accent, s);
        l.gap(12.0);
    }
    let mut all: Vec<Button> = vec![
        (Some(g::LINK), tr("Open on GitHub"), Kind::Primary, Act::Report(Reporting::Open)),
        if r.done == Some(Done::Copied) { (Some(g::CHECK), tr("Copied"), Kind::Quiet, Act::Report(Reporting::Copy)) } else { (Some(g::COPY), tr("Copy"), Kind::Quiet, Act::Report(Reporting::Copy)) },
    ];
    if r.crash.is_some() {
        all.push((Some(g::SEARCH), tr("Has it been reported?"), Kind::Quiet, Act::Report(Reporting::Known)));
    }
    l.buttons(promise, all);
    l.gap(12.0);
    if r.done == Some(Done::Opened) {
        l.hint(g::CHECK, c.good, tr("The page is open in your browser. Read it once more and send it there."));
        l.gap(8.0);
    }
}

/// About something an assistant has said. That can be private, so the way that leads to us alone comes first.
fn answer(l: &mut List, r: &Report) {
    let c = l.ui.c;
    let promise = tr("Nothing is sent until you send it yourself. An e-mail comes only to us, a report on GitHub can be read by anyone.");
    l.hint(g::SHIELD, c.dim, promise);
    l.gap(10.0);
    l.block("words", (ROW_PAD, 16.0), c.card, |l| {
        field(l, tr("What is wrong with it?"), tr("It is dangerous, hurtful or simply false"), Field::BugWhat, 2);
    });
    l.gap(12.0);
    let by = r.answer.as_deref().unwrap_or_default();
    l.switch(tr("Add the answer"), &tr("By {}. Leave it out if something in it is private").replace("{}", by), r.with, Act::Report(Reporting::Details));
    along(l, r, voice(12.5));
    l.gap(12.0);
    // The clipboard is only needed for what does not fit, and the mail is the longer one of the two.
    let said = if r.with { r.details.as_str() } else { "" };
    if smooth_core::report::mailed(l.ui.st.draft(Field::BugWhat), by, said).cut {
        l.hint(g::STASH, c.accent, tr("This is too long for a link. It will be copied, and you paste it there with Ctrl+V."));
        l.gap(12.0);
    }
    let copy = if r.done == Some(Done::Copied) { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    let all: Vec<Button> = vec![
        (Some(g::MAIL), tr("Write an e-mail"), Kind::Primary, Act::Report(Reporting::Mail)),
        (Some(g::LINK), tr("Open on GitHub"), Kind::Quiet, Act::Report(Reporting::Open)),
        (Some(copy.0), copy.1, Kind::Quiet, Act::Report(Reporting::Copy)),
    ];
    l.buttons(promise, all);
    l.gap(12.0);
    let done = match r.done {
        Some(Done::Written) => tr("The e-mail is open. If nothing came up, copy the report and send it to {}."),
        Some(Done::Opened) => tr("The page is open in your browser. Read it once more and send it there."),
        _ => return,
    };
    l.hint(g::CHECK, c.good, &done.replace("{}", smooth_core::report::CONTACT));
    l.gap(8.0);
}

/// The technical part: all of it, as it goes along, and whether it does.
fn details(l: &mut List, r: &Report) {
    l.switch(tr("Add the technical details"), tr("They help to find the bug. Your name, files and messages are not in them"), r.with, Act::Report(Reporting::Details));
    along(l, r, SMALL);
}
fn along(l: &mut List, r: &Report, v: Voice) {
    let c = l.ui.c;
    if !r.with {
        return;
    }
    let w = l.a.w - 2.0 * ROW_PAD;
    let Ok(text) = l.ui.p.shared().rich(&r.details, v, &[], w) else { return };
    let Some(q) = l.slot("details", text.h.ceil() + 22.0) else { return };
    let ui = &mut *l.ui;
    let at = rect(q.x + ROW_PAD, q.y + 11.0, w, text.h);
    let s = ui.spot(at, tr("What goes along"), 0.0, Act::None);
    (s.role, s.glow, s.detail) = (Role::Text, None, r.details.replace('\n', ". "));
    ui.part("details", at, |ui| ui.p.rich(&text, (at.x, at.y), &[c.dim], None));
}

/// A field that is as high as what stands in it.
fn field(l: &mut List, title: &str, example: &str, f: Field, least: usize) {
    let (st, c) = (l.ui.st, l.ui.c);
    l.lines(title, 12.5, 600, c.dim);
    l.gap(6.0);
    let on = st.field == Some(f);
    let shown = st.drafts.get(&f).map_or(String::new(), |t| if on { t.display_text() } else { t.text.clone() });
    let v = voice(SIZE);
    let Ok(text) = l.ui.p.shared().rich(&shown, v, &[], l.a.w - 28.0) else { return };
    let h = text.h.clamp(least as f32 * v.line, MOST as f32 * v.line).ceil();
    let r = l.a.cut_top(h + 20.0);
    if l.dry {
        return;
    }
    let ui = &mut *l.ui;
    ui.plate(("field", f), r, CARD, if on { c.raised } else { c.well });
    ui.begin(("field", f), r);
    ui.live();
    let a = r.inset(14.0, 10.0);
    let s = ui.spot(r, title, CARD, Act::Field(f));
    (s.role, s.glow) = (Role::Field, None);
    if shown.is_empty() {
        ui.text(example, rect(a.x + 2.0, a.y, a.w, v.line), SIZE, 400, c.faint);
    }
    ui.written(a, f, &shown, &text, SIZE);
    ui.end();
}
