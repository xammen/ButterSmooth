// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The rows of the volume mixer: an app, how loud it is and where it plays. Below them on the page of the sound is what
//! BetterTrumpet adds, if it is there.
use super::bar::percent;
use super::settings::List;
use crate::services::Mark;
use crate::state::*;
use crate::trumpet;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::trumpet::{Wish, HOME, NAME};
use smooth_core::{rect, Rect};
use smooth_platform::audio::{Device, Session};

const ROW: f32 = 56.0;
/// The question whether the widget is to be on the bar, with the room above it.
const OFFER: f32 = 44.0;
const PRESET: f32 = 44.0;
const HEAD: f32 = 28.0;

fn output<'a>(st: &'a State, on: &[String]) -> Option<&'a Device> {
    st.sound.devices.iter().find(|d| on.first() == Some(&d.id))
}
fn glyph(d: Option<&Device>) -> char {
    if d.is_some_and(|d| d.headphones) {
        g::HEADPHONES
    } else {
        g::SPEAKER
    }
}

/// The Start menu often knows a program by a better name than its file.
pub(super) fn called(st: &State, exe: &str) -> String {
    let by_target = || st.apps.iter().find(|a| a.target.eq_ignore_ascii_case(exe));
    by_target().filter(|_| !st.names.contains_key(exe)).map_or_else(|| st.app_name(exe), |a| a.name.clone())
}

pub fn height(st: &State) -> f32 {
    st.sound.sessions.len().max(1) as f32 * ROW
}
/// How an app gets to another output, from its row.
#[derive(Clone, Copy, PartialEq)]
enum Choose {
    /// Nowhere on this page.
    No,
    /// Not this one, but its line ends where those of the others do.
    Not,
    /// In a menu.
    Menu,
}
pub fn rows(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.sound.sessions.is_empty() {
        let r = a.cut_top(40.0);
        ui.part("silence", r, |ui| ui.text(tr("Nothing is playing"), r.inset(4.0, 0.0), 13.0, 400, c.faint));
    }
    // Where it is always the same place there is nothing to choose.
    let choose = st.trumpet.known().is_some() && st.sound.devices.len() > 1;
    for s in &st.sound.sessions {
        // Of Windows itself nothing can be moved.
        let how = match choose {
            false => Choose::No,
            _ if s.exe.is_empty() => Choose::Not,
            _ => Choose::Menu,
        };
        row(ui, a.cut_top(ROW).inset(4.0, 2.0), s, how);
    }
}
/// One app.
fn row(ui: &mut Ui, mut r: Rect, s: &Session, choose: Choose) {
    let (st, c) = (ui.st, ui.c);
    let all = r;
    {
        ui.begin(("app", &s.exe), r);
        ui.live();
        let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { called(st, &s.exe) };
        let i = r.cut_left(32.0).center(30.0, 30.0);
        if s.exe.is_empty() {
            ui.p.icon(g::SPEAKER, i, 18.0, c.dim);
        } else {
            ui.picture(&IconRef::App(s.exe.clone()), i);
        }
        ui.spot(i, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 9.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
        r.cut_left(12.0);
        let on = output(st, &s.on);
        // The lines of all rows end at the same place.
        let button = (choose != Choose::No).then(|| r.cut_right(42.0)).filter(|_| choose != Choose::Not).map(|q| rect(q.right() - 32.0, all.cy() - 16.0, 32.0, 32.0));
        let mut top = r.cut_top(24.0);
        ui.right(&if s.muted { tr("Muted").to_string() } else { percent(s.volume) }, top.cut_right(64.0), 11.5, 400, c.dim);
        // Only what plays somewhere else says where.
        let place = on.filter(|d| d.id != st.sound.device).map_or("", |d| &d.name);
        let w = ui.p.measure(&name, 12.5, 600).ceil() + 1.0;
        ui.text(&name, rect(top.x, top.y, w.min(top.w), top.h), 12.5, 600, c.text);
        if !place.is_empty() && top.w - w > 48.0 {
            ui.text(place, rect(top.x + w + 8.0, top.y + 0.5, top.w - w - 8.0, top.h), 11.5, 400, c.faint);
        }
        let line = r.cut_top(18.0);
        let v = if s.muted { 0.0 } else { s.volume };
        let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, c.level);
        ui.p.circle(b.x + 6.0 + (b.w - 12.0) * v, b.cy(), 7.0, c.level.mix(c.text, 0.35));
        ui.end();
        let slide = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
        slide.role = Role::Slider;
        slide.glow = None;
        slide.value = v;
        if let Some(q) = button {
            let b = ui.icon_button(
                q,
                glyph(on.or(st.sound.devices.iter().find(|d| d.id == st.sound.device))),
                &format!("{} {name}", tr("Play through")),
                Act::Open(What::Menu(Menu::Output(s.exe.clone()))),
            );
            b.tip = Some(on.map_or(tr("Play through").to_string(), |d| d.name.clone()));
        }
    }
}

/// What is shown here that the sound itself does not say, for `quick::steady`.
pub fn says(st: &State) -> u64 {
    let presets = st.trumpet.known().map(|k| k.presets.iter().map(|p| (p.name.clone(), p.last)).collect::<Vec<_>>());
    smooth_compose::painter::mark((presets, more_height(st).to_bits()))
}

/// How high the part of BetterTrumpet is, with the room above it.
pub fn more_height(st: &State) -> f32 {
    trumpet_height(st) + if trumpet::offers(st) { OFFER } else { 0.0 }
}
fn trumpet_height(st: &State) -> f32 {
    match st.trumpet.known() {
        Some(k) if !k.presets.is_empty() => 12.0 + HEAD + 4.0 + k.presets.len() as f32 * PRESET,
        Some(_) if trumpet::icon(st).is_some() => 12.0 + PRESET,
        None if !st.trumpet.running && trumpet::installed(st).is_some() => 12.0 + PRESET,
        _ => 0.0,
    }
}
pub fn more(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if trumpet::offers(st) {
        let r = a.cut_top(OFFER);
        super::inbox::ask_once(ui, rect(r.x, r.y + 10.0, r.w, 32.0), g::SPEAKER, tr("The mixer on the bar, too?"), [true, false].map(Act::TrumpetOffer));
    }
    if trumpet_height(st) == 0.0 {
        return;
    }
    a.cut_top(12.0);
    let line = |ui: &mut Ui, r: Rect, glyph, label: &'static str, act| {
        ui.part("trumpet", r, |ui| {
            let mut q = r.inset(4.0, 0.0);
            ui.p.icon(glyph, q.cut_left(32.0), 15.0, c.dim);
            q.cut_left(12.0);
            ui.text(label, q, 13.0, 400, c.dim);
        });
        ui.spot(r, label, 10.0, act);
    };
    let Some(k) = st.trumpet.known() else {
        return line(ui, a.cut_top(PRESET).inset(0.0, 2.0), g::QUEUE, tr("Start BetterTrumpet"), Act::StartTrumpet);
    };
    let mixer = trumpet::icon(st);
    if k.presets.is_empty() {
        let i = mixer.unwrap_or_default();
        return line(ui, a.cut_top(PRESET).inset(0.0, 2.0), g::QUEUE, tr("Open the mixer of BetterTrumpet"), Act::Tray(i));
    }
    let mut head = a.cut_top(HEAD);
    if let Some(i) = mixer {
        let label = tr("Open the mixer of BetterTrumpet");
        ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::QUEUE, label, Act::Tray(i)).tip = Some(label.into());
    }
    if k.presets.len() > 1 {
        for (glyph, label, wish) in [(g::RIGHT, tr("Next preset"), Wish::Next), (g::LEFT, tr("Previous preset"), Wish::Previous)] {
            ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), glyph, label, Act::Trumpet(wish)).tip = Some(label.into());
        }
    }
    ui.heading(head, tr("Presets"));
    a.cut_top(4.0);
    for p in &k.presets {
        super::quick::choice(ui, a.cut_top(PRESET).inset(0.0, 2.0), &p.name, p.last, Act::Trumpet(Wish::Apply(p.name.clone())));
    }
}

/// In the settings: is it there, and what for.
pub(super) fn settings(l: &mut List) {
    let st = l.ui.st;
    let t = &st.trumpet;
    l.section(NAME);
    let version = t.known().map(|k| k.version.trim_end_matches(".0").to_string()).unwrap_or_default();
    let version = if version.is_empty() { String::new() } else { tr("Version {}").replace("{}", &version) };
    let open = trumpet::mixer(st);
    match (t.running, trumpet::installed(st), open) {
        (true, ..) if t.mute => l.says(tr("BetterTrumpet does not answer"), tr("It may have been started as administrator")),
        (true, _, true) => l.button(tr("Connected"), &version, tr("Open its mixer"), Act::TrumpetMixer),
        (true, ..) => l.says(tr("Connected"), &version),
        (_, Some(_), _) => l.button(tr("Installed, but not running"), "", tr("Start it"), Act::StartTrumpet),
        _ => l.button(tr("Not found on this PC"), tr("A volume mixer that goes well with ButterSmooth"), tr("Have a look at it"), Act::Url(HOME.into())),
    }
    if trumpet::settings(st) {
        l.button(tr("Settings of BetterTrumpet"), "", tr("Open"), Act::TrumpetSettings);
    }
    l.more("trumpet", tr("What BetterTrumpet adds"), |l| {
        for (sign, s) in [
            (g::HEADPHONES, tr("An output of its own for each app, from its menu in the dock and from the volume mixer")),
            (g::SPEAKER, tr("A widget for the bar, with the volume of every app, its output and your presets")),
            (g::QUEUE, tr("Your presets on the sound page and in the search of Start")),
            (g::SHIELD, tr("ButterSmooth asks it only while you look at the sound, and nothing leaves this PC. The volume of each app works without it.")),
        ] {
            l.fact(Mark::Sign(sign), s);
        }
    });
}
