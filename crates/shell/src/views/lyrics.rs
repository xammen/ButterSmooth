//! The words of the song in the panel of the music. Who plays it stays on top as it was, and what is sung takes the place
//! of the lists. The lines that go along with the song are on layers of their own, see `verses.rs`; here is only where they
//! go. Words nobody has timed are a text to read.
use super::bar::music_color;
use super::home;
use super::spotify::{self, notice};
use crate::lyrics::{Stage, AIR};
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, TextStyle};
use smooth_core::i18n::{colon, decimal_comma, tr};
use smooth_core::lyrics::ask::SOURCE;
use smooth_core::lyrics::clock::STEP;
use smooth_core::lyrics::Words;
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const HIGH: f32 = 600.0;
/// The row under the words: where they come from, and having them sooner or later.
const FOOT: f32 = 28.0;
/// Words without times: a text that is read, and what stands above it.
const READ: f32 = 15.5;
const NOTE: f32 = 34.0;
const VERSE: f32 = 14.0;

fn wide(st: &State) -> f32 {
    if st.mini || st.large {
        spotify::W
    } else {
        home::PLAYER.0
    }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    (wide(st), HIGH.min(ctx.h - 24.0))
}
/// What it is about, and what there is to see.
pub fn key(st: &State) -> (String, String) {
    let l = &st.lyrics;
    // The song on top stays, whether its words are below or a list.
    (spotify::key(st).0, format!("words{}{:?}{}", l.turn, l.stage, st.cfg.music.lyrics))
}

/// A sign for words: three lines of them, and the one in the middle is sung.
pub fn sign(ui: &Ui, r: Rect, on: bool) {
    let c = ui.c;
    let (x, y) = ((r.cx() - 7.5).round(), r.cy().round());
    let quiet = if on { c.text.alpha(c.text.a * 0.55) } else { c.dim.alpha(c.dim.a * 0.6) };
    let bright = if on { c.accent } else { c.dim };
    for (dy, w, h, col) in [(-6.0, 10.0, 2.0, quiet), (-1.5, 15.0, 3.0, bright), (4.0, 8.0, 2.0, quiet)] {
        ui.p.fill(rect(x, y + dy, w, h), h / 2.0, col);
    }
}
/// The button that brings the words, and takes them away again.
pub fn door(ui: &mut Ui, r: Rect, named: bool) {
    let on = ui.st.lyrics.open;
    let c = ui.c;
    let round = if named { (r.h / 2.0).min(CARD) } else { soft(r.h) };
    let mut q = r;
    if named {
        ui.plate("words door", r, round, if on { c.track } else { c.track.alpha(0.0) });
        ui.part("words name", r, |ui| {
            sign(ui, q.cut_left(38.0), on);
            ui.text(tr("Lyrics"), q, 13.0, 600, if on { c.text } else { c.dim });
        });
    } else {
        ui.part("words sign", r, |ui| sign(ui, r, on));
    }
    let s = ui.spot(r, tr("Lyrics"), round, Act::Lyrics(Lyric::Open(!on)));
    s.role = Role::Toggle(on);
    s.tip = Some(if on { tr("Hide the lyrics") } else { tr("Show the lyrics") }.into());
}
/// How wide that is with its name.
pub fn door_width(ui: &Ui) -> f32 {
    ui.p.measure(tr("Lyrics"), 13.0, 600) + 52.0
}

/// The whole panel has something of the cover, most of it where that is. Below it is a plate: what comes and goes on it
/// must not take its color along.
pub fn wash(ui: &mut Ui, all: Rect) {
    let tint = music_color(ui.st);
    ui.plate(
        "wash",
        all,
        PANEL,
        tint.alpha(if ui.st.large {
            0.15
        } else if ui.c.dark {
            0.11
        } else {
            0.09
        }),
    );
    // Not where the cover grows and shrinks: this belongs to the page, and what moves on it would leave holes in it.
    if !ui.st.large {
        ui.p.fill_gradient(rect(all.x, all.y, all.w, 130.0), PANEL, &[(0.0, tint.alpha(0.16)), (1.0, tint.alpha(0.0))], false);
    }
}
pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let all = ui.p.area();
    wash(ui, all);
    // To the right of all lists.
    ui.out.place.0 = 50;
    let mut a;
    if st.mini {
        a = all.inset(PAD, PAD);
        spotify::head(ui, a.cut_top(56.0));
        a.cut_top(10.0);
        let foot = a.cut_bottom(30.0);
        spotify::footer(ui, foot);
        let row = a.cut_bottom(super::tune::high(st));
        super::tune::row(ui, row);
        a.cut_bottom(4.0);
    } else if st.large {
        a = super::player::frame(ui, all, true);
    } else {
        a = all;
        home::player_in(ui, a.cut_top(home::PLAYER.1 + super::tune::high(st)));
        // Below the cover, and as far as the timeline goes.
        a = rect(a.x + 14.0, a.y, a.w - 28.0, a.h - 12.0);
    }
    let mut foot = a.cut_bottom(FOOT);
    if !st.mini && !st.large {
        // What the last button has around its name is not to be seen.
        foot.w += 10.0;
    }
    if !st.cfg.music.lyrics {
        let text = tr("To find them, ButterSmooth sends the title, artist, album and length of each song to LRCLIB, a free service on the internet.");
        return notice(ui, a, g::MUSIC, tr("Follow the lyrics as the song plays"), text, vec![(tr("Show the lyrics"), Kind::Primary, Act::Lyrics(Lyric::Allow))]);
    }
    let l = &st.lyrics;
    let quiet = |ui: &mut Ui, s: &str| {
        let r = rect(a.x, a.y + a.h * 0.4 - 10.0, a.w, 20.0);
        ui.part(("quiet", s), r, |ui| ui.center(s, r, 13.5, 400, ui.c.dim));
    };
    match (l.stage, &l.words) {
        _ if st.track.is_none() => quiet(ui, tr("Nothing is playing")),
        (Stage::Before | Stage::Looking, _) => {}
        (Stage::Long, _) => quiet(ui, tr("Looking for the lyrics…")),
        (Stage::Failed, _) => {
            let text = tr("Check your internet connection, then try again.");
            notice(ui, a, g::OFFLINE, tr("The lyrics could not be loaded"), text, vec![(tr("Try again"), Kind::Primary, Act::Lyrics(Lyric::Again))])
        }
        (_, Words::None) => quiet(ui, tr("No lyrics for this song")),
        (_, Words::Instrumental) => quiet(ui, tr("This one has no words")),
        (_, Words::Plain(lines)) => {
            credit(ui, foot, false);
            let tall = NOTE + lines.iter().map(|l| height(ui, l, a.w)).sum::<f32>() + 40.0;
            ui.out.body = Some((a, tall));
        }
        (_, Words::Timed(_)) => {
            credit(ui, foot, true);
            let plan = l.plan(ui.p.shared(), a.w, a.h);
            ui.out.begin = plan.scroll(l.near());
            ui.out.body = Some((a, plan.total));
        }
    }
}
fn height(ui: &Ui, s: &str, w: f32) -> f32 {
    if s.is_empty() {
        VERSE
    } else {
        ui.p.height(s, READ, 400, w).ceil() + 7.0
    }
}

/// So many seconds later, as somebody would write it.
pub fn seconds(ms: i32) -> String {
    let s = format!("{:.2}", ms.abs() as f32 / 1000.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let s = if decimal_comma() { s.replace('.', ",") } else { s.into() };
    let sign = match ms {
        0 => "",
        1.. => "+",
        _ => "−",
    };
    format!("{sign}{s}\u{a0}s")
}
/// Where they come from, and a way to have them sooner or later if they are off.
fn credit(ui: &mut Ui, r: Rect, timed: bool) {
    let c = ui.c;
    let st = ui.st;
    let r = rect(r.x, r.y + 2.0, r.w, r.h - 4.0);
    let from = format!("{}{}{SOURCE}", tr("Lyrics"), colon());
    if !timed {
        return ui.part("credit", r, |ui| ui.text(&from, r, 11.5, 400, c.faint));
    }
    let mut q = r;
    let l = &st.lyrics;
    let mut button = |ui: &mut Ui, label: &str, act: Lyric, bright: bool| {
        let w = ui.p.measure(label, 12.0, 600).ceil() + 20.0;
        let b = q.cut_right(w);
        ui.part(("tune", label), b, |ui| ui.center(label, b, 12.0, 600, if bright { c.text } else { c.dim }));
        ui.spot(b, label, 9.0, Act::Lyrics(act));
        b
    };
    if !l.tuning {
        let label = if l.shift == 0 { tr("Out of sync?").to_string() } else { seconds(l.shift) };
        button(ui, &label, Lyric::Tune, false);
        let s = ui.out.spots.last_mut().unwrap();
        s.role = Role::Fold(false);
        s.detail = tr("Show the lyrics earlier or later").into();
        s.tip = Some(s.detail.clone());
    } else {
        button(ui, tr("Done"), Lyric::Tune, false);
        ui.out.spots.last_mut().unwrap().role = Role::Fold(true);
        button(ui, tr("Later"), Lyric::Shift(STEP), true);
        let w = 58.0;
        let b = q.cut_right(w);
        let says = seconds(l.shift);
        ui.part("shift", b, |ui| {
            ui.live();
            ui.center(&says, b, 12.0, 400, if l.shift == 0 { c.dim } else { c.text })
        });
        let w = ui.p.measure(tr("Earlier"), 12.0, 600).ceil() + 20.0;
        let b = q.cut_right(w);
        ui.part("sooner", b, |ui| ui.center(tr("Earlier"), b, 12.0, 600, c.text));
        ui.spot(b, tr("Earlier"), 9.0, Act::Lyrics(Lyric::Shift(-STEP)));
        for s in ui.out.spots.iter_mut().rev().take(3).filter(|s| matches!(s.act, Act::Lyrics(Lyric::Shift(_)))) {
            s.detail.clone_from(&says);
        }
    }
    ui.part("credit", q, |ui| ui.text(&from, q, 11.5, 400, c.faint));
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let c = ui.c;
    let l = &st.lyrics;
    let mut a = ui.p.area();
    match &l.words {
        Words::Timed(_) if l.stage == Stage::Known => {
            // The page is as high as its lines, so what is asked for here is the plan that `draw` has made.
            let Some(plan) = l.planned() else { return };
            let can = st.track.as_ref().is_some_and(|t| t.can_seek && t.duration > 0.0);
            for (i, (v, (y, h))) in l.verses.iter().zip(&plan.rows).enumerate() {
                let r = rect(0.0, *y, a.w, *h);
                if !ui.staged {
                    still(ui, i, r, &plan.texts[i]);
                }
                let label = if v.is_break() { tr("Instrumental break").to_string() } else { v.text.replace('\n', " · ") };
                let s = ui.spot(r, &label, 12.0, if can { Act::Lyrics(Lyric::Go(i)) } else { Act::None });
                s.glow = None;
                if can {
                    s.detail = tr("Play from here").into();
                }
            }
            if ui.staged {
                ui.out.verses = Some(plan);
            }
        }
        Words::Plain(lines) if l.stage == Stage::Known => {
            let r = a.cut_top(NOTE);
            ui.part("untimed", r, |ui| ui.text(tr("Nobody has timed these lyrics yet"), rect(r.x, r.y + 4.0, r.w, 18.0), 12.0, 400, c.dim));
            for (i, s) in lines.iter().enumerate() {
                let r = a.cut_top(height(ui, s, a.w));
                if !s.is_empty() {
                    ui.part(("plain", i), r, |ui| ui.p.text(s, r, TextStyle { wrap: true, ..Ui::style(READ, 400, c.text, Align::Left) }));
                }
            }
        }
        _ => {}
    }
}
/// A line in a picture, where nothing has a life of its own.
fn still(ui: &Ui, i: usize, r: Rect, (text, wide): &(String, f32)) {
    use crate::lyrics::{LARGE, SMALL, WEIGHT};
    let l = &ui.st.lyrics;
    if !ui.p.sees(r) {
        return;
    }
    let sung = l.at == Some(i);
    let col = ui.c.text.alpha(ui.c.text.a * l.light(i, false, ui.c.dark));
    if l.verses[i].is_break() {
        for n in 0..3 {
            ui.p.circle(r.x + 5.5 + 18.0 * n as f32, r.cy(), 4.5, col);
        }
        return;
    }
    let size = if sung { LARGE } else { LARGE * SMALL };
    let q = rect(r.x, r.y + AIR + (r.h - 2.0 * AIR) * (1.0 - size / LARGE) / 2.0, wide * size / LARGE, r.h);
    ui.p.text(text, q, TextStyle { wrap: true, ..Ui::style(size, WEIGHT, col, Align::Left) });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_shift_is_written_as_somebody_would() {
        let v = [0, 250, -500, 1000, -10_000].map(seconds);
        assert_eq!(v.map(|s| s.replace(',', ".")), ["0\u{a0}s", "+0.25\u{a0}s", "−0.5\u{a0}s", "+1\u{a0}s", "−10\u{a0}s"]);
    }
}
