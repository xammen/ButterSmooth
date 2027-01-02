// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Who is in the call: the panel with everybody, and the guide in the settings that connects Discord for it. The steps are in
//! `core/company.rs`; here are the words and the pictures.
use super::bar::face;
use super::connect::copyable;
use super::mail::{number, verdict, At, Button, STEP};
use super::settings::{List, ROW_HIGH, ROW_PAD, ROW_RADIUS};
use super::widgets::{call_key, silent};
use crate::services::{self, Mark};
use crate::state::*;
use crate::swing::Swing;
use crate::ui::*;
use smooth_compose::{Align, Painter};
use smooth_core::color::Color;
use smooth_core::company::{Guide, Link, Person, Right, Step, Trouble, DEFAULT, REDIRECT};
use smooth_core::config::{Island, Width};
use smooth_core::i18n::tr;
use smooth_core::line::named;
use smooth_core::screens::Reach;
use smooth_core::voice::{Says, Switch, Voice};
use smooth_core::{inner, rect, Rect};
use smooth_platform::line::{Device, Side};
use std::rc::Rc;

// The panel.

const WIDE: f32 = 368.0;
const ROW: f32 = 40.0;
const DEVICE: f32 = 48.0;
/// In milliseconds.
const LATER: u16 = 50;
/// On the cards.
const IN: f32 = 14.0;
/// From one card to the next, and the name over the devices.
const GAP: f32 = 10.0;
const NAME: f32 = 28.0;
const HEAD: f32 = 30.0;
const TILE: f32 = 44.0;
/// The line that swings while somebody speaks, and who does under it.
const LINE_HIGH: f32 = 34.0;
const ENDS: f32 = 18.0;
const KEYS: f32 = 56.0;
/// How wide the last two buttons are, and the arrow at the end of the first two.
const NARROW: f32 = 50.0;
const ARROW: f32 = 28.0;
/// A line about what cannot be done.
const LINE: f32 = 24.0;
/// Up to here everybody is shown at once. With more there are fewer of them, and a row that shows the rest.
const SEEN: usize = 6;
/// In `State::unfolded`: all of them are shown.
pub const PEOPLE: &str = "people";
/// The same for the devices: those one speaks into, or those one listens on. In the order of `Sides`, and never both.
pub const LISTS: [&str; 2] = ["speak into", "listen on"];

/// All of them, the owner last.
fn everybody(st: &State) -> Vec<(&Person, bool)> {
    let me = st.company.me.as_deref();
    let own = st.company.room.iter().flat_map(|r| &r.people).filter(|p| Some(p.id.as_str()) == me);
    st.company.others().into_iter().map(|p| (p, false)).chain(own.map(|p| (p, true))).collect()
}
/// Those who are shown, and whether there is a row that shows more or fewer.
fn shown(st: &State) -> (Vec<(&Person, bool)>, bool) {
    let mut all = everybody(st);
    let many = all.len() > SEEN;
    if many && !st.unfolded.contains(&PEOPLE) {
        all.truncate(SEEN - 1);
    }
    (all, many)
}
/// A quiet line where there is nobody else.
fn alone(st: &State) -> Option<&'static str> {
    match &st.company.room {
        None => Some(tr("Discord does not answer")),
        Some(_) => st.company.others().is_empty().then(|| tr("Nobody else is here yet")),
    }
}
/// Discord is connected, so there is a list, even if it is empty.
fn listed(st: &State) -> bool {
    st.company.link == Link::On
}
fn silence(st: &State) -> Option<&'static str> {
    match st.call.as_ref()?.says {
        Some(Says::Nothing(why)) => Some(silent(why)),
        _ => None,
    }
}
fn people_high(st: &State) -> f32 {
    let (all, many) = shown(st);
    if listed(st) {
        (all.len() + many as usize + alone(st).is_some() as usize) as f32 * ROW + 8.0
    } else {
        0.0
    }
}
fn card_high(st: &State) -> f32 {
    2.0 * IN + TILE + 10.0 + LINE_HIGH + ENDS + 14.0 + KEYS + if silence(st).is_some() { LINE } else { 0.0 }
}
/// The list of devices that is open.
fn unfolded(st: &State) -> Option<(usize, &Side)> {
    let i = LISTS.iter().position(|l| st.unfolded.contains(l))?;
    Some((i, &st.sides()?[i]))
}
/// Those of them that are shown. Where Discord keeps to its own, nothing would come of choosing another one.
fn offered(s: &Side) -> impl Iterator<Item = &Device> {
    s.devices.iter().filter(|d| !s.stays || d.id == s.chosen)
}
/// What may be said under them, or done: a line, one more about it, its sign, and where it leads.
fn beside(st: &State, n: usize, s: &Side) -> Vec<(&'static str, &'static str, &'static str, char, Act)> {
    let discord = [tr("Change the microphone in Discord"), tr("Change the output in Discord")][n];
    if st.theirs.is_some() {
        let missed = st.company.missed == Some(n);
        let row = || ("discord", [tr("Discord has kept its microphone"), tr("Discord has kept its output")][n], tr("Try again, or change it in Discord"), g::INFO, st.to_discord());
        return missed.then(row).into_iter().collect();
    }
    if !s.stays {
        return vec![];
    }
    // Whoever has connected it already allows one thing more. Where Discord has said no, nobody is led there again.
    let lead = match (st.company.link, st.company.right) {
        (_, Right::Refused) | (Link::Waiting, _) | (Link::On, Right::Given | Right::Unknown) => None,
        (Link::On, Right::Missing) => Some((tr("Discord will ask you for your permission"), Joining::More)),
        _ => Some((tr("Connect Discord first, only once"), Joining::Start)),
    };
    let here = lead.map(|(why, to)| ("here", [tr("Choose the microphone here"), tr("Choose the output here")][n], why, g::LINK, Act::Joining(to)));
    here.into_iter().chain([("discord", discord, tr("Discord follows its own voice settings"), g::WINDOW, st.to_discord())]).collect()
}
/// Discord goes back to its own choice after the call.
const LASTS: f32 = 26.0;
fn devices_high(st: &State, n: usize, s: &Side) -> f32 {
    // One more for a word about there being none.
    let rows = offered(s).count() + beside(st, n, s).len() + s.devices.is_empty() as usize;
    NAME + rows as f32 * DEVICE + if st.theirs.is_some() { LASTS } else { 0.0 }
}
/// The one that follows Windows has another name in each Discord.
fn called<'a>(st: &State, d: &'a Device) -> (&'a str, &'a str) {
    if st.theirs.is_some() && d.id == DEFAULT {
        (tr("Default"), tr("The same as in Windows"))
    } else {
        named(&d.name)
    }
}
/// Under the card: the devices, and who is there.
fn rest_high(st: &State) -> f32 {
    let (list, people) = (unfolded(st).map_or(0.0, |(n, s)| devices_high(st, n, s)), people_high(st));
    list + people + if list > 0.0 && people > 0.0 { GAP } else { 0.0 }
}
pub fn size(st: &State, max: f32) -> (f32, f32) {
    let rest = rest_high(st);
    (WIDE, (2.0 * 18.0 + HEAD + card_high(st) + if rest > 0.0 { GAP + rest } else { 0.0 }).min(max).min(820.0))
}
/// How long it has lasted. Painted once a second while the panel is open.
pub fn time(p: &Painter, st: &State, r: Rect) {
    let Some(t) = &st.call else { return };
    let says = t.since.map_or(tr("In a call").into(), |s| smooth_core::date::countdown(s.elapsed().as_secs() as i64));
    p.text(&says, r, Ui::style(13.5, 600, st.pal.good, Align::Left));
}
pub fn draw(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.call else { return };
    super::widgets::title(ui, &mut a, tr("Call"), "");
    let card = a.cut_top(card_high(st));
    ui.card(card);
    let mut q = card.inset(IN, IN);

    let mut head = q.cut_top(TILE);
    let tile = head.cut_left(TILE);
    ui.part("mark", tile, |ui| services::tile(ui, Mark::Discord, tile));
    head.cut_left(12.0);
    let name = st.company.room.as_ref().map(|r| r.name.as_str()).filter(|n| !n.is_empty()).unwrap_or("Discord");
    let r = rect(head.x, head.y + 1.0, head.w, 22.0);
    ui.part(("room", name), r, |ui| ui.p.text_fading(name, r, Ui::style(16.0, 600, c.text, Align::Left), 20.0));
    let r = rect(head.x, head.y + 23.0, head.w, 20.0);
    ui.part("time", r, |ui| {
        ui.live();
        time(ui.p, st, r);
    });
    ui.out.talk = Some(r);
    q.cut_top(10.0);

    // The same as in the bar.
    let (window, voice) = match t.says {
        Some(Says::Voice(w, v)) => (w, Some(v)),
        _ => (0, None),
    };
    let seen = voice.or(st.company.voice);
    let off = seen.unwrap_or(Voice { muted: false, deafened: false });
    let muted = off.on(Switch::Mute) || off.deafened;
    // A microphone of which nobody knows whether it is off shows nothing, or it could seem to be open.
    let on = [!muted && seen.is_some(), !off.deafened];
    ui.out.swing = Some(Swing { r: q.cut_top(LINE_HIGH), on, colors: [c.text, c.good, c.faint, c.dim] });
    let mut ends = q.cut_top(ENDS);
    let left = ends.cut_left(ends.w / 2.0);
    for (end, r, side, text) in [(0, left, Align::Left, if muted { tr("Microphone off") } else { tr("You") }), (1, ends, Align::Right, if off.deafened { tr("Sound off") } else { tr("Others") })] {
        ui.part(("end", end), r, |ui| ui.p.text(text, r, Ui::style(12.5, 400, c.dim, side)));
    }
    q.cut_top(14.0);

    let mut keys = q.cut_top(KEYS);
    let wide = (keys.w - 3.0 * 8.0 - 2.0 * NARROW) / 2.0;
    // `arrow`: how much of it is something else.
    let mut key = |ui: &mut Ui, name: &'static str, glyph: char, struck: bool, label: &str, ground, ink, arrow: f32| {
        let all = keys.cut_left(if arrow > 0.0 { wide } else { NARROW });
        keys.cut_left(8.0);
        ui.plate(("key", name), all, KEY, ground);
        let r = rect(all.x, all.y, all.w - arrow, all.h);
        ui.part(("key", name), r, |ui| {
            let i = rect(r.x, r.y + 9.0, r.w, 20.0);
            ui.p.icon(glyph, i, 18.0, ink);
            if struck {
                strike(ui.p, i.cx(), i.cy(), 8.0, ink, ground);
            }
            ui.center(label, rect(r.x + 1.0, r.y + 32.0, r.w - 2.0, 17.0), 11.5, 600, ink);
        });
        all
    };
    let open = unfolded(st).map(|o| o.0);
    for (n, (s, id, label)) in [(Switch::Mute, "mic", tr("Mic")), (Switch::Deafen, "sound", tr("Sound"))].into_iter().enumerate() {
        let (glyph, names) = call_key(s);
        let on = seen.is_some() && off.on(s);
        let ink = match seen {
            None => c.faint,
            Some(_) if on => c.solid,
            Some(_) => c.text,
        };
        let r = key(ui, id, glyph, on, if on { tr("Turned off") } else { label }, if on { c.bad } else { c.track }, ink, ARROW);
        // One button with two places in it: each has its light, a little inside of the edge they share.
        let seam = rect(r.right() - ARROW, r.y + 12.0, 1.0, r.h - 24.0);
        let line = if on { c.solid.alpha(0.3) } else { c.line };
        ui.part(("seam", id), seam, |ui| ui.p.fill(seam, 0.0, line));
        if voice.is_some() {
            let r = rect(r.x, r.y, r.w - ARROW, r.h);
            let s = ui.spot(r, names[on as usize], HALF, Act::Discord(window, s, !on));
            (s.role, s.tip, s.ground) = (Role::Toggle(on), Some(s.label.clone()), Some(r.inset(3.0, 3.0)));
        }
        let (r, open, side) = (rect(seam.x, r.y, ARROW, r.h), open == Some(n), st.sides().map(|s| &s[n]));
        let ink = match side {
            None => c.faint,
            Some(_) if on => c.solid,
            Some(_) if open => c.text,
            Some(_) => c.dim,
        };
        ui.arrow(id, r, 9.0, ink, open);
        if let Some(side) = side {
            let now = side.devices.iter().find(|d| d.id == side.chosen).map_or("", |d| called(st, d).0);
            let s = ui.spot(r, [tr("Choose the microphone"), tr("Choose where you hear the others")][n], HALF, Act::Unfold(LISTS[n]));
            (s.role, s.detail, s.ground) = (Role::Fold(open), now.into(), Some(r.inset(3.0, 3.0)));
            // Folded up it is the only place that says which one it is.
            s.tip = Some(if now.is_empty() || open { s.label.clone() } else { format!("{} ({now})", s.label) });
        }
    }
    let r = key(ui, "open", g::WINDOW, false, tr("Open"), c.track, c.text, 0.0);
    ui.spot(r, tr("Open Discord"), KEY, st.to_discord());
    // Quieter than what is off: it is a way out and no state.
    let ink = if t.leave.is_some() { c.bad } else { c.faint };
    let r = key(ui, "leave", g::HANG_UP, false, tr("Leave"), if t.leave.is_some() { c.bad.alpha(0.16) } else { c.track }, ink, 0.0);
    if let Some(w) = t.leave {
        ui.spot(r, tr("Leave the call"), KEY, Act::HangUp(w));
    }
    if let Some(s) = silence(st) {
        let r = rect(q.x, q.y + 6.0, q.w, LINE - 4.0);
        ui.part("silent", r, |ui| ui.p.text_fading(s, r, Ui::style(12.0, 400, c.dim, Align::Center), 12.0));
    }
    // With nothing in it, it is there all the same: what opens grows out of it, and can turn around on its way.
    let rest = rest_high(st).max(1.0);
    ui.out.body = Some((rect(a.x, a.y + GAP, a.w, (a.h - GAP).max(1.0)), rest));
}
/// Across a sign that is off, with a little air on one side, so that both can be read.
pub fn strike(p: &Painter, x: f32, y: f32, far: f32, ink: Color, ground: Color) {
    p.line((x - far + 1.6, y - far), (x + far + 1.6, y + far), 1.6, ground);
    p.line((x - far, y - far), (x + far, y + far), 1.6, ink);
}
/// Corners of the four large buttons, and of the light in a part of one.
const KEY: f32 = inner(CARD, 4.0);
const HALF: f32 = inner(KEY, 3.0);

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if let Some((n, side)) = unfolded(st) {
        // The names of one list are gone before those of the other can be read over them.
        ui.arriving(LATER, |ui| devices(ui, a.cut_top(devices_high(st, n, side)), n, side));
        a.cut_top(GAP);
    }
    if listed(st) {
        let mut card = a.cut_top(people_high(st));
        ui.row_card("people", card, CARD, c.card);
        card = card.inset(0.0, 4.0);
        if let Some(s) = alone(st) {
            let r = card.cut_top(ROW).inset(IN, 0.0);
            ui.part("alone", r, |ui| ui.text(s, r, 13.0, 400, c.dim));
        }
        let (all, many) = shown(st);
        for (p, me) in all {
            person(ui, card.cut_top(ROW), p, me);
        }
        if many {
            let open = st.unfolded.contains(&PEOPLE);
            let r = card.cut_top(ROW);
            let label = if open { tr("Show fewer").to_string() } else { tr("Show all {}").replace("{}", &everybody(st).len().to_string()) };
            ui.part("more", r, |ui| {
                ui.text(&label, r.inset(IN, 0.0), 13.0, 600, c.dim);
                ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.right() - IN - 14.0, r.y, 14.0, r.h), 11.0, c.dim);
            });
            ui.spot(r.inset(4.0, 2.0), &label, inner(CARD, 4.0), Act::Unfold(PEOPLE)).role = Role::Fold(open);
        }
    }
}
/// The devices of one end of the call, and which one it is. Both lists are one card, so that one turns into the other.
fn devices(ui: &mut Ui, mut a: Rect, n: usize, side: &Side) {
    let (st, c, mic) = (ui.st, ui.c, n == 0);
    if st.unfolded.last() == Some(&LISTS[n]) {
        ui.out.opened = Some(a);
    }
    let title = if mic { tr("Speak into") } else { tr("Listen on") };
    ui.heading(rect(a.x, a.y, a.w, 20.0), title);
    a.cut_top(NAME);
    if st.theirs.is_some() {
        let r = a.cut_bottom(LASTS);
        let s = tr("Your choice lasts until the end of the call.");
        ui.part(("lasts", mic), r, |ui| ui.p.text_fading(s, rect(r.x + 4.0, r.y + 6.0, r.w - 8.0, 18.0), Ui::style(12.0, 400, c.dim, Align::Left), 12.0));
        let s = ui.spot(r, s, 0.0, Act::None);
        (s.role, s.glow) = (Role::Text, None);
    }
    let card = a;
    ui.row_card("devices", card, CARD, c.card);
    let row = |i: usize| rect(card.x, card.y + i as f32 * DEVICE, card.w, DEVICE);
    let words = |r: Rect, end: f32| rect(r.x + 44.0, r.y, end - r.x - 44.0, r.h);
    let two = |ui: &mut Ui, q: Rect, name: &str, more: &str| {
        let y = if more.is_empty() { q.cy() - 10.0 } else { q.cy() - 18.0 };
        ui.p.text_fading(name, rect(q.x, y, q.w, 20.0), Ui::style(13.5, 400, c.text, Align::Left), 20.0);
        ui.p.text_fading(more, rect(q.x, q.cy() + 1.0, q.w, 16.0), Ui::style(11.5, 400, c.dim, Align::Left), 20.0);
    };
    let line = |ui: &mut Ui, r: Rect, of: &str| {
        let l = rect(r.x + 44.0, r.y, r.w - 44.0 - IN, 1.0);
        ui.part(("line", mic, of), l, |ui| ui.p.fill(l, 0.0, c.line));
    };
    for (i, d) in offered(side).enumerate() {
        let (r, on) = (row(i), d.id == side.chosen);
        let tick = rect(r.right() - IN - 20.0, r.cy() - 10.0, 20.0, 20.0);
        if on {
            ui.tick("device", card, tick);
        }
        let glyph = match (mic, d.headphones) {
            (true, _) => g::MIC,
            (_, true) => g::HEADPHONES,
            _ => g::SPEAKER,
        };
        // Only the sign changes with the choice. The names stand still.
        let sign = rect(r.x + IN, r.cy() - 9.0, 18.0, 18.0);
        ui.part(("sign", mic, &d.id), sign, |ui| ui.p.icon(glyph, sign, 16.0, if on { c.chosen } else { c.dim }));
        if i > 0 {
            line(ui, r, &d.id);
        }
        let q = words(r, tick.x - 10.0);
        let (name, more) = called(st, d);
        ui.part(("device", mic, &d.id), q, |ui| two(ui, q, name, more));
        let label = if more.is_empty() { name.to_string() } else { format!("{name}, {more}") };
        let s = ui.spot(r.inset(4.0, 4.0), &label, inner(CARD, 4.0), Act::Line(mic, d.id.clone()));
        (s.role, s.detail) = (Role::Radio(on), title.into());
        if side.stays {
            (s.role, s.act, s.glow) = (Role::Text, Act::None, None);
        }
    }
    let below = beside(st, n, side);
    let first = offered(side).count();
    if below.is_empty() && side.devices.is_empty() {
        let r = row(first);
        let (q, s) = (r.inset(IN, 0.0), if mic { tr("No microphone found") } else { tr("No output found") });
        ui.part(("none", mic), q, |ui| ui.text(s, q, 13.0, 400, c.dim));
        let s = ui.spot(r, s, CARD, Act::None);
        (s.role, s.glow) = (Role::Text, None);
    }
    for (i, (id, name, why, glyph, act)) in below.into_iter().enumerate() {
        let r = row(first + i);
        let sign = rect(r.x + IN, r.cy() - 9.0, 18.0, 18.0);
        ui.part(("sign", mic, id), sign, |ui| ui.p.icon(glyph, sign, 15.0, c.dim));
        if r.y > card.y {
            line(ui, r, id);
        }
        let q = words(r, r.right() - IN);
        ui.part(("device", mic, id, name), q, |ui| two(ui, q, name, why));
        ui.spot(r.inset(4.0, 4.0), name, inner(CARD, 4.0), act).detail = why.into();
    }
}
fn person(ui: &mut Ui, r: Rect, p: &Person, me: bool) {
    let c = ui.c;
    let f = face(ui.st, p, rect(r.x + IN, r.cy() - 14.0, 28.0, 28.0), false);
    let name = if me { tr("You") } else { &p.name };
    ui.part(("somebody", &p.id), r, |ui| {
        crate::faces::portrait(ui.p, &c, &f, f.r);
        let mut q = rect(f.r.right() + 12.0, r.y, r.right() - IN - f.r.right() - 12.0, r.h);
        if let Some(sign) = f.quiet {
            let r = q.cut_right(20.0);
            ui.p.icon(sign, r, 14.0, c.bad);
            ui.p.line((r.cx() - 6.5, r.cy() - 6.5), (r.cx() + 6.5, r.cy() + 6.5), 1.5, c.bad);
            q.cut_right(8.0);
        }
        ui.p.text_fading(name, q, Ui::style(13.5, 400, if f.quiet.is_some() { c.dim } else { c.text }, Align::Left), 20.0);
    });
    let s = ui.spot(r, name, CARD, Act::None);
    s.glow = None;
    s.detail = if p.deafened {
        tr("sound off")
    } else if p.muted {
        tr("microphone off")
    } else {
        ""
    }
    .into();
    ui.out.faces.push(f);
}

// The settings.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand {
    Steps,
    Waiting,
    Trouble(Trouble),
    Done,
}
pub fn stand(st: &State) -> Stand {
    match st.company.link {
        Link::On if st.company.guide.as_ref().is_some_and(|g| g.more) => Stand::Steps,
        Link::Out => Stand::Steps,
        Link::Waiting => Stand::Waiting,
        Link::Stopped(t) => Stand::Trouble(t),
        Link::On => Stand::Done,
    }
}
/// What is on show. Something wrong in the field is said next to it and moves nothing.
pub fn key(st: &State) -> String {
    st.company.guide.as_ref().map_or(String::new(), |g| format!("Company{:?}{:?}", g.step, stand(st)))
}
pub fn depth(st: &State) -> i32 {
    match (&st.company.guide, stand(st)) {
        (None, _) => 0,
        (Some(g), Stand::Steps) => g.place() as i32,
        (_, Stand::Waiting) => 20,
        _ => 21,
    }
}
/// What the keyboard should be on after a step was taken.
pub fn leads_on(a: &Act) -> bool {
    use Joining::*;
    matches!(a, Act::Joining(Start | More | Next | Page | Copy(_) | Allow | Leave | Cancel))
}
/// The step in words, for those who cannot see it.
pub fn speech(st: &State) -> String {
    let Some(g) = &st.company.guide else { return String::new() };
    match (stand(st), g.trouble) {
        (Stand::Steps, Some(t)) => complaint(t).1.into(),
        (Stand::Steps, None) => {
            let (title, text) = words(g.step);
            let says = if g.step == Step::Allow { sees() } else { "" };
            if g.more {
                return format!("{title}. {text} {says}");
            }
            format!("{}. {title}. {text} {says}", progress(g))
        }
        (s, _) => {
            let (title, text) = outcome(st, s);
            format!("{title}. {text}")
        }
    }
}
/// All it can do, in one sentence, where somebody is about to allow it.
fn sees() -> &'static str {
    tr("ButterSmooth will see who is in your call and can change your microphone and your output in Discord. It reads no messages.")
}
fn progress(g: &Guide) -> String {
    tr("Step {} of {}").replacen("{}", &g.place().to_string(), 1).replacen("{}", &Step::ALL.len().to_string(), 1)
}

fn words(s: Step) -> (&'static str, &'static str) {
    match s {
        Step::Create => (tr("Create your app at Discord"), tr("Sign in on Discord's page for developers. Choose “New Application”, enter this name and choose “Create”.")),
        Step::Set => (tr("Set up the app"), tr("Open “OAuth2” in the menu on the left. There are two things to set.")),
        Step::ClientId => (tr("Paste the Client ID"), tr("It is at the top of the same page. Never paste the “Client Secret”.")),
        Step::Allow => (tr("Allow ButterSmooth"), tr("Discord will ask you for your permission. Choose “Authorize” there.")),
    }
}
fn further(s: Step) -> Vec<&'static str> {
    match s {
        Step::Create => vec![
            tr("It is free and takes a few minutes, only once. The app belongs to you, and ButterSmooth works with it only for your own account."),
            tr("Take the account you use in Discord, and do not choose a team."),
            tr("Discord may ask you to accept its terms for developers."),
        ],
        Step::Set => vec![tr("Nobody ever opens this address. Discord only compares it."), tr("“Public Client” means that ButterSmooth works without the secret of your app.")],
        Step::ClientId => vec![tr("The Client ID has 17 to 20 digits."), tr("ButterSmooth does not need the “Client Secret”. Never give that to anybody.")],
        Step::Allow => vec![
            tr("It also sees who is speaking and who is muted. It changes a device only when you choose one, and nothing else in Discord."),
            tr("After the call, or when ButterSmooth ends, Discord goes back to the devices in its own settings."),
            tr("Names and pictures are never saved. The key to this stays in Windows Credential Manager on this PC."),
        ],
    }
}
/// What went wrong, and what to do about it, in a line.
pub fn complaint(t: Trouble) -> (&'static str, &'static str) {
    match t {
        Trouble::NotAnId => ("", tr("A Client ID has 17 to 20 digits and nothing else.")),
        Trouble::Client => (tr("Discord does not know this Client ID"), tr("Copy it once more from the page of your app.")),
        Trouble::NoDiscord => (tr("Discord is not open"), tr("Open Discord on this PC, then try again. In the browser it does not work.")),
        Trouble::Denied => (tr("You did not allow ButterSmooth"), tr("Nothing was connected. Try again and agree this time.")),
        Trouble::TimedOut => (tr("No answer from Discord"), tr("Try again. Discord's question may be behind another window.")),
        Trouble::Tester => (tr("Discord does not let this app in"), tr("Create the app with the account you use in Discord, and without a team.")),
        Trouble::NotEnough => (tr("Something is missing"), tr("Discord did not allow everything this needs. Try again.")),
        Trouble::NoChoice => (tr("Discord does not let your app change the devices"), tr("Everything else works as before. Change your microphone and your output in Discord.")),
        Trouble::Public => (tr("“Public Client” is off"), tr("Switch it on in your app under “OAuth2”, save, and try again.")),
        Trouble::Redirect => (tr("The address in your app is not right"), tr("Copy it once more into your app under “OAuth2”, and save.")),
        Trouble::Expired => (tr("Discord asks for your permission again"), tr("Allow ButterSmooth again. Your app stays the same.")),
        Trouble::Offline => (tr("No connection"), tr("Check your internet connection, then try again.")),
        Trouble::Discord => (tr("Discord has a problem"), tr("Try again in a moment.")),
        Trouble::NotSaved => (tr("Could not save the key of your account"), tr("Try again, or restart the PC first.")),
    }
}
fn outcome(st: &State, s: Stand) -> (&'static str, &'static str) {
    match s {
        Stand::Trouble(t) => complaint(t),
        Stand::Done if st.company.right == Right::Refused => {
            (tr("Discord is connected"), tr("In its wide size the Discord widget now shows who is in the call. Discord does not let your app change the devices, so change those in Discord."))
        }
        Stand::Done => (tr("Discord is connected"), tr("In its wide size the Discord widget now shows who is in the call. In the panel of the call, the small arrows open the devices of Discord.")),
        _ => (tr("Waiting for Discord"), tr("Choose “Authorize” in Discord. Its question may be behind another window.")),
    }
}

/// The quiet row that offers it.
pub(super) fn row(l: &mut List) {
    let (st, c) = (l.ui.st, l.ui.c);
    let on = st.company.link == Link::On;
    let known = on || !st.cfg.bar.discord.is_empty();
    let name = tr("Connect Discord");
    let Some(r) = l.slot(name, ROW_HIGH) else { return };
    let mut q = r.inset(ROW_PAD, 0.0);
    let mut button = |l: &mut List, label: &str, kind: Kind, act: Joining| {
        let w = l.ui.p.measure(label, 13.0, 600) + 32.0;
        l.ui.within(name, |ui| ui.button(q.cut_right(w).center(w, 32.0), None, label, kind, Act::Joining(act)).detail = name.into());
        q.cut_right(6.0);
    };
    if known && !on {
        button(l, tr("Connect again"), Kind::Normal, Joining::Start);
        button(l, tr("Disconnect"), Kind::Quiet, Joining::Disconnect);
    } else if on {
        button(l, tr("Disconnect"), Kind::Normal, Joining::Disconnect);
    } else {
        button(l, tr("Connect"), Kind::Normal, Joining::Start);
    }
    q.cut_right(8.0);
    let sub = match st.company.link {
        Link::On => tr("Connected, with the app you created at Discord"),
        Link::Stopped(t) if !complaint(t).0.is_empty() => complaint(t).0,
        _ if known => tr("Not connected at the moment"),
        _ => tr("To see who is in the call and choose your devices"),
    };
    l.ui.part(("row", name), q, |ui| {
        ui.text(name, rect(q.x, r.y + 10.0, q.w, 20.0), 13.5, 400, c.text);
        ui.text(sub, rect(q.x, r.y + 30.0, q.w, 18.0), 12.0, 400, c.dim);
    });
}

pub(super) fn guide(l: &mut List) {
    let Some(g) = l.ui.st.company.guide.clone() else { return };
    let c = l.ui.c;
    let stand = stand(l.ui.st);
    let mut head = l.a.cut_top(36.0);
    if !l.dry {
        let w = l.ui.p.measure(tr("Back"), 13.0, 600) + 40.0;
        let back = match g.back() {
            Some(s) if stand == Stand::Steps && !g.more => Joining::Step(s),
            _ => Joining::Leave,
        };
        l.ui.button(head.cut_left(w).center(w, 32.0), Some(g::LEFT), tr("Back"), Kind::Quiet, Act::Joining(back));
        head.cut_left(8.0);
        let far = head.cut_right(110.0);
        l.ui.part("who", head, |ui| {
            services::draw(ui, Mark::Discord, head.cut_left(24.0).center(22.0, 22.0));
            head.cut_left(10.0);
            ui.text(tr("Connect Discord"), head, 14.0, 600, c.text);
        });
        if stand == Stand::Steps && !g.more {
            l.ui.part("progress", far, |ui| ui.right(&progress(&g), far.inset(4.0, 0.0), 12.5, 600, c.dim));
        }
    }
    l.gap(10.0);
    if stand != Stand::Steps {
        return result(l, stand);
    }
    let now = g.place();
    for (i, s) in Step::ALL.iter().enumerate().map(|(i, s)| (i + 1, *s)) {
        let title = words(s).0;
        // The app is there already.
        if g.more && i != now {
            continue;
        }
        if i == now {
            l.block(STEP, (ROW_PAD, 16.0), c.card, |l| {
                let top = l.a.cut_top(26.0);
                if !l.dry {
                    number(l.ui, top, if g.more { 1 } else { i }, title, At::Now);
                }
                l.gap(8.0);
                l.a.cut_left(38.0);
                let scope = l.ui.unfold(i);
                step(l, &g);
                l.ui.leave(scope);
            });
            l.gap(4.0);
            continue;
        }
        let r = l.a.cut_top(44.0);
        if l.dry {
            continue;
        }
        if i < now {
            l.ui.spot(r.inset(0.0, 2.0), title, ROW_RADIUS, Act::Joining(Joining::Step(s))).detail = tr("Done").into();
        }
        number(l.ui, r.inset(ROW_PAD, 9.0), i, title, if i < now { At::Done } else { At::Later });
    }
}
fn step(l: &mut List, g: &Guide) {
    let c = l.ui.c;
    let (title, text) = words(g.step);
    let detail = format!("{title}. {text}");
    let go = |label, kind, to| -> Button { (None, label, kind, Act::Joining(to)) };
    let page = |kind| -> Button { (Some(g::LINK), tr("Open Discord's page"), kind, Act::Joining(Joining::Page)) };
    l.groups.under.0 = title.into();
    l.lines(text, 13.0, 400, c.dim);
    l.gap(14.0);
    match g.step {
        Step::Create => {
            copyable(l, "Name", smooth_core::NAME, g.copied == Some(smooth_core::NAME), false, Act::Joining(Joining::Copy(smooth_core::NAME)));
            l.gap(14.0);
            let (first, second) = if g.opened { (Kind::Normal, Kind::Primary) } else { (Kind::Primary, Kind::Normal) };
            l.buttons(&detail, vec![page(first), go(tr("I have created it"), second, Joining::Next)]);
        }
        Step::Set => {
            l.hint(g::CHECK, c.accent, tr("Switch on “Public Client”."));
            l.gap(8.0);
            l.hint(g::ADD, c.accent, tr("Choose “Add Redirect” and paste this address:"));
            l.gap(8.0);
            copyable(l, "Redirect", REDIRECT, g.copied == Some(REDIRECT), true, Act::Joining(Joining::Copy(REDIRECT)));
            l.gap(10.0);
            l.hint(g::CHECK, c.dim, tr("Then choose “Save Changes” at the bottom."));
            l.gap(14.0);
            l.buttons(&detail, vec![go(tr("I have saved it"), Kind::Primary, Joining::Next), page(Kind::Normal)]);
        }
        Step::ClientId => {
            l.entry("Client ID", 380.0, Field::DiscordId, tr("Paste it here"));
            if let Some(t) = g.trouble {
                l.hint(g::INFO, c.bad, complaint(t).1);
                l.gap(12.0);
            }
            l.buttons(&detail, vec![(None, tr("Continue"), Kind::Primary, Act::Submit(Field::DiscordId)), page(Kind::Normal)]);
        }
        Step::Allow => {
            l.hint(g::CHECK, c.accent, sees());
            l.gap(14.0);
            l.buttons(&format!("{detail} {}", sees()), vec![go(tr("Continue to Discord"), Kind::Primary, Joining::Allow)]);
        }
    }
    l.facts("step", tr("Learn more"), further(g.step));
}
fn result(l: &mut List, stand: Stand) {
    let (st, c) = (l.ui.st, l.ui.c);
    let (title, text) = outcome(st, stand);
    let (glyph, colour) = match stand {
        Stand::Done => (g::CHECK, c.good),
        Stand::Trouble(Trouble::Offline) => (g::OFFLINE, c.warn),
        Stand::Trouble(Trouble::Expired) => (g::RESTART, c.warn),
        Stand::Trouble(_) => (g::INFO, c.bad),
        _ => (g::MORE, c.accent),
    };
    let go = |label, kind, to| -> Button { (None, label, kind, Act::Joining(to)) };
    let there: Vec<isize> = st.plugs.iter().map(|p| p.monitor).filter(|m| st.row_on(*m).has(Island::Discord)).collect();
    let wide = there.iter().any(|m| st.width_on(*m, Island::Discord) == Width::Wide);
    l.block(STEP, (24.0, 24.0), c.card, |l| {
        let top = l.a.cut_top(48.0);
        if !l.dry {
            verdict(l.ui, top, glyph, colour, title, "");
        }
        l.groups.under.0 = title.into();
        l.gap(16.0);
        l.lines(text, 13.5, 400, c.text);
        l.gap(18.0);
        let all = match stand {
            Stand::Done if wide => vec![go(tr("Done"), Kind::Primary, Joining::Leave)],
            Stand::Done => {
                let plugs = st.plugs.clone();
                let widen = Act::Set(Rc::new(move |c| {
                    if !c.bar.anywhere(&plugs, Island::Discord) {
                        c.bar.add(Island::Discord);
                    }
                    c.bar.arrange(&plugs, 0, Reach::Everywhere, |r| r.size(Island::Discord, Width::Wide));
                }));
                vec![(None, tr("Make the widget wide"), Kind::Primary, widen), go(tr("Done"), Kind::Normal, Joining::Leave)]
            }
            // The same would come of it.
            Stand::Trouble(Trouble::NoChoice) => vec![go(tr("Done"), Kind::Primary, Joining::Leave)],
            Stand::Trouble(t) => {
                let mut all = vec![go(tr("Try again"), Kind::Primary, Joining::Allow)];
                match t.step() {
                    Step::Allow => {}
                    Step::ClientId => all.insert(0, go(tr("Enter the Client ID again"), Kind::Primary, Joining::Step(Step::ClientId))),
                    s => all.push(go(tr("Check your app"), Kind::Normal, Joining::Step(s))),
                }
                if t.step() == Step::ClientId {
                    all.truncate(1);
                }
                all
            }
            _ => vec![go(tr("Cancel"), Kind::Normal, Joining::Cancel)],
        };
        l.buttons(&format!("{title}. {text}"), all);
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn example(n: usize) -> State {
        let mut st = crate::render::demo(true, None, None);
        crate::render::call(&mut st, "on", 5);
        crate::render::company(&mut st, n);
        st
    }
    pub fn rehearse(st: &State, w: f32, h: f32, f: impl FnOnce(&mut Ui)) -> Out {
        let gfx = smooth_compose::Gfx::new().unwrap();
        let ctx =
            Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h: 1080.0, widths: [Width::Wide; Island::Tools as usize + 1], room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let mut out = Out::default();
        gfx.rehearse(w, h, 1.0, rect(0.0, 0.0, w, h), |p| {
            let mut ui = Ui::new(p, st, ctx);
            f(&mut ui);
            out = ui.done();
        })
        .unwrap();
        out
    }
    #[test]
    fn the_bar_shows_some_and_the_panel_everybody() {
        crate::reel::on_stage();
        let wide = |st: &State| {
            let gfx = smooth_compose::Gfx::new().unwrap();
            let ctx = Ctx {
                docked: false,
                apps: 0,
                monitor: 1,
                w: 1920.0,
                h: 1080.0,
                widths: [Width::Wide; Island::Tools as usize + 1],
                room: Default::default(),
                lines: 0,
                runs: 0,
                mail: true,
                night: false,
            };
            super::super::bar::size(st, &gfx.shared, ctx, Island::Discord).0
        };
        let mut last = 0.0;
        for (n, seen) in [(0, 0), (1, 1), (5, 5), (6, 6), (7, 5), (25, 5)] {
            let st = example(n);
            let w = wide(&st);
            let out = rehearse(&st, w, 40.0, |ui| super::super::bar::draw(ui, Island::Discord));
            assert_eq!(out.faces.len(), seen, "{n}");
            let opens = out.spots.iter().filter(|s| matches!(s.act, Act::Toggle(What::Widget(Island::Discord)))).count();
            assert_eq!(opens, 1);
            assert!(out.faces.iter().all(|f| f.id != "1000" && f.r.right() < w), "without the owner");
            assert!(n > 6 || w > last, "{n}: {w}");
            last = w;

            // Many of them are folded, and one press shows them all.
            let few = if n + 1 > SEEN { SEEN - 1 } else { n + 1 };
            let (_, out, _) = panel(&st);
            assert_eq!(out.faces.len(), few);
            assert_eq!(out.spots.iter().any(|s| matches!(s.act, Act::Unfold(PEOPLE))), few <= n);
            let mut st = st;
            st.unfolded.push(PEOPLE);
            let (_, out, tall) = panel(&st);
            assert_eq!(out.faces.len(), n + 1);
            assert_eq!(out.faces.last().unwrap().id, "1000", "the owner last");
            assert!(out.faces.iter().all(|f| !f.loose) && out.spots.iter().all(|s| s.r.bottom() <= tall + 0.5));
        }
    }
    /// What stands, what scrolls under it, and how high that is.
    fn panel(st: &State) -> (Out, Out, f32) {
        let (w, h) = size(st, 900.0);
        assert!(h <= 820.0);
        let top = rehearse(st, w, h, |ui| draw(ui, ui.p.area().inset(18.0, 18.0)));
        let (r, tall) = top.body.unwrap();
        assert!(r.h > 100.0 || r.h >= tall - 0.5, "{} of {tall}", r.h);
        assert!(r.bottom() <= h - 16.0, "it reaches into the edge");
        let rest = rehearse(st, r.w, tall, body);
        (top, rest, tall)
    }
    #[test]
    fn the_panel_can_do_everything_about_the_call() {
        crate::reel::on_stage();
        let mut st = example(2);
        crate::render::devices(&mut st, false);
        let (top, rest, _) = panel(&st);
        let act = |f: fn(&Act) -> bool| top.spots.iter().filter(|s| f(&s.act)).count();
        assert_eq!(act(|a| matches!(a, Act::Discord(_, Switch::Mute, true))), 1);
        assert_eq!(act(|a| matches!(a, Act::Discord(_, Switch::Deafen, true))), 1);
        assert_eq!(act(|a| matches!(a, Act::HangUp(_))), 1);
        assert_eq!(arrows(&top), [Role::Fold(false); 2]);
        assert_eq!(top.spots.len(), 6, "and the way to Discord");
        assert!(choices(&rest).is_empty(), "the devices are folded up");
        // Two places in one button, side by side and large enough.
        let of = |f: fn(&Act) -> bool| top.spots.iter().filter(|s| f(&s.act)).map(|s| s.r).collect::<Vec<_>>();
        for (main, arrow) in of(|a| matches!(a, Act::Discord(..))).into_iter().zip(of(|a| matches!(a, Act::Unfold(_)))) {
            assert!(main.right() <= arrow.x + 0.01 && main.w >= 44.0 && arrow.w >= 28.0 && arrow.h >= 44.0, "{main:?} {arrow:?}");
        }
    }
    /// A lit one says that others can hear.
    #[test]
    fn the_own_level_is_dark_unless_the_microphone_is_known_to_be_open() {
        crate::reel::on_stage();
        for (state, own, others) in [("on", true, true), ("muted", false, true), ("deafened", false, false), ("old", false, true), ("waiting", false, true)] {
            let mut st = example(2);
            st.company.voice = None;
            crate::render::call(&mut st, state, 5);
            st.levels = [30, 30];
            let (top, ..) = panel(&st);
            assert_eq!(top.swing.unwrap().on, [own, others], "{state}");
        }
    }
    /// The devices that can be chosen, and those that are only named.
    fn choices(o: &Out) -> Vec<(bool, &str, bool)> {
        o.spots.iter().filter_map(|s| if let (Act::Line(mic, id), Role::Radio(on)) = (&s.act, s.role) { Some((*mic, id.as_str(), on)) } else { None }).collect()
    }
    fn arrows(o: &Out) -> Vec<Role> {
        o.spots.iter().filter(|s| matches!(s.act, Act::Unfold(l) if LISTS.contains(&l))).map(|s| s.role).collect()
    }
    #[test]
    fn one_list_opens_under_the_card() {
        crate::reel::on_stage();
        let mut st = example(2);
        crate::render::devices(&mut st, false);
        let folded = size(&st, 900.0).1;
        let mut tall = 0.0;
        for (n, many) in [(0, 4), (1, 5)] {
            st.unfolded = vec![LISTS[n]];
            let (top, rest, _) = panel(&st);
            assert_eq!(arrows(&top), [Role::Fold(n == 0), Role::Fold(n == 1)]);
            let all = choices(&rest);
            assert_eq!((all.len(), all.iter().filter(|c| c.2).count()), (many, 1));
            assert!(all.iter().all(|c| c.0 == (n == 0)));
            let h = size(&st, 900.0).1;
            assert!(h > folded.max(tall), "with one more it is taller");
            tall = h;
        }
        // Many of them scroll, and the panel is no higher than its place.
        let side = &mut st.line.as_mut().unwrap()[1];
        side.devices = (0..40).map(|i| Device { id: i.to_string(), name: format!("Headphones ({i})"), headphones: true }).collect();
        assert_eq!(size(&st, 700.0).1, 700.0);
        assert_eq!(choices(&panel(&st).1).len(), 40);
        // Without any it says so.
        st.line.as_mut().unwrap()[1].devices.clear();
        let (_, rest, _) = panel(&st);
        assert!(choices(&rest).is_empty() && rest.spots.iter().any(|s| s.label == tr("No output found")));
    }
    #[test]
    fn nothing_is_offered_that_would_do_nothing() {
        crate::reel::on_stage();
        let mut st = example(0);
        crate::render::devices(&mut st, true);
        st.unfolded = vec![LISTS[0]];
        st.company.right = Right::Missing;
        let (_, rest, _) = panel(&st);
        assert!(choices(&rest).is_empty());
        let of: Vec<_> = rest.spots.iter().take(2).map(|s| (s.role, s.label.as_str(), matches!(s.act, Act::None))).collect();
        assert_eq!(of, [(Role::Text, "Studio Mic, Microphone", true), (Role::Button, tr("Choose the microphone here"), false)]);
        // The other end follows Windows, so there one can choose.
        st.unfolded = vec![LISTS[1]];
        assert_eq!(choices(&panel(&st).1).len(), 5);
        // As long as nobody has read them there is nothing to open.
        st.line = None;
        let (top, ..) = panel(&st);
        assert!(arrows(&top).is_empty());
    }
    /// Where the rows under the devices lead. There is always the way to Discord, and never one that leads nowhere.
    #[test]
    fn one_calm_row_leads_to_the_connection() {
        crate::reel::on_stage();
        let mut st = example(0);
        crate::render::devices(&mut st, true);
        st.unfolded = vec![LISTS[0]];
        for (link, right, to) in [
            (Link::Out, Right::Unknown, Some(Joining::Start)),
            (Link::Stopped(Trouble::Expired), Right::Unknown, Some(Joining::Start)),
            (Link::On, Right::Missing, Some(Joining::More)),
            (Link::On, Right::Unknown, None),
            (Link::On, Right::Refused, None),
            (Link::Waiting, Right::Unknown, None),
        ] {
            (st.company.link, st.company.right) = (link, right);
            let (_, rest, _) = panel(&st);
            let leads: Vec<_> = rest.spots.iter().filter_map(|s| if let Act::Joining(j) = &s.act { Some(*j) } else { None }).collect();
            assert_eq!(leads, to.into_iter().collect::<Vec<_>>(), "{link:?} {right:?}");
            assert_eq!(rest.spots.iter().filter(|s| s.label == tr("Change the microphone in Discord")).count(), 1);
        }
        // Where Discord follows Windows there is nothing to ask for.
        crate::render::devices(&mut st, false);
        assert!(!panel(&st).1.spots.iter().any(|s| matches!(s.act, Act::Joining(_))));
    }
    #[test]
    fn the_whole_list_of_discord() {
        crate::reel::on_stage();
        let mut st = example(2);
        crate::render::devices(&mut st, true);
        crate::render::theirs(&mut st);
        for (n, many) in [(0, 5), (1, 6)] {
            st.unfolded = vec![LISTS[n]];
            let (_, rest, tall) = panel(&st);
            let all = choices(&rest);
            assert_eq!((all.len(), all.iter().filter(|c| c.2).count()), (many, 1));
            assert!(all[0].1 == DEFAULT && rest.spots.iter().any(|s| s.label == format!("{}, {}", tr("Default"), tr("The same as in Windows"))));
            assert!(rest.spots.iter().any(|s| s.label == tr("Your choice lasts until the end of the call.")));
            assert!(!rest.spots.iter().any(|s| matches!(s.act, Act::Joining(_)) || s.label == tr("Change the microphone in Discord")));
            // One that failed says so under its own list only.
            st.company.missed = Some(0);
            let (_, rest, more) = panel(&st);
            assert_eq!((choices(&rest).len(), more - tall), (many, if n == 0 { DEVICE } else { 0.0 }));
            st.company.missed = None;
        }
    }
    #[test]
    fn what_discord_says_is_shown_while_its_window_is_silent() {
        crate::reel::on_stage();
        let mut st = example(3);
        crate::render::call(&mut st, "old", 5);
        st.company.voice = Some(Voice { muted: true, deafened: false });
        assert!(super::super::bar::detail(&st, Island::Discord).contains(tr("microphone off")));
        // It can be seen and not pressed: only its window can do that.
        let (w, h) = size(&st, 900.0);
        let out = rehearse(&st, w, h, |ui| draw(ui, ui.p.area().inset(18.0, 18.0)));
        assert!(!out.spots.iter().any(|s| matches!(s.act, Act::Discord(..) | Act::HangUp(_))));
    }
    /// None of their names gets into what could be written down.
    #[test]
    fn nobody_is_printed() {
        crate::reel::on_stage();
        let st = example(25);
        let said = format!("{:?}{:?}", st.company, super::super::bar::call_key(&st));
        assert!(!said.contains("Alix") && !said.contains("Games") && !said.contains("cdn"), "{said}");
    }
    #[test]
    fn every_step_leads_on() {
        crate::reel::on_stage();
        let mut st = example(0);
        for (s, link) in Step::ALL
            .into_iter()
            .map(|s| (s, Link::Out))
            .chain([(Step::Allow, Link::Waiting), (Step::Allow, Link::On)])
            .chain(Trouble::ALL.into_iter().skip(1).map(|t| (Step::Allow, Link::Stopped(t))))
        {
            (st.company.guide, st.company.link) = (Some(Guide { more: s == Step::Allow && link == Link::On, ..Guide::at(s) }), link);
            let area = (880.0, 680.0);
            let out = rehearse(&st, area.0, area.1, |ui| super::super::settings::draw(ui, Page::Bar));
            let (r, tall) = out.body.unwrap();
            let out = rehearse(&st, r.w, tall, |ui| super::super::settings::body(ui, Page::Bar));
            let on = out.spots.iter().filter(|s| leads_on(&s.act) || matches!(s.act, Act::Submit(Field::DiscordId))).count();
            assert!(on > 0, "{s:?} {link:?} is a dead end");
        }
    }
    #[test]
    fn everything_is_explained() {
        for t in Trouble::ALL {
            let (title, text) = complaint(t);
            assert!(!text.is_empty() && (title.is_empty() == (t == Trouble::NotAnId)), "{t:?}");
        }
        for s in Step::ALL {
            assert!(!words(s).0.is_empty() && !words(s).1.is_empty() && !further(s).is_empty(), "{s:?}");
        }
    }
}
