// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The workspaces: each with a small picture of where its windows go, and the page that gives a name to a new one.
use crate::spaces::{Before, Naming, Spacing};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::i18n::tr;
use smooth_core::places::Stands;
use smooth_core::resume::Arrangement;
use smooth_core::spaces::{sketch, Space, MOST, SIGNS};
use smooth_core::{inner, rect, Rect};

const W: f32 = 480.0;
const PAD: f32 = 18.0;
const HEAD: f32 = 34.0;
const ROW: f32 = 108.0;
const GAP: f32 = 8.0;
const FOOT: f32 = 36.0;
/// The picture in a row, with the same air on three sides, and the one on the page where it gets its name.
const PICTURE: (f32, f32) = (184.0, ROW - 24.0);
const LARGE: f32 = 128.0;
const KEY: f32 = 28.0;
const FIELD: f32 = 40.0;
const LABEL: f32 = 26.0;
const APP: f32 = 40.0;
/// So many apps can be added by hand: a row of them.
const ADDABLE: usize = 9;
const EMPTY: f32 = 150.0;

/// The signs to choose from. Each has a name, which a workspace goes by until somebody types another.
pub fn sign(n: usize) -> (char, &'static str) {
    [
        ('\u{E821}', tr("Work")),
        (g::CODE, tr("Code")),
        (g::BRUSH, tr("Design")),
        (g::MUSIC, tr("Music")),
        (g::GAMEPAD, tr("Games")),
        ('\u{E80F}', tr("Home")),
        (g::EDIT, tr("Writing")),
        ('\u{E714}', tr("Video")),
        ('\u{E82D}', tr("Reading")),
        (g::GLOBE, tr("Web")),
    ][n % SIGNS]
}
/// What was done, for the line that takes it back.
pub fn undone(b: &Before) -> String {
    if b.at.is_some() { tr("“{}” is deleted") } else { tr("“{}” is up to date") }.replace("{}", &b.space.name)
}
/// The names of the apps in it.
pub(super) fn apps(st: &State, a: &Arrangement) -> String {
    st.apps_of(a).into_iter().map(|a| a.1).collect::<Vec<_>>().join(", ")
}
/// What could be opened too: the pinned apps that are not in it.
fn addable(st: &State, n: &Naming) -> Vec<String> {
    let inside = |id: &String| n.what.windows.iter().any(|w| w.app == *id);
    let pins = st.pins().iter().filter(|p| !n.more.contains(p));
    n.more.iter().chain(pins.filter(|p| st.app(p).is_some())).filter(|p| !inside(p)).take(ADDABLE).cloned().collect()
}
/// Those that were chosen would come first in that list, and jump there under the pointer. So it keeps the order of the pins.
fn in_order(st: &State, n: &Naming) -> Vec<String> {
    let mut all = addable(st, n);
    all.sort_by_key(|a| st.pins().iter().position(|p| p == a).unwrap_or(usize::MAX));
    all
}

pub fn key(st: &State) -> &'static str {
    if st.naming.is_some() {
        "name"
    } else {
        "list"
    }
}
fn has_foot(st: &State) -> bool {
    st.spaces.all.len() < MOST || st.gone_space.is_some()
}
pub fn size(st: &State, max: f32) -> (f32, f32) {
    let h = match &st.naming {
        Some(n) => {
            let more = if in_order(st, n).is_empty() { 0.0 } else { LABEL + APP + 14.0 };
            2.0 * PAD + HEAD + LARGE + 14.0 + FIELD + 12.0 + APP + 14.0 + more + FOOT
        }
        None if st.spaces.all.is_empty() => 2.0 * PAD + HEAD + EMPTY + FOOT,
        None => 2.0 * PAD + HEAD + st.spaces.all.len() as f32 * (ROW + GAP) - GAP + if has_foot(st) { 12.0 + FOOT } else { 0.0 },
    };
    (W, h.min(max))
}

pub fn draw(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    ui.out.place.0 = st.naming.is_some() as i32;
    let head = a.cut_top(HEAD);
    if let Some(n) = &st.naming {
        return naming(ui, head, a, n);
    }
    ui.title(tr("Workspaces"), rect(head.x, head.y, head.w, 24.0));
    if has_foot(st) {
        let foot = a.cut_bottom(FOOT);
        a.cut_bottom(12.0);
        footer(ui, foot);
    }
    if st.spaces.all.is_empty() {
        let r = rect(a.x, a.y - 6.0, a.w, a.h);
        return ui.empty(r, g::SPACES, tr("There is no workspace yet"), tr("It opens your apps where you want them, all at once"));
    }
    ui.out.body = Some((a, st.spaces.all.len() as f32 * (ROW + GAP) - GAP));
}

/// The way to a new one, or back from what was just done.
fn footer(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(b) = &st.gone_space else {
        ui.button(r, None, tr("Save what is open as a workspace"), Kind::Normal, Act::Space(Spacing::New));
        return;
    };
    let says = undone(b);
    ui.part(("undone", &says), r, |ui| {
        let mut q = r.inset(4.0, 0.0);
        let label = tr("Undo");
        let w = ui.p.measure(label, 13.0, 600).ceil() + 28.0;
        let key = q.cut_right(w).center(w, 30.0);
        ui.button(key, None, label, Kind::Normal, Act::Space(Spacing::Undo)).detail = says.clone();
        q.cut_right(10.0);
        ui.text(&says, q, 13.0, 400, c.dim);
    });
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    if st.naming.is_some() {
        return;
    }
    let mut a = ui.p.area();
    for (i, s) in st.spaces.all.iter().enumerate() {
        let r = a.cut_top(ROW);
        a.cut_top(GAP);
        ui.within(("space", s.id), |ui| row(ui, r, i, s));
    }
}

fn row(ui: &mut Ui, r: Rect, i: usize, s: &Space) {
    let (st, c) = (ui.st, ui.c);
    let here = st.spaces.here == Some(s.id);
    let names = apps(st, &s.what);
    ui.row_card("row", r, CARD, c.card);
    let of = ui.out.spots.len();
    let spot = ui.spot(r, &tr("Open {}").replace("{}", &s.name), CARD, Act::Space(Spacing::Open(s.id)));
    spot.detail = if here { format!("{}, {names}", tr("Open now")) } else { names.clone() };
    spot.help = format!("Ctrl + Win + Alt + {}", i + 1);
    let mut q = r.inset(12.0, 12.0);
    let at = q.cut_left(PICTURE.0);
    ui.part("picture", at, |ui| picture(ui, &s.what, at, 15.0));
    q.cut_left(16.0);
    let mut top = q.cut_top(22.0);
    let n = (i + 1).to_string();
    let end = top.cut_right(14.0);
    ui.part("number", end, |ui| ui.right(&n, end, 12.0, 400, c.faint));
    let (gl, _) = sign(s.sign);
    ui.part("name", top, |ui| {
        let mut top = top;
        ui.p.icon(gl, top.cut_left(18.0), 15.0, if here { c.accent } else { c.dim });
        top.cut_left(8.0);
        ui.text(&s.name, top, 15.0, 600, c.text);
    });
    q.cut_top(4.0);
    // Two lines of names, or as much of them as there is room for.
    let words = rect(q.x, q.y, q.w, 32.0);
    ui.part("apps", words, |ui| {
        ui.p.clip(words);
        ui.p.text(&names, words, smooth_compose::TextStyle { size: 12.0, weight: 400, align: Align::Left, color: c.dim, wrap: true });
        ui.p.unclip();
    });
    let mut x = r.right() - 8.0 - 3.0 * KEY;
    for (glyph, label, act) in
        [(g::REFRESH, tr("Save what is open now in {}"), Spacing::Update(s.id)), (g::EDIT, tr("Change {}"), Spacing::Rename(s.id)), (g::DELETE, tr("Delete {}"), Spacing::Delete(s.id))]
    {
        let at = ui.out.spots.len();
        let label = label.replace("{}", &s.name);
        let b = ui.spot(rect(x, r.bottom() - 7.0 - KEY, KEY, KEY), &label, inner(CARD, 7.0).max(8.0), Act::Space(act));
        b.tip = Some(label.clone());
        ui.out.reveals.push(Reveal { of, at, glyph, look: Look::Plain });
        x += KEY;
    }
}

/// The screens with the windows on them, each with the icon of its app in its middle.
pub(super) fn picture(ui: &Ui, a: &Arrangement, room: Rect, icon: f32) {
    let c = ui.c;
    let k = sketch(a, room, 2.0);
    // Each window hides what is behind it, whatever the ground is made of.
    // Only darker than the ground of the theme.
    let ground = if c.dark { c.solid.mix(smooth_core::color::Color::BLACK, 0.6) } else { c.solid.mix(smooth_core::color::Color::BLACK, 0.06) }; // typed
    let sheet = if c.dark { c.solid.mix(c.text, 0.2) } else { c.raised };
    for s in &k.screens {
        ui.p.fill(*s, 4.0, ground);
    }
    for (_, r) in &k.windows {
        ui.p.fill(r.inset(-1.0, -1.0), 4.0, ground);
        ui.p.fill(*r, 3.0, sheet);
    }
    for (i, r) in &k.windows {
        // One that is all covered shows no icon: it would belong to the window in front of it.
        let mid = r.center_point();
        let after = k.windows.iter().skip_while(|w| w.0 != *i).skip(1);
        let hidden = after.into_iter().any(|w| w.1.contains(mid.0, mid.1));
        if hidden {
            continue;
        }
        let side = icon.min(r.w - 2.0).min(r.h - 2.0).max(6.0);
        ui.picture(&IconRef::App(a.windows[*i].app.clone()), r.center(side, side));
    }
}

fn naming(ui: &mut Ui, head: Rect, mut a: Rect, n: &Naming) {
    let (st, c) = (ui.st, ui.c);
    let title = if n.id.is_some() { tr("Change the workspace") } else { tr("New workspace") };
    ui.title(title, rect(head.x, head.y, head.w, 24.0));
    let shown = a.cut_top(LARGE);
    a.cut_top(14.0);
    ui.row_card("shown", shown, CARD, c.card);
    let some = n.what.windows.iter().any(|w| w.place.is_some_and(|p| p.stands != Stands::Minimised));
    if some {
        ui.part("large", shown, |ui| picture(ui, &n.what, shown.inset(12.0, 12.0), 20.0));
    } else {
        ui.part("nothing", shown, |ui| ui.center(tr("No window is open. Choose apps below."), shown, 13.0, 400, c.dim));
    }
    ui.field(a.cut_top(FIELD), Field::Space, sign(n.sign).1, None, 15.0);
    a.cut_top(12.0);
    let row = a.cut_top(APP);
    a.cut_top(14.0);
    let cells = row.columns(SIGNS, 4.0);
    ui.light("sign", row, cells[n.sign % SIGNS], inner(CARD, 4.0), c.track);
    for (i, r) in cells.iter().enumerate() {
        let (gl, name) = sign(i);
        let on = i == n.sign;
        ui.part(("sign", i), *r, |ui| ui.p.icon(gl, *r, 17.0, if on { c.accent } else { c.dim }));
        let s = ui.spot(*r, name, inner(CARD, 4.0), Act::Space(Spacing::Sign(i)));
        (s.role, s.tip) = (Role::Radio(on), Some(name.into()));
    }
    let more = in_order(st, n);
    if !more.is_empty() {
        let label = a.cut_top(LABEL);
        ui.part("also", label, |ui| ui.text(tr("Open these too"), rect(label.x, label.y, label.w, 18.0), 12.5, 600, c.dim));
        let row = a.cut_top(APP);
        a.cut_top(14.0);
        for (id, r) in more.iter().zip(row.columns(ADDABLE, 4.0)) {
            let (on, name) = (n.more.contains(id), st.app_name(id));
            let tile = r.center(APP, APP);
            ui.plate(("chosen", id), tile, inner(CARD, 4.0), if on { c.track } else { c.track.alpha(0.0) });
            ui.part(("app", id), tile, |ui| {
                let pic = tile.center(24.0, 24.0);
                match st.icon(id) {
                    Some(b) => ui.p.image_fit(&b, pic, if on { 1.0 } else { 0.45 }),
                    None => letter(ui.p, &c, &name, pic),
                }
                if on {
                    let (x, y) = (tile.right() - 9.0, tile.bottom() - 9.0);
                    ui.p.circle(x, y, 6.5, c.chosen);
                    ui.p.icon(g::CHECK, rect(x - 6.0, y - 6.0, 12.0, 12.0), 7.5, c.on_chosen);
                }
            });
            let s = ui.spot(tile, &name, inner(CARD, 4.0), Act::Space(Spacing::Also(id.clone())));
            (s.role, s.tip) = (Role::Toggle(on), Some(name.clone()));
        }
    }
    let foot = a.cut_bottom(FOOT);
    let [no, yes] = foot.columns(2, 10.0)[..] else { return };
    ui.button(no, None, tr("Cancel"), Kind::Normal, Act::Space(Spacing::Cancel));
    let able = some || !n.more.is_empty();
    let s = ui.button(yes, None, tr("Save"), if able { Kind::Primary } else { Kind::Normal }, Act::Space(Spacing::Save));
    if !able {
        (s.off, s.glow) = (true, None);
    }
}
