// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The panel behind the cover in the bar when YouTube Music plays: the song, as large as there is room for it, or on top of
//! its words. What a browser does not tell, like the next songs, has no place here, so none is empty.
use super::home::{cover, timeline, transport_keys};
use super::{lyrics, spotify};
use crate::services::{self, Mark};
use crate::state::*;
use crate::ui::*;
use smooth_core::date::countdown;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::media::{Cmd, Repeat, Track};

const PAD: f32 = 18.0;
const COVER: f32 = 264.0;
const FOOT: f32 = 30.0;
/// The song above its words.
const HEAD: f32 = 100.0;
const KEYS: f32 = 32.0;
const HIGH: f32 = PAD + COVER + 18.0 + 24.0 + 20.0 + 14.0 + 16.0 + 10.0 + KEYS + 18.0 + FOOT + PAD;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let offer = if super::tube::offered(st) { super::tube::OFFER } else { 0.0 };
    (spotify::W, (HIGH + offer + super::tune::high(st)).min(ctx.h - 24.0))
}
/// What leads to the player, with its name.
pub fn open(st: &State) -> String {
    let name = st.track.as_ref().map(|t| st.player_name(&t.app, &t.title)).filter(|n| !n.is_empty());
    name.map_or_else(|| tr("Open the player").into(), |n| tr("Open {}").replace("{}", &n))
}

pub fn draw(ui: &mut Ui) {
    let all = ui.p.area();
    lyrics::wash(ui, all);
    frame(ui, all, false);
}
/// All but the words. Returns the room there is for them, if they are open.
pub fn frame(ui: &mut Ui, all: Rect, words: bool) -> Rect {
    let mut a = all.inset(PAD, PAD);
    let foot = a.cut_bottom(FOOT);
    footer(ui, foot);
    if !words && super::tube::offered(ui.st) {
        super::tube::offer(ui, a.cut_bottom(super::tube::OFFER));
    }
    let row = a.cut_bottom(super::tune::high(ui.st));
    super::tune::row(ui, row);
    if let Some(t) = &ui.st.track {
        if words {
            small(ui, t, a.cut_top(HEAD));
        } else {
            large(ui, t, a);
        }
    }
    a.cut_top(10.0);
    a.cut_bottom(4.0);
    a
}
/// Only the cover is the same thing with and without the words, and goes from one place to the other. The rest comes and
/// goes along with it: on their own ways the buttons would run across the title.
fn large(ui: &mut Ui, t: &Track, mut a: Rect) {
    // On a low screen the cover gives way, and nothing else.
    let side = COVER.min(a.h - (HIGH - 2.0 * PAD - FOOT - COVER));
    let top = a.cut_top(side);
    face(ui, t, top.center(side, side));
    let was = ui.unfold("large");
    others(ui, t, rect(top.right() - 30.0, top.y - 2.0, 32.0, 32.0));
    a.cut_top(18.0);
    names(ui, t, a.cut_top(44.0), true);
    a.cut_top(14.0);
    time(ui, t, a.cut_top(16.0));
    a.cut_top(10.0);
    keys(ui, t, a.cut_top(KEYS).center(232.0, KEYS));
    ui.leave(was);
}
fn small(ui: &mut Ui, t: &Track, mut a: Rect) {
    face(ui, t, a.cut_left(HEAD));
    let was = ui.unfold("small");
    a.cut_left(16.0);
    let mut top = a.cut_top(44.0);
    others(ui, t, top.cut_right(if t.others.is_empty() { 0.0 } else { 34.0 }).center(32.0, 32.0));
    names(ui, t, top, false);
    keys(ui, t, a.cut_bottom(KEYS));
    time(ui, t, a.center(a.w, 16.0));
    ui.leave(was);
}
/// The cover. It leads to where the music comes from.
fn face(ui: &mut Ui, t: &Track, r: Rect) {
    ui.spot(r, &open(ui.st), CARD, Act::ShowPlayer).detail = t.title.clone();
    cover(ui, t, r, CARD);
}
fn others(ui: &mut Ui, t: &Track, r: Rect) {
    if !t.others.is_empty() {
        ui.icon_button(r, g::CAST, tr("Choose another player"), Act::Media(Cmd::Other));
    }
}
/// Without an artist the title has the place for itself.
fn names(ui: &mut Ui, t: &Track, r: Rect, middle: bool) {
    let c = ui.c;
    let (big, two) = (if middle { 17.0 } else { 15.0 }, !t.artist.is_empty());
    let above = rect(r.x, r.y + if two { 0.0 } else { 10.0 }, r.w, 24.0);
    let below = rect(r.x, r.y + 24.0, r.w, 20.0);
    ui.begin(("names", middle), r);
    let text = |s: &str, r: Rect, size, weight, col| if middle { ui.center(s, r, size, weight, col) } else { ui.text(s, r, size, weight, col) };
    text(&t.title, above, big, 600, c.text);
    text(&t.artist, below, 13.0, 400, c.dim);
    ui.end();
    if ui.p.measure(&t.title, big, 600) > r.w || ui.p.measure(&t.artist, 13.0, 400) > r.w {
        let full = if two { format!("{} – {}", t.title, t.artist) } else { t.title.clone() };
        let way = open(ui.st);
        let s = ui.spot(r, &full, 8.0, Act::ShowPlayer);
        (s.tip, s.glow, s.detail) = (Some(full), None, way);
    }
}
/// How far it is. A stream has no end, and says so; what does not say how long it is has nothing here.
fn time(ui: &mut Ui, t: &Track, mut r: Rect) {
    let c = ui.c;
    if t.live {
        return ui.part("live", r, |ui| {
            let w = ui.p.measure(tr("Live"), 12.0, 600).ceil() + 14.0;
            let q = r.center(w, r.h);
            ui.p.circle(q.x + 3.0, q.cy(), 3.0, super::bar::line_color(ui.st));
            ui.text(tr("Live"), rect(q.x + 14.0, q.y, w, q.h), 12.0, 600, c.dim);
        });
    }
    if t.duration <= 0.0 {
        return;
    }
    let w = if t.duration >= 3600.0 { 52.0 } else { 38.0 };
    let (from, to) = (r.cut_left(w), r.cut_right(w));
    ui.begin("times", rect(from.x, from.y, to.right() - from.x, from.h));
    ui.live();
    ui.text(&countdown(t.now() as i64), from, 11.5, 400, c.dim);
    ui.right(&countdown(t.duration as i64), to, 11.5, 400, c.dim);
    ui.end();
    timeline(ui, t, r);
}
/// The buttons. Mixing and repeating stand at the ends if the player lets others do that; browsers do not so far.
fn keys(ui: &mut Ui, t: &Track, r: Rect) {
    transport_keys(ui, r, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
    let ends = [rect(r.x, r.y, KEYS, KEYS), rect(r.right() - KEYS, r.y, KEYS, KEYS)];
    let mix = t.shuffle.map(|on| (g::SHUFFLE, if on { tr("Shuffle: on") } else { tr("Shuffle: off") }, on, Cmd::Shuffle));
    let again = t.repeat.map(|how| {
        let (glyph, says) = super::bar::repeat(Some(how));
        (glyph, says, how != Repeat::Off, Cmd::Repeat)
    });
    for (r, what) in ends.into_iter().zip([mix, again]) {
        let Some((glyph, says, on, cmd)) = what else { continue };
        ui.part(("way", glyph), r, |ui| ui.p.icon(glyph, r, 15.0, if on { ui.c.accent } else { ui.c.dim }));
        ui.spot(r, says, soft(KEYS), Act::Media(cmd));
    }
}
/// Where it comes from, the words, and the way there.
fn footer(ui: &mut Ui, mut a: Rect) {
    super::sleeve::back(ui, &mut a);
    let mark = a.cut_left(24.0).center(24.0, 24.0);
    let tube = ui.st.tube();
    ui.part(("mark", tube), mark, |ui| match &ui.st.track {
        Some(_) if tube => services::draw(ui, Mark::YoutubeMusic, mark),
        Some(t) => ui.picture(&IconRef::App(ui.st.player_icon(&t.app, &t.title)), mark),
        None => {}
    });
    let door = lyrics::door_width(ui);
    let mut label = open(ui.st);
    if ui.p.measure(&label, 13.0, 600) + 28.0 > a.w - door - 14.0 {
        label = tr("Open the player").into();
    }
    let w = ui.p.measure(&label, 13.0, 600) + 28.0;
    ui.button(a.cut_right(w), None, &label, Kind::Quiet, Act::ShowPlayer);
    a.cut_right(4.0);
    lyrics::door(ui, a.cut_right(door), true);
}
