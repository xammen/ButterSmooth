// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The panel of the widget of BetterTrumpet: one line for where the sound goes and how loud, one for every app, and one for the
//! presets. It has the same size whatever is opened in it: the outputs come as a small list that lies over the lines. The volumes
//! are those of Windows, so all but the presets and the outputs of single apps is there without BetterTrumpet, too.
use super::mixer;
use super::quick;
use crate::dial::{Dial, Form, Number, KNOB};
use crate::state::*;
use crate::trumpet;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::i18n::tr;
use smooth_core::line::{apart, named};
use smooth_core::trumpet::{preset_name, taken, Wish, DEFAULT, HOME};
use smooth_core::{inner, rect, Rect};
use smooth_platform::audio::{Device, Session};

const W: f32 = 404.0;
const PAD: f32 = 10.0;
/// The line of the output in use, one app, and the presets at the foot.
const TOP: f32 = 44.0;
const ROW: f32 = 36.0;
const FOOT: f32 = 32.0;
/// From here on down there are the apps.
pub const UNDER: f32 = PAD + TOP + 4.0;
const GAP: f32 = 5.0;
/// More lines than this are scrolled, and half of one says so.
const MOST: usize = 9;
/// The columns every line has: a sign, a name, the volume with its number, and where it is heard.
const SIGN: f32 = 28.0;
const NAME: f32 = 134.0;
const NUMBER: f32 = 34.0;
const TO: f32 = 30.0;
const CHIP: f32 = 28.0;
const CHIP_LONG: f32 = 130.0;
/// The panel itself, and what is lit in it.
pub const ROUND: f32 = 24.0;
const LIT: f32 = 11.0;
/// The list of outputs: one that needs a second line, how many can be seen at once, and its edge.
const LIST: f32 = 198.0;
const PLACE: f32 = 30.0;
const PLACE_TWO: f32 = 42.0;
const SEEN: f32 = 8.5;
const EDGE: f32 = 4.0;

/// In `State::unfolded`: the apps that say nothing.
pub const QUIET: &str = "quiet apps";

/// Those that matter, and those that would only be in the way: Windows itself, what has no window and makes no sound, and
/// ButterSmooth. By their names, so that none of them jumps when it falls silent.
fn crowd(st: &State) -> (Vec<&Session>, Vec<&Session>) {
    let ours = |exe: &str| {
        let file = smooth_platform::util::file_stem(exe).to_lowercase();
        file == "buttersmooth" || file == "smooth"
    };
    let window = |exe: &str| st.wins.iter().any(|w| w.exe.eq_ignore_ascii_case(exe));
    // Whoever has turned one down wants to find it again.
    let touched = |s: &Session| s.muted || s.volume < 0.995;
    let matters = |s: &&Session| !s.exe.is_empty() && !ours(&s.exe) && (s.playing || window(&s.exe) || touched(s));
    let (mut a, mut b): (Vec<_>, Vec<_>) = st.sound.sessions.iter().partition(matters);
    a.sort_by_key(|s| mixer::called(st, &s.exe).to_lowercase());
    b.sort_by_key(|s| (s.exe.is_empty(), mixer::called(st, &s.exe).to_lowercase()));
    (a, b)
}
fn name_of(st: &State, s: &Session) -> String {
    if s.exe.is_empty() {
        tr("System sounds").into()
    } else {
        mixer::called(st, &s.exe)
    }
}
/// The outputs an app can be sent to, and whether it can be told to follow Windows again. Only what is sure to work.
fn ways<'a>(st: &'a State, s: &Session) -> (Vec<&'a Device>, bool) {
    let Some(k) = st.trumpet.known().filter(|_| !s.exe.is_empty()) else { return (vec![], false) };
    let here = |d: &Device| s.on.first() == Some(&d.id);
    let all: Vec<_> = st.sound.devices.iter().filter(|d| here(d) || !k.moves(&s.exe, &d.id).is_empty()).collect();
    let back = !k.moves(&s.exe, DEFAULT).is_empty();
    if back || all.iter().any(|d| !here(d)) {
        (all, back)
    } else {
        (vec![], false)
    }
}
fn movable(st: &State, s: &Session) -> bool {
    let (to, back) = ways(st, s);
    back || !to.is_empty()
}
fn unfolded(st: &State) -> bool {
    st.unfolded.contains(&QUIET)
}
/// How many lines there are, folded and as it is.
fn lines(st: &State) -> (usize, usize) {
    let (a, b) = crowd(st);
    let few = a.len().max(1) + !b.is_empty() as usize;
    (few, few + if unfolded(st) { b.len() } else { 0 })
}

/// What is shown here that the sound itself does not say, for `quick::steady`.
pub fn says(st: &State) -> u64 {
    let t = &st.trumpet;
    let presets = t.known().map(|k| (k.starting, k.can.clone(), k.presets.iter().map(|p| (p.name.clone(), p.last)).collect::<Vec<_>>()));
    let ways: Vec<_> = st.sound.sessions.iter().map(|s| movable(st, s)).collect();
    let crowd = crowd(st).1.len();
    smooth_compose::painter::mark((t.running, t.mute, t.naming, &t.routing, &st.unfolded, presets, ways, crowd, trumpet::settings(st)))
}

/// Whether how it sounds now can be kept as a preset.
fn keeps(st: &State) -> bool {
    st.trumpet.known().is_some_and(|k| !k.starting)
}
/// Why the name in the field cannot be used.
fn unusable(st: &State) -> bool {
    let (k, name) = (st.trumpet.known(), preset_name(st.draft(Field::Preset)));
    k.zip(name).is_some_and(|(k, n)| taken(&k.presets, &n))
}
/// What there is to say about BetterTrumpet itself, and what a click on it does.
fn foot(st: &State) -> Option<(&'static str, &'static str, Act)> {
    if st.trumpet.running {
        return match st.trumpet.known() {
            Some(k) if k.starting => Some((tr("BetterTrumpet is starting…"), "", Act::None)),
            _ if st.trumpet.mute => Some((tr("BetterTrumpet does not answer"), "", Act::None)),
            _ => None,
        };
    }
    Some(match trumpet::installed(st) {
        Some(_) => (tr("BetterTrumpet is not running"), tr("Start it"), Act::StartTrumpet),
        None => (tr("Presets come with BetterTrumpet"), tr("Have a look at it"), Act::Url(HOME.into())),
    })
}
/// The same whatever is opened in it.
pub fn size(st: &State, max: f32) -> (f32, f32) {
    let few = lines(st).0;
    let seen = if few > MOST { MOST as f32 - 0.5 } else { few as f32 };
    let h = 2.0 * PAD + TOP + GAP + seen * ROW + GAP + FOOT;
    (W, h.min(max))
}

pub fn draw(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    ui.out.steady = quick::steady(st, &trumpet::PANEL);
    let mut a = r.inset(PAD, PAD);
    let top = a.cut_top(TOP);
    a.cut_top(GAP);
    output(ui, top);
    let foot = a.cut_bottom(FOOT);
    a.cut_bottom(GAP);
    presets(ui, foot);
    ui.out.body = Some((a, lines(st).1 as f32 * ROW));
}

fn sign_of(d: Option<&Device>) -> char {
    if d.is_some_and(|d| d.headphones) {
        g::HEADPHONES
    } else {
        g::SPEAKER
    }
}
/// The outputs by what tells them apart; the second is empty unless two would look the same.
fn told(st: &State) -> Vec<(String, String)> {
    apart(&st.sound.devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>())
}
/// Where in a line everything is: the sign, the name, the line of the volume, the number, and the way to the outputs.
fn columns(r: Rect) -> [Rect; 5] {
    let mut a = rect(r.x + 8.0, r.y, r.w - 12.0, r.h);
    let sign = a.cut_left(SIGN).center(SIGN, SIGN);
    a.cut_left(8.0);
    let name = a.cut_left(NAME).center(NAME, SIGN);
    a.cut_left(10.0);
    let to = a.cut_right(TO).center(TO, SIGN);
    a.cut_right(5.0);
    [sign, name, rect(a.x, r.cy() - 14.0, a.w - NUMBER, 28.0), rect(a.right() - NUMBER, r.y, NUMBER, r.h), to]
}
/// The way to the outputs of all (`None`), or of one app.
fn leads(ui: &mut Ui, r: Rect, sign: char, who: Option<&str>, label: &str, detail: &str, own: bool) {
    let c = ui.c;
    let open = ui.st.trumpet.routing.as_deref() == Some(who.unwrap_or(""));
    let key = ("to", who.unwrap_or(""));
    ui.part((key, sign), r, |ui| ui.p.icon(sign, r, 15.0, if own || open { c.text } else { c.dim }));
    let s = ui.spot(r, label, 8.0, Act::Open(What::Menu(Menu::Places(who.map(String::from)))));
    (s.role, s.detail, s.tip) = (Role::Fold(open), detail.into(), (!open && !detail.is_empty()).then(|| detail.into()));
}

/// Where the sound goes, and how loud all of it is.
fn output(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    if st.trumpet.routing.as_deref() == Some("") {
        ui.plate("open", r, CARD, c.glow);
    }
    let [sign, name, line, number, to] = columns(r);
    let d = Dial {
        sign: Some((super::bar::volume_glyph(&st.sound), sign, 16.0)),
        number: Some(Number { r: number, size: 13.5, weight: 600, align: Align::Right }),
        quiet: st.sound.muted,
        ..Dial::new(Slide::Volume, Form::Line, line, st.sound.volume)
    };
    let s = ui.dial(d, tr("Volume"));
    (s.r, s.run) = (r, Some(line.inset(KNOB / 2.0, 0.0)));
    super::controls::mutes(ui, sign);
    let at = st.sound.devices.iter().position(|d| d.id == st.sound.device);
    let all = at.map_or("", |i| &st.sound.devices[i].name);
    let says = at.map_or_else(|| tr("No output").to_string(), |i| told(st).swap_remove(i).0);
    ui.part(("output", &says), name, |ui| ui.p.text_fading(&says, name, Ui::style(13.5, 600, c.text, Align::Left), 20.0));
    if st.sound.devices.len() > 1 || at.is_none() && !st.sound.devices.is_empty() {
        // For the pointer. The keyboard has the sign at the end of the line, which does the same.
        let wide = (ui.p.measure(&says, 13.5, 600) + 12.0).min(NAME + 6.0);
        let s = ui.spot(rect(name.x - 6.0, name.y, wide, name.h), &says, 8.0, Act::Open(What::Menu(Menu::Places(None))));
        (s.role, s.origin) = (Role::Text, Some(to));
        leads(ui, to, sign_of(at.map(|i| &st.sound.devices[i])), None, tr("Choose the output"), all, true);
    } else {
        ui.part("only", to, |ui| ui.p.icon(sign_of(at.map(|i| &st.sound.devices[i])), to, 15.0, c.dim));
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let (all, quiet) = crowd(st);
    if all.is_empty() {
        let r = a.cut_top(ROW).inset(10.0, 0.0);
        ui.part("silence", r, |ui| ui.text(tr("Nothing is playing"), r, 13.0, 400, c.dim));
    }
    let names = told(st);
    // Without anything to choose the lines are as long as they can be, all of them.
    let choose = all.iter().chain(&quiet).any(|s| movable(st, s));
    for s in all {
        app(ui, a.cut_top(ROW), s, &names, choose);
    }
    if quiet.is_empty() {
        return;
    }
    let open = unfolded(st);
    let from = a.y;
    let r = a.cut_top(ROW);
    let mut q = rect(r.x + 10.0, r.y, r.w - 20.0, r.h);
    for s in quiet.iter().take(3) {
        let i = q.cut_left(18.0).center(18.0, 18.0);
        ui.part(("quiet", &s.exe), i, |ui| if s.exe.is_empty() { ui.p.icon(g::SPEAKER, i, 13.0, c.dim) } else { ui.picture(&IconRef::App(s.exe.clone()), i) });
        q.cut_left(3.0);
    }
    q.cut_left(7.0);
    let label = tr("In the background ({})").replace("{}", &quiet.len().to_string());
    ui.part("more", q, |ui| ui.text(&label, q, 13.0, 400, c.dim));
    ui.arrow(QUIET, rect(r.right() - 27.0, r.y, 16.0, r.h), 9.0, c.dim, open);
    ui.spot(r, &label, LIT, Act::Unfold(QUIET)).role = Role::Fold(open);
    if open {
        for s in quiet {
            app(ui, a.cut_top(ROW), s, &names, choose);
        }
        ui.out.opened = Some(rect(r.x, from, r.w, a.y - from));
    }
}

/// One app, all of it in one line.
fn app(ui: &mut Ui, r: Rect, s: &Session, names: &[(String, String)], choose: bool) {
    let (st, c) = (ui.st, ui.c);
    let [sign, name, mut line, mut number, to] = columns(r);
    if !choose {
        (line.w, number.x) = (line.w + TO, number.x + TO);
    }
    let called = name_of(st, s);
    let b = rect(line.x, line.cy() - 2.5, line.w, 5.0);
    let run = line.inset(6.5, 0.0);
    let slide = ui.spot(r, &called, LIT, Act::Slide(Slide::App(s.exe.clone())));
    (slide.role, slide.value, slide.run) = (Role::Slider, s.volume, Some(run));
    if s.muted {
        slide.detail = tr("Muted").into();
    }
    ui.begin(("app", &s.exe), r);
    if st.trumpet.routing.as_ref().is_some_and(|w| *w == s.exe && !w.is_empty()) {
        ui.p.fill(r, LIT, c.glow);
    }
    ui.live();
    let i = sign.center(24.0, 24.0);
    if s.exe.is_empty() {
        ui.p.icon(g::SPEAKER, i, 16.0, c.dim);
    } else {
        ui.picture(&IconRef::App(s.exe.clone()), i);
    }
    let at = st.sound.devices.iter().position(|d| s.on.first() == Some(&d.id));
    // Only what plays somewhere else says where.
    let place = at.filter(|i| st.sound.devices[*i].id != st.sound.device).map_or("", |i| &names[i].0);
    let w = (ui.p.measure(&called, 13.0, 500).ceil() + 1.0).min(name.w);
    ui.p.text_fading(&called, rect(name.x, name.y, w, name.h), Ui::style(13.0, 500, if s.muted { c.dim } else { c.text }, Align::Left), 20.0);
    // All of it, or enough to know which one it is.
    if !place.is_empty() && ui.p.measure(place, 12.0, 400).min(56.0) <= name.w - w - 7.0 {
        ui.p.text_fading(place, rect(name.x + w + 7.0, name.y + 0.5, name.w - w - 7.0, name.h), Ui::style(12.0, 400, c.faint, Align::Left), 20.0);
    }
    // Muted it still says how loud it would be.
    let fill = if s.muted { c.level.mix(c.solid, 0.55) } else { c.level };
    let x = run.x + run.w * s.volume;
    ui.p.fill(b, 2.5, c.track);
    ui.p.fill(rect(b.x, b.y, x - b.x, b.h), 2.5, fill);
    ui.p.circle(x, b.cy(), 6.5, fill);
    if s.muted {
        ui.p.icon(g::MUTE, rect(number.right() - 18.0, number.y, 18.0, number.h), 13.0, c.dim);
    } else {
        ui.right(&((s.volume * 100.0).round() as u32).to_string(), number, 12.5, 400, c.dim);
    }
    ui.end();
    if s.playing && !s.muted {
        // Up to where the knob begins.
        ui.out.lights.push(crate::lights::Light { exe: s.exe.clone(), r: rect(b.x + 3.0, b.cy() - 1.0, run.w, 2.0), fill: ((x - b.x - 11.0) / run.w).max(0.0), color: c.on_level.alpha(0.6) });
    }
    let what = if s.muted { tr("Unmute") } else { tr("Mute") };
    let m = ui.spot(sign, &format!("{what} {called}"), 8.0, Act::MuteApp(s.exe.clone(), !s.muted));
    (m.role, m.tip) = (Role::Toggle(s.muted), Some(what.into()));
    if choose && movable(st, s) {
        let d = at.map(|i| &st.sound.devices[i]);
        let now = d.or(st.sound.devices.iter().find(|d| d.id == st.sound.device));
        leads(ui, to, sign_of(now), Some(&s.exe), &format!("{} {called}", tr("Play through")), now.map_or("", |d| &d.name), !place.is_empty());
    }
}

/// The presets, what there is to say about BetterTrumpet, or the name of a new one: always one line.
fn presets(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    a = a.center(a.w, CHIP);
    if st.trumpet.naming {
        return naming(ui, a);
    }
    if trumpet::settings(st) {
        let label = tr("Settings of BetterTrumpet");
        ui.icon_button(a.cut_right(TO), g::SETTINGS, label, Act::TrumpetSettings).tip = Some(label.into());
        a.cut_right(4.0);
    }
    if let Some((says, does, act)) = foot(st) {
        if !does.is_empty() {
            let w = ui.p.measure(does, 13.0, 600).ceil() + 26.0;
            ui.button(a.cut_right(w), None, does, Kind::Normal, act).detail = says.into();
            a.cut_right(10.0);
        }
        return ui.part("foot", a, |ui| ui.p.text_fading(says, a.inset(8.0, 0.0), Ui::style(12.5, 400, c.dim, Align::Left), 16.0));
    }
    let Some(k) = st.trumpet.known() else { return };
    let keep = tr("Keep this as a preset");
    if k.presets.is_empty() {
        if keeps(st) {
            let short = tr("Keep these volumes");
            let w = (ui.p.measure(short, 12.5, 500).ceil() + 1.0 + 41.0).min(a.w);
            let r = a.cut_left(w);
            ui.plate("new preset", r, LIT, c.card);
            ui.part("new preset", r, |ui| {
                ui.p.icon(g::ADD, rect(r.x + 10.0, r.y, 13.0, r.h), 11.0, c.text);
                ui.text(short, rect(r.x + 30.0, r.y, r.w - 34.0, r.h), 12.5, 500, c.text);
            });
            ui.spot(r, keep, LIT, Act::PresetName(true));
        }
        return;
    }
    if keeps(st) {
        ui.icon_button(a.cut_right(TO), g::ADD, keep, Act::PresetName(true)).tip = Some(keep.into());
        a.cut_right(6.0);
    }
    let wide: Vec<f32> = k.presets.iter().map(|p| (ui.p.measure(&p.name, 12.5, 500).ceil() + 23.0).min(CHIP_LONG)).collect();
    let (seen, more) = fitting(&wide, a.w);
    for (p, w) in k.presets.iter().zip(&wide).take(seen) {
        let r = a.cut_left(*w);
        a.cut_left(GAP);
        ui.plate(("preset", &p.name), r, LIT, if p.last { c.track } else { c.card });
        ui.part(("preset", &p.name), r, |ui| ui.p.text_fading(&p.name, r.inset(11.0, 0.0), Ui::style(12.5, 500, c.text, Align::Left), 16.0));
        let s = ui.spot(r, &p.name, LIT, Act::Trumpet(Wish::Apply(p.name.clone())));
        (s.role, s.detail, s.alt) = (Role::Radio(p.last), tr("Preset").into(), Act::Open(What::Menu(Menu::Preset(p.name.clone()))));
    }
    if more {
        let r = a.cut_left(MORE);
        let on = k.presets[seen..].iter().any(|p| p.last);
        let label = format!("+{}", k.presets.len() - seen);
        ui.plate("more presets", r, LIT, if on { c.track } else { c.card });
        ui.part("more presets", r, |ui| ui.center(&label, r, 12.5, 500, c.text));
        ui.spot(r, tr("Presets"), LIT, Act::Open(What::Menu(Menu::Presets))).detail = label;
    }
}
const MORE: f32 = 40.0;
/// How many of them have room beside each other, and whether there has to be one that leads to the others.
fn fitting(wide: &[f32], room: f32) -> (usize, bool) {
    let count = |room: f32| {
        let mut x = 0.0;
        wide.iter()
            .take_while(|w| {
                x += **w + GAP;
                x - GAP <= room
            })
            .count()
    };
    match count(room) {
        n if n == wide.len() => (n, false),
        _ => (count(room - MORE - GAP), true),
    }
}
fn naming(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.icon_button(a.cut_right(TO), g::CLOSE, tr("Cancel"), Act::PresetName(false));
    a.cut_right(4.0);
    // Why it cannot be used stands where one would click.
    let bad = unusable(st);
    let label = if bad { tr("Name in use") } else { tr("Save") };
    let w = ui.p.measure(label, 13.0, 600).ceil() + 26.0;
    let yes = a.cut_right(w);
    a.cut_right(6.0);
    ui.field(a, Field::Preset, tr("Name of the preset"), None, 13.0);
    if bad {
        ui.part("why", yes, |ui| ui.center(label, yes, 12.5, 500, c.warn));
        let s = ui.spot(yes, tr("There is already a preset with this name"), 0.0, Act::Submit(Field::Preset));
        (s.off, s.glow, s.tip) = (true, None, Some(tr("There is already a preset with this name").into()));
        return;
    }
    let able = preset_name(st.draft(Field::Preset)).is_some();
    let s = ui.button(yes, None, label, if able { Kind::Primary } else { Kind::Normal }, Act::Submit(Field::Preset));
    if !able {
        (s.off, s.glow) = (true, None);
    }
}

/// One line of the list of outputs.
struct Place {
    id: String,
    sign: char,
    name: String,
    more: String,
    on: bool,
}
/// Where all of it can be heard, or one app.
fn places(st: &State, who: Option<&str>) -> Vec<Place> {
    let names = told(st);
    let line = |d: &Device, on| {
        let i = st.sound.devices.iter().position(|x| x.id == d.id).unwrap_or(0);
        let (name, more) = names[i].clone();
        Place { id: d.id.clone(), sign: sign_of(Some(d)), name, more, on }
    };
    let Some(exe) = who else { return st.sound.devices.iter().map(|d| line(d, d.id == st.sound.device)).collect() };
    let Some(s) = st.sound.sessions.iter().find(|s| s.exe == exe) else { return vec![] };
    let (to, back) = ways(st, s);
    // Windows does not say whether it was told to play there or only follows, so what is marked is where it is heard.
    let home = back.then(|| Place { id: DEFAULT.into(), sign: g::RESTART, name: tr("The same as in Windows").into(), more: String::new(), on: false });
    home.into_iter().chain(to.into_iter().map(|d| line(d, s.on.first() == Some(&d.id)))).collect()
}
fn high(p: &Place) -> f32 {
    if p.more.is_empty() {
        PLACE
    } else {
        PLACE_TWO
    }
}
pub fn list_size(st: &State, sh: &Shared, who: Option<&str>) -> (f32, f32) {
    let all = places(st, who);
    let wide = all.iter().map(|p| sh.measure(&p.name, 13.0, 500, None).0.ceil() + 2.0 * EDGE + 34.0 + 27.0).fold(LIST, f32::max);
    (wide.min(260.0), all.iter().map(high).sum::<f32>().min(SEEN * PLACE) + 2.0 * EDGE)
}
/// The list lies on the lines of the panel, so nothing of them may shine through it.
pub fn list(ui: &mut Ui, who: Option<&str>) {
    let (a, c) = (ui.p.area(), ui.c);
    ui.p.fill(a, MENU, c.solid.alpha(1.0));
    ui.p.fill(a, MENU, c.raised.alpha(c.raised.a * 0.7));
    ui.out.body = Some((a.inset(EDGE, EDGE), places(ui.st, who).iter().map(high).sum()));
}
pub fn list_body(ui: &mut Ui, who: Option<&str>) {
    let c = ui.c;
    let mut a = ui.p.area();
    for p in places(ui.st, who) {
        let r = a.cut_top(high(&p));
        ui.part(("place", &p.id, p.on), r, |ui| {
            ui.p.icon(p.sign, rect(r.x + 8.0, r.y, 18.0, r.h), 14.0, if p.on { c.text } else { c.dim });
            let t = rect(r.x + 34.0, r.y, r.w - 34.0 - 27.0, r.h);
            if p.more.is_empty() {
                ui.p.text_fading(&p.name, t, Ui::style(13.0, 500, c.text, Align::Left), 16.0);
            } else {
                ui.p.text_fading(&p.name, rect(t.x, t.cy() - 18.0, t.w, 19.0), Ui::style(13.0, 500, c.text, Align::Left), 16.0);
                ui.p.text_fading(&p.more, rect(t.x, t.cy() + 0.5, t.w, 16.0), Ui::style(11.5, 400, c.dim, Align::Left), 16.0);
            }
            if p.on {
                ui.p.icon(g::CHECK, rect(r.right() - 24.0, r.y, 14.0, r.h), 11.0, c.text);
            }
        });
        let act = match who {
            _ if p.on => Act::None,
            None => Act::Output(p.id.clone()),
            Some(exe) => Act::Route(exe.into(), p.id.clone()),
        };
        let s = ui.spot(r, &p.name, inner(MENU, EDGE), act);
        (s.role, s.detail) = (Role::Radio(p.on), p.more);
    }
}
/// What the list is about, for screen readers.
pub fn list_name(st: &State, who: Option<&str>) -> String {
    who.map_or(tr("Choose the output").into(), |e| format!("{} {}", tr("Play through"), mixer::called(st, e)))
}
/// Where the sign is that leads to this list, on a panel at `r` that is not scrolled.
pub fn leads_from(st: &State, r: Rect, who: Option<&str>) -> Option<Rect> {
    let a = r.inset(PAD, PAD);
    let Some(exe) = who else { return Some(columns(rect(a.x, a.y, a.w, TOP))[4]) };
    let (all, quiet) = crowd(st);
    let n = all.iter().position(|s| s.exe == exe).or_else(|| Some(all.len() + 1 + quiet.iter().position(|s| s.exe == exe)?))?;
    Some(columns(rect(a.x, a.y + TOP + GAP + n as f32 * ROW, a.w, ROW))[4])
}
/// The name of one output in as few words as it takes, for a menu.
pub fn said(st: &State, d: &Device) -> String {
    let i = st.sound.devices.iter().position(|x| x.id == d.id);
    match i.map(|i| told(st).swap_remove(i)) {
        Some((name, more)) if !more.is_empty() => format!("{name} ({more})"),
        Some((name, _)) => name,
        None => named(&d.name).0.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Out;

    /// The page and its list, at the size it takes.
    fn panel(view: &str) -> (State, Out, Out, f32) {
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, view).unwrap();
        let (w, h) = size(&st, 900.0);
        let top = crate::views::company::tests::rehearse(&st, w, h, |ui| draw(ui, ui.p.area()));
        let (r, tall) = top.body.unwrap();
        assert!(r.bottom() <= h - PAD + 0.5 && (r.h >= tall - 0.5 || view.contains("quiet") || r.h == (MOST as f32 - 0.5) * ROW), "{view}: {} of {tall}", r.h);
        let rest = crate::views::company::tests::rehearse(&st, r.w, tall, body);
        assert!(rest.spots.iter().all(|s| s.r.bottom() <= tall + 0.5 && s.r.right() <= r.w + 0.5), "{view}");
        (st, top, rest, h)
    }
    fn count(o: &Out, f: impl Fn(&Act) -> bool) -> usize {
        o.spots.iter().filter(|s| f(&s.act)).count()
    }
    /// The list that lies on it.
    fn lies(view: &str) -> Out {
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, view).unwrap();
        let who = st.trumpet.routing.clone().filter(|w| !w.is_empty());
        let sh = smooth_compose::Gfx::new().unwrap().shared.clone();
        let (w, h) = list_size(&st, &sh, who.as_deref());
        let (r, tall) = crate::views::company::tests::rehearse(&st, w, h, |ui| list(ui, who.as_deref())).body.unwrap();
        crate::views::company::tests::rehearse(&st, r.w, tall, |ui| list_body(ui, who.as_deref()))
    }
    /// Whatever is opened, and however many there are, it stays where it is. All can be hit, and has a name.
    #[test]
    fn it_never_changes_its_size() {
        crate::reel::on_stage();
        let high = |view: &str| panel(view).3;
        let usual = high("trumpet-panel");
        for more in ["-outputs", "-route", "-back", "-quiet", "-save", "-taken", "-first", "-muted", "-starting", "-away", "-none", "-one"] {
            assert_eq!(high(&format!("trumpet-panel{more}")), usual, "{more}");
        }
        assert!(high("trumpet-panel-full") <= 322.0 && high("trumpet-panel-fifteen") <= 440.0);
        for view in ["trumpet-panel", "trumpet-panel-back-fifteen", "trumpet-panel-quiet-many", "trumpet-panel-save"] {
            let (_, top, rest, _) = panel(view);
            for s in top.spots.iter().chain(&rest.spots) {
                assert!(s.r.h >= 27.9 && s.r.w >= 27.9 && !s.label.is_empty(), "{view}: {} {:?}", s.label, s.r);
            }
        }
        // A second line only for those that need it.
        let two = |view| lies(view).spots.iter().filter(|s| !s.detail.is_empty()).count();
        assert_eq!((two("trumpet-panel-outputs"), two("trumpet-panel-same-outputs")), (0, 2));
    }
    #[test]
    fn only_what_can_be_done_is_offered() {
        crate::reel::on_stage();
        let (st, top, rest, _) = panel("trumpet-panel");
        assert_eq!(count(&top, |a| matches!(a, Act::TrumpetSettings)), 1);
        assert_eq!(count(&rest, |a| matches!(a, Act::Slide(Slide::App(_)))), 4, "those in the background are folded away");
        assert_eq!(count(&rest, |a| matches!(a, Act::Open(What::Menu(Menu::Places(Some(_)))))), 4);
        assert_eq!(count(&rest, |a| matches!(a, Act::Output(_))), 0);
        assert_eq!(rest.lights.len(), 3, "one that is muted has none");
        assert!(rest.lights.iter().all(|l| l.reach(&st.peaks) > 0.0 && l.reach(&st.peaks) <= l.r.w * l.fill));
        assert_eq!(count(&lies("trumpet-panel-outputs"), |a| matches!(a, Act::Output(_))), 4, "what is in use is only marked");
        assert_eq!(count(&panel("trumpet-panel-one").1, |a| matches!(a, Act::Open(What::Menu(Menu::Places(_))))), 0);
        // Back to the default is only there if it can be done.
        let routes = |view| count(&lies(view), |a| matches!(a, Act::Route(..)));
        assert_eq!((routes("trumpet-panel-route"), routes("trumpet-panel-back")), (4, 5));
        // Without BetterTrumpet the volumes are still there.
        for view in ["trumpet-panel-away", "trumpet-panel-none"] {
            let (_, top, rest, _) = panel(view);
            assert_eq!(count(&top, |a| matches!(a, Act::TrumpetSettings)), 0);
            assert_eq!(count(&top, |a| matches!(a, Act::StartTrumpet | Act::Url(_))), 1);
            assert_eq!(count(&rest, |a| matches!(a, Act::Open(_))) + count(&top, |a| matches!(a, Act::Trumpet(_) | Act::PresetName(_))), 0);
            assert_eq!(count(&rest, |a| matches!(a, Act::Slide(Slide::App(_)))), 4);
        }
    }
    #[test]
    fn a_name_that_is_taken_cannot_be_saved() {
        crate::reel::on_stage();
        let off = |view| panel(view).1.spots.iter().find(|s| matches!(s.act, Act::Submit(_))).unwrap().off;
        assert!(!off("trumpet-panel-save") && off("trumpet-panel-taken"));
    }
    /// While somebody turns the volume nothing is painted, but everything else that is different is.
    #[test]
    fn it_is_steady_while_only_the_volume_moves() {
        crate::reel::on_stage();
        let what = crate::trumpet::PANEL;
        let (mut st, ..) = panel("trumpet-panel");
        let was = quick::steady(&st, &what);
        (st.sound.volume, st.peaks) = (0.9, vec![]);
        assert!(was.is_some() && quick::steady(&st, &what) == was);
        st.trumpet.known.as_mut().unwrap().presets[0].last = true;
        assert_ne!(quick::steady(&st, &what), was);
        st.trumpet.known.as_mut().unwrap().presets[0].last = false;
        assert_eq!(quick::steady(&st, &what), was);
        st.trumpet.routing = Some("x".into());
        assert_ne!(quick::steady(&st, &what), was);
    }
}
