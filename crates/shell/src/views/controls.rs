// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The layouts of the control centre. All of them have the same things under the same names, so one glides into another:
//! sound and brightness, the network and Bluetooth, eight small switches. What lies behind them, the pages in `quick.rs`,
//! has the sound in the same form.
use super::quick::{self, TILE};
use crate::dial::{Dial, Form, Number};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::config::Controls;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

/// Between any two cards, and between tiles.
pub const GAP: f32 = 8.0;
/// Before what is on the edge of a card.
const IN: f32 = 14.0;
pub(super) const GAUGE: f32 = 104.0;
/// The card with two gauges, and with one that has its name beside it.
const PAIR: f32 = 156.0;
const LONE: f32 = 132.0;
const NET: f32 = 56.0;
const LIT: f32 = 86.0;
const METER: f32 = 74.0;
const RULER: f32 = 38.0;
const BIG: f32 = 88.0;
/// One line of the list, and less where the screen is low.
const LINE: f32 = 33.0;
const LOW: f32 = 28.0;

pub fn form(c: Controls) -> Form {
    match c {
        Controls::Tiles => Form::Pill,
        Controls::Gauges => Form::Gauge,
        Controls::Meters => Form::Meter,
        Controls::Ruler => Form::Ruler,
        Controls::Big => Form::Block,
    }
}
fn chosen(st: &State) -> Controls {
    st.cfg.look.controls
}
fn line(ctx: Ctx) -> f32 {
    if ctx.h < 780.0 {
        LOW
    } else {
        LINE
    }
}
/// How high all of it is, down to the icons of the tray. Only for those that are not the tiles.
pub fn height(st: &State, ctx: Ctx) -> f32 {
    let small = quick::small_height(st) - GAP;
    let two = quick::brightness(st, ctx).is_some();
    let nets = quick::nets(st).len() as f32;
    let net = nets * NET + GAP;
    match chosen(st) {
        Controls::Tiles => 0.0,
        Controls::Gauges => (if two { PAIR } else { LONE }) + GAP + net + small,
        Controls::Meters => LIT + GAP + (1.0 + two as u8 as f32) * (METER + GAP) + small,
        Controls::Ruler => ruler_card(two) + groups(st).iter().filter(|n| **n > 0).map(|n| *n as f32 * line(ctx) + 6.0 + GAP).sum::<f32>(),
        Controls::Big => (1.0 + two as u8 as f32) * (BIG + GAP) + net + small,
    }
}
/// How high the sound is on its own page, with its card.
pub fn sound_height(st: &State) -> f32 {
    match chosen(st) {
        Controls::Tiles => 38.0,
        Controls::Gauges => LONE,
        Controls::Meters => METER,
        Controls::Ruler => ruler_card(false),
        Controls::Big => BIG,
    }
}
fn ruler_card(two: bool) -> f32 {
    RULER * (1.0 + two as u8 as f32) + 12.0
}
/// How many lines each group of the list has: the networks, what is switched, what leads to a page, and the rest.
fn groups(st: &State) -> [usize; 4] {
    let mut n = [quick::nets(st).len(), 0, 2, 0];
    for s in quick::switches(st, true) {
        n[match s {
            quick::Switch { leads: Some(_), .. } => 2,
            quick::Switch { on: Some(_), .. } => 1,
            _ => 3,
        }] += 1;
    }
    n
}

pub fn draw(ui: &mut Ui, a: &mut Rect) {
    let light = quick::brightness(ui.st, ui.ctx).map(|s| (Slide::Brightness(s.monitor), s.level));
    let way = chosen(ui.st);
    // Another layout comes in its place while the panel takes its size: only the tiles, which are in most of them, go along.
    let was = ui.enter(("way", form(way) as u8));
    match way {
        Controls::Tiles => {}
        Controls::Gauges => {
            match light {
                Some(b) => {
                    let r = a.cut_top(PAIR);
                    ui.row_card("levels", r, TILE, ui.c.card);
                    let cell = rect(r.x, r.y, r.w, r.h).columns(2, 0.0);
                    let at = |r: Rect| rect((r.cx() - GAUGE / 2.0).round(), r.y + 16.0, GAUGE, GAUGE);
                    gauge(ui, at(cell[0]), None);
                    let under = |r: Rect| rect(r.x + 10.0, r.y + 16.0 + GAUGE - 1.0, r.w - 20.0, 28.0);
                    leads_to_sound(ui, under(cell[0]), true);
                    gauge(ui, at(cell[1]), Some(b));
                    let q = under(cell[1]);
                    ui.part("light", q, |ui| ui.center(tr("Brightness"), q, 12.5, 600, ui.c.text));
                }
                None => lone(ui, a.cut_top(LONE), true),
            }
            a.cut_top(GAP);
            networks(ui, a);
        }
        Controls::Meters => {
            filled(ui, a.cut_top(LIT));
            a.cut_top(GAP);
            meter(ui, a.cut_top(METER), None, true);
            a.cut_top(GAP);
            if light.is_some() {
                meter(ui, a.cut_top(METER), light, false);
                a.cut_top(GAP);
            }
        }
        Controls::Ruler => {
            ruler(ui, a.cut_top(ruler_card(light.is_some())), light);
            a.cut_top(GAP);
            list(ui, a);
        }
        Controls::Big => {
            block(ui, a.cut_top(BIG), None, true);
            a.cut_top(GAP);
            if light.is_some() {
                block(ui, a.cut_top(BIG), light, false);
                a.cut_top(GAP);
            }
            networks(ui, a);
        }
    }
    ui.leave(was);
    if way != Controls::Ruler {
        quick::grid(ui, a.cut_top(quick::small_height(ui.st) - GAP));
    }
}

/// How loud it is, on the page of the sound.
pub fn sound(ui: &mut Ui, r: Rect) {
    let way = chosen(ui.st);
    let was = ui.enter(("way", form(way) as u8));
    match way {
        Controls::Tiles => {
            let d = Dial { sign: Some((super::bar::volume_glyph(&ui.st.sound), rect(r.x, r.y, r.h, r.h), 16.5)), ..level(ui, r, None) };
            ui.dial(d, tr("Volume"));
        }
        Controls::Gauges => lone(ui, r, false),
        Controls::Meters => meter(ui, r, None, false),
        Controls::Ruler => ruler(ui, r, None),
        Controls::Big => block(ui, r, None, false),
    }
    ui.leave(was);
}

/// The value itself, still without a sign or a number. `light`: the brightness of a screen, and not the sound.
pub fn level(ui: &Ui, r: Rect, light: Option<(Slide, f32)>) -> Dial {
    let form = form(chosen(ui.st));
    let (plain, (slide, _)) = (light.is_some(), light.unwrap_or((Slide::Volume, 0.0)));
    let v = quick::level(ui.st, ui.ctx, &slide, form).map_or(0.0, |l| l.0);
    let quiet = !plain && ui.st.sound.muted && form != Form::Pill;
    Dial { quiet, plain: plain && form == Form::Block, ..Dial::new(slide, form, r, v) }
}
fn sign(ui: &Ui, light: &Option<(Slide, f32)>) -> char {
    if light.is_some() {
        g::SUN
    } else {
        super::bar::volume_glyph(&ui.st.sound)
    }
}
fn name(light: &Option<(Slide, f32)>) -> &'static str {
    if light.is_some() {
        tr("Brightness")
    } else {
        tr("Volume")
    }
}
/// The sign of the sound mutes it.
pub(super) fn mutes(ui: &mut Ui, r: Rect) {
    let on = ui.st.sound.muted;
    let what = if on { tr("Unmute") } else { tr("Mute") };
    let s = ui.spot(r, what, soft(r.h), Act::Mute);
    (s.role, s.tip) = (Role::Toggle(on), Some(what.into()));
}
/// The output in use, as short as it can be said, and all of it.
fn output(st: &State) -> (String, String) {
    st.sound.devices.iter().find(|d| d.id == st.sound.device).map_or_else(|| (tr("No output").into(), String::new()), |d| (quick::short(&d.name).0.to_string(), d.name.clone()))
}
/// The name of the output and an arrow. `mid`: in the middle of `r`, or at its beginning.
fn leads_to_sound(ui: &mut Ui, r: Rect, mid: bool) {
    let (c, (short, all)) = (ui.c, output(ui.st));
    let w = (ui.p.measure(&short, 12.5, 600) + 1.0).min(r.w - 26.0);
    let x = if mid { (r.cx() - (w + 14.0) / 2.0).round() } else { r.x + 8.0 };
    let all_of_it = rect(x - 8.0, r.y, w + 14.0 + 14.0, r.h);
    ui.part("output", all_of_it, |ui| {
        ui.p.text_fading(&short, rect(x, r.y, w, r.h), Ui::style(12.5, 600, c.text, Align::Left), 16.0);
        ui.p.icon(g::RIGHT, rect(x + w + 4.0, r.y + 0.5, 10.0, r.h), 8.5, c.dim);
    });
    let s = ui.spot(all_of_it, &format!("{}: {all}", tr("Sound")), 9.0, Act::Open(What::Quick(Quick::Sound)));
    s.tip = (short != all && !all.is_empty()).then_some(all);
}

pub(super) fn gauge(ui: &mut Ui, r: Rect, light: Option<(Slide, f32)>) {
    let at = rect(r.cx() - 15.0, r.cy() + 15.0, 30.0, 26.0);
    let d = Dial {
        sign: Some((sign(ui, &light), at, 14.0)),
        number: Some(Number { r: rect(r.x + 14.0, r.cy() - 25.0, r.w - 28.0, 38.0), size: 31.0, weight: 600, align: Align::Center }),
        ..level(ui, r, light.clone())
    };
    ui.dial(d, name(&light));
    if light.is_none() {
        mutes(ui, at);
    }
}
/// One gauge, and beside it what it is about. On the page of the sound there is nothing more to say than its name.
fn lone(ui: &mut Ui, r: Rect, leads: bool) {
    ui.row_card("levels", r, TILE, ui.c.card);
    gauge(ui, rect(r.x + 36.0, r.y + 14.0, GAUGE, GAUGE), None);
    let (c, st) = (ui.c, ui.st);
    let (short, all) = output(st);
    let a = rect(r.x + 36.0 + GAUGE + 26.0, r.cy() - 26.0, r.right() - r.x - 36.0 - GAUGE - 26.0 - 12.0, 52.0);
    let t = a.inset(10.0, 0.0);
    let room = t.w - if leads { 16.0 } else { 0.0 };
    ui.part("output", a, |ui| {
        ui.p.text_fading(&short, rect(t.x, a.y + 5.0, room, 23.0), Ui::style(16.0, 600, c.text, Align::Left), 20.0);
        let sub = if st.sound.muted { tr("Muted") } else { tr("Volume") };
        ui.text(sub, rect(t.x, a.y + 28.0, room, 18.0), 12.5, 400, c.dim);
        if leads {
            ui.p.icon(g::RIGHT, rect(t.right() - 10.0, a.y, 10.0, a.h), 10.0, c.dim);
        }
    });
    if leads {
        let s = ui.spot(a, &format!("{}: {all}", tr("Sound")), 12.0, Act::Open(What::Quick(Quick::Sound)));
        s.tip = (short != all && !all.is_empty()).then_some(all);
    }
}

fn meter(ui: &mut Ui, r: Rect, light: Option<(Slide, f32)>, leads: bool) {
    let c = ui.c;
    ui.row_card(("level", light.is_some()), r, TILE, c.card);
    let a = r.inset(IN, 0.0);
    let head = rect(a.x, r.y + 9.0, a.w, 26.0);
    let at = rect(a.x - 6.0, head.y, 30.0, head.h);
    let d = Dial {
        sign: Some((sign(ui, &light), at, 15.0)),
        number: Some(Number { r: rect(a.right() - 60.0, head.y, 60.0, head.h), size: 15.0, weight: 600, align: Align::Right }),
        ..level(ui, rect(a.x, r.bottom() - 14.0 - 20.0, a.w, 20.0), light.clone())
    };
    ui.dial(d, name(&light));
    let t = rect(a.x + 28.0, head.y, a.w - 28.0 - 50.0, head.h);
    if light.is_some() {
        ui.part("light", t, |ui| ui.text(tr("Brightness"), t, 13.0, 600, c.text));
        return;
    }
    if leads {
        leads_to_sound(ui, rect(t.x - 8.0, t.y, t.w + 8.0, t.h), false);
    } else {
        ui.part("output", t, |ui| ui.text(tr("Volume"), t, 13.0, 600, c.text));
    }
    mutes(ui, at);
}

fn ruler(ui: &mut Ui, r: Rect, light: Option<(Slide, f32)>) {
    ui.row_card("levels", r, TILE, ui.c.card);
    let mut a = r.inset(IN, 6.0);
    for l in [Some(None), light.map(Some)].into_iter().flatten() {
        let q = a.cut_top(RULER);
        let at = rect(q.x - 6.0, q.cy() - 14.0, 30.0, 28.0);
        let d = Dial {
            sign: Some((sign(ui, &l), at, 15.0)),
            number: Some(Number { r: rect(q.right() - 40.0, q.y, 40.0, q.h), size: 14.0, weight: 600, align: Align::Right }),
            ..level(ui, rect(q.x + 34.0, q.cy() - 15.0, q.w - 34.0 - 46.0, 30.0), l.clone())
        };
        ui.dial(d, name(&l));
        if l.is_none() {
            mutes(ui, at);
        }
    }
}

fn block(ui: &mut Ui, r: Rect, light: Option<(Slide, f32)>, leads: bool) {
    const SIDE: f32 = 16.0;
    let at = rect(r.right() - SIDE - 23.0, r.y + 9.0, 30.0, 28.0);
    let what = if light.is_some() || ui.st.sound.devices.is_empty() { String::new() } else { output(ui.st).0 };
    let wide = (ui.p.measure(&what, 12.5, 400) + 2.0).min(r.w * 0.55);
    let low = rect(r.right() - SIDE - wide, r.bottom() - 32.0, wide, 20.0);
    let mut words = vec![(name(&light).to_string(), rect(r.x + SIDE, r.y + 12.0, r.w * 0.6, 20.0), 12.5, 600, Align::Left)];
    if !what.is_empty() {
        words.push((what, low, 12.5, 400, Align::Right));
    }
    let d = Dial {
        sign: Some((sign(ui, &light), at, 16.0)),
        number: Some(Number { r: rect(r.x + SIDE - 1.0, r.y + 32.0, 120.0, 48.0), size: 40.0, weight: 700, align: Align::Left }),
        words,
        ..level(ui, r, light.clone())
    };
    ui.dial(d, name(&light));
    if light.is_none() {
        mutes(ui, at);
        if leads {
            let all = output(ui.st).1;
            let s = ui.spot(low.inset(-8.0, -4.0), &format!("{}: {all}", tr("Sound")), 9.0, Act::Open(What::Quick(Quick::Sound)));
            s.tip = (!all.is_empty()).then_some(all);
        }
    }
}

/// A network or Bluetooth, for the layouts that show them alike.
pub struct Net {
    /// What it is called whatever it is connected to.
    pub key: &'static str,
    pub glyph: char,
    pub title: String,
    pub sub: String,
    pub on: bool,
    /// Its sign switches it, if it can be switched.
    pub switch: Option<Act>,
    pub more: Option<Act>,
}

fn separator(ui: &mut Ui, r: Rect, from: f32) {
    let line = rect(r.x + from, r.y - 0.5, r.w - from - IN, 1.0);
    ui.p.fill(line, 0.0, ui.c.line.alpha(ui.c.line.a * 0.7));
}

/// One under the other in a card.
fn networks(ui: &mut Ui, a: &mut Rect) {
    let c = ui.c;
    let all = quick::nets(ui.st);
    let r = a.cut_top(all.len() as f32 * NET);
    a.cut_top(GAP);
    ui.plate("networks", r, TILE, c.card);
    for (i, n) in all.into_iter().enumerate() {
        let r = rect(r.x, r.y + i as f32 * NET, r.w, NET);
        if i > 0 {
            separator(ui, r, 62.0);
        }
        let sign = rect(r.x + 12.0, r.cy() - 18.0, 36.0, 36.0);
        let label = format!("{}: {}", n.title, n.sub);
        let whole = r.inset(4.0, 4.0);
        let open = n.more.clone().or(n.switch.clone()).unwrap_or(Act::None);
        ui.spot(whole, &label, TILE - 4.0, open);
        ui.plate(("sign", n.key), sign, 18.0, if n.on { c.accent } else { c.track });
        ui.begin(("tile", n.key), r);
        ui.part("sign", sign, |ui| ui.p.icon(n.glyph, sign, 16.0, if n.on { c.on_accent } else { c.text }));
        let t = rect(r.x + 62.0, r.y, r.w - 62.0 - 40.0, r.h);
        let q = rect(t.x, t.cy() - 18.0, t.w, 19.0);
        ui.part("title", q, |ui| ui.p.text_fading(&n.title, q, Ui::style(13.5, 600, c.text, Align::Left), 20.0));
        let q = rect(t.x, t.cy() + 1.0, t.w, 17.0);
        ui.part("about", q, |ui| ui.p.text_fading(&n.sub, q, Ui::style(12.0, 400, c.dim, Align::Left), 20.0));
        if n.more.is_some() {
            ui.p.icon(g::RIGHT, rect(r.right() - 30.0, r.y, 14.0, r.h), 11.0, c.dim);
        }
        ui.end();
        if let Some(act) = n.switch {
            let s = ui.spot(sign, n.key, 18.0, act);
            (s.role, s.tip) = (Role::Toggle(n.on), Some(if n.on { tr("Switch off") } else { tr("Switch on") }.into()));
        }
    }
}

/// Side by side, and filled as long as they are on.
fn filled(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    let all = quick::nets(ui.st);
    for (n, r) in all.iter().zip(r.columns(all.len(), GAP)) {
        let (ink, low) = if n.on { (c.on_chosen, c.on_chosen.alpha(0.72)) } else { (c.text, c.dim) };
        ui.plate(("tile", n.key), r, TILE, if n.on { c.chosen } else { c.card });
        let act = n.switch.clone().or(n.more.clone()).unwrap_or(Act::None);
        let s = ui.spot(r, &format!("{}: {}", n.title, n.sub), TILE, act);
        if n.switch.is_some() {
            s.role = Role::Toggle(n.on);
        }
        ui.begin(("tile", n.key), r);
        let a = r.inset(IN, 0.0);
        let q = rect(a.x - 1.0, r.y + 12.0, 22.0, 22.0);
        ui.part("sign", q, |ui| ui.p.icon(n.glyph, q, 18.0, ink));
        let q = rect(a.x, r.bottom() - 46.0, a.w, 19.0);
        ui.part("title", q, |ui| ui.p.text_fading(&n.title, q, Ui::style(13.5, 600, ink, Align::Left), 20.0));
        let q = rect(a.x, r.bottom() - 28.0, a.w, 17.0);
        ui.part("about", q, |ui| ui.p.text_fading(&n.sub, q, Ui::style(12.0, 400, low, Align::Left), 20.0));
        if let (Some(more), true) = (&n.more, n.switch.is_some()) {
            let q = rect(r.right() - 38.0, r.y + 7.0, 32.0, 32.0);
            ui.p.icon(g::RIGHT, q, 11.0, low);
            ui.spot(q, &format!("{}: {}", n.title, tr("more")), soft(32.0), more.clone());
        }
        ui.end();
    }
}

/// Everything as a list, with a letter for each line.
fn list(ui: &mut Ui, a: &mut Rect) {
    struct Row {
        key: String,
        glyph: char,
        lit: bool,
        title: String,
        value: String,
        opens: bool,
        role: Option<bool>,
        act: Act,
    }
    let (st, c, h) = (ui.st, ui.c, line(ui.ctx));
    let nets: Vec<Row> = quick::nets(st)
        .into_iter()
        .map(|n| Row {
            key: n.key.into(),
            glyph: n.glyph,
            lit: n.on,
            value: if n.title == n.key { n.sub } else { n.title },
            title: n.key.into(),
            opens: n.more.is_some(),
            role: None,
            act: n.more.or(n.switch).unwrap_or(Act::None),
        })
        .collect();
    let to = |q| Act::Open(What::Quick(q));
    let more = |key: &'static str, glyph, value: String, q| Row { key: key.into(), glyph, lit: false, title: key.into(), value, opens: true, role: None, act: to(q) };
    let (leading, plain): (Vec<_>, Vec<_>) = quick::switches(st, c.dark).into_iter().partition(|s| s.leads.is_some());
    let leading = leading.into_iter().map(|s| Row {
        key: s.label.into(),
        glyph: s.glyph,
        lit: s.on == Some(true),
        title: s.label.into(),
        value: s.leads.unwrap_or_default(),
        opens: true,
        role: None,
        act: s.act,
    });
    let (mut on, mut off): (Vec<Row>, Vec<Row>) = plain
        .into_iter()
        .map(|s| Row {
            key: s.label.into(),
            glyph: s.glyph,
            lit: s.on == Some(true),
            // What it is called while it is on says nothing beside a word for on and off.
            title: if s.dark { tr("Dark mode").into() } else { s.label.into() },
            value: s.on.map_or("", |on| if on { tr("On") } else { tr("Off") }).into(),
            opens: s.page(),
            role: s.on,
            act: s.act,
        })
        .partition(|r| r.role.is_some());
    let mut all = [
        nets,
        std::mem::take(&mut on),
        [more(tr("Sound"), quick::output_glyph(st), output(st).0, Quick::Sound), more(tr("Power"), g::SPEED, quick::power_state(st), Quick::Power)].into_iter().chain(leading).collect(),
        std::mem::take(&mut off),
    ];
    let keys = letters(&all.iter().flatten().map(|r| r.title.as_str()).collect::<Vec<_>>());
    let mut key = keys.into_iter();
    for (n, rows) in all.iter_mut().enumerate().filter(|g| !g.1.is_empty()) {
        let mut card = a.cut_top(rows.len() as f32 * h + 6.0);
        a.cut_top(GAP);
        ui.plate(("list", n), card, TILE, c.card);
        card = card.inset(0.0, 3.0);
        for row in rows.drain(..) {
            let r = card.cut_top(h);
            let k = key.next().unwrap_or(' ');
            let s = ui.spot(r.inset(3.0, 0.0), &if row.value.is_empty() { row.title.clone() } else { format!("{}: {}", row.title, row.value) }, TILE - 3.0, row.act);
            if let Some(on) = row.role {
                s.role = Role::Toggle(on);
            }
            let at = ui.out.spots.len() - 1;
            ui.out.keys.push((k, at));
            ui.begin(("tile", &row.key), r);
            let mut b = r.inset(IN, 0.0);
            let q = b.cut_left(20.0);
            ui.part("sign", q, |ui| ui.p.icon(row.glyph, q, 15.0, if row.lit { c.accent } else { c.dim }));
            b.cut_left(12.0);
            let cap = b.cut_right(20.0).center(20.0, 20.0);
            ui.p.fill(cap, 6.0, c.track);
            ui.center(&k.to_string(), cap, 10.5, 600, c.dim);
            b.cut_right(10.0);
            if row.opens {
                ui.p.icon(g::RIGHT, b.cut_right(12.0), 9.0, c.dim);
                b.cut_right(4.0);
            }
            let w = ui.p.measure(&row.title, 13.0, 500) + 2.0;
            let q = b.cut_left(w.min(b.w * 0.7));
            ui.part("title", q, |ui| ui.text(&row.title, q, 13.0, 500, c.text));
            b.cut_left(14.0);
            let weight = if row.lit { 500 } else { 400 };
            let w = (ui.p.measure(&row.value, 12.5, weight) + 2.0).min(b.w);
            let q = b.cut_right(w);
            let ink = if row.lit { c.accent } else { c.dim };
            ui.part("about", q, |ui| ui.p.text_fading(&row.value, q, Ui::style(12.5, weight, ink, Align::Left), 18.0));
            ui.end();
        }
    }
}

/// A letter for each of them, the first one of its name that is still free.
fn letters(names: &[&str]) -> Vec<char> {
    let mut taken = vec![];
    for n in names {
        let own = n.chars().filter(|c| c.is_alphabetic()).filter_map(|c| c.to_uppercase().next());
        let k = own.chain('A'..='Z').find(|c| !taken.contains(c)).unwrap_or(' ');
        taken.push(k);
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_list_has_a_letter_of_its_own() {
        let k = letters(&["Wi-Fi", "Bluetooth", "Silencieux", "Son", "Sombre", "Alimentation", "Nuit", "Accessibilité", "Été"]);
        assert_eq!(k, ['W', 'B', 'S', 'O', 'M', 'A', 'N', 'C', 'É']);
        assert_eq!(letters(&["12", "a", "a"]), ['A', 'B', 'C']);
    }
    #[test]
    fn a_low_screen_still_shows_the_whole_list() {
        let mut st = crate::render::demo(true, None, None);
        st.cfg.look.controls = Controls::Ruler;
        for h in [680.0, 720.0, 768.0, 1080.0] {
            let ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1366.0, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
            let all = height(&st, ctx) + 32.0 + 44.0;
            assert!(all <= h - 60.0, "{all} on {h}");
        }
    }

    /// Every layout with a mouse, a wheel and the keyboard, in the whole program on a desktop of its own. Nothing of it gets
    /// to the sound or the screens of this PC: what would have been sent there is looked at here.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell controls::tests::by_hand -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn by_hand() {
        use crate::app::{App, Run};
        use crate::overlay::Slot;
        use crate::win::{self, Button, Ev};
        use smooth_platform::audio::Cmd;
        use std::sync::mpsc::channel;
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::WinRT::*;
        use windows::Win32::UI::Input::KeyboardAndMouse::{VK_RIGHT, VK_TAB};
        windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
        windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothControls"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = smooth_core::config::Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = smooth_core::config::Glass::Solid;
        cfg.save(&crate::app::file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let (audio, sent) = channel();
        let ((light, lit), (power, _kept)) = (channel(), channel());
        (a.to.audio, a.to.light, a.to.power) = (audio, light, power);
        a.run_for(500);
        let demo = crate::render::demo(true, None, None);
        a.st.sound = demo.sound.clone();
        let monitor = a.screens[0].m.id;
        a.st.screens = vec![smooth_platform::power::Screen { monitor, level: 0.5 }];

        for way in Controls::ALL.iter().copied() {
            let page = What::Quick(Quick::Main);
            a.set(|c| c.look.controls = way);
            a.open(page.clone(), Some(monitor), None);
            a.run_for(700);
            let place = |a: &App, slide: &Slide| {
                let p = &a.screens[0].surface(Slot::Pop).expect("the panel is not there").page;
                p.order().into_iter().find(|p| a.screens[0].spot(Slot::Pop, *p).is_some_and(|(s, _)| matches!(&s.act, Act::Slide(x) if x == slide))).unwrap()
            };
            let input = a.screens[0].input;
            let (x0, y0, k) = (a.screens[0].m.x as f32, a.screens[0].m.y as f32, a.screens[0].scale);
            let px = |x: f32, y: f32| ((x0 + x * k).round() as i32, (y0 + y * k).round() as i32);
            let shown = |a: &App, slide: &Slide| a.screens[0].spot(Slot::Pop, place(a, slide)).unwrap().0.value;

            let r = a.screens[0].spot(Slot::Pop, place(&a, &Slide::Volume)).unwrap().1;
            let gauge = form(way) == Form::Gauge;
            let ((x, y), (to_x, to_y)) = match gauge {
                true => ((r.cx(), r.y + 4.0), (r.right() - 4.0, r.cy())),
                false => ((r.x + r.w * 0.3, r.cy()), (r.x + r.w * 0.8, r.cy())),
            };
            sent.try_iter().for_each(drop);
            let (px1, py1) = px(x, y);
            win::push(Ev::Press(input, Button::Left, px1, py1));
            a.run_for(60);
            let first = a.st.sound.volume;
            assert!((first - if gauge { 0.5 } else { 0.3 }).abs() < 0.06 && a.st.sliding.is_some(), "{way:?}: {first}");
            let (px2, py2) = px(to_x, to_y);
            for i in 1..=10 {
                let mid = |a: i32, b: i32| a + (b - a) * i / 10;
                win::push(Ev::Move(input, mid(px1, px2), mid(py1, py2)));
                a.run_for(12);
            }
            let there = a.st.sound.volume;
            assert!((there - if gauge { 0.833 } else { 0.8 }).abs() < 0.06, "{way:?}: {there}");
            win::push(Ev::Release(input, Button::Left, px2, py2));
            a.run_for(60);
            assert!(a.st.sliding.is_none() && (shown(&a, &Slide::Volume) - there).abs() < 0.001, "{way:?}: the page says something else");
            let last = sent.try_iter().filter_map(|c| if let Cmd::Volume(v) = c { Some(v) } else { None }).last();
            assert_eq!(last, Some(there), "{way:?}");

            win::push(Ev::Wheel(input, -120, px2, py2));
            a.run_for(60);
            let turned = a.st.sound.volume;
            assert!((turned - ((there * 100.0).round() - 2.0) / 100.0).abs() < 0.001, "{way:?}: {there} {turned}");

            let bright = Slide::Brightness(monitor);
            let r = a.screens[0].spot(Slot::Pop, place(&a, &bright)).unwrap().1;
            let (x, y) = px(r.cx(), if gauge { r.y + 4.0 } else { r.cy() });
            a.st.screens[0].level = 0.9;
            win::push(Ev::Press(input, Button::Left, x, y));
            win::push(Ev::Release(input, Button::Left, x, y));
            a.run_for(60);
            assert!((a.st.screens[0].level - 0.5).abs() < 0.03 && lit.try_iter().count() > 0, "{way:?}: {}", a.st.screens[0].level);

            // With the keyboard to the volume, and a step up.
            let on = |a: &App| a.focus.and_then(|f| a.screens[0].spot(f.1, f.2)).is_some_and(|(s, _)| matches!(s.act, Act::Slide(Slide::Volume)));
            for _ in 0..40 {
                if on(&a) {
                    break;
                }
                win::push(Ev::Key(VK_TAB.0));
                a.run_for(15);
            }
            assert!(on(&a), "{way:?}: the keyboard does not get to the volume");
            let was = a.st.sound.volume;
            win::push(Ev::Key(VK_RIGHT.0));
            a.run_for(60);
            assert!((a.st.sound.volume - was - 0.05).abs() < 0.001, "{way:?}");

            // A letter opens a page where the letters stand, and does nothing elsewhere.
            win::push(Ev::Char('s'));
            a.run_for(400);
            let went = a.screens[0].surface(Slot::Pop).map(|s| s.what.clone());
            assert_eq!(went, Some(if way == Controls::Ruler { What::Quick(Quick::Sound) } else { page }), "{way:?}");
            // At rest nothing asks to be woken for a movement.
            a.run_for(900);
            assert!(a.screens[0].tick(std::time::Instant::now()).is_none(), "{way:?}: something goes on at rest");
            a.close(false);
            a.run_for(500);
        }
    }
}
