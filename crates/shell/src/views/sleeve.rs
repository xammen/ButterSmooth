// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The faces of the player, for who wants to see the song before its lists: the cover that ends in the ground, a page in
//! the colour of it, and a small one with a wave. All of them lead on to the words, the queue, the playlists and the
//! search, which are the panels there always were (`spotify.rs`, `player.rs`, `lyrics.rs`).
//!
//! Covers from Spotify are shown whole here too, with corners of 4 and nothing on top of them. What has no such rules may
//! reach the edge of the panel.
use super::bar::cover_color;
use super::home::cover;
use super::{lyrics, player};
use crate::services::{self, Mark};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::color::Color;
use smooth_core::config::Player;
use smooth_core::cover::{self as colours, sheet, BESIDE, READ};
use smooth_core::date::countdown;
use smooth_core::i18n::tr;
use smooth_core::music::{is_spotify, Link, Tab};
use smooth_core::{rect, Rect};
use smooth_platform::media::{Cmd, Repeat, Track};

const PAD: f32 = 18.0;
/// The cover.
const WIDE: f32 = 340.0;
/// A picture of a film, and what stands in place of one that is not there.
const FILM: f32 = 9.0 / 16.0;
const NONE: f32 = 168.0;
/// The colour.
const BROAD: f32 = 384.0;
const TITLE: f32 = 32.0;
const LINE: f32 = 43.0;
const SMALL: f32 = 132.0;
/// The wave.
const SLIM: f32 = 372.0;
const STAMP: f32 = 88.0;
const TIMES: f32 = 16.0;
const FOOT: f32 = 32.0;

/// Whether the panel shows a face now, and not a list or the words.
pub fn shown(st: &State) -> bool {
    st.face && !st.lyrics.open && st.cfg.look.player != Player::Plain && st.track.is_some()
}
fn ruled(st: &State) -> bool {
    st.track.as_ref().is_some_and(|t| is_spotify(&t.app))
}
/// How far down the picture on the first one goes, and how far it can be seen.
fn picture(st: &State) -> (f32, f32) {
    match &st.cover {
        None => (NONE, NONE),
        Some(_) if st.film() => (WIDE * FILM, WIDE * FILM + 4.0),
        Some(_) if ruled(st) => (PAD + WIDE - 2.0 * PAD, PAD + WIDE - 2.0 * PAD + 16.0),
        Some(_) => (WIDE, WIDE * 0.9),
    }
}
/// In how many lines the title stands on the second.
fn lines(sh: &Shared, t: &Track) -> f32 {
    if sh.measure(&t.title, TITLE, 700, None).0 > BROAD - 2.0 * PAD - 8.0 {
        2.0
    } else {
        1.0
    }
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let Some(t) = &st.track else { return (WIDE, WIDE) };
    let timed = if t.live || t.duration > 0.0 { TIMES } else { 0.0 };
    let (w, h) = match st.cfg.look.player {
        Player::Cover => (WIDE, picture(st).1 + 50.0 + 14.0 + timed + 12.0 + 48.0 + 12.0 + FOOT + 14.0),
        Player::Colour => (BROAD, PAD + lines(sh, t) * LINE + 26.0 + 18.0 + SMALL + 16.0 + FOOT + 14.0),
        _ => (SLIM, 16.0 + STAMP + 14.0 + if timed > 0.0 { timed + 14.0 } else { 0.0 } + 40.0 + 12.0 + FOOT + 12.0),
    };
    let offer = if super::tube::offered(st) { super::tube::OFFER } else { 0.0 };
    (w, (h + offer + super::tune::high(st)).min(ctx.h - 24.0))
}
pub fn key(st: &State) -> String {
    format!("face{:?}", st.cfg.look.player)
}

pub fn draw(ui: &mut Ui) {
    let Some(t) = &ui.st.track else { return };
    let all = ui.p.area();
    // The lists have names of their own for the same things: on the way to them the panel is what moves, and what is on it
    // changes its light. From face to face all of it goes along.
    ui.within("face", |ui| match ui.st.cfg.look.player {
        Player::Cover => with_cover(ui, t, all),
        Player::Colour => in_colour(ui, t, all),
        _ => with_wave(ui, t, all),
    })
}

/// The whole panel in one colour. By one name in all faces: from song to song, and from face to face, it changes its light.
fn ground(ui: &mut Ui, all: Rect, c: Color) {
    ui.plate("ground", all, PANEL, c);
}
/// So much of the colour of the cover as the words allow.
fn wash(ui: &Ui, most: f32) -> Color {
    let c = ui.c;
    let Some(Some(tint)) = cover_color(ui.st) else { return c.solid.alpha(0.0) };
    tint.alpha(colours::share(&[tint], c.solid, &[(c.text, READ), (c.dim, BESIDE)], most))
}

fn with_cover(ui: &mut Ui, t: &Track, all: Rect) {
    let (st, c) = (ui.st, ui.c);
    // The colour around a cover that has to be left alone is what makes a face of it.
    let around = if ruled(st) { wash(ui, 0.3) } else { c.solid.alpha(0.0) };
    ground(ui, all, around);
    let all = offer(ui, all, PAD + 4.0);
    let (high, end) = picture(st);
    // On a low screen it is the picture that gives way.
    let more = ui.p.area().h - all.h;
    let less = (size_of(st, ui) - more - all.h).max(0.0);
    let pic = rect(0.0, 0.0, all.w, high - less);
    match &st.cover {
        Some(_) if ruled(st) => {
            let r = rect(PAD, PAD, pic.w - 2.0 * PAD, pic.h - PAD);
            cover(ui, t, r.center(r.w.min(r.h), r.h), CARD);
        }
        // A film is shown as wide as it is.
        Some(k) => {
            let from = if st.film() { 0.55 } else { 0.42 };
            // It is the largest thing here, and the time below it changes every second.
            ui.backdrop(Backdrop { map: k.1.clone(), r: pic, much: 1.0, end: (from, 0.89) });
        }
        None => cover(ui, t, pic.center(112.0, 112.0).offset(0.0, 8.0), CARD),
    }
    ui.spot(pic, &player::open(st), PANEL, Act::ShowPlayer).glow = None;
    let mut a = all.inset(PAD + 4.0, 0.0);
    a.cut_top(end - less);
    let r = a.cut_top(50.0);
    names(ui, t, r, 20.0, Align::Left);
    a.cut_top(14.0);
    if time(ui, t, a.cut_top(TIMES)) {
        a.cut_top(12.0);
    }
    let row = a.cut_top(48.0);
    keys(ui, t, row.center(168.0, 48.0), 48.0, 40.0);
    ends(ui, t, [rect(row.x - 8.0, row.y, 36.0, 48.0), rect(row.right() - 28.0, row.y, 36.0, 48.0)]);
    foot(ui, t, all, false);
}
fn size_of(st: &State, ui: &Ui) -> f32 {
    size(st, ui.p.shared(), Ctx { h: f32::MAX, ..ui.ctx }).1
}

fn in_colour(ui: &mut Ui, t: &Track, all: Rect) {
    let was = ui.c;
    // A grey cover, or none, has no colour to give: then it is the card of the theme.
    let shade = match cover_color(ui.st) {
        Some(Some(c)) => {
            let s = sheet(c);
            ui.c.dark = s.ink.luminance() > 0.5;
            (ui.c.text, ui.c.dim, ui.c.faint, ui.c.track, ui.c.accent, ui.c.level) = (s.ink, s.quiet, s.quiet, s.track, s.ink, s.ink);
            ui.c.on_text = s.ground;
            s.ground
        }
        _ => was.card,
    };
    ground(ui, all, shade);
    (ui.c.primary, ui.c.on_primary, ui.c.card, ui.c.solid) = (ui.c.text, ui.c.on_text, ui.c.track, shade);
    let all = offer(ui, all, PAD + 4.0);
    let mut a = all.inset(PAD + 4.0, PAD);
    let n = lines(ui.p.shared(), t);
    let title = a.cut_top(n * LINE);
    let c = ui.c;
    ui.part("title", title, |ui| {
        let style = TextStyle { size: TITLE, weight: 700, align: Align::Left, color: c.text, wrap: n > 1.0 };
        ui.p.text(&t.title, rect(title.x - 1.0, title.y - 2.0, title.w + 2.0, title.h + 4.0), style);
    });
    let by = a.cut_top(26.0);
    ui.part("artist", by, |ui| ui.text(&t.artist, by, 15.0, 400, c.dim));
    full(ui, t, rect(title.x, title.y, title.w, title.h + by.h), ui.p.measure(&t.title, TITLE, 700) > title.w * n * 0.94);
    a.cut_top(18.0);
    let mut row = a.cut_top(SMALL);
    // Whole, and as round as it may be, at the same distance from the edge as the words.
    let pic = row.cut_right(SMALL);
    cover(ui, t, pic, CARD);
    ui.spot(pic, &player::open(ui.st), cover_corner(t), Act::ShowPlayer).detail = t.title.clone();
    row.cut_right(24.0);
    let big = row.cut_top(72.0);
    round(ui, t, rect(big.x, big.y, 72.0, 72.0), 26.0);
    let mut x = big.x + 72.0 + 10.0;
    for (gl, l, cmd) in [(g::PREV, tr("Previous"), t.can_prev.then_some(Cmd::Prev)), (g::NEXT, tr("Next"), t.can_next.then_some(Cmd::Next))] {
        if let Some(cmd) = cmd {
            key_sign(ui, rect(x, big.cy() - 20.0, 40.0, 40.0), gl, l, cmd);
            x += 42.0;
        }
    }
    time(ui, t, row.cut_bottom(TIMES));
    foot(ui, t, all, true);
    ui.c = was;
}

fn with_wave(ui: &mut Ui, t: &Track, all: Rect) {
    let tint = wash(ui, 0.12);
    ground(ui, all, tint);
    let all = offer(ui, all, 16.0);
    let mut a = all.inset(16.0, 16.0);
    let mut top = a.cut_top(STAMP);
    let pic = top.cut_left(STAMP);
    cover(ui, t, pic, inner_corner());
    ui.spot(pic, &player::open(ui.st), cover_corner(t), Act::ShowPlayer).detail = t.title.clone();
    top.cut_left(16.0);
    let wave = top.cut_right(34.0);
    top.cut_right(10.0);
    names(ui, t, top.center(top.w, 48.0), 18.0, Align::Left);
    // It rests with the music, and where Windows shows no animations.
    ui.out.wave = Some((rect(wave.x + 2.0, wave.cy() - 14.0, 30.0, 28.0), super::bar::line_color(ui.st)));
    a.cut_top(14.0);
    if time(ui, t, a.cut_top(TIMES)) {
        a.cut_top(14.0);
    }
    let row = a.cut_top(40.0);
    let c = ui.c;
    let side = 48.0;
    let pill = rect(row.x + side, row.y, row.w - 2.0 * side, row.h);
    ui.plate("toggle", pill, row.h / 2.0, c.track);
    let sign = if t.playing { g::PAUSE } else { g::PLAY };
    let at = pill.center(SIGN, SIGN);
    ui.part("sign", at, |ui| ui.p.icon(sign, at, 16.0, c.text));
    ui.spot(pill, if t.playing { tr("Pause") } else { tr("Play") }, row.h / 2.0, Act::Media(Cmd::Toggle));
    if t.can_prev {
        key_sign(ui, rect(row.x, row.y, 40.0, 40.0), g::PREV, tr("Previous"), Cmd::Prev);
    }
    if t.can_next {
        key_sign(ui, rect(row.right() - 40.0, row.y, 40.0, 40.0), g::NEXT, tr("Next"), Cmd::Next);
    }
    foot(ui, t, all, true);
}
/// Of a cover 16 units from the edge of the panel.
fn inner_corner() -> f32 {
    smooth_core::inner(PANEL, 16.0)
}
fn cover_corner(t: &Track) -> f32 {
    super::home::cover_round(&t.app, CARD)
}

/// The title and who plays it. Without an artist the title has the place for itself.
fn names(ui: &mut Ui, t: &Track, r: Rect, size: f32, align: Align) {
    let c = ui.c;
    let two = !t.artist.is_empty();
    let high = size * 1.4;
    let q = r.center(r.w, if two { high + 21.0 } else { high });
    ui.begin("names", r);
    let style = |size, weight, color| TextStyle { size, weight, align, color, wrap: false };
    ui.p.text_fading(&t.title, rect(q.x, q.y, q.w, high), style(size, 600, c.text), 28.0);
    ui.p.text_fading(&t.artist, rect(q.x, q.y + high, q.w, 21.0), style(14.0, 400, c.dim), 28.0);
    ui.end();
    let long = ui.p.measure(&t.title, size, 600) > r.w || ui.p.measure(&t.artist, 14.0, 400) > r.w;
    full(ui, t, r, long);
}
/// What does not fit is said by a tip.
fn full(ui: &mut Ui, t: &Track, r: Rect, long: bool) {
    if long {
        let says = if t.artist.is_empty() { t.title.clone() } else { format!("{} – {}", t.title, t.artist) };
        let way = player::open(ui.st);
        let s = ui.spot(r, &says, 8.0, Act::ShowPlayer);
        (s.tip, s.glow, s.detail) = (Some(says), None, way);
    }
}
/// How far it is, in the colours of the face. A stream says that it is one, and what does not tell its length has nothing here.
fn time(ui: &mut Ui, t: &Track, mut r: Rect) -> bool {
    let c = ui.c;
    if t.live {
        ui.part("live", r, |ui| {
            ui.p.circle(r.x + 4.0, r.cy(), 3.5, c.text);
            ui.text(tr("Live"), rect(r.x + 15.0, r.y, r.w, r.h), 13.0, 600, c.dim);
        });
        return true;
    }
    if t.duration <= 0.0 {
        return false;
    }
    let w = if t.duration >= 3600.0 { 56.0 } else { 40.0 };
    let (from, to) = (r.cut_left(w), r.cut_right(w));
    ui.begin("times", rect(from.x, from.y, to.right() - from.x, from.h));
    ui.live();
    ui.text(&countdown(t.now() as i64), from, 12.0, 400, c.dim);
    ui.right(&countdown(t.duration as i64), to, 12.0, 400, c.dim);
    ui.end();
    let bar = rect(r.x, r.cy() - 2.0, r.w, 4.0);
    let v = (t.now() / t.duration).clamp(0.0, 1.0) as f32;
    ui.begin("line", rect(r.x - 6.0, r.y, r.w + 12.0, r.h));
    ui.live();
    ui.p.fill(bar, 2.0, c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, c.text);
    if t.can_seek {
        ui.p.circle(bar.x + bar.w * v, bar.cy(), 5.0, c.text);
    }
    ui.end();
    if t.can_seek {
        let s = ui.spot(r, tr("Position"), 0.0, Act::Slide(Slide::Seek));
        (s.role, s.glow, s.value) = (Role::Slider, None, v);
    }
    true
}
/// The round button in the colour of the words.
fn round(ui: &mut Ui, t: &Track, r: Rect, sign: f32) {
    let c = ui.c;
    ui.plate("toggle", r, r.h / 2.0, c.text);
    let gl = if t.playing { g::PAUSE } else { g::PLAY };
    let at = r.center(SIGN, SIGN);
    ui.part("sign", at, |ui| ui.p.icon(gl, at, sign, c.on_text));
    ui.spot(r, if t.playing { tr("Pause") } else { tr("Play") }, r.h / 2.0, Act::Media(Cmd::Toggle));
}
fn key_sign(ui: &mut Ui, r: Rect, gl: char, label: &str, cmd: Cmd) {
    ui.part(("key", gl), r, |ui| ui.p.icon(gl, r, 18.0, ui.c.text));
    ui.spot(r, label, soft(r.h), Act::Media(cmd));
}
/// The three in the middle. What the player does not offer leaves its place empty.
fn keys(ui: &mut Ui, t: &Track, r: Rect, big: f32, small: f32) {
    round(ui, t, r.center(big, big), 19.0);
    if t.can_prev {
        key_sign(ui, rect(r.x, r.cy() - small / 2.0, small, small), g::PREV, tr("Previous"), Cmd::Prev);
    }
    if t.can_next {
        key_sign(ui, rect(r.right() - small, r.cy() - small / 2.0, small, small), g::NEXT, tr("Next"), Cmd::Next);
    }
}
/// Mixing and repeating, if others may do that.
fn ways(t: &Track) -> [Option<(char, &'static str, bool, Cmd)>; 2] {
    let mix = t.shuffle.map(|on| (g::SHUFFLE, if on { tr("Shuffle: on") } else { tr("Shuffle: off") }, on, Cmd::Shuffle));
    let again = t.repeat.map(|how| {
        let (glyph, says) = super::bar::repeat(Some(how));
        (glyph, says, how != Repeat::Off, Cmd::Repeat)
    });
    [mix, again]
}
fn way(ui: &mut Ui, r: Rect, (glyph, says, on, cmd): (char, &'static str, bool, Cmd)) {
    let c = ui.c;
    ui.part(("way", glyph), r, |ui| {
        ui.p.icon(glyph, r, 15.0, if on { c.text } else { c.dim });
        if on {
            // Between two signs so alike it is this that says which.
            ui.p.circle(r.cx(), r.cy() + 13.0, 2.0, c.text);
        }
    });
    let s = ui.spot(r, says, soft(r.w.min(r.h)), Act::Media(cmd));
    (s.role, s.tip) = (Role::Toggle(on), Some(says.into()));
}
fn ends(ui: &mut Ui, t: &Track, at: [Rect; 2]) {
    for (r, what) in at.into_iter().zip(ways(t)) {
        if let Some(w) = what {
            way(ui, r.center(36.0, 36.0), w);
        }
    }
}
/// How loud it is, and the row that offers our extension, above the foot. All that is above them, and the foot, stand as they
/// always do: returned is the panel without the two. `side`: where the words of this face begin.
fn offer(ui: &mut Ui, mut all: Rect, side: f32) -> Rect {
    let (offered, high) = (super::tube::offered(ui.st), super::tune::high(ui.st));
    let y = all.bottom() - FOOT - 12.0 - 5.0 - high - if offered { super::tube::OFFER } else { 0.0 };
    super::tune::row(ui, rect(all.x + side, y, all.w - 2.0 * side, high));
    if !offered {
        all.h -= high;
        return all;
    }
    let y = all.bottom() - FOOT - 12.0 - 8.0 - super::tube::OFFER + 4.0;
    super::tube::offer(ui, rect(all.x + 16.0, y, all.w - 32.0, super::tube::OFFER));
    rect(all.x, all.y, all.w, all.h - super::tube::OFFER - high)
}
/// Where it comes from, and the way to all the rest. `both`: mixing and repeating are here too.
fn foot(ui: &mut Ui, t: &Track, all: Rect, both: bool) {
    let st = ui.st;
    let mut a = rect(all.x + 16.0, ui.p.area().bottom() - FOOT - 12.0, all.w - 32.0, FOOT);
    let mark = a.cut_left(30.0).center(22.0, 22.0);
    let (tube, ruled) = (st.tube(), ruled(st));
    ui.part(("mark", tube, ruled), mark, |ui| {
        if tube {
            services::draw(ui, Mark::YoutubeMusic, mark);
        } else {
            ui.picture(&IconRef::App(st.player_icon(&t.app, &t.title)), mark);
        }
    });
    let open = player::open(st);
    ui.spot(mark.inset(-5.0, -5.0), &open, soft(32.0), Act::ShowPlayer).tip = Some(open.clone());
    let mut cut = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui, Rect)| f(ui, a.cut_right(34.0).center(32.0, 32.0));
    if !t.others.is_empty() {
        cut(ui, &mut |ui, r| ui.icon_button(r, g::CAST, tr("Choose another player"), Act::Media(Cmd::Other)).tip = Some(tr("Choose another player").into()));
    }
    // Who has not connected anything yet finds the way to that behind the queue.
    let lists = if st.songs().link == Link::On && st.mini {
        &[(g::SEARCH, tr("Search"), Tab::Search), (PLAYLISTS, tr("Playlists"), Tab::Playlists), (g::QUEUE, tr("Up next"), Tab::Next)][..]
    } else if st.mini || super::tube::offered(st) {
        &[(g::QUEUE, tr("Up next"), Tab::Next)][..]
    } else {
        &[]
    };
    for (gl, l, tab) in lists {
        cut(ui, &mut |ui, r| ui.icon_button(r, *gl, l, Act::SongTab(*tab)).tip = Some((*l).into()));
    }
    cut(ui, &mut |ui, r| lyrics::door(ui, r, false));
    if both {
        for w in ways(t).into_iter().rev().flatten() {
            cut(ui, &mut |ui, r| way(ui, r, w.clone()));
        }
    }
}
/// The place of the sign on the button that plays. As large on every face, however wide the button is, so from one face to
/// another there is one sign on its way and not two.
const SIGN: f32 = 48.0;
const PLAYLISTS: char = '\u{E8F1}';
/// The way back to the face, before the foot of the lists.
pub fn back(ui: &mut Ui, a: &mut Rect) {
    let st = ui.st;
    if st.cfg.look.player == Player::Plain || st.lyrics.open || st.track.is_none() {
        return;
    }
    let r = a.cut_left(30.0);
    a.cut_left(6.0);
    let l = tr("Back to the song");
    ui.icon_button(r.offset(-4.0, 0.0), g::LEFT, l, Act::Face).tip = Some(l.into());
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::views;
    use smooth_core::config::{Island, Width};

    pub(in crate::views) fn page(name: &str, h: f32) -> (State, (f32, f32), Out, Out) {
        let gfx = smooth_compose::Gfx::new().unwrap();
        let mut st = crate::render::demo(true, None, None);
        let what = crate::render::pick(&mut st, name).unwrap_or_else(|| panic!("no {name}")).remove(0);
        let ctx = Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h, widths: [Width::Wide; Island::Tools as usize + 1], room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let size = views::size(&st, &gfx.shared, ctx, &what);
        let see = |r: (f32, f32), f: &dyn Fn(&mut Ui)| {
            let mut out = Out::default();
            gfx.rehearse(r.0, r.1, 1.0, rect(0.0, 0.0, r.0, r.1), |p| {
                let mut ui = Ui::new(p, &st, ctx);
                f(&mut ui);
                out = ui.done();
            })
            .unwrap();
            out
        };
        let head = see(size, &|ui| views::draw(ui, &what));
        let body = head.body.map_or(Out::default(), |b| see((b.0.w, b.1), &|ui| views::body(ui, &what)));
        (st, size, head, body)
    }
    /// Whatever plays, on every face it can be stopped, and from every face there is a way to the words and to the lists.
    #[test]
    fn every_face_leads_everywhere() {
        crate::reel::on_stage();
        for face in ["cover", "colour", "wave"] {
            for what in ["", "-spotify", "-tube", "-film", "-bare", "-grey", "-live", "-long", "-ends-others", "-spotify-ends-long-others", "-offer"] {
                for h in [1080.0, 560.0] {
                    let name = match (what, face) {
                        ("-offer", "cover") => "web-offer".into(),
                        ("-offer", _) => format!("web-offer-{face}"),
                        _ => format!("face-{face}{what}"),
                    };
                    let (st, (w, tall), out, _) = page(&name, h);
                    assert!(shown(&st) && tall <= h - 24.0, "{name}");
                    let has = |f: fn(&Act) -> bool| out.spots.iter().any(|s| f(&s.act));
                    assert!(has(|a| matches!(a, Act::Media(Cmd::Toggle))) && has(|a| matches!(a, Act::ShowPlayer)), "{name}");
                    assert_eq!(has(|a| matches!(a, Act::SongTab(Tab::Next))), what.contains("spotify") || what == "-offer", "{name}");
                    assert_eq!(has(|a| matches!(a, Act::SongTab(Tab::Playlists))), what.contains("spotify"), "{name}");
                    assert_eq!(has(|a| matches!(a, Act::Tubing(crate::state::Tubing::Start))), what == "-offer", "{name}");
                    assert_eq!(out.wave.is_some(), face == "wave", "{name}");
                    for s in &out.spots {
                        assert!(s.r.x >= 0.0 && s.r.y >= 0.0 && s.r.right() <= w && s.r.bottom() <= tall, "{name}: {} at {:?} of {w} x {tall}", s.label, s.r);
                        assert!(!s.label.is_empty(), "{name}");
                    }
                    // No two of its buttons lie on each other.
                    let keys: Vec<_> = out.spots.iter().filter(|s| matches!(s.act, Act::Media(_) | Act::SongTab(_))).collect();
                    for (i, a) in keys.iter().enumerate() {
                        for b in &keys[i + 1..] {
                            let apart = a.r.right() <= b.r.x + 0.5 || b.r.right() <= a.r.x + 0.5 || a.r.bottom() <= b.r.y + 0.5 || b.r.bottom() <= a.r.y + 0.5;
                            assert!(apart, "{name}: {} and {}", a.label, b.label);
                        }
                    }
                }
            }
        }
    }
    /// The help is what counts then: at 200 % many a screen is only 540 high.
    #[test]
    fn the_guide_fits_on_a_low_screen() {
        crate::reel::on_stage();
        for name in ["web-paste-help", "web-drop", "web-drop-missed", "web-drop-off-edge", "web-met"] {
            for h in [1080.0, 540.0] {
                let (_, (w, tall), out, _) = page(name, h);
                assert!(tall <= h - 24.0 && !out.spots.is_empty() | (name == "web-met"), "{name}");
                assert!(name == "web-met" || out.peek.is_some() == (h > 600.0 || name == "web-drop" || name == "web-paste-help"), "{name} at {h}");
                for s in &out.spots {
                    assert!(s.r.x >= 0.0 && s.r.y >= 0.0 && s.r.right() <= w && s.r.bottom() <= tall, "{name}: {} at {:?} of {w} x {tall}", s.label, s.r);
                }
            }
        }
    }
    #[test]
    fn the_lists_lead_back_to_a_face_only_if_there_is_one() {
        crate::reel::on_stage();
        let gfx = smooth_compose::Gfx::new().unwrap();
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, "spotify-queue").unwrap();
        for (player, leads) in [(Player::Plain, false), (Player::Cover, true)] {
            (st.cfg.look.player, st.face) = (player, false);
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
            let (w, h) = views::size(&st, &gfx.shared, ctx, &What::Player);
            let mut back = 0;
            gfx.rehearse(w, h, 1.0, rect(0.0, 0.0, w, h), |p| {
                let mut ui = Ui::new(p, &st, ctx);
                views::draw(&mut ui, &What::Player);
                back = ui.done().spots.iter().filter(|s| matches!(s.act, Act::Face)).count();
            })
            .unwrap();
            assert_eq!(back, leads as usize);
        }
    }
}
