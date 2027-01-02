//! Quick settings: what the status island grows into.
use super::bar::{battery_glyph, net_glyph, percent, volume_glyph};
use super::controls::{self, Net, GAP};
use super::{links, mixer};
use crate::dial::{Dial, Form};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::mark;
use smooth_compose::Align;
use smooth_core::config::{Controls, Island, Tile, TILES};
use smooth_core::i18n::tr;
use smooth_core::links::Way;
use smooth_core::tips::Tip;
use smooth_core::{inner, rect, Rect};
use smooth_platform::devices::{Device, Kind as Sort, Level, Rough};
use smooth_platform::power::Mode;
use std::rc::Rc;

const W: f32 = 384.0;
const PAD: f32 = 16.0;
/// The title of a page, and what comes before the next heading.
const HEAD: f32 = 48.0;
const TITLE: f32 = 38.0;
/// A row in a card: with one line of words or two.
const ROW: f32 = 48.0;
/// The large name on top of a page, with a line under it.
pub(super) const HERO: f32 = 74.0;
/// Tiles and rows on that margin.
pub(super) const TILE: f32 = inner(PANEL, PAD);
const TRAY_COLS: usize = 8;

fn tray(st: &State) -> Vec<usize> {
    st.tray.iter().enumerate().filter(|(_, i)| i.available()).map(|(i, _)| i).collect()
}

pub fn tray_label(st: &State, i: usize) -> String {
    let tip = &st.tray[i].tip;
    if tip.is_empty() {
        tr("App in the background").to_string()
    } else {
        tip.replace(['\r', '\n'], " ")
    }
}

pub(super) fn toggle_pin(key: String) -> Act {
    Act::Set(Rc::new(move |cfg| cfg.bar.toggle_tray_pin(&key)))
}

pub(super) fn tray_icon(ui: &mut Ui, i: usize, q: Rect) {
    tray_spot(ui, i, q);
    ui.begin(("tray", &ui.st.tray[i].pin_key), q);
    ui.live();
    ui.picture(&IconRef::File(format!("tray:{i}")), q.center(16.0, 16.0));
    ui.end();
}
#[cfg(test)]
thread_local!(
    /// The icons on the bar are painted on the page, to see whether that looks any different.
    pub static ON_THE_PAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
);
/// The same on the bar. There the picture is one of its own, since it may be another one all day long.
pub(super) fn tray_sprite(ui: &mut Ui, i: usize, q: Rect) {
    #[cfg(test)]
    if ON_THE_PAGE.get() {
        return tray_icon(ui, i, q);
    }
    tray_spot(ui, i, q);
    let r = q.center(16.0, 16.0);
    match ui.st.icon(&format!("tray:{i}")) {
        Some(b) => ui.out.sprites.push(Sprite { key: format!("tray:{}", ui.st.tray[i].pin_key), r, draw: Drawn::Small(b, i), badge: None, magnify: false }),
        None => ui.picture(&IconRef::File(format!("tray:{i}")), r),
    }
}
fn tray_spot(ui: &mut Ui, i: usize, q: Rect) {
    let tip = tray_label(ui.st, i);
    let s = ui.spot(q, &tip, 11.0, Act::Tray(i));
    s.alt = Act::TrayMenu(i);
    s.tip = Some(tip);
}
pub(super) fn brightness(st: &State, ctx: Ctx) -> Option<&smooth_platform::power::Screen> {
    st.screens.iter().find(|s| s.monitor == ctx.monitor)
}

#[test]
fn the_dark_tile_comes_back_to_windows() {
    use smooth_core::config::Theme;
    let mut st = crate::render::demo(true, None, None);
    for windows in [true, false] {
        (st.look.dark, st.cfg.look.theme) = (windows, Theme::Auto);
        for side in [if windows { Theme::Light } else { Theme::Dark }, Theme::Auto] {
            let dark = smooth_core::theme::dark(&st.cfg.look, windows);
            let Some(Switch { act: Act::Set(f), .. }) = switch(&st, dark, Tile::Dark) else { panic!() };
            f(&mut st.cfg);
            assert_eq!(st.cfg.look.theme, side);
            assert_ne!(smooth_core::theme::dark(&st.cfg.look, windows), dark, "a click has to be seen");
        }
    }
}
#[test]
fn brightness_never_controls_a_different_screen() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
    st.screens.push(smooth_platform::power::Screen { monitor: 2, level: 0.5 });
    assert!(brightness(&st, ctx).is_none());
    st.screens.push(smooth_platform::power::Screen { monitor: 1, level: 0.3 });
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.3);
}

pub fn size(st: &State, ctx: Ctx, q: Quick) -> (f32, f32) {
    let h = match q {
        Quick::Main => {
            let sliders = 1.0 + brightness(st, ctx).is_some() as u8 as f32;
            let n = tray(st).len().div_ceil(TRAY_COLS) as f32;
            let all = match st.cfg.look.controls {
                Controls::Tiles => 2.0 * 62.0 + 8.0 + 12.0 + sliders * 48.0 + small_height(st) - 8.0,
                _ => controls::height(st, ctx),
            };
            PAD * 2.0 + all + 8.0 + AWAKE + 12.0 + if n > 0.0 { 28.0 + n * 42.0 + 8.0 } else { 0.0 } + 36.0
        }
        Quick::Wifi => (PAD * 2.0 + HEAD + wifi_height(st)).clamp(300.0, 560.0) + links::strip_height(st),
        Quick::Vpn => PAD * 2.0 + HEAD + links::vpn_height(st),
        Quick::Hotspot => PAD * 2.0 + HEAD + links::hotspot_height(),
        Quick::Bluetooth => (PAD * 2.0 + HEAD + devices_height(st) + 54.0).clamp(if listed(st).is_empty() { 300.0 } else { 0.0 }, 560.0),
        Quick::Tray => (PAD * 2.0 + 48.0 + tray(st).len().max(1) as f32 * 46.0).min(500.0),
        Quick::Sound => (PAD * 2.0 + HEAD + controls::sound_height(st) + sound_list(st)).min(760.0),
        Quick::Power => PAD * 2.0 + HEAD + power_height(st),
    };
    (W, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui, q: Quick) {
    let a = ui.p.area().inset(PAD, PAD);
    ui.out.place.0 = (q != Quick::Main).into();
    ui.out.steady = steady(ui.st, &What::Quick(q));
    match q {
        Quick::Main => main(ui, a),
        Quick::Tray => {
            let mut a = a;
            head(ui, &mut a, tr("Show on the bar"), None);
            let n = tray(ui.st).len();
            if n == 0 {
                ui.part("none", a, |ui| ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim));
            } else {
                ui.out.body = Some((a, n as f32 * 46.0));
            }
        }
        Quick::Wifi => wifi(ui, a),
        Quick::Vpn => links::vpn(ui, a),
        Quick::Hotspot => links::hotspot(ui, a),
        Quick::Bluetooth => bluetooth(ui, a),
        Quick::Sound => {
            let mut a = a;
            head(ui, &mut a, tr("Sound"), None);
            controls::sound(ui, a.cut_top(controls::sound_height(ui.st)));
            ui.out.body = Some((a, sound_list(ui.st)));
        }
        Quick::Power => power(ui, a),
    }
}

pub(super) fn head(ui: &mut Ui, a: &mut Rect, title: &str, switch: Option<(bool, Act)>) {
    header(ui, a, title, switch, None);
}
/// `refresh`: what looks again, and what that does.
pub(super) fn header(ui: &mut Ui, a: &mut Rect, title: &str, switch: Option<(bool, Act)>, refresh: Option<(&str, Act)>) {
    let mut h = a.cut_top(36.0);
    a.cut_top(12.0);
    let from = if title == "VPN" || title == tr("Hotspot") { ui.st.quick_back } else { Quick::Main };
    ui.back(h.cut_left(34.0), tr("Back"), Act::Open(What::Quick(from)));
    if let Some((on, act)) = switch {
        let of = if title == tr("Devices") { "Bluetooth" } else { title };
        ui.toggle(h.cut_right(46.0), 0.0, 12.0, on, of, act);
        if of != title {
            h.cut_right(8.0);
            let q = h.cut_right(ui.p.measure(of, 12.5, 400) + 2.0);
            ui.part("switch of", q, |ui| ui.right(of, q, 12.5, 400, ui.c.dim));
        }
    }
    if let Some((label, act)) = refresh {
        h.cut_right(8.0);
        let q = h.cut_right(32.0).center(32.0, 32.0);
        let busy = matches!(act, Act::None);
        ui.part("refresh", q, |ui| ui.p.icon(g::REFRESH, q, 14.0, if busy { ui.c.faint } else { ui.c.dim }));
        let s = ui.spot(q, label, soft(32.0), act);
        s.off = busy;
        s.tip = Some(label.into());
        if busy {
            s.glow = None;
        }
    }
    ui.title(title, h);
}

/// A wide tile: the left part switches, the arrow leads further.
#[allow(clippy::too_many_arguments)]
fn wide(ui: &mut Ui, r: Rect, glyph: char, title: &str, sub: &str, on: bool, act: Act, more: Option<Act>) {
    let c = ui.c;
    ui.plate(("tile", title), r, TILE, if on { c.lit } else { c.card });
    let (ink, quiet) = if on { (c.on_lit, c.quiet_on_lit()) } else { (c.text, c.dim) };
    let s = ui.spot(r, &format!("{title}: {sub}"), TILE, act);
    s.role = Role::Toggle(on);
    ui.begin(("tile", title), r);
    let mut a = r.inset(11.0, 0.0);
    let i = a.cut_left(36.0).center(36.0, 36.0);
    ui.begin("sign", i);
    ui.p.circle(i.cx(), i.cy(), 18.0, if on { c.badge } else { c.track });
    ui.p.icon(glyph, i, 16.0, if on { c.on_badge } else { c.text });
    ui.end();
    a.cut_left(10.0);
    if let Some(m) = more {
        let b = a.cut_right(22.0);
        ui.p.icon(g::RIGHT, b, 11.0, quiet);
        ui.spot(rect(b.x - 6.0, r.y, r.right() - b.x + 6.0, r.h), &format!("{title}: {}", tr("more")), TILE, m);
    }
    ui.text(title, rect(a.x, a.cy() - 18.0, a.w, 18.0), 13.0, 600, ink);
    let q = rect(a.x, a.cy() + 1.0, a.w, 16.0);
    ui.part("about", q, |ui| ui.text(sub, q, 11.5, 400, quiet));
    ui.end();
}

/// Something that is switched, or done, with one click.
pub(super) struct Switch {
    pub glyph: char,
    pub label: &'static str,
    /// The same in one short word, for a small tile.
    pub short: &'static str,
    pub on: Option<bool>,
    pub act: Act,
    /// Its label says which of two things it is, and not what it switches.
    pub dark: bool,
    /// It leads to where more can be done, and this is how things stand there.
    pub leads: Option<String>,
}
impl Switch {
    /// It is no switch at all, but the way to a page of Windows.
    pub fn page(&self) -> bool {
        self.on.is_none() && matches!(&self.act, Act::Url(u) if u.starts_with("ms-settings"))
    }
}

pub(super) fn small(ui: &mut Ui, r: Rect, s: Switch) {
    let page = s.page();
    let Switch { glyph, label, short, on, act, dark, leads } = s;
    let c = ui.c;
    // Where the values are what one sees first, a tile that is on only has its sign in the colour. That it is dark can be
    // seen without that.
    let quiet = ui.st.cfg.look.controls != Controls::Tiles;
    let lit = on == Some(true) && !(quiet && dark);
    let (ground, ink, words) = match (lit, quiet) {
        (false, _) => (c.card, c.text, c.dim),
        (true, false) => (c.chosen, c.on_chosen, c.on_chosen),
        (true, true) => (c.track, c.accent, c.text),
    };
    ui.plate(("tile", label), r, TILE, ground);
    ui.begin(("tile", label), r);
    let q = rect(r.x, r.y + 9.0, r.w, 24.0);
    ui.part("sign", q, |ui| ui.p.icon(glyph, q, 17.0, ink));
    if page {
        let q = rect(r.right() - 21.0, r.y + 7.0, 14.0, 14.0);
        ui.part("page", q, |ui| ui.p.icon(g::WINDOW, q, 9.0, c.faint));
    }
    let q = rect(r.x + 3.0, r.bottom() - 25.0, r.w - 6.0, 16.0);
    // "Ne pas déranger" is a hair too long, and another word for it than everywhere else would be worse than half a point.
    let wide = ui.p.shared().measure(short, 11.0, 400, None).0;
    let size = (11.0 * (q.w - 1.0) / wide.max(1.0)).clamp(10.0, 11.0);
    ui.part("title", q, |ui| ui.center(short, q, size, 400, words));
    ui.end();
    let says = leads.as_ref().map(|how| format!("{label}: {how}"));
    let s = ui.spot(r, says.as_deref().unwrap_or(label), TILE, act);
    s.tip = says.filter(|_| lit);
    if let (Some(v), None) = (on, leads) {
        s.role = Role::Toggle(v);
    }
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr("Efficiency"),
        Mode::Balanced => tr("Balanced"),
        Mode::Performance => tr("Performance"),
    }
}

fn main(ui: &mut Ui, mut a: Rect) {
    if ui.st.cfg.look.controls == Controls::Tiles {
        tiles(ui, &mut a);
    } else {
        controls::draw(ui, &mut a);
    }
    a.cut_top(8.0);
    awake(ui, a.cut_top(AWAKE));
    a.cut_top(12.0);
    foot(ui, a);
}
const AWAKE: f32 = 48.0;
/// How long the screen is still kept on, in words.
pub fn awake_for(a: &smooth_core::store::Awake) -> String {
    match a.left(smooth_platform::util::now()) {
        Some(s) => tr("Another {}").replace("{}", &smooth_core::i18n::span(s)),
        None => tr("No time limit").into(),
    }
}
/// The screen stays on: not at all, for an hour, until somebody has enough of it. The same in every layout.
fn awake(ui: &mut Ui, r: Rect) {
    use crate::awake::Waking;
    let (st, c) = (ui.st, ui.c);
    ui.row_card("awake", r, TILE, c.card);
    let mut a = r.inset(14.0, 0.0);
    let hour = smooth_core::i18n::exact(crate::awake::HOUR);
    let all = [
        (tr("No").to_string(), st.awake.is_none(), Act::Awake(Waking::Off)),
        (hour, st.awake.is_some_and(|a| a.until.is_some()), Act::Awake(Waking::Hour)),
        (tr("Always").to_string(), st.awake.is_some_and(|a| a.until.is_none()), Act::Awake(Waking::Stay)),
    ];
    let widths = all.each_ref().map(|x| ui.p.measure(&x.0, 12.5, 600).ceil() + 20.0);
    let mut right = a.cut_right(widths.iter().sum::<f32>() - 6.0).offset(6.0, 0.0);
    let home = right;
    let cells = widths.map(|w| right.cut_left(w).center(w, 32.0));
    ui.within("awake", |ui| ui.choices(home, &cells, &all));
    for (s, says) in ui.out.spots.iter_mut().rev().zip([tr("Keep the screen on until I stop it"), tr("Keep the screen on for an hour"), tr("Let the screen go dark as usual")]) {
        (s.label, s.tip) = (says.into(), Some(says.into()));
    }
    a.cut_right(8.0);
    let on = st.awake.is_some();
    let sign = a.cut_left(20.0);
    ui.part("cup", sign, |ui| ui.p.icon(g::CUP, sign, 17.0, if on { c.accent } else { c.text }));
    a.cut_left(12.0);
    let line = rect(a.x, if on { r.y + 7.0 } else { r.cy() - 9.0 }, a.w, 18.0);
    ui.part("screen", line, |ui| ui.p.text_fading(tr("Screen kept on"), line, Ui::style(12.5, 600, c.text, Align::Left), 14.0));
    if let Some(k) = &st.awake {
        let line = rect(a.x, r.y + 24.0, a.w, 16.0);
        ui.part("left", line, |ui| ui.p.text_fading(&awake_for(k), line, Ui::style(11.5, 400, c.dim, Align::Left), 14.0));
    }
}

fn tiles(ui: &mut Ui, a: &mut Rect) {
    let st = ui.st;
    let n = &st.net;
    let row = a.cut_top(62.0).columns(2, 8.0);
    let name = if n.name.is_empty() { tr("Not connected") } else { &n.name };
    match n.wifi {
        Some(on) if n.wireless || n.name.is_empty() => {
            wide(ui, row[0], if on { net_glyph(st) } else { g::WIFI[0] }, "Wi-Fi", if on { name } else { tr("Off") }, on, Act::Wifi(!on), Some(Act::Open(What::Quick(Quick::Wifi))))
        }
        w => {
            let page = (w.is_some() || links::any(st)).then_some(Act::Open(What::Quick(Quick::Wifi)));
            wide(ui, row[0], net_glyph(st), tr("Network"), name, n.online, page.clone().unwrap_or_else(|| Act::Url("ms-settings:network".into())), page)
        }
    }
    let bt = n.bluetooth.unwrap_or(false);
    let shown = listed(st);
    // What is running low comes first, and its number before its name: a long name is cut at the end.
    let sub = match (shown.iter().find(|d| d.low()), shown.iter().find(|d| d.connected && d.bluetooth)) {
        (Some(d), _) => format!("{} · {}", left(d).unwrap_or_default(), device_name(d)),
        _ if n.bluetooth.is_none() => tr("Not available").into(),
        _ if !bt => tr("Off").into(),
        (_, Some(d)) => device_name(d),
        _ => tr("On").into(),
    };
    let more = (n.bluetooth.is_some() || !shown.is_empty()).then_some(Act::Open(What::Quick(Quick::Bluetooth)));
    wide(ui, row[1], g::BLUETOOTH, "Bluetooth", &sub, bt, Act::Bluetooth(!bt), more);
    a.cut_top(8.0);
    let row = a.cut_top(62.0).columns(2, 8.0);
    let out = st.sound.devices.iter().find(|d| d.id == st.sound.device);
    wide(
        ui,
        row[0],
        if out.is_some_and(|d| d.headphones) { g::HEADPHONES } else { g::SPEAKER },
        tr("Sound"),
        out.map_or(tr("No output"), |d| &d.name),
        !st.sound.muted && out.is_some(),
        Act::Mute,
        Some(Act::Open(What::Quick(Quick::Sound))),
    );
    let plan = st.mode.map(mode_name).or(st.plans.iter().find(|p| p.active).map(|p| p.name.as_str())).unwrap_or("");
    let saver = st.battery.is_some_and(|b| b.saver) || st.mode == Some(Mode::Efficiency);
    wide(ui, row[1], if saver { g::LEAF } else { g::SPEED }, tr("Power"), plan, saver, Act::Open(What::Quick(Quick::Power)), Some(Act::Open(What::Quick(Quick::Power))));
    a.cut_top(12.0);
    if let Some(s) = brightness(st, ui.ctx) {
        let r = a.cut_top(38.0);
        ui.dial(Dial { sign: Some((g::SUN, rect(r.x, r.y, r.h, r.h), 16.7)), ..Dial::new(Slide::Brightness(s.monitor), Form::Pill, r, s.level) }, tr("Brightness"));
        a.cut_top(10.0);
    }
    let mut volume = a.cut_top(38.0);
    let button = volume.cut_right(38.0);
    volume.cut_right(6.0);
    controls::sound(ui, volume);
    a.cut_top(10.0);

    let label = tr("Volume mixer");
    let toggle = ui.icon_button(button, if st.mixer { g::UP } else { g::DOWN }, label, Act::Mixer);
    toggle.role = Role::Toggle(st.mixer);
    toggle.tip = Some(label.into());

    // Use the tile area so the volume control and the tray stay under the pointer.
    let mut tiles = a.cut_top(small_height(st) - 8.0);
    if st.mixer {
        ui.heading(tiles.cut_top(28.0), label);
        ui.out.body = Some((tiles, mixer::height(st)));
    } else {
        grid(ui, tiles);
    }
}

/// Four in a row, and no empty places in the first one.
pub(super) fn grid(ui: &mut Ui, mut a: Rect) {
    let all = switches(ui.st, ui.c.dark);
    let across = all.len().clamp(1, 4);
    let mut it = all.into_iter().peekable();
    while it.peek().is_some() {
        for (r, s) in a.cut_top(66.0).columns(across, 8.0).into_iter().zip(&mut it) {
            small(ui, r, s);
        }
        a.cut_top(8.0);
    }
}
/// The rows of small tiles, each with the gap after it. The mixer takes their place and needs that of two.
pub(super) fn small_height(st: &State) -> f32 {
    let rows = switches(st, true).len().div_ceil(4);
    if st.mixer && st.cfg.look.controls == Controls::Tiles {
        2.0 * 74.0
    } else {
        rows as f32 * 74.0
    }
}

/// What programs keep in the background, and what is there in every layout.
fn foot(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let icons = tray(st);
    if !icons.is_empty() {
        let mut heading = a.cut_top(28.0).inset(4.0, 0.0);
        let label = tr("Pin icons");
        let width = ui.p.measure(label, 13.0, 600) + 40.0;
        ui.button(heading.cut_right(width), Some(g::PIN), label, Kind::Normal, Act::Open(What::Quick(Quick::Tray)));
        ui.heading(heading.inset(-4.0, 0.0), tr("In the background"));
        for row in icons.chunks(TRAY_COLS) {
            for (i, r) in row.iter().zip(a.cut_top(42.0).columns(TRAY_COLS, 0.0)) {
                tray_icon(ui, *i, r.center(38.0, 38.0));
            }
        }
        a.cut_top(8.0);
    }
    let mut foot = a.cut_top(36.0);
    ui.icon_button(foot.cut_right(36.0), g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
    ui.icon_button(foot.cut_right(36.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    ui.icon_button(foot.cut_right(36.0), g::LOCK, tr("Lock"), Act::Session(Session::Lock));
    foot.cut_right(8.0);
    // How the battery is doing gives way to it, for this once.
    if st.tip == Some(Tip::Volume) && crate::tips::line(ui, Tip::Volume, foot, Align::Left).is_some() {
        return;
    }
    // The tiles and the list lead to the page about power themselves.
    let leads = !matches!(st.cfg.look.controls, Controls::Tiles | Controls::Ruler);
    ui.begin("state", foot);
    ui.live();
    let whole = foot;
    let mut said = None;
    if let Some(b) = &st.battery {
        let left = b.minutes.map(|m| format!(" · {}", smooth_core::i18n::span(m as i64 * 60))).unwrap_or_default();
        said = Some((battery_glyph(b), 18.0, c.text, smooth_core::i18n::percent(b.percent) + &left));
    } else if let Some(m) = st.in_use.microphone.first() {
        said = Some((g::MIC, 14.0, c.warn, tr("{} is listening").replace("{}", &st.app_name(m))));
    } else if leads {
        let saver = st.mode == Some(Mode::Efficiency);
        said = Some((if saver { g::LEAF } else { g::SPEED }, 15.0, c.dim, power_state(st)));
    }
    let mut wide = 0.0;
    if let Some((glyph, size, ink, words)) = said {
        ui.p.icon(glyph, foot.cut_left(24.0), size, ink);
        foot.cut_left(6.0);
        wide = (ui.p.measure(&words, 12.5, 400) + 1.0).min(foot.w);
        ui.p.text_fading(&words, foot, Ui::style(12.5, 400, c.dim, Align::Left), 16.0);
    }
    ui.end();
    if leads && wide > 0.0 {
        let r = rect(whole.x - 6.0, whole.y + 3.0, wide + 30.0 + 14.0, whole.h - 6.0);
        ui.spot(r, &format!("{}: {}", tr("Power"), power_state(st)), 9.0, Act::Open(What::Quick(Quick::Power)));
    }
}

/// What the next card on a page is about. Closer to that than to what comes before.
fn under(ui: &mut Ui, a: &mut Rect, title: &str) {
    let mut r = a.cut_top(TITLE);
    r.cut_top(9.0);
    ui.heading(r, title);
}

/// The small tiles that were chosen, as far as this PC has a use for them.
pub(super) fn switches(st: &State, dark: bool) -> Vec<Switch> {
    st.cfg.look.tiles.iter().filter_map(|t| switch(st, dark, *t)).take(TILES).collect()
}
pub(super) fn switch(st: &State, dark: bool, t: Tile) -> Option<Switch> {
    let focus = st.timer.as_ref().is_some_and(|t| t.focus);
    let to = |url: &str| Act::Url(url.into());
    let s = |glyph, label, on, act| Switch { glyph, label, short: label, on, act, dark: false, leads: None };
    // To the side Windows is on, and it goes along with Windows again: whoever never chose a side does not lose that by a look at the other.
    use smooth_core::config::Theme;
    let to_side = if dark != st.look.dark {
        Theme::Auto
    } else if dark {
        Theme::Light
    } else {
        Theme::Dark
    };
    let theme = Act::Set(Rc::new(move |c| c.look.theme = to_side));
    Some(match t {
        Tile::Quiet => s(g::BELL, tr("Do not disturb"), Some(st.cfg.alerts.do_not_disturb), Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true))),
        Tile::Focus => s(g::FOCUS, tr("Focus"), Some(focus), if focus { Act::TimerStop } else { Act::Focus }),
        Tile::Dark => Switch { dark: true, ..s(g::BRUSH, if dark { tr("Dark") } else { tr("Light") }, Some(dark), theme) },
        Tile::Screenshot => Switch { short: tr("Capture"), ..s(g::PICTURE, tr("Screenshot"), None, to("ms-screenclip:")) },
        Tile::Picker => s(g::PICKER, tr("Colour picker"), None, Act::ColorPicker),
        Tile::NightLight => s(g::NIGHT, tr("Night light"), None, to("ms-settings:nightlight")),
        Tile::Cast => s(g::CAST, tr("Cast"), None, to("ms-settings-connectabledevices:devicediscovery")),
        Tile::Accessibility => s(g::ACCESS, tr("Accessibility"), None, to("ms-settings:easeofaccess")),
        Tile::Vpn | Tile::Hotspot | Tile::Wireless => return links::switch(st, t),
        // Only Windows switches it. A PC without a battery has another way to save, on the page about its power.
        Tile::Saver => {
            let on = st.battery?.saver;
            Switch { leads: Some(tr(if on { "On" } else { "Off" }).into()), short: tr("Saver"), ..s(g::LEAF, tr("Energy saver"), Some(on), to(SAVER)) }
        }
    })
}
const SAVER: &str = "ms-settings:batterysaver";

/// What a value of the control centre is now, and its sign.
pub fn level(st: &State, ctx: Ctx, s: &Slide, form: Form) -> Option<(f32, char)> {
    match s {
        // The pill has no number and no other colour to say that it is muted.
        Slide::Volume => Some((if st.sound.muted && form == Form::Pill { 0.0 } else { st.sound.volume }, volume_glyph(&st.sound))),
        Slide::Music => st.tuned().map(|t| (t.loud.volume, super::bar::glyph_of(t.loud))),
        Slide::Brightness(m) if *m == ctx.monitor => brightness(st, ctx).map(|s| (s.level, g::SUN)),
        _ => None,
    }
}
/// All that a page says about the sound and the screens except how loud and how bright. While somebody drags, only those are
/// different, and then nothing has to be painted.
pub fn steady(st: &State, w: &What) -> Option<u64> {
    let more = match w {
        What::Quick(_) => mark((st.mixer, mixer::says(st), st.tip)),
        w if *w == crate::trumpet::PANEL => super::trumpet::says(st),
        // Whoever has the volume, and how loud the computer is, says nothing there.
        What::Player => return Some(mark(st.tuned().map(|t| (t.holder, t.loud.muted, t.note)))),
        // On the bar the number and the sign change where they are, as long as the number needs no more room.
        What::Island(i @ (Island::System | Island::Status | Island::Trumpet)) => {
            let (s, wide) = (&st.sound, percent(st.sound.volume) == percent(1.0));
            let mark_of_it = (crate::trumpet::awake(st), s.muted, &s.device);
            return Some(mark((st.volume_shown(), wide, (*i == Island::Trumpet).then_some(mark_of_it))));
        }
        _ => return None,
    };
    let s = &st.sound;
    let apps: Vec<_> = s.sessions.iter().map(|x| (&x.exe, x.volume.to_bits(), x.muted, x.playing, &x.on)).collect();
    let names = |d: &[smooth_platform::audio::Device]| d.iter().map(|d| mark((&d.id, &d.name, d.headphones))).collect::<Vec<_>>();
    let lit: Vec<_> = st.screens.iter().map(|s| s.monitor).collect();
    Some(mark((s.muted, &s.device, &s.input, names(&s.devices), names(&s.inputs), apps, lit, more)))
}

/// The name of a device, and what else there is to say about it, as in the panel of a call.
pub(super) fn short(name: &str) -> (&str, &str) {
    smooth_core::line::named(name)
}
pub(super) fn output_glyph(st: &State) -> char {
    if st.sound.devices.iter().any(|d| d.id == st.sound.device && d.headphones) {
        g::HEADPHONES
    } else {
        g::SPEAKER
    }
}
/// How the PC deals with its power, in a word or two.
pub(super) fn power_state(st: &State) -> String {
    match (&st.battery, st.mode) {
        (Some(b), _) => smooth_core::i18n::percent(b.percent),
        (None, Some(m)) => mode_name(m).into(),
        _ => st.plans.iter().find(|p| p.active).map(|p| p.name.clone()).unwrap_or_default(),
    }
}

/// The network, and Bluetooth if this PC has it.
pub(super) fn nets(st: &State) -> Vec<Net> {
    let n = &st.net;
    let open = |q| Some(Act::Open(What::Quick(q)));
    let mut out = vec![match n.wifi {
        Some(on) if n.wireless || n.name.is_empty() => Net {
            key: "Wi-Fi",
            glyph: if on { net_glyph(st) } else { g::WIFI[0] },
            title: if on && !n.name.is_empty() { n.name.clone() } else { "Wi-Fi".into() },
            sub: if !on {
                tr("Off")
            } else if n.name.is_empty() {
                tr("Not connected")
            } else {
                tr("Connected")
            }
            .into(),
            on: on && !n.name.is_empty(),
            switch: Some(Act::Wifi(!on)),
            more: open(Quick::Wifi),
        },
        w => Net {
            key: tr("Network"),
            glyph: net_glyph(st),
            title: if n.name.is_empty() { tr("Network").into() } else { n.name.clone() },
            sub: if n.online { tr("Connected by cable") } else { tr("Not connected") }.into(),
            on: n.online,
            switch: None,
            more: if w.is_some() || links::any(st) { open(Quick::Wifi) } else { Some(Act::Url("ms-settings:network".into())) },
        },
    }];
    let shown = listed(st);
    if n.bluetooth.is_some() || !shown.is_empty() {
        let on = n.bluetooth.unwrap_or(false);
        let (title, sub) = match (shown.iter().find(|d| d.low()), shown.iter().find(|d| d.connected && d.bluetooth)) {
            (Some(d), _) => (device_name(d), format!("{} · {}", tr("Low battery"), left(d).unwrap_or_default())),
            (_, Some(d)) => (device_name(d), left(d).unwrap_or_else(|| tr("Connected").into())),
            _ if n.bluetooth.is_none() => ("Bluetooth".into(), tr("Not available").into()),
            _ => ("Bluetooth".into(), if on { tr("On") } else { tr("Off") }.into()),
        };
        out.push(Net { key: "Bluetooth", glyph: g::BLUETOOTH, title, sub, on, switch: n.bluetooth.map(|on| Act::Bluetooth(!on)), more: open(Quick::Bluetooth) });
    }
    out
}

/// A card with rows of the same height, thin lines between them.
pub(super) fn card(ui: &mut Ui, a: &mut Rect, name: &str, n: usize, h: f32) -> Vec<Rect> {
    let r = a.cut_top(n as f32 * h);
    ui.row_card(("rows", name), r, TILE, ui.c.card);
    let rows: Vec<_> = (0..n).map(|i| rect(r.x, r.y + i as f32 * h, r.w, h)).collect();
    for q in rows.iter().skip(1) {
        ui.p.fill(rect(q.x + 46.0, q.y - 0.5, q.w - 60.0, 1.0), 0.0, ui.c.line.alpha(ui.c.line.a * 0.7));
    }
    rows
}
fn whole(rows: &[Rect]) -> Rect {
    rect(rows[0].x, rows[0].y, rows[0].w, rows[0].h * rows.len() as f32)
}
/// A row that leads out of here.
pub(super) fn leads_on(ui: &mut Ui, a: &mut Rect, glyph: char, label: &str, act: Act) {
    leads_with(ui, a, glyph, label, "", act);
}
/// `value`: how things stand there.
fn leads_with(ui: &mut Ui, a: &mut Rect, glyph: char, label: &str, value: &str, act: Act) {
    let (c, r) = (ui.c, a.cut_top(44.0));
    ui.row_card(("leads", label), r, TILE, c.card);
    ui.part(("leads", label), r, |ui| {
        ui.p.icon(glyph, rect(r.x + 14.0, r.y, 20.0, r.h), 15.0, c.dim);
        let wide = if value.is_empty() { 0.0 } else { ui.p.measure(value, 12.5, 400) + 12.0 };
        ui.right(value, rect(r.x + 46.0, r.y, r.w - 86.0, r.h), 12.5, 400, c.dim);
        ui.text(label, rect(r.x + 46.0, r.y, r.w - 86.0 - wide, r.h), 13.0, 500, c.text);
        ui.p.icon(g::RIGHT, rect(r.right() - 32.0, r.y, 18.0, r.h), 10.0, c.dim);
    });
    ui.spot(r, &if value.is_empty() { label.to_string() } else { format!("{label}: {value}") }, TILE, act);
}
/// One of several, in a card: the round light behind the check goes to whichever is chosen.
#[allow(clippy::too_many_arguments)]
pub(super) fn option(ui: &mut Ui, r: Rect, home: Rect, key: &str, glyph: char, (title, sub): (&str, &str), on: bool, act: Act) {
    let c = ui.c;
    let s = ui.spot(r.inset(4.0, 3.0), &if sub.is_empty() { title.to_string() } else { format!("{title}, {sub}") }, TILE - 4.0, act);
    s.role = Role::Radio(on);
    let q = rect(r.right() - 14.0 - 20.0, r.cy() - 10.0, 20.0, 20.0);
    if on {
        ui.tick("chosen", home, q);
    }
    ui.begin(("option", key), r);
    let i = rect(r.x + 14.0, r.y, 20.0, r.h);
    ui.part("sign", i, |ui| ui.p.icon(glyph, i, 16.0, if on { c.chosen } else { c.dim }));
    let t = rect(r.x + 46.0, r.y, r.w - 46.0 - 44.0, r.h);
    let (up, w) = if sub.is_empty() { (t, 500) } else { (rect(t.x, t.cy() - 17.5, t.w, 18.0), 500) };
    ui.p.text_fading(title, up, Ui::style(13.0, w, c.text, Align::Left), 20.0);
    if !sub.is_empty() {
        ui.p.text_fading(sub, rect(t.x, t.cy() + 0.5, t.w, 16.0), Ui::style(11.5, 400, c.dim, Align::Left), 20.0);
    }
    ui.end();
}
/// What a page is about, as large as it fits, and what there is to say about it.
fn hero(ui: &mut Ui, a: &mut Rect, name: &str, sub: &str) {
    hero_in(ui, a, name, sub, ui.c.dim);
}
pub(super) fn hero_in(ui: &mut Ui, a: &mut Rect, name: &str, sub: &str, ink: smooth_core::color::Color) {
    let c = ui.c;
    let r = a.cut_top(HERO).inset(4.0, 0.0);
    let size = [30.0, 26.0, 22.0].into_iter().find(|s| ui.p.measure(name, *s, 700) <= r.w).unwrap_or(22.0);
    let q = rect(r.x, r.y + 4.0, r.w, 40.0);
    ui.part(("hero", name), q, |ui| ui.p.text_fading(name, q, Ui::style(size, 700, c.text, Align::Left), 28.0));
    let q = rect(r.x, r.y + 45.0, r.w, 20.0);
    ui.part(("hero of", name), q, |ui| ui.text(sub, q, 13.0, 400, ink));
}

/// The network this PC is in by radio, as the list has it.
fn joined(st: &State) -> Option<&smooth_platform::net::Wifi> {
    st.net.networks.iter().find(|w| w.connected).filter(|_| st.net.wifi == Some(true) && !st.net.blocked)
}
fn others(st: &State) -> Vec<&smooth_platform::net::Wifi> {
    st.net.networks.iter().filter(|w| !w.connected).collect()
}
fn wifi_top(st: &State) -> f32 {
    match (joined(st), wired(st)) {
        (Some(_), _) => HERO + 38.0,
        (None, true) => HERO + 4.0,
        _ => 0.0,
    }
}
fn wired(st: &State) -> bool {
    st.net.online && !st.net.wireless && !st.net.name.is_empty()
}
fn wifi_list(st: &State) -> f32 {
    TITLE + others(st).len() as f32 * ROW + st.wifi_ask.is_some() as u8 as f32 * 46.0
}
fn wifi_height(st: &State) -> f32 {
    let listed = st.net.wifi == Some(true) && !st.net.blocked && !st.net.networks.is_empty();
    wifi_top(st)
        + if listed && others(st).is_empty() {
            0.0
        } else if listed {
            wifi_list(st) + 10.0
        } else if st.net.wifi.is_none() && wired(st) {
            0.0
        } else {
            200.0
        }
        + 44.0
}

fn wifi(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let on = st.net.wifi.unwrap_or(false);
    let refresh = on.then_some(if st.net.scanning { (tr("Refreshing…"), Act::None) } else { (tr("Refresh"), Act::RefreshWifi) });
    header(ui, &mut a, if st.net.wifi.is_some() { "Wi-Fi" } else { tr("Network") }, st.net.wifi.map(|on| (on, Act::Wifi(!on))), refresh);
    leads_on(ui, &mut a.cut_bottom(44.0), g::SETTINGS, tr("Network settings"), Act::Url("ms-settings:network".into()));
    a.cut_bottom(10.0);
    links::strip(ui, a.cut_bottom(links::strip_height(st)));
    if let Some(w) = joined(st) {
        hero(ui, &mut a, &w.ssid, if st.net.refused.as_ref() == Some(&w.ssid) { tr("That did not work") } else { signal(w.signal) });
        let mut r = a.cut_top(38.0);
        if w.auto.is_some() {
            let b = rect(r.right() - 34.0, r.y - 7.0, 34.0, 34.0);
            r.cut_right(40.0);
            let s = ui.icon_button(b, g::MORE, tr("More"), Act::Open(What::Menu(Menu::Wifi(w.ssid.clone()))));
            (s.detail, s.tip) = (w.ssid.clone(), Some(tr("More").into()));
        }
        let label = tr("Disconnect");
        let q = rect(r.x - 4.0, r.y - 4.0, ui.p.measure(label, 13.0, 500) + 17.0, 28.0);
        ui.part("disconnect", q, |ui| ui.text(label, q.inset(8.0, 0.0), 13.0, 500, c.bad));
        ui.spot(q, label, 9.0, Act::Disconnect);
    } else if wired(st) {
        hero(ui, &mut a, &st.net.name, tr("Connected by cable"));
        a.cut_top(4.0);
    }
    if st.net.wifi.is_none() {
        if !wired(st) {
            ui.empty(a, net_glyph(st), tr("Not connected"), "");
        }
    } else if !on {
        ui.empty(a, g::WIFI[0], tr("Wi-Fi is off"), "");
    } else if st.net.blocked {
        ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::PLACE, tr("Windows hides the network list"), tr("Allow location access for desktop apps"));
        ui.button(rect(a.cx() - 90.0, a.cy() + 28.0, 180.0, 34.0), None, tr("Open the Windows settings"), Kind::Normal, Act::Url("ms-settings:privacy-location".into()));
    } else if st.net.networks.is_empty() {
        ui.empty(a, g::WIFI[4], tr("Looking for networks…"), "");
    } else if !others(st).is_empty() {
        ui.out.body = Some((a, wifi_list(st)));
    }
}
fn signal(percent: u32) -> &'static str {
    match percent {
        75.. => tr("Excellent signal"),
        50..=74 => tr("Good signal"),
        25..=49 => tr("Fair signal"),
        _ => tr("Weak signal"),
    }
}

fn bluetooth(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.bluetooth.unwrap_or(false);
    // The switch is Bluetooth's alone, and says so: a mouse on its own receiver is not turned off by it.
    head(ui, &mut a, tr("Devices"), st.net.bluetooth.map(|on| (on, Act::Bluetooth(!on))));
    leads_on(ui, &mut a.cut_bottom(44.0), g::ADD, tr("Add a device"), Act::Url("ms-settings:bluetooth".into()));
    a.cut_bottom(10.0);
    if listed(st).is_empty() {
        ui.empty(a, g::BLUETOOTH, if on { tr("No paired devices") } else { tr("Bluetooth is off") }, "");
    } else {
        ui.out.body = Some((a, devices_height(st)));
    }
}
fn devices_height(st: &State) -> f32 {
    let shown = listed(st);
    shown.len() as f32 * 52.0 + if both(&shown) { TITLE } else { 0.0 }
}

/// What the Bluetooth page lists: what is paired while the radio is on, and whatever else tells its battery.
fn listed(st: &State) -> Vec<&Device> {
    let on = st.net.bluetooth == Some(true);
    let mut out: Vec<&Device> = st.devices.iter().filter(|d| on || !d.bluetooth).collect();
    out.sort_by_key(|d| !d.bluetooth);
    out
}

/// Put `new` in the order of `old`; what was not there goes to the end.
pub fn keep_places(old: &[Device], new: &mut [Device]) {
    new.sort_by_key(|d| old.iter().position(|o| o.id == d.id).unwrap_or(usize::MAX));
}

/// Whether there is something to set the other devices apart from.
fn both(shown: &[&Device]) -> bool {
    shown.iter().any(|d| d.bluetooth) && shown.iter().any(|d| !d.bluetooth)
}

fn device_name(d: &Device) -> String {
    match d.id.strip_prefix("xinput:").and_then(|i| i.parse::<u8>().ok()) {
        Some(0) => tr("Xbox controller").into(),
        Some(i) => format!("{} {}", tr("Xbox controller"), i + 1),
        None => d.name.clone(),
    }
}

/// What its switch does. While it is on its way it stands where it is going.
fn offer(d: &Device) -> Option<bool> {
    d.way.offer(d.going.unwrap_or(d.connected)).or(d.going.map(|on| !on))
}
/// How things stand with a device.
fn device_state(d: &Device, c: &smooth_core::color::Palette) -> (&'static str, smooth_core::color::Color) {
    match (d.going, d.failed) {
        (Some(true), _) => (tr("Connecting…"), c.dim),
        (Some(false), _) => (tr("Disconnecting…"), c.dim),
        (_, Some(true)) => (tr("No answer. Is it on?"), c.warn),
        (_, Some(false)) => (tr("Could not disconnect"), c.warn),
        _ if d.charging => (tr("Charging"), c.dim),
        // On its own receiver or a cable: there is nothing to let go of here, so it has no switch.
        _ if d.connected && !d.bluetooth => (tr("Connected without Bluetooth"), c.dim),
        _ if d.connected => (tr("Connected"), c.dim),
        // It can only begin by itself.
        _ if d.way == Way::Cut => (tr("Switch it on to connect"), c.dim),
        _ if d.bluetooth => (tr("Paired"), c.dim),
        _ => (tr("Asleep or switched off"), c.dim),
    }
}

/// What is left, as it is written beside a name.
fn left(d: &Device) -> Option<String> {
    d.battery.map(|l| match l {
        Level::Percent(p) => smooth_core::i18n::percent(p),
        Level::Rough(Rough::Empty) => tr("Empty").into(),
        Level::Rough(Rough::Low) => tr("Low").into(),
        Level::Rough(Rough::Medium) => tr("Medium").into(),
        Level::Rough(Rough::Full) => tr("Full").into(),
    })
}

/// The title and the words about what is running low. The number comes first: the bar has room for the title only,
/// and cuts it at the end.
pub fn low_words(low: &[&Device]) -> (String, String) {
    let one = |d: &Device| match d.battery {
        Some(Level::Percent(p)) => format!("{} · {}", smooth_core::i18n::percent(p), device_name(d)),
        _ => device_name(d),
    };
    match low {
        [d] => (one(d), tr("Its battery is running low").into()),
        _ => (tr("Batteries running low").into(), low.iter().map(|d| one(d)).collect::<Vec<_>>().join(", ")),
    }
}

fn device_glyph(k: Sort) -> char {
    match k {
        Sort::Mouse => g::MOUSE,
        Sort::Keyboard => g::KEYBOARD,
        Sort::Headset => g::HEADPHONES,
        Sort::Speaker => g::SPEAKER,
        Sort::Gamepad => g::GAMEPAD,
        Sort::Phone => g::PHONE,
        Sort::Other => g::BLUETOOTH,
    }
}

fn power(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, tr("Power"), None);
    if let Some(b) = &st.battery {
        let sub = if b.charging {
            tr("Charging").to_string()
        } else if b.plugged {
            tr("Plugged in").to_string()
        } else {
            b.minutes.map_or(tr("On battery").to_string(), |m| format!("{} {}", smooth_core::i18n::span(m as i64 * 60), tr("left")))
        };
        let r = a.cut_top(HERO).inset(4.0, 0.0);
        ui.begin("battery", r);
        ui.live();
        ui.text(&smooth_core::i18n::percent(b.percent), rect(r.x, r.y, r.w, 46.0), 36.0, 700, if b.percent <= 15 && !b.plugged { c.bad } else { c.text });
        ui.text(&sub, rect(r.x, r.y + 46.0, r.w, 20.0), 13.0, 400, c.dim);
        ui.end();
    }
    if let Some(m) = st.mode {
        under(ui, &mut a, tr("Power mode"));
        let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
        ui.segments(a.cut_top(40.0), &items);
    }
    if !st.plans.is_empty() {
        under(ui, &mut a, tr("Power plan"));
        let rows = card(ui, &mut a, "plans", st.plans.len(), 44.0);
        let home = whole(&rows);
        for (p, r) in st.plans.iter().zip(rows) {
            option(ui, r, home, &p.name, g::BOLT, (&p.name, ""), p.active, Act::Plan(p.id));
        }
    }
    a.cut_top(GAP);
    if let Some(b) = &st.battery {
        leads_with(ui, &mut a, g::LEAF, tr("Energy saver"), tr(if b.saver { "On" } else { "Off" }), Act::Url(SAVER.into()));
        a.cut_top(GAP);
    }
    leads_on(ui, &mut a, g::SETTINGS, tr("Power settings"), Act::Url("ms-settings:powersleep".into()));
}
fn power_height(st: &State) -> f32 {
    let plans = st.plans.len() as f32;
    st.battery.is_some() as u8 as f32 * (HERO + 44.0 + GAP) + st.mode.is_some() as u8 as f32 * (TITLE + 40.0) + if plans > 0.0 { TITLE + plans * 44.0 } else { 0.0 } + GAP + 44.0
}

pub(super) fn choice(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.plate(("choice", label), r, TILE, if on { c.chosen.alpha(0.22) } else { c.card });
    ui.begin(("choice", label), r);
    let mut a = r.inset(14.0, 0.0);
    let q = a.cut_right(20.0);
    if on {
        ui.part("check", q, |ui| ui.p.icon(g::CHECK, q, 13.0, c.chosen));
    }
    ui.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
    ui.end();
    ui.spot(r, label, TILE, act).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui, q: Quick) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    match q {
        Quick::Tray => {
            for i in tray(st) {
                let r = a.cut_top(46.0).inset(0.0, 2.0);
                let key = st.tray[i].pin_key.clone();
                let label = tray_label(st, i);
                let on = st.cfg.bar.tray_pins.contains(&key);
                ui.row_card(("tray", &key), r, TILE, c.card);
                let name = mark(&key);
                ui.toggle(r, 12.0, TILE, on, &label, toggle_pin(key));
                ui.begin(("tray", name), r);
                let mut row = r.inset(12.0, 0.0);
                ui.picture(&IconRef::File(format!("tray:{i}")), row.cut_left(22.0).center(16.0, 16.0));
                row.cut_left(10.0);
                row.cut_right(54.0);
                ui.text(&label, row, 13.0, 500, c.text);
                ui.end();
            }
        }
        Quick::Wifi => {
            under(ui, &mut a, if joined(st).is_some() || wired(st) { tr("Other networks") } else { tr("Networks") });
            let list = others(st);
            // Around the field for a password there are two cards.
            let ask = st.wifi_ask.as_ref().and_then(|w| list.iter().position(|x| x.ssid == *w));
            let first = ask.map_or(list.len(), |i| i + 1);
            for (n, part) in [&list[..first], &list[first..]].into_iter().enumerate().filter(|p| !p.1.is_empty()) {
                let rows = card(ui, &mut a, if n == 0 { "networks" } else { "more networks" }, part.len(), ROW);
                for (w, r) in part.iter().zip(rows) {
                    let ask = w.secure && !w.known;
                    // Who one is there is asked by Windows, with all it takes.
                    let act = if w.by_windows { Act::Url("ms-settings:network-wifi".into()) } else { Act::Connect(w.ssid.clone(), ask) };
                    let of = ui.out.spots.len();
                    let s = ui.spot(r.inset(4.0, 3.0), &format!("{}, {}", w.ssid, signal(w.signal)), TILE - 4.0, act);
                    s.role = if w.by_windows { Role::Button } else { Role::Radio(false) };
                    let note = if st.net.failed.as_ref() == Some(&w.ssid) {
                        Some((tr("Could not connect"), c.warn))
                    } else if st.net.refused.as_ref() == Some(&w.ssid) {
                        Some((tr("That did not work"), c.warn))
                    } else {
                        w.by_windows.then(|| (tr("You sign in through Windows"), c.dim))
                    };
                    s.detail = note.map(|n| n.0.to_string()).unwrap_or_default();
                    if w.auto.is_some() {
                        let menu = Act::Open(What::Menu(Menu::Wifi(w.ssid.clone())));
                        s.alt = menu.clone();
                        let b = rect(r.right() - if w.secure { 70.0 } else { 44.0 }, r.y, 30.0, r.h).center(30.0, 30.0);
                        ui.spot(b, &format!("{}, {}", tr("More"), w.ssid), 9.0, menu);
                        ui.out.reveals.push(Reveal { of, at: of + 1, glyph: g::MORE, look: Look::Plain });
                    }
                    ui.begin(("network", &w.ssid), r);
                    let q = rect(r.x + 14.0, r.y, 20.0, r.h);
                    ui.part("signal", q, |ui| ui.p.icon(g::WIFI[(w.signal as usize).div_ceil(25).clamp(1, 4)], q, 16.0, c.dim));
                    let mut t = rect(r.x + 46.0, r.y, r.w - 60.0, r.h);
                    if w.secure {
                        ui.p.icon(g::LOCK, t.cut_right(18.0), 11.0, c.faint);
                        t.cut_right(8.0);
                    }
                    if w.auto.is_some() {
                        t.cut_right(32.0);
                    }
                    let up = if note.is_some() { rect(t.x, t.cy() - 17.5, t.w, 18.0) } else { t };
                    ui.p.text_fading(&w.ssid, up, Ui::style(13.0, 500, c.text, Align::Left), 20.0);
                    if let Some((says, ink)) = note {
                        ui.text(says, rect(t.x, t.cy() + 0.5, t.w, 16.0), 11.5, 400, ink);
                    }
                    ui.end();
                }
                if n == 0 && ask.is_some() {
                    let mut f = a.cut_top(46.0).inset(0.0, 5.0);
                    ui.button(f.cut_right(90.0), None, tr("Connect"), Kind::Primary, Act::Submit(Field::WifiPassword));
                    f.cut_right(8.0);
                    ui.field(f, Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
                }
            }
        }
        Quick::Vpn => links::vpns(ui, a),
        Quick::Bluetooth => {
            let shown = listed(st);
            let two = both(&shown);
            // One column for the batteries, whether or not there is a switch beside them.
            let able = shown.iter().any(|d| offer(d).is_some());
            for (own, title) in [(true, "devices"), (false, "others")] {
                let part: Vec<_> = shown.iter().filter(|d| !two && own || two && d.bluetooth == own).collect();
                if part.is_empty() {
                    continue;
                }
                if !own {
                    under(ui, &mut a, tr("Other devices"));
                }
                let rows = card(ui, &mut a, title, part.len(), 52.0);
                for (d, r) in part.into_iter().zip(rows) {
                    let (how, ink) = device_state(d, &c);
                    if let Some(on) = offer(d) {
                        let act = if d.going.is_some() { Act::None } else { Act::Device(d.id.clone(), on) };
                        // Two of them can have the same name.
                        ui.within(&d.id, |ui| ui.toggle(r.inset(4.0, 3.0), 10.0, TILE - 4.0, !on, &format!("{}: {how}", device_name(d)), act));
                    }
                    ui.begin(("device", &d.id), r);
                    ui.p.icon(device_glyph(d.kind), rect(r.x + 14.0, r.y, 20.0, r.h), 16.0, if d.connected { c.accent } else { c.dim });
                    let mut t = rect(r.x + 46.0, r.y, r.w - 62.0, r.h);
                    if able {
                        t.cut_right(52.0);
                    }
                    if let Some(l) = left(d) {
                        let q = t.cut_right(ui.p.measure(&l, 13.0, 600) + 2.0);
                        t.cut_right(10.0);
                        let ink = match () {
                            _ if d.low() => c.bad,
                            _ if d.connected => c.text,
                            _ => c.faint,
                        };
                        ui.part("level", q, |ui| ui.right(&l, q, 13.0, 600, ink));
                    }
                    // What is only remembered is pale.
                    let pale = !d.connected && !d.bluetooth;
                    ui.p.text_fading(&device_name(d), rect(t.x, t.cy() - 18.5, t.w, 19.0), Ui::style(13.0, 500, if pale { c.dim } else { c.text }, Align::Left), 20.0);
                    let q = rect(t.x, t.cy() + 0.5, t.w, 16.0);
                    ui.part("how", q, |ui| ui.text(how, q, 11.5, 400, ink));
                    ui.end();
                }
            }
        }
        Quick::Sound => {
            let s = &st.sound;
            for (title, list, now) in [(tr("Listen on"), &s.devices, &s.device), (tr("Speak into"), &s.inputs, &s.input)] {
                if list.is_empty() {
                    continue;
                }
                under(ui, &mut a, title);
                let rows = card(ui, &mut a, title, list.len(), ROW);
                let home = whole(&rows);
                let mic = std::ptr::eq(list, &s.inputs);
                ui.within(title, |ui| {
                    for (d, r) in list.iter().zip(rows) {
                        let glyph = match () {
                            _ if d.headphones => g::HEADPHONES,
                            _ if mic => g::MIC,
                            _ => g::SPEAKER,
                        };
                        let act = if mic { Act::Input(d.id.clone()) } else { Act::Output(d.id.clone()) };
                        option(ui, r, home, &d.id, glyph, short(&d.name), d.id == *now, act);
                    }
                });
            }
            if st.tip == Some(Tip::Mixer) {
                let mut r = rect(a.x, a.y + 9.0, a.w - 4.0, TITLE - 9.0);
                r.cut_left(ui.p.measure(tr("Apps"), 12.5, 600).ceil() + 24.0);
                crate::tips::line(ui, Tip::Mixer, r, Align::Right);
            }
            under(ui, &mut a, tr("Apps"));
            let r = a.cut_top(mixer::height(st) + 12.0);
            ui.row_card("apps", r, TILE, c.card);
            mixer::rows(ui, r.inset(12.0, 6.0));
            mixer::more(ui, a.cut_top(mixer::more_height(st)));
            a.cut_top(GAP);
            leads_on(ui, &mut a, g::SETTINGS, tr("Sound settings"), Act::Url("ms-settings:sound".into()));
        }
        Quick::Main if st.mixer => super::mixer::rows(ui, a),
        _ => {}
    }
}

/// How high the list under the slider is on the page of the sound.
fn sound_list(st: &State) -> f32 {
    let part = |n: usize| if n > 0 { TITLE + n as f32 * ROW } else { 0.0 };
    part(st.sound.devices.len()) + part(st.sound.inputs.len()) + TITLE + mixer::height(st) + 12.0 + mixer::more_height(st) + GAP + 44.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_keeps_volume_and_tray_in_place() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let closed = size(&st, ctx, Quick::Main);
        st.mixer = true;
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(mixer::height(&st), 56.0);
        st.sound.sessions = vec![smooth_platform::audio::Session { exe: String::new(), volume: 0.5, muted: false, playing: true, on: vec![] }; 10];
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(mixer::height(&st), 560.0);
    }
    /// Only how loud and how bright it is may change without painting.
    #[test]
    fn nothing_but_a_level_is_shown_without_painting() {
        let mut st = crate::render::demo(true, None, None);
        let page = What::Quick(Quick::Sound);
        let was = steady(&st, &page);
        assert!(was.is_some() && steady(&st, &What::Home).is_none());
        st.sound.volume = 0.11;
        st.screens.iter_mut().for_each(|s| s.level = 0.2);
        assert_eq!(steady(&st, &page), was);
        let differs = |change: &dyn Fn(&mut State)| {
            let mut st = crate::render::demo(true, None, None);
            change(&mut st);
            steady(&st, &page) != was
        };
        assert!(differs(&|st| st.sound.muted ^= true));
        assert!(differs(&|st| st.sound.device = "another".into()));
        assert!(differs(&|st| st.sound.input = "another".into()));
        assert!(differs(&|st| st.sound.sessions[0].volume = 0.01));
        assert!(differs(&|st| st.screens.clear()));
    }
    /// Without a screen that can be dimmed, without Wi-Fi and Bluetooth, and with everything: nothing is cut off, and
    /// what is not there leaves no hole.
    #[test]
    fn every_layout_is_as_tall_as_what_the_pc_has() {
        use smooth_core::config::Controls;
        let ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        for way in Controls::ALL {
            let mut st = crate::render::demo(true, None, None);
            st.cfg.look.controls = *way;
            let all = size(&st, ctx, Quick::Main).1;
            st.screens.clear();
            let less = size(&st, ctx, Quick::Main).1;
            assert!(less < all && all < 760.0, "{way:?}: {less} {all}");
        }
    }
}
