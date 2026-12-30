// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What stands in the place of the music for a while: a question about windows that were open, and how far it is with putting
//! them back. The words are there first; what joins them has its place from the start, so nothing moves for it.
use super::bar::{lit_round, tile, Flow, AIR};
use crate::resume::{failed, Ask, Asked, Reply, Work};
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Island, Width};
use smooth_core::guest::Guest;
use smooth_core::i18n::tr;
use smooth_core::{inner, rect};

/// The icons, and how far it is from one to the next.
const ICON: f32 = 20.0;
const NEXT: f32 = 24.0;
/// So many of them say what it is about. The rest is a number.
const ICONS: usize = 4;
const WORDS: f32 = 13.0;
const BUTTON: f32 = 26.0;
/// The ring, and the disc it turns into.
const RING: f32 = 18.0;
/// Words that change while windows are put back have a place of about the same size, or the whole bar would move for each app.
const LEAST: f32 = 96.0;
const MOST: f32 = 230.0;

/// How many things join the words one after the other.
pub fn pictures(apps: usize) -> usize {
    apps.min(ICONS)
}
/// Where one page of it ends and the next begins.
pub fn key(st: &State, g: Guest) -> String {
    match st.guests.asked(g) {
        Some(a) => format!("{:?}", a.what),
        None => "work".into(),
    }
}
pub fn question(a: Ask) -> String {
    match a {
        Ask::Before => tr("Pick up where you left off?"),
        Ask::Crash => tr("Open again what has just closed?"),
        Ask::Space => tr("Keep these apps as a workspace?"),
        Ask::Others => tr("Make the other screens lighter?"),
        Ask::Report => tr("ButterSmooth crashed. Report it?"),
        Ask::Install => tr("Install ButterSmooth?"),
    }
    .into()
}
/// The same where there is no room.
fn brief(a: Ask) -> &'static str {
    match a {
        Ask::Before => tr("Pick up again?"),
        Ask::Crash => tr("Open again?"),
        Ask::Space => tr("New workspace?"),
        Ask::Others => tr("Lighter bars?"),
        Ask::Report => tr("Report the crash?"),
        Ask::Install => tr("Install it?"),
    }
}
/// How it went, in words.
pub fn outcome(w: &Work) -> String {
    let Some(e) = &w.end else { return doing(w) };
    if e.failed.is_empty() {
        return if e.stopped { tr("Stopped") } else { done(w) }.into();
    }
    format!("{}, {}", count(e.done, e.of), failed(e))
}
fn done(w: &Work) -> &'static str {
    if w.space.is_some() {
        tr("Everything is in place")
    } else {
        tr("Everything is back")
    }
}
fn doing(w: &Work) -> String {
    match (&w.opening, &w.space) {
        (Some(app), _) => tr("Opening {}").replace("{}", app),
        (None, Some(name)) => tr("Opening {}").replace("{}", name),
        (None, None) => tr("Putting it all back").into(),
    }
}
fn count(done: usize, of: usize) -> String {
    tr("{} of {}").replacen("{}", &done.to_string(), 1).replacen("{}", &of.to_string(), 1)
}

pub(super) fn guest(f: &mut Flow, st: &State, ctx: Ctx, g: Guest) {
    let full = ctx.width(Island::Music) != Width::Compact;
    let from = f.ui.as_ref().map_or(0, |ui| ui.out.spots.len());
    if let Some(ui) = &mut f.ui {
        // The ground of it all: a right click means the bar, as everywhere on it.
        let a = ui.p.area();
        let s = ui.spot(a, "", 0.0, Act::None);
        (s.glow, s.off, s.alt) = (None, true, Act::Open(What::Menu(Menu::Bar(Some(Island::Music)))));
    }
    let says = match (g, &st.guests.work, st.guests.asked(g)) {
        (Guest::Work, Some(w), _) => {
            work(f, st, w, full);
            outcome(w)
        }
        (_, _, Some(a)) => {
            asks(f, st, a, full);
            question(a.what)
        }
        _ => return,
    };
    if let Some(ui) = &mut f.ui {
        ui.out.spots[from].label = says;
    }
}

fn asks(f: &mut Flow, st: &State, a: &Asked, full: bool) {
    let c = f.c;
    f.gap(AIR);
    if full && !a.apps.is_empty() {
        let n = if a.apps.len() > ICONS { ICONS - 1 } else { a.apps.len() };
        let (more, there) = (a.apps.len() - n, a.steps.pictures(pictures(a.apps.len())));
        if let Some(ui) = &mut f.ui {
            for (i, (id, name)) in a.apps[..n.min(there)].iter().enumerate() {
                let r = rect(f.x + i as f32 * NEXT, (f.h - ICON) / 2.0, ICON, ICON);
                ui.out.faces.push(Face { id: format!("app:{id}"), r, loose: true, pic: st.icon(id), letter: name.clone(), quiet: None, app: true });
            }
        }
        f.gap(ICON + (n - 1) as f32 * NEXT);
        if more > 0 {
            f.gap(6.0);
            let s = format!("+{more}");
            if there > n || f.ui.is_none() {
                f.part("more", false, &|f| f.text(&s, 12.0, 600, c.dim));
            } else {
                f.gap(f.sh.measure(&s, 12.0, 600, None).0.ceil() + 1.0);
            }
        }
        f.gap(10.0);
    }
    let words = if full { question(a.what) } else { brief(a.what).into() };
    f.part("question", false, &|f| f.text(&words, WORDS, 600, c.text));
    f.gap(12.0);
    let n = pictures(a.apps.len());
    for (label, kind, act, there) in [(tr("Yes"), Kind::Primary, Reply::Yes, a.steps.yes(n)), (tr("No"), Kind::Normal, Reply::No, a.steps.no(n))] {
        let w = (f.sh.measure(label, 13.0, 600, None).0.ceil() + 24.0).max(44.0);
        let r = rect(f.x, (f.h - BUTTON) / 2.0, w, BUTTON);
        if let Some(ui) = f.ui.as_mut().filter(|_| there) {
            let others = a.what == Ask::Others;
            let s = ui.button(r, None, label, kind, if others { Act::Lighten(act == Reply::Yes) } else { Act::Resume(act) });
            if others && act == Reply::Yes {
                s.tip = Some(tr("Only your apps and the clock stay there").into());
            }
            (s.detail, s.alt) = (question(a.what), Act::Open(What::Menu(Menu::Bar(Some(Island::Music)))));
        }
        f.gap(w + 6.0);
    }
    f.gap(AIR - 6.0 - 2.0);
}

fn work(f: &mut Flow, st: &State, w: &Work, full: bool) {
    let c = f.c;
    f.gap(AIR);
    let mark = rect(f.x, (f.h - RING) / 2.0, RING, RING);
    let well = w.end.as_ref().is_none_or(|e| e.failed.is_empty());
    if let Some(ui) = &mut f.ui {
        match &w.end {
            Some(e) => ui.part(("mark", well, e.stopped), mark, |ui| {
                // On light glass these colours are dark, so what lies on them is always the opposite of the words.
                let ink = c.solid;
                let (ground, glyph) = if e.stopped {
                    (c.track, None)
                } else if well {
                    (c.good, Some(g::CHECK))
                } else {
                    (c.warn, None)
                };
                ui.p.circle(mark.cx(), mark.cy(), RING / 2.0, ground);
                match glyph {
                    Some(gl) => ui.p.icon(gl, mark, 10.5, ink),
                    None if e.stopped => ui.p.fill(mark.center(6.0, 6.0), 1.5, c.dim),
                    None => {
                        ui.p.fill(rect(mark.cx() - 1.0, mark.y + 4.5, 2.0, 5.5), 1.0, ink);
                        ui.p.circle(mark.cx(), mark.bottom() - 5.0, 1.2, ink);
                    }
                }
            }),
            // The bit at the beginning says that something has begun.
            None => ui.out.gauge = Some(Gauge { r: mark, line: 2.4, value: (w.done as f32 / w.of.max(1) as f32).max(0.04), track: c.track, fill: c.accent }),
        }
    }
    f.gap(RING + 9.0);
    // The number comes first and is as wide from the beginning to the end, so the names of the apps change behind it and
    // push nothing around.
    let counts = full && w.of > 1 && !(well && w.end.is_some());
    let done = w.end.as_ref().map_or(w.done, |e| e.done);
    if counts || !well {
        let (now, like) = (count(done, w.of), count(w.of, w.of));
        f.part("count", w.end.is_none(), &|f| f.sized(&now, &like, WORDS, 600, c.text));
        f.gap(8.0);
    }
    let words = w.end.as_ref().filter(|e| !e.failed.is_empty()).map_or_else(|| outcome(w), failed);
    if well || full {
        let (weight, col) = if counts { (400, c.dim) } else { (600, c.text) };
        let from = f.x;
        f.part(("words", &words), false, &|f| f.short(&words, MOST, WORDS, weight, col));
        if w.end.is_none() {
            f.x = f.x.max(from + LEAST);
        }
    }
    // What went well goes by itself, and nobody has to do anything about it.
    if w.end.as_ref().is_none_or(|e| !e.failed.is_empty()) {
        f.gap(6.0);
        let r = rect(f.x, (f.h - BUTTON) / 2.0, BUTTON, BUTTON);
        if let Some(ui) = &mut f.ui {
            let label = if w.end.is_some() { tr("Close") } else { tr("Stop") };
            ui.part("stop", r, |ui| ui.p.icon(g::CLOSE, r, 10.0, c.dim));
            let s = ui.spot(r, label, soft(BUTTON).min(inner(lit_round(st), 2.0)), Act::Resume(Reply::Stop));
            (s.tip, s.ground) = (Some(label.into()), Some(tile(r.x, r.w, r.h).offset(0.0, r.y)));
        }
        f.gap(BUTTON);
        f.gap(4.0);
    } else {
        f.gap(AIR);
    }
}
