// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What somebody puts over Start: the choice among the settings, and the page where they cut it by hand. The frame there is
//! the top of Start itself, as large as it is, with everything that is written on it.
use super::settings::{List, ROW_PAD};
use crate::backs::{says, Back, Crop};
use crate::canvas::{Bench, Show};
use crate::state::*;
use crate::ui::*;
use smooth_core::backdrop::{self as plan, End, Ink, Own, Part};
use smooth_core::color::Color;
use smooth_core::config::{Band, Config};
use smooth_core::date::minutes;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use std::rc::Rc;

// The choice.

/// How wide one of them is at least, and how high the words under it are.
const LEAST: f32 = 168.0;
const NAME: f32 = 28.0;
const BETWEEN: f32 = 8.0;

pub(super) fn choose(l: &mut List) {
    const HEAD: f32 = 58.0;
    let st = l.ui.st;
    let (own, c) = (&st.backs.all, l.ui.c);
    let more = own.len() < plan::MOST;
    let wide = l.a.w - 2.0 * ROW_PAD + BETWEEN;
    let cols = (wide / (LEAST + BETWEEN)).floor().max(2.0) as usize;
    let w = wide / cols as f32 - BETWEEN;
    let high = (w - 8.0) * plan::H / plan::W + 8.0 + NAME;
    let count = 2 + own.len() + more as usize;
    let rows = count.div_ceil(cols);
    let title = tr("At the top of Start");
    if let Some(r) = l.slot(title, HEAD + rows as f32 * (high + BETWEEN) + ROW_PAD - BETWEEN) {
        let ui = &mut *l.ui;
        let mut q = r.inset(ROW_PAD, 0.0);
        let head = q.cut_top(HEAD);
        ui.part(("row", title), head, |ui| {
            ui.text(title, rect(head.x, head.y + 9.0, head.w, 20.0), 13.5, 400, c.text);
            ui.text(tr("Drop your pictures, videos and GIFs here, or paste them"), rect(head.x, head.y + 29.0, head.w, 18.0), 12.0, 400, c.dim);
        });
        let cell = |i: usize| rect(q.x + (i % cols) as f32 * (w + BETWEEN), q.y + (i / cols) as f32 * (high + BETWEEN), w, high);
        let worn = st.wearing().map(|o| o.id.clone());
        let on = match (&st.cfg.search.band, &worn) {
            (_, Some(id)) => 2 + own.iter().position(|o| o.id == *id).unwrap_or(0),
            (Band::None, _) => 1,
            _ => 0,
        };
        ui.within(title, |ui| {
            ui.light("chosen", q, cell(on), 14.0, c.track);
            let set = |b: Band| Act::Set(Rc::new(move |c: &mut Config| (c.search.band, c.search.band_daily) = (b.clone(), false)));
            for (i, (b, name)) in [(Band::Wallpaper, tr("Your wallpaper")), (Band::None, tr("No picture"))].into_iter().enumerate() {
                let r = cell(i);
                let paper = st.wallpaper.clone().filter(|_| b == Band::Wallpaper);
                // Without a picture it is the plain panel with the time on it, and the field where it is in Start.
                let plain = b == Band::None;
                tile(ui, ("kind", i), r, name, on == i, plain.then_some(c.text), |ui, p| {
                    ui.p.fill(p, 10.0, if plain { c.solid } else { c.well });
                    if plain {
                        let k = p.w / plan::W;
                        ui.p.fill(rect(p.x + 18.0 * k, p.bottom() - 52.0 * k, p.w - 36.0 * k, 36.0 * k), 9.0 * k, c.raised);
                        ui.p.stroke(p, 10.0, 1.0, c.line);
                    }
                    if let Some(m) = &paper {
                        ui.p.image_ending(m, p, 10.0, 0.75, (0.3, 1.0));
                    }
                });
                let s = ui.spot(r, name, 14.0, set(b));
                (s.role, s.detail) = (Role::Radio(on == i), title.into());
            }
            for (i, o) in own.iter().enumerate() {
                mine(ui, cell(2 + i), o, on == 2 + i);
            }
            if more {
                let r = cell(count - 1);
                let over = st.backs.over;
                let label = if over { tr("Drop it here") } else { tr("Add…") };
                tile(ui, ("add", over), r, label, false, None, |ui, p| {
                    ui.p.fill(p, 10.0, if over { c.accent.alpha(0.22) } else { c.well });
                    if over {
                        ui.p.stroke(p, 10.0, 1.5, c.accent);
                    }
                    ui.p.icon(g::ADD, p, 17.0, if over { c.accent } else { c.dim });
                });
                ui.spot(r, tr("Add…"), 14.0, Act::Back(Back::Add)).detail = title.into();
            }
        });
    }
    if let Some((why, name)) = &st.backs.said {
        l.says(says(*why), name);
    }
    if own.len() > 1 {
        let change = |c: &mut Config| {
            c.search.band_daily ^= true;
        };
        let first = own[0].id.clone();
        let on = st.cfg.search.band_daily && matches!(st.cfg.search.band, Band::Own(_));
        // Whoever wants another one every day wants one of these.
        let act = Act::Set(Rc::new(move |c: &mut Config| {
            if !matches!(c.search.band, Band::Own(_)) {
                (c.search.band, c.search.band_daily) = (Band::Own(first.clone()), false);
            }
            change(c)
        }));
        l.switch(tr("Another one each day"), "", on, act);
    }
}
/// A picture with a name under it.
fn tile(ui: &mut Ui, key: impl std::hash::Hash, r: Rect, name: &str, on: bool, ink: Option<Color>, f: impl FnOnce(&mut Ui, Rect)) {
    let c = ui.c;
    let p = rect(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - NAME - 4.0);
    let word = rect(r.x + 8.0, r.bottom() - NAME + 5.0, r.w - 16.0, 18.0);
    ui.part(key, r, |ui| {
        f(ui, p);
        if let Some(col) = ink {
            // As it looks in Start, only smaller.
            ui.text(&ui.st.clock(minutes(ui.st.now)), rect(p.x + 8.0, p.y + 4.0, p.w - 40.0, 18.0), 13.0, 600, col);
        }
        ui.center(name, word, 12.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
    });
}
fn mine(ui: &mut Ui, r: Rect, o: &Own, on: bool) {
    let (st, c) = (ui.st, ui.c);
    let making = st.backs.making.get(&o.id).copied();
    let path = o.still(&crate::backs::folder());
    let map = st.backs.fresh.get(&o.id).cloned().or_else(|| st.icon(&format!("{}{}", crate::icons::BACK, path.to_string_lossy())));
    let says = if making.is_some() { tr("Being prepared…") } else { &o.name };
    let p = rect(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - NAME - 4.0);
    ui.within(("own", &o.id), |ui| {
        tile(ui, ("picture", o.turn), r, says, on, Some(o.veil.ink.color()), |ui, p| {
            match &map {
                Some(m) => ui.p.image(m, p, 10.0, 1.0),
                None => ui.p.fill(p, 10.0, c.well),
            }
            if o.film && making.is_none() {
                let at = rect(p.right() - 25.0, p.bottom() - 25.0, 18.0, 18.0);
                ui.p.circle(at.cx(), at.cy(), 9.0, Color::BLACK.alpha(0.5)); // typed: on a picture
                ui.p.icon(g::PLAY, at.offset(0.5, 0.0), 7.5, Color::WHITE); // typed: on a picture
            }
        });
        if let Some(done) = making {
            let line = rect(p.x + 10.0, p.bottom() - 11.0, p.w - 20.0, 3.0);
            ui.begin("done", line);
            ui.live();
            ui.p.fill(line, 1.5, Color::BLACK.alpha(0.4)); // typed: on a picture
            ui.p.fill(rect(line.x, line.y, line.w * done.clamp(0.03, 1.0), line.h), 1.5, Color::WHITE); // typed: on a picture
            ui.end();
        }
        let of = ui.out.spots.len();
        let s = ui.spot(r, &o.name, 14.0, Act::Back(Back::Wear(o.id.clone())));
        (s.role, s.detail) = (Role::Radio(on), if making.is_some() { says.into() } else { tr("At the top of Start").into() });
        if making.is_some() {
            return;
        }
        s.alt = Act::Open(What::Menu(Menu::Back(o.id.clone())));
        for (i, (glyph, label, act)) in [(g::CLOSE, tr("Remove"), Back::Remove(o.id.clone())), (g::EDIT, tr("Crop again"), Back::Recut(o.id.clone()))].into_iter().enumerate() {
            let k = rect(p.right() - 28.0 - i as f32 * 27.0, p.y + 4.0, 24.0, 24.0);
            let at = ui.out.spots.len();
            let s = ui.spot(k, label, 12.0, Act::Back(act));
            (s.detail, s.tip) = (o.name.clone(), Some(label.into()));
            ui.out.reveals.push(Reveal { of, at, glyph, look: Look::Plain });
        }
    });
}

// The cut.

/// One after another is another page.
pub fn key(st: &State) -> String {
    st.backs.crop.as_ref().map_or("Crop".into(), |c| format!("Crop{}", c.n()))
}
/// How high the row of pictures is, and as wide as this the chosen part always is.
const STRIP: f32 = 46.0;
const THIN: f32 = 56.0;
const HOLD: f32 = 13.0;
/// How many seconds the pointer goes with each unit.
pub fn step(secs: f32, end: End) -> f32 {
    let all = secs / plan::W;
    // In a long film the ends go slowly enough to be put somewhere.
    if end == End::Both {
        all
    } else {
        all.min(0.12)
    }
}
/// Where the part is on a row this wide.
fn chosen(row: Rect, part: Part, secs: f32) -> Rect {
    let k = row.w / secs.max(0.01);
    let w = (part.secs() * k).max(THIN).min(row.w);
    let mid = row.x + (part.from + part.to) / 2.0 * k;
    rect((mid - w / 2.0).clamp(row.x, row.right() - w), row.y, w, row.h)
}
fn time(secs: f32) -> String {
    let tenths = (secs * 10.0).round() as u32;
    let (m, s, t) = (tenths / 600, tenths / 10 % 60, tenths % 10);
    if t == 0 {
        format!("{m}:{s:02}")
    } else {
        format!("{m}:{s:02}{}{t}", if smooth_core::i18n::decimal_comma() { ',' } else { '.' })
    }
}

fn length(secs: f32) -> String {
    let s = format!("{}", (secs * 10.0).round() / 10.0);
    if smooth_core::i18n::decimal_comma() {
        s.replace('.', ",")
    } else {
        s
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    // It lies under the page it is reached from.
    ui.out.place.1 = Page::Search as i32 * 100 + 1;
    let all = ui.p.area();
    let mut a = all.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.icon_button(head.cut_right(38.0).center(32.0, 32.0), g::MINIMIZE, tr("Minimize"), Act::Minimize);
    ui.back(head.cut_left(34.0), tr("Back"), Act::Back(Back::Leave));
    let Some(crop) = &st.backs.crop else { return };
    let title = tr("Crop");
    let w = ui.p.measure(title, 20.0, 600).ceil() + 12.0;
    let t = head.cut_left(w);
    ui.part("title", t, |ui| ui.text(title, t, 20.0, 600, c.text));
    ui.part("name", head, |ui| ui.text(&crop.own.name, rect(head.x, head.y + 3.0, head.w - 12.0, head.h - 3.0), 13.0, 400, c.dim));
    let film = crop.info.map_or(crop.own.film, |i| i.film);
    let (r, panel, a) = places(a, crop.size(), film);
    let k = r.w / plan::W;
    if let Some(why) = crop.why {
        return cannot(ui, panel, says(why), &crop.own.name);
    }
    let ready = crop.still.is_some();
    let ink = if ready {
        crop.veil.ink
    } else if c.dark {
        Ink::Light
    } else {
        Ink::Dark
    };
    let mut a = a;
    let hint = a.cut_top(HINT);
    let line = a.cut_top(ZOOM).center(300.0f32.min(a.w - 80.0), 28.0);
    let strip_at = film.then(|| {
        a.cut_top(GAP);
        a.cut_top(STRIP)
    });
    let mut foot = a.cut_bottom(FOOT);
    ui.show(Show {
        r,
        end: plan::END,
        still: crop.still.clone(),
        film: crop.reel.clone(),
        veil: crop.veil,
        cut: crop.own.cut,
        size: crop.size(),
        bench: Some(Bench { room: all, panel, solid: c.solid }),
        round: strip_at.map(|r| (chosen(r, crop.own.part, crop.secs()).inset(HOLD + 1.0, 3.0), crop.own.part)),
    });
    super::band::sample(ui, r, k, ink);
    // On a dark picture it would be lost without an edge.
    ui.part("edge", panel, |ui| ui.p.stroke(panel, PANEL * k, 1.0, c.text.alpha(0.16)));
    if !ready {
        ui.whirl("reading", r.offset(0.0, 16.0 * k), 20.0, c.dim, true);
    } else {
        let s = ui.spot(r, tr("Your picture"), PANEL * k, Act::Back(Back::Read));
        (s.glow, s.help) = (None, tr("Drag it to move it, turn the wheel to go closer").into());
    }
    ui.part("hint", hint, |ui| ui.center(tr("Drag it to move it, turn the wheel to go closer"), hint, 12.0, 400, c.dim));
    // How close it is.
    for (glyph, label, q, by) in [('\u{E738}', tr("Further away"), rect(line.x - 34.0, line.y, 28.0, 28.0), 1.0 / 1.25), (g::ADD, tr("Closer"), rect(line.right() + 6.0, line.y, 28.0, 28.0), 1.25)] {
        ui.part(("zoom", glyph), q, |ui| ui.p.icon(glyph, q, 12.0, c.dim));
        ui.spot(q, label, 14.0, Act::Back(Back::Closer(by)));
    }
    let v = crop.own.cut.zoom.max(1.0).ln() / plan::CLOSEST.ln();
    ui.line_slider(line, v, tr("Zoom"), Slide::Zoom);
    if let Some(r) = strip_at {
        strip(ui, crop, r);
    }
    // What is done with it.
    let keep = tr("Save");
    let w = (ui.p.measure(keep, 13.0, 600) + 44.0).max(104.0);
    let s = ui.button(foot.cut_right(w), None, keep, Kind::Primary, Act::Back(Back::Keep));
    s.off = !ready;
    foot.cut_right(8.0);
    let w = (ui.p.measure(tr("Cancel"), 13.0, 600) + 44.0).max(104.0);
    ui.button(foot.cut_right(w), None, tr("Cancel"), Kind::Normal, Act::Back(Back::Leave));
    foot.cut_right(12.0);
    if let Some(i) = crop.info.filter(|_| ready) {
        let mut says = format!("{} × {}", i.w, i.h);
        if film {
            says += &format!("   {}", tr("{} s in a loop").replace("{}", &length(crop.own.part.secs())));
        }
        ui.part("facts", foot, |ui| ui.text(&says, foot, 12.0, 400, c.dim));
    }
}
/// How high each of the things under the band is.
const HINT: f32 = 34.0;
const ZOOM: f32 = 30.0;
const GAP: f32 = 12.0;
const FOOT: f32 = 36.0;
/// What is free around the controls on the panel.
const PAD: f32 = 22.0;
/// The band, the panel it belongs to and what is under it on that, for a picture of this size. The band is as large as the
/// window lets it be. Of a picture that is wider than the band some is left to see on both sides.
fn places(a: Rect, size: (f32, f32), film: bool) -> (Rect, Rect, Rect) {
    let under = HINT + ZOOM + if film { GAP + STRIP } else { 0.0 } + GAP + 4.0 + FOOT + PAD;
    let wider = size.0 / size.1.max(1.0) > plan::W / plan::H * 1.05;
    // The more room there is, the more of it the rest of the picture gets.
    let spare = ((a.h - 400.0) * 0.3).max(0.0);
    let k = ((a.h - spare - under) / plan::H).min(a.w * if wider { 0.88 } else { 0.92 } / plan::W).clamp(0.5, 2.2);
    let (w, h) = ((plan::W * k).round(), (plan::H * k).round());
    let panel = a.center(w, h + under);
    let r = rect(panel.x, panel.y, w, h);
    (r, panel, rect(r.x + PAD, r.bottom(), w - 2.0 * PAD, under - PAD))
}
/// The film from its beginning to its end, and the part that goes round.
fn strip(ui: &mut Ui, crop: &Crop, r: Rect) {
    let c = ui.c;
    let n = crop.strip.len();
    ui.part("strip", r, |ui| {
        ui.p.fill(r, 10.0, c.well);
        ui.p.clip(r);
        for (i, (m, q)) in crop.strip.iter().zip(r.columns(n, 0.0)).enumerate() {
            let Some(m) = m else { continue };
            // Only what is at the end of the row has round corners: it goes on under its neighbour.
            match i {
                0 => ui.p.image(m, rect(q.x, q.y, q.w + 12.0, q.h), 10.0, 1.0),
                i if i + 1 == n => ui.p.image(m, rect(q.x - 12.0, q.y, q.w + 12.0, q.h), 10.0, 1.0),
                _ => {}
            }
        }
        for (i, (m, q)) in crop.strip.iter().zip(r.columns(n, 0.0)).enumerate() {
            if let Some(m) = m.as_ref().filter(|_| i > 0 && i + 1 < n) {
                ui.p.image(m, rect(q.x, q.y, q.w + 0.5, q.h), 0.0, 1.0);
            }
        }
        ui.p.unclip();
    });
    if crop.still.is_none() {
        return;
    }
    let (part, secs) = (crop.own.part, crop.secs());
    let q = chosen(r, part, secs);
    ui.begin("part", r);
    ui.live();
    // What does not go round steps back.
    let veil = c.solid.alpha(0.68);
    if q.x > r.x + 0.5 {
        ui.p.fill(rect(r.x, r.y, q.x - r.x + 6.0, r.h), 0.0, veil);
    }
    if q.right() < r.right() - 0.5 {
        ui.p.fill(rect(q.right() - 6.0, r.y, r.right() - q.right() + 6.0, r.h), 0.0, veil);
    }
    ui.p.stroke(q.inset(1.0, 1.0), 9.0, 2.0, c.chosen);
    for x in [q.x, q.right() - HOLD] {
        let h = rect(x, r.y, HOLD, r.h);
        ui.p.fill(h, 6.0, c.chosen);
        ui.p.fill(h.center(2.0, 16.0), 1.0, c.on_chosen.alpha(0.6));
    }
    ui.end();
    let says = |t: f32| tr("At {}").replace("{}", &time(t));
    for (end, label, at, r) in [
        (End::Both, tr("Part of the film"), part.from, rect(q.x + HOLD + 4.0, q.y, (q.w - 2.0 * HOLD - 8.0).max(8.0), q.h)),
        // Easier to get hold of than they are wide.
        (End::From, tr("Where it begins"), part.from, rect(q.x - 8.0, q.y - 4.0, HOLD + 12.0, q.h + 8.0)),
        (End::To, tr("Where it ends"), part.to, rect(q.right() - HOLD - 4.0, q.y - 4.0, HOLD + 12.0, q.h + 8.0)),
    ] {
        let s = ui.spot(r, label, 8.0, Act::Slide(Slide::Part(end)));
        (s.role, s.glow, s.value, s.detail) = (Role::Slider, None, at / secs.max(0.01), says(at));
    }
}
/// The file is of no use.
fn cannot(ui: &mut Ui, a: Rect, why: &str, name: &str) {
    ui.empty(a.offset(0.0, -30.0), g::PICTURE, why, name);
    let (other, w) = (tr("Choose another file"), |ui: &Ui, s: &str| (ui.p.measure(s, 13.0, 600) + 44.0).max(104.0));
    let (first, second) = (w(ui, tr("Cancel")), w(ui, other));
    let mut foot = rect(a.x, a.cy() + 34.0, a.w, FOOT).center(first + 8.0 + second, FOOT);
    ui.button(foot.cut_left(first), None, tr("Cancel"), Kind::Normal, Act::Back(Back::Leave));
    ui.button(foot.cut_right(second), None, other, Kind::Primary, Act::Back(Back::Add));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_chosen_part_can_always_be_taken_hold_of() {
        let r = rect(80.0, 0.0, 720.0, 46.0);
        for secs in [1.0, 7.5, 16.0, 600.0, 7200.0] {
            for from in [0.0, 0.4, 1.0] {
                let part = Part::first(secs).pulled(End::Both, from * secs, secs);
                let q = chosen(r, part, secs);
                assert!(q.x >= r.x - 0.01 && q.right() <= r.right() + 0.01 && q.w >= THIN.min(r.w) - 0.01, "{secs} {from}: {q:?}");
            }
        }
        // Pulled along the whole row it goes from one end of the film to the other, and an end follows the hand if it can.
        assert_eq!(step(720.0, End::Both), 1.0);
        assert_eq!(step(72.0, End::To), 0.1);
        assert_eq!(step(7200.0, End::To), 0.12);
    }
    #[test]
    fn everything_fits_and_no_window_is_empty() {
        for (w, h) in [(800.0, 460.0), (880.0, 680.0), (1920.0, 1040.0)] {
            let mut a = rect(0.0, 0.0, w, h).inset(26.0, 16.0);
            a.cut_top(42.0);
            for size in [(3000.0, 4000.0), (4000.0, 3000.0), (3840.0, 2160.0), (6000.0, 1000.0), (720.0, 232.0)] {
                for film in [false, true] {
                    let (r, panel, under) = places(a, size, film);
                    assert!(panel.y >= a.y - 0.5 && panel.bottom() <= a.bottom() + 0.5 && panel.w <= a.w, "{w} {size:?} {film}: {panel:?}");
                    assert!((r.w / r.h - plan::W / plan::H).abs() < 0.02 && under.bottom() < panel.bottom());
                    // A third of the height at most is left to the picture above and below.
                    assert!(panel.h > a.h * 0.6, "{w} {size:?} {film}: {panel:?}");
                }
            }
        }
    }
    #[test]
    fn times_are_short() {
        smooth_core::i18n::set_language("en");
        assert_eq!([0.0, 9.96, 65.0, 12.34].map(time), ["0:00", "0:10", "1:05", "0:12.3"]);
    }
}
