// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What can be on the bar. A few are seen first, and one gesture brings the others. Whatever is chosen drops onto the real bar, and
//! what is there can be made smaller or larger, or taken off again.
use super::*;
use crate::views::settings;
use smooth_core::tour;
use smooth_core::zones::{Ready, Zone};
use std::rc::Rc;

/// What each is good for, in a few words.
fn says(i: Island) -> &'static str {
    match i {
        Island::Music => tr("What is playing, and the buttons for it"),
        Island::Mail => tr("Your mail and your codes"),
        Island::Cpu => tr("How busy the processor is"),
        Island::Memory => tr("How much memory is in use"),
        Island::Disk => tr("How much space is left"),
        Island::Network => tr("What comes in and what goes out"),
        Island::Ai => tr("Your limits at Claude and Codex"),
        Island::Github => tr("Your contributions of the day"),
        Island::ScreenTime => tr("Your time in each app"),
        Island::Discord => tr("Your call, microphone and headset"),
        Island::Spaces => tr("Your windows in groups"),
        Island::Wallpaper => tr("Change it with one click"),
        Island::Chat => tr("A question without changing windows"),
        Island::Clips => tr("What you have copied"),
        Island::Toolbox => tr("Screenshots, and text from the screen"),
        _ => tr("Shows the desktop"),
    }
}

pub(super) fn draw(ui: &mut Ui, on: &On) {
    let st = ui.st;
    let t = st.tour.unwrap_or_default();
    let mut all = tour::widgets(st.has_discord());
    let wide = ((on.b.w / on.z - 32.0 - 5.0 * 8.0) / 6.0).floor();
    let cells = if t.more {
        on.b.row(all.len(), (wide, 58.0), 8.0, -302.0, 6)
    } else {
        all.truncate(5);
        on.b.row(6, (wide, 78.0), 8.0, -190.0, 6)
    };
    let last = cells[cells.len() - 1];
    for (n, (i, r)) in all.iter().copied().zip(cells).enumerate() {
        // The first few are there already when the others come.
        let wait = if t.more { 7 * (n as u16).saturating_sub(4) } else { 7 * n as u16 };
        ui.arriving(wait, |ui| widget(ui, on, i, r, t));
    }
    if !t.more {
        ui.arriving(35, |ui| others(ui, on, last));
    }
    let row = on.line(-98.0, 20.0);
    ui.arriving(60, |ui| arranged(ui, on, row));
    if let Some(i) = t.size.filter(|i| st.cfg.bar.row.has(*i)) {
        sizes(ui, on, i, row);
    }
}
/// The sign and the name under it, in the middle of the tile.
fn face(ui: &mut Ui, on: &On, r: Rect, name: &str, color: Color, sign: impl FnOnce(&mut Ui, Rect)) {
    let z = on.z;
    let small = r.h < 70.0 * z;
    let (side, gap, words) = if small { (20.0, 3.0, 17.0) } else { (24.0, 8.0, 17.0) };
    let top = r.cy() - (side + gap + words) * z / 2.0;
    sign(ui, rect(r.x, top, r.w, side * z));
    on.middle(ui, name, rect(r.x + 5.0 * z, top + (side + gap) * z, r.w - 10.0 * z, words * z), (if small { 12.0 } else { 12.5 }, 600), color);
}
fn others(ui: &mut Ui, on: &On, r: Rect) {
    let (c, z, says) = (ui.c, on.z, tr("See the others"));
    on.tile(ui, "others", r, TILE);
    ui.part("others", r, |ui| face(ui, on, r, says, c.dim, |ui, q| ui.p.icon(g::DOWN, q, 15.0 * z, c.text)));
    ui.spot(r, says, TILE * z, Act::Tour(Go::More));
}
fn widget(ui: &mut Ui, on: &On, i: Island, r: Rect, t: Tour) {
    let (st, c, z) = (ui.st, ui.c, on.z);
    let (there, name) = (st.cfg.bar.row.has(i), settings::island_name(i));
    if !there {
        on.tile(ui, i as u8, r, TILE);
    }
    ui.part(("widget", i as u8), r, |ui| {
        // What is on the bar has left its place here.
        let ink = if there { c.text.alpha(0.5) } else { c.text };
        if there {
            ui.p.stroke(r.inset(0.75, 0.75), TILE * z - 0.75, 1.5, c.track);
        }
        face(ui, on, r, name, ink, |ui, q| sign(ui, i, q, if r.h < 70.0 * z { 18.0 } else { 21.0 } * z, ink));
    });
    // The first click on one that is there shows its sizes, the next one takes it off.
    let go = match there {
        false => Go::Put(i, true),
        true if t.size == Some(i) => Go::Put(i, false),
        true => Go::Size(Some(i)),
    };
    let s = ui.spot(r, name, TILE * z, Act::Tour(go));
    (s.role, s.detail, s.tip) = (Role::Toggle(there), says(i).into(), Some(says(i).into()));
}

/// The three ways the bar can be laid out, each as the bar would be: with its own widgets, as wide as they are.
fn arranged(ui: &mut Ui, on: &On, line: Rect) {
    let (st, z) = (ui.st, on.z);
    let row = st.row_on(ui.ctx.monitor);
    let cell = |i: usize| rect((line.x + (3.0 + 62.0 * i as f32) * z).round(), (line.y + 3.0 * z).round(), (60.0 * z).round(), (30.0 * z).round());
    let cells = [cell(0), cell(1), cell(2)];
    let bar = st.on_bar.borrow();
    let name = |r: Ready| match r {
        Ready::Centre => tr("All in the centre"),
        Ready::Windows => tr("Like Windows"),
        Ready::Spread => tr("Spread out"),
    };
    let items = Ready::ALL
        .iter()
        .map(|r| {
            (
                name(*r).to_string(),
                row.is_ready(*r),
                Act::Row(Rc::new({
                    let r = *r;
                    move |w| w.ready(r)
                })),
            )
        })
        .collect();
    let from = ui.out.spots.len();
    on.choices(ui, "arranged", &cells, items, |ui, n, r, chosen| {
        let mut other = row.clone();
        other.ready(Ready::ALL[n]);
        let a = r.center(r.w - 14.0 * z, (5.0 * z).round());
        let gap = 1.0;
        let k = a.w / ui.ctx.w.max(1.0);
        let own = |zone: Zone| bar.iter().filter(|b| other.zone(b.0) == zone && b.1.w > 0.0).map(|b| (b.1.w * k - gap).max(1.0)).collect::<Vec<f32>>();
        let wide = |own: &[f32]| own.iter().sum::<f32>() + gap * own.len().saturating_sub(1) as f32;
        let right = a.right() - wide(&own(Zone::Right));
        for zone in [Zone::Left, Zone::Centre, Zone::Right] {
            let own = own(zone);
            let w = wide(&own);
            let mut x = match zone {
                Zone::Left => a.x,
                // What is at the end pushes it aside, as on the bar.
                Zone::Centre => (a.cx() - w / 2.0).min(right - 3.0 * gap - w).max(a.x),
                Zone::Right => right,
            };
            for w in own {
                ui.p.fill(rect(x, a.y, w, a.h), 1.5 * z, if chosen { ui.c.text } else { ui.c.dim });
                x += w + gap;
            }
        }
    });
    for s in &mut ui.out.spots[from..] {
        s.tip = Some(s.label.clone());
    }
}
/// How large the widget is that was put there last, and the way off.
fn sizes(ui: &mut Ui, on: &On, i: Island, line: Rect) {
    let (st, c, z) = (ui.st, ui.c, on.z);
    let now = st.width_on(ui.ctx.monitor, i);
    let items: Vec<_> = st
        .cfg
        .widths(i)
        .iter()
        .map(|w| {
            let w = *w;
            (settings::width_name(w).to_string(), w == now, Act::Row(Rc::new(move |r| r.size(i, w))))
        })
        .collect();
    let r = rect(line.right() - line.h, line.y, line.h, line.h);
    let label = tr("Remove from the bar");
    ui.part("off", r, |ui| ui.p.icon(g::CLOSE, r, 11.0 * z, c.dim));
    let s = ui.spot(r, label, 10.0 * z, Act::Tour(Go::Put(i, false)));
    s.tip = Some(label.into());
    let mut right = r.x - 6.0 * z;
    if items.len() > 1 {
        let cells = on.cells(ui, (right, line.y), items.iter().map(|i| i.0.as_str()));
        right = cells[0].x - 14.0 * z;
        on.names(ui, "sizes", &cells, items);
    }
    // What the ways to lay out the bar leave of the row.
    let left = line.x + 200.0 * z;
    let q = rect(left, line.y, right - left, line.h);
    let name = settings::island_name(i);
    ui.part(("name", i as u8), q, |ui| on.words(ui, name, q, (13.0, 600), c.text, Align::Right));
}
