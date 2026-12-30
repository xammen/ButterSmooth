// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Where the music comes from. Once that is said there is a song as the player shows it: the one that plays, or one of nobody.
use super::*;
use crate::services::{self, Mark};
use smooth_core::config::Idle;
use smooth_core::music::Link;
use std::rc::Rc;

/// A song that does not exist. It is not translated, as no song is.
const SONG: [&str; 4] = ["Stay a little longer", "under northern lights", "let the quiet hours", "run into the night"];

pub(super) fn draw(ui: &mut Ui, on: &On) {
    let st = ui.st;
    let t = st.tour.unwrap_or_default();
    let cells = match t.source {
        None => on.b.row(3, (178.0, 86.0), 10.0, -150.0, 3),
        Some(_) => on.b.row(3, (178.0, 44.0), 10.0, 58.0, 3),
    };
    let home = rect(cells[0].x, cells[0].y, cells[2].right() - cells[0].x, cells[0].h);
    let chosen = t.source.map(|n| cells[n.min(2) as usize]);
    if let Some(r) = chosen {
        // The frame around it goes from one to the next.
        let thin = 1.8;
        ui.light("ring", home, r, TILE * on.z, ui.c.accent);
        ui.light("in it", home.inset(thin, thin), r.inset(thin, thin), TILE * on.z - thin, ui.c.solid.alpha(1.0));
    }
    let signs = [(Some(Mark::YoutubeMusic), smooth_core::sites::TUBE), (Some(Mark::Spotify), "Spotify"), (None, tr("Somewhere else"))];
    for (n, ((icon, name), r)) in signs.into_iter().zip(cells).enumerate() {
        ui.arriving(14 * n as u16, |ui| source(ui, on, (n as u8, icon, name), r, t.source));
    }
    let Some(n) = t.source else { return };
    ui.arriving(60, |ui| song(ui, on, t.line));
    let row = on.line(-94.0, 22.0);
    // The package may not say where to get an extension that is not in a store.
    if n == 0 && !st.packaged || n == 1 {
        let on_now = if n == 0 { st.web.link } else { st.music.link } == Link::On;
        ui.arriving(100, |ui| search(ui, on, row, on_now));
    }
    ui.arriving(120, |ui| idle(ui, on, row));
}
fn source(ui: &mut Ui, on: &On, (n, icon, name): (u8, Option<Mark>, &str), r: Rect, now: Option<u8>) {
    let (c, z) = (ui.c, on.z);
    on.tile(ui, n, r, TILE);
    ui.part(("source", n), r, |ui| {
        let draw = |ui: &Ui, q: Rect| match icon {
            None => ui.p.icon(g::MUSIC, q, q.w * 0.88, c.text),
            Some(m) => services::draw(ui, m, q),
        };
        if now.is_none() {
            let side = (30.0 * z).round();
            draw(ui, rect((r.cx() - side / 2.0).round(), (r.cy() - 26.0 * z).round(), side, side));
            return on.middle(ui, name, rect(r.x + 8.0 * z, r.cy() + 9.0 * z, r.w - 16.0 * z, 18.0 * z), (12.5, 600), c.text);
        }
        let (side, gap) = ((23.0 * z).round(), 10.0 * z);
        let most = r.w - side - gap - 20.0 * z;
        let size = on.fits(ui, name, most, 12.5, 600);
        let w = ui.p.measure(name, size, 600).min(most);
        let x = (r.cx() - (side + gap + w) / 2.0).round();
        draw(ui, rect(x, (r.cy() - side / 2.0).round(), side, side));
        ui.text(name, rect(x + side + gap, r.y, w + 2.0, r.h), size, 600, c.text);
    });
    ui.spot(r, name, TILE * z, Act::Tour(Go::Source(n))).role = Role::Radio(now == Some(n));
}
fn song(ui: &mut Ui, on: &On, line: u8) {
    let (st, z, c) = (ui.st, on.z, ui.c);
    let cover = on.at(-250.0, 116.0, 112.0, 112.0);
    let plays = st.track.as_ref().filter(|t| !t.title.is_empty());
    let own = st.cover.as_ref().filter(|_| plays.is_some()).map(|c| c.1.clone());
    ui.part(("cover", own.is_some()), cover, |ui| match &own {
        Some(b) => ui.p.image(b, cover, 12.0 * z, 1.0),
        None => logo::aurora(ui.p, cover, 12.0 * z),
    });
    let words = |y: f32| on.at(-112.0, y, 380.0, 34.0);
    if let Some(t) = plays {
        let (a, b) = (words(138.0), words(170.0));
        ui.part(("title", &t.title), a, |ui| on.words(ui, &t.title, a, (24.0, 650), c.text, Align::Left));
        return ui.part(("artist", &t.artist), b, |ui| on.words(ui, &t.artist, b, (15.0, 500), c.dim, Align::Left));
    }
    ui.strip("lines", line as i64, (0.0, 34.0 * z), |ui| {
        for (n, y, light) in [(line.wrapping_sub(1), 121.0, 0.26), (line, 155.0, 1.0), (line.wrapping_add(1), 189.0, 0.26)] {
            let r = words(y);
            ui.part(("line", n), r, |ui| on.words(ui, SONG[n as usize % 4], r, (24.0, 650), c.text.alpha(light), Align::Left));
        }
    });
}
/// It leads to the way to connect the service, or to its songs once that is done.
fn search(ui: &mut Ui, on: &On, row: Rect, connected: bool) {
    let (c, z, label) = (ui.c, on.z, tr("Search for a song"));
    let w = (ui.p.measure(label, 13.0 * z, 500) + if connected { 72.0 } else { 52.0 } * z).max(190.0 * z).ceil();
    let r = Rect { w, ..row };
    ui.row_card("search", r, 12.0 * z, c.card);
    ui.part("search", r, |ui| {
        let mut q = r.inset(14.0 * z, 0.0);
        ui.p.icon(g::SEARCH, q.cut_left(14.0 * z), 13.0 * z, c.dim);
        q.cut_left(8.0 * z);
        if connected {
            ui.p.icon(g::CHECK, q.cut_right(13.0 * z), 11.0 * z, c.accent);
        }
        ui.text(label, q, 13.0 * z, 500, c.dim);
    });
    let act = if connected { Act::Open(What::Player) } else { Act::Tour(Go::Connect) };
    let s = ui.spot(r, label, 12.0 * z, act);
    if !connected {
        s.detail = tr("Connect").into();
    }
}
/// What the bar shows of the music while there is none.
fn idle(ui: &mut Ui, on: &On, row: Rect) {
    let (st, z, label) = (ui.st, on.z, tr("When nothing plays"));
    let now = st.cfg.music.idle;
    let to = |i: Idle| Act::Set(Rc::new(move |c: &mut smooth_core::config::Config| c.music.idle = i));
    let items = vec![(tr("A button").to_string(), now == Idle::Button, to(Idle::Button)), (tr("Nothing").to_string(), now == Idle::Nothing, to(Idle::Nothing))];
    let cells = on.cells(ui, (row.right(), row.y), items.iter().map(|i| i.0.as_str()));
    // What the search leaves of the row.
    let right = cells[0].x - 15.0 * z;
    let r = rect(row.x + 200.0 * z, row.y, right - row.x - 200.0 * z, row.h);
    ui.part("idle", r, |ui| on.words(ui, label, r, (13.0, 600), ui.c.text, Align::Right));
    on.names(ui, "idle", &cells, items);
}
