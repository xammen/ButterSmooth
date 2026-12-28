//! The other Start: under a band with the time, the pins, the workspaces, what was open last and what is to do today, and
//! then all apps. Typing turns what is under the field into what was found, and leaves the band where it is.
use super::start::{hints, listed, pinned, searching, verb, ROWS};
use crate::canvas::Show;
use crate::logo::Still;
use crate::spaces::Spacing;
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, TextStyle};
use smooth_core::backdrop::{self as plan, Cut, Ink};
use smooth_core::cover::{share, BESIDE, READ};
use smooth_core::date::minutes;
use smooth_core::i18n::{capital, long_date, tr};
use smooth_core::{inner, rect, Rect};
use std::path::Path;

const W: f32 = 720.0;
const PAD: f32 = 18.0;
/// The time and the day, over the picture. That is a little higher, and ends behind the field.
const BAND: f32 = 104.0;
const PICTURE: f32 = 176.0;
/// The same where somebody has put something of their own there: that is what they want to see.
const OWN: f32 = 160.0;
const TIME: f32 = 54.0;
const FIELD: f32 = 48.0;
const GAP: f32 = 12.0;
const COLS: usize = 7;
/// An app. Its name has two lines, as most of those that do not fit in one do in two.
const TILE: f32 = 96.0;
const UNDER: f32 = 4.0;
/// A workspace, and how many of them there is room for.
const SPACE: f32 = 92.0;
const SPACES: usize = 3;
/// The two cards: their heading, a line, and how many lines at most.
const HEAD: f32 = 40.0;
const LINE: f32 = 44.0;
const LINES: usize = 4;
const ALL: f32 = 36.0;
/// A line of what was found, what can be done with the chosen one, and the card beside the list.
const ROW: f32 = 50.0;
const DO: f32 = 40.0;
const SIDE: f32 = 232.0;
const FOOT: f32 = 20.0;
/// As high as this, or a little less, where there is not much above all apps: then they have the room. About as high as
/// the other Start.
const USUAL: f32 = 680.0;

/// The size of the picture on a screen with this scale, in pixels.
pub fn picture(scale: f32) -> (u32, u32) {
    ((W * scale).round() as u32, (PICTURE * scale).round() as u32)
}

fn high(st: &State) -> f32 {
    if st.wearing().is_some() {
        OWN
    } else {
        BAND
    }
}

/// What there is to do today that is not over yet: when, what, where, and which task it is.
struct Due {
    when: String,
    what: String,
    place: String,
    task: Option<usize>,
}
fn due(st: &State) -> Vec<Due> {
    let (h, today) = (&st.cfg.home, st.today());
    let mut v = vec![];
    for (start, end, what, place, _) in st.agenda(today) {
        let whole = start == today.at(0) && end == today.add(1).at(0);
        if end.max(start) >= st.now {
            v.push(Due { when: if whole { tr("All day").into() } else { st.clock(minutes(start)) }, what, place, task: None });
        }
    }
    if h.todo {
        v.extend(st.todo_on(today).into_iter().filter(|i| !st.todos[*i].done).map(|i| Due { when: String::new(), what: st.todos[i].text.clone(), place: String::new(), task: Some(i) }));
    }
    v
}
fn files(st: &State) -> &[(String, String)] {
    let n = if st.cfg.search.recent { st.recent.len() } else { 0 };
    &st.recent[..n]
}

/// What lies under the field, from top to bottom. What there is nothing of has no place at all.
struct Plan {
    /// A heading over the pins, see `new`.
    head: f32,
    pins: f32,
    spaces: f32,
    cards: f32,
    all: f32,
}
impl Plan {
    fn new(st: &State, due: usize) -> Plan {
        let files = files(st).len();
        // A card that is alone has the whole width, and lies in two columns.
        let cols = if files == 0 || due == 0 { 2 } else { 1 };
        let lines = files.max(due).div_ceil(cols).min(LINES);
        let all = listed(st).len().div_ceil(COLS);
        let spaces = if st.spaces.all.is_empty() { 0.0 } else { SPACE + GAP };
        let cards = if lines == 0 { 0.0 } else { HEAD + lines as f32 * LINE + 6.0 + GAP };
        // A few pins with only all apps under them look left over there, unless they are said to be what they are.
        let few = (1..COLS).contains(&pinned(st).len()) && all > 0 && spaces + cards == 0.0;
        Plan {
            head: if few { ALL } else { 0.0 },
            // Names of two lines do not stand on the card below.
            pins: pinned(st).len().div_ceil(COLS).max(1) as f32 * TILE + if spaces + cards > 0.0 { UNDER } else { 0.0 },
            spaces,
            cards,
            all: if all == 0 { 0.0 } else { ALL + all as f32 * TILE },
        }
    }
    fn high(&self) -> f32 {
        self.head + self.pins + self.spaces + self.cards + self.all
    }
}

/// How high the list of what was found wants to be. The chosen line is the higher one, whichever it is, so going through the
/// list moves nothing but that.
pub fn tall(st: &State) -> f32 {
    (st.results.len().min(ROWS) as f32 * ROW + DO).max(5.0 * ROW)
}
/// How high it is with nothing typed, where `most` is all the room there is.
fn idle(st: &State, most: f32) -> f32 {
    let p = Plan::new(st, due(st).len());
    let above = PAD + high(st) + FIELD + GAP + p.head + p.pins + p.spaces + p.cards;
    let end = PAD - GAP;
    if p.all == 0.0 {
        return above + end;
    }
    // Of the last row so much that it is clear there is more below: whole icons without their names would look like a
    // mistake. Over it, as many whole rows as the usual height has room for.
    let cut = above + ALL + 0.4 * TILE;
    let rows = ((USUAL.min(most) - cut) / TILE).floor().max(0.0);
    // Where all of them fit, it ends where they end.
    (cut + rows * TILE).min(above + p.all + end)
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    // All that there is between the bar and the other edge of the screen.
    let most = crate::layout::popover(st, ctx, Rect::default(), (W, f32::MAX)).h;
    let idle = idle(st, most);
    let h = if searching(st) {
        let found = PAD + high(st) + FIELD + GAP + tall(st).max(st.tall) + GAP + FOOT + PAD;
        // Of the usual height it stays as high, and neither the field nor the band moves with the first letter.
        if idle <= USUAL.min(most) {
            found.max(idle)
        } else {
            found
        }
    } else {
        idle
    };
    (W.min(ctx.w - 24.0), h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let all = ui.p.area();
    let found = searching(st);
    (ui.out.brisk, ui.out.settled) = (found, st.settled);
    band(ui, all);
    let mut a = all.inset(PAD, PAD);
    a.cut_top(high(st));
    ui.field(a.cut_top(FIELD), Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    a.cut_top(GAP);
    if found {
        return ui.within("found", |ui| results(ui, a));
    }
    // The list goes on to the edge of the panel.
    a.h += PAD;
    ui.out.body = Some((a, Plan::new(st, due(st).len()).high()));
}

/// The time, the day and who is there, over a strip of the wallpaper, or something of their own, that ends in the ground of
/// the panel.
fn band(ui: &mut Ui, all: Rect) {
    let st = ui.st;
    // Under everything else: here somebody finds out how to put another picture.
    let s = ui.spot(rect(0.0, 0.0, all.w, PAD + high(st)), tr("At the top of Start"), 0.0, Act::None);
    (s.alt, s.role, s.glow) = (Act::Open(What::Settings(Page::Search)), Role::Text, None);
    let own = st.wearing();
    let scene = st.scene.as_ref().filter(|s| match (own, &s.own) {
        (Some(_), _) => true,
        // Until the wallpaper has been read again, what was there stays.
        (None, _) => st.band_wallpaper(),
    });
    let ink = scene.and_then(|s| s.own.as_ref()).map(|o| o.veil.ink);
    if let Some(s) = scene.filter(|s| s.own.is_some()) {
        let r = rect(0.0, 0.0, all.w, plan::H);
        ui.backdrop(Backdrop { map: s.map.clone(), r, much: 1.0, end: plan::END });
        let film = st.backs.reel.clone().filter(|_| ui.staged);
        if let (Some(f), Some(o)) = (film, &s.own) {
            let size = (s.map.w as f32, s.map.h as f32);
            ui.show(Show { r, end: plan::END, still: None, film: Some(f), veil: o.veil, cut: Cut::default(), size, bench: None, round: None });
        }
    } else if let Some(s) = scene {
        let c = ui.c;
        let r = rect(0.0, 0.0, all.w, PICTURE);
        // As much of it as the words allow. The ground is what the panel is made of already.
        let much = share(&s.ends, c.solid, &[(c.text, READ), (c.dim, BESIDE)], if c.dark { 0.8 } else { 0.9 });
        ui.backdrop(Backdrop { map: s.map.clone(), r, much, end: (0.3, 1.0) });
    }
    // What is written there has the colour that can be read on it.
    let was = ui.c;
    if let Some(i) = ink {
        (ui.c.text, ui.c.dim) = (i.color(), i.color().alpha(plan::QUIET));
    }
    words(ui, all);
    ui.c = was;
}
/// The same where somebody is cutting a picture for it, `k` times as large, with the field that lies over its end.
pub fn sample(ui: &mut Ui, r: Rect, k: f32, ink: Ink) {
    let was = ui.c;
    let q = rect(r.x + PAD * k, r.y + (PAD + OWN) * k, r.w - 2.0 * PAD * k, FIELD * k);
    ui.part("field", q, |ui| {
        // As it is there: somebody can type at once.
        ui.p.fill(q, CARD * k, ui.c.raised);
        let mut a = q.inset(14.0 * k, 0.0);
        ui.p.icon(g::SEARCH, a.cut_left(18.0 * k), 15.0 * k, ui.c.dim);
        a.cut_left(8.0 * k);
        ui.text(tr("Search apps, files and the web"), a, 15.0 * k, 400, ui.c.dim);
    });
    (ui.c.text, ui.c.dim) = (ink.color(), ink.color().alpha(plan::QUIET));
    ui.within("sample", |ui| small(ui, r, k));
    ui.c = was;
}
fn small(ui: &mut Ui, r: Rect, k: f32) {
    let (st, c) = (ui.st, ui.c);
    let at = |x: f32, y: f32, w: f32, h: f32| rect(r.x + x * k, r.y + y * k, w * k, h * k);
    let key = ink_key(c.text);
    let all = at(0.0, 0.0, W, PAD + BAND);
    // In one piece: from one ink to the other all of it changes at once.
    ui.part(("words", key), all, |ui| {
        for (i, gl) in [g::POWER, g::LOCK, g::SETTINGS, g::MORE].into_iter().enumerate() {
            ui.p.icon(gl, at(W - PAD - 36.0 - i as f32 * 38.0, PAD - 4.0, 36.0, 36.0), 15.0 * k, c.dim);
        }
        let time = st.clock(minutes(st.now));
        let (digits, half) = time.split_once(' ').unwrap_or((&time, ""));
        ui.text(digits, at(PAD + 4.0, PAD - 6.0, 400.0, 62.0), TIME * k, 600, c.text);
        if !half.is_empty() {
            let w = ui.p.measure(digits, TIME * k, 600) / k;
            ui.text(half, at(PAD + 12.0 + w, PAD + 18.0, 60.0, 28.0), 18.0 * k, 600, c.dim);
        }
        let hello = super::bar::greeting(st);
        let w = ui.p.measure(&hello, 15.0 * k, 600) / k;
        ui.text(&hello, at(PAD + 4.0, PAD + 62.0, w + 4.0, 22.0), 15.0 * k, 600, c.text);
        ui.text(&capital(&long_date(st.today())), at(PAD + 16.0 + w, PAD + 62.0, 400.0, 22.0), 15.0 * k, 400, c.dim);
    });
}
fn ink_key(c: smooth_core::color::Color) -> bool {
    c.r > 0.5
}
fn words(ui: &mut Ui, all: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = all.inset(PAD + 4.0, PAD);
    let mut keys = rect(a.x, a.y - 4.0, a.w + 4.0, 36.0);
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
        (g::MORE, tr("More"), Act::Open(What::Menu(Menu::More))),
    ] {
        ui.icon_button(keys.cut_right(36.0), gl, l, act).tip = Some(l.into());
        keys.cut_right(2.0);
    }
    let time = st.clock(minutes(st.now));
    let (digits, half) = time.split_once(' ').unwrap_or((&time, ""));
    let mut line = a.cut_top(62.0);
    line.y -= 6.0;
    let label = format!("{time}, {}", long_date(st.today()));
    ui.within("time", |ui| {
        // One by one: from one minute to the next mostly the last one is another.
        for (i, d) in digits.chars().enumerate() {
            let d = d.to_string();
            let r = line.cut_left(ui.p.measure(&d, TIME, 600));
            ui.part(("digit", i), r, |ui| ui.text(&d, rect(r.x, r.y, r.w + 4.0, r.h), TIME, 600, c.text));
        }
        if !half.is_empty() {
            let r = rect(line.x + 8.0, line.y + 24.0, 60.0, 28.0);
            ui.part("half", r, |ui| ui.text(half, r, 18.0, 600, c.dim));
        }
    });
    let line = a.cut_top(22.0);
    let hello = super::bar::greeting(st);
    let w = ui.p.measure(&hello, 15.0, 600).ceil();
    let day = capital(&long_date(st.today()));
    let who = rect(line.x, line.y, w.min(line.w * 0.6), line.h);
    ui.part("hello", who, |ui| ui.text(&hello, who, 15.0, 600, c.text));
    ui.spot(rect(who.x - 8.0, who.y - 3.0, who.w + 16.0, who.h + 6.0), tr("Account settings"), 9.0, Act::Url("ms-settings:yourinfo".into())).detail = label;
    let r = rect(who.right() + 12.0, line.y, line.right() - who.right() - 12.0, line.h);
    ui.part("day", r, |ui| ui.text(&day, r, 15.0, 400, c.dim));
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    if searching(st) {
        return;
    }
    let (mut a, due) = (ui.p.area(), due(st));
    let plan = Plan::new(st, due.len());
    if plan.head > 0.0 {
        let r = a.cut_top(plan.head);
        ui.part("pinned", r, |ui| ui.text(tr("Pinned"), r.inset(6.0, 0.0), 13.0, 600, c.dim));
    }
    let mut top = a.cut_top(plan.pins);
    let pins = pinned(st);
    if pins.is_empty() {
        ui.part("none", top, |ui| ui.center(tr("Right-click an app to pin it here"), top, 13.0, 400, c.dim));
    }
    for row in pins.chunks(COLS) {
        for (id, r) in row.iter().zip(top.cut_top(TILE).columns(COLS, 0.0)) {
            tile(ui, r, id, &st.app_name(id), "pin");
        }
    }
    if plan.spaces > 0.0 {
        let row = a.cut_top(SPACE);
        a.cut_top(GAP);
        // The one that is open comes first, then the latest.
        let mut some: Vec<_> = st.spaces.all.iter().collect();
        some.sort_by_key(|s| st.spaces.here != Some(s.id));
        some.truncate(SPACES);
        for (s, r) in some.iter().zip(row.columns(some.len(), GAP)) {
            space(ui, r, s);
        }
    }
    if plan.cards > 0.0 {
        let row = a.cut_top(plan.cards - GAP);
        a.cut_top(GAP);
        let files = files(st);
        match (files.is_empty(), due.is_empty()) {
            (false, false) => {
                let [l, r] = row.columns(2, GAP)[..] else { return };
                left_off(ui, l, files, 1);
                today(ui, r, &due, 1);
            }
            (false, true) => left_off(ui, row, files, 2),
            _ => today(ui, row, &due, 2),
        }
    }
    // The list takes a moment after the start.
    if plan.all > 0.0 {
        let r = a.cut_top(ALL);
        ui.part("all", r, |ui| ui.text(tr("All apps"), r.inset(6.0, 0.0), 13.0, 600, c.dim));
    }
    for row in listed(st).chunks(COLS) {
        for (app, r) in row.iter().zip(a.cut_top(TILE).columns(COLS, 0.0)) {
            tile(ui, r, &app.id, &app.name, "app");
        }
    }
}

/// An app, with its name in one line or in two.
fn tile(ui: &mut Ui, r: Rect, id: &str, name: &str, list: &str) {
    let q = r.inset(3.0, 2.0);
    ui.spot(q, name, CARD, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    let key = ui.st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    ui.begin((list, id), r);
    ui.picture(&IconRef::App(key.into()), rect(q.cx() - 20.0, q.y + 9.0, 40.0, 40.0));
    let t = rect(q.x + 3.0, q.y + 54.0, q.w - 6.0, 34.0);
    // Most of all the apps are out of sight.
    let wrap = ui.p.sees(r) && ui.p.measure(name, 12.0, 400) > t.w;
    let style = TextStyle { size: 12.0, weight: 400, align: Align::Center, color: ui.c.text, wrap };
    ui.p.text(name, if wrap { t } else { rect(t.x, t.y, t.w, 17.0) }, style);
    ui.end();
}
/// A workspace: where its windows go, and what it is called.
fn space(ui: &mut Ui, r: Rect, s: &smooth_core::spaces::Space) {
    let (st, c) = (ui.st, ui.c);
    let here = st.spaces.here == Some(s.id);
    let names = super::spaces::apps(st, &s.what);
    ui.row_card(("space", s.id), r, CARD, c.card);
    let spot = ui.spot(r, &tr("Open {}").replace("{}", &s.name), CARD, Act::Space(Spacing::Open(s.id)));
    spot.detail = if here { format!("{}, {names}", tr("Open now")) } else { names.clone() };
    ui.begin(("space", s.id), r);
    // The picture says which apps they are, so it has the room, and the name is under it.
    let mut q = r.inset(14.0, 10.0);
    super::spaces::picture(ui, &s.what, q.cut_top(SPACE - 46.0), 18.0);
    let mut q = q.cut_bottom(20.0);
    if here {
        let says = tr("Is open");
        let w = ui.p.measure(says, 12.0, 400).ceil();
        ui.right(says, q.cut_right(w), 12.0, 400, c.accent);
        q.cut_right(10.0);
    }
    ui.text(&s.name, q, 13.5, 600, c.text);
    ui.end();
}

/// The heading of a card.
fn head(ui: &mut Ui, r: &mut Rect, key: &str, title: &str) -> Rect {
    let c = ui.c;
    ui.row_card(key, *r, CARD, c.card);
    let q = r.cut_top(HEAD).inset(16.0, 0.0);
    ui.part((key, "title"), q, |ui| ui.text(title, rect(q.x, q.y + 4.0, q.w, q.h - 4.0), 13.0, 600, c.dim));
    q
}
/// The files that were open last.
fn left_off(ui: &mut Ui, mut r: Rect, files: &[(String, String)], cols: usize) {
    head(ui, &mut r, "files", tr("Where you left off"));
    for row in files.chunks(cols).take(LINES) {
        for ((name, path), q) in row.iter().zip(r.cut_top(LINE).inset(6.0, 0.0).columns(cols, 0.0)) {
            let dir = Path::new(path).parent().and_then(Path::file_name).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
            let s = ui.spot(q, name, inner(CARD, 6.0), Act::Url(path.clone()));
            (s.alt, s.detail) = (Act::Open(What::Menu(Menu::File(path.clone()))), dir.clone());
            ui.begin(("file", path), q);
            let mut q = q.inset(10.0, 0.0);
            ui.picture(&IconRef::File(path.clone()), q.cut_left(26.0).center(26.0, 26.0));
            q.cut_left(12.0);
            two(ui, q, name, &dir, 400);
            ui.end();
        }
    }
}
/// A name with something quieter under it, if there is anything.
fn two(ui: &Ui, r: Rect, name: &str, sub: &str, weight: u16) {
    let c = ui.c;
    if sub.is_empty() {
        return ui.text(name, r, 13.5, weight, c.text);
    }
    let q = r.center(r.w, 37.0);
    ui.text(name, rect(q.x, q.y, q.w, 20.0), 13.5, weight, c.text);
    ui.text(sub, rect(q.x, q.y + 19.0, q.w, 17.0), 12.0, 400, c.dim);
}
/// The next appointments and what is still to do. What there is no room for is in the calendar.
fn today(ui: &mut Ui, mut r: Rect, due: &[Due], cols: usize) {
    let c = ui.c;
    let q = head(ui, &mut r, "today", tr("Today"));
    let more = due.len().saturating_sub(LINES * cols);
    let says = if more > 0 { tr("{} more").replace("{}", &more.to_string()) } else { tr("Calendar").into() };
    let w = ui.p.measure(&says, 12.5, 400).ceil();
    let key = rect(q.right() - w - 10.0, q.cy() - 11.0, w + 20.0, 26.0);
    ui.part("calendar", key, |ui| ui.center(&says, key, 12.5, 400, c.dim));
    ui.spot(key, tr("Open the calendar"), 9.0, Act::Open(What::Home));
    let shown = &due[..due.len().min(LINES * cols)];
    let rows = shown.len().div_ceil(cols);
    // The words of tasks and of events begin at the same place, in each column.
    let whens: Vec<f32> = shown.chunks(rows.max(1)).map(|part| part.iter().filter(|d| d.task.is_none()).map(|d| ui.p.measure(&d.when, 13.0, 600).ceil()).fold(18.0, f32::max).min(96.0)).collect();
    for (n, d) in shown.iter().enumerate() {
        // Down one column and then the other: they are in the order of the day.
        let mut q = rect(r.x, r.y + (n % rows) as f32 * LINE, r.w, LINE).columns(cols, 0.0)[n / rows];
        ui.begin(("due", &d.what, &d.when), q);
        if let Some(i) = d.task {
            let s = ui.spot(q.inset(6.0, 0.0), &d.what, inner(CARD, 6.0), Act::TodoDone(i));
            s.role = Role::Toggle(false);
        }
        q = q.inset(16.0, 0.0);
        let at = q.cut_left(whens[n / rows]);
        match d.task {
            Some(_) => ui.ring(rect(at.x + 1.0, at.cy() - 8.0, 16.0, 16.0), false, c.dim, c.dim),
            None => ui.text(&d.when, at, 13.0, 600, c.dim),
        }
        q.cut_left(14.0);
        two(ui, q, &d.what, &d.place, 400);
        ui.end();
    }
}

// What was found.

/// The menu of a result: what a right click opens.
fn menu(h: &Hit) -> Act {
    match (&h.act, &h.icon) {
        (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
        (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
        _ => Act::None,
    }
}
fn results(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let foot = a.cut_bottom(FOOT);
    a.cut_bottom(GAP);
    if st.results.is_empty() {
        return ui.rest(a, Still::Dish, tr("Nothing found"), &tr("Nothing matches “{}”").replace("{}", st.draft(Field::Search).trim()));
    }
    let admin = st.results.get(st.selected).is_some_and(|h| h.more.iter().any(|m| matches!(m.2, Act::Admin(_))));
    let mut keys = vec![("Enter", st.results.get(st.selected).map_or(tr("Open"), word)), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))];
    if admin {
        keys.insert(1, ("Ctrl + Enter", tr("As administrator")));
    }
    ui.part("keys", foot, |ui| hints(ui, foot, &keys));
    let side = a.cut_right(SIDE);
    a.cut_right(GAP);
    // Under the list and by one name: it goes from one line to the next.
    ui.plate("chosen", rect(a.x, a.y + st.selected as f32 * ROW, a.w, ROW + DO), CARD, ui.c.card);
    let mut doing = None;
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        let on = i == st.selected;
        let high = ROW + if on { DO } else { 0.0 };
        // On a low screen the last ones have no room.
        if a.h + 0.5 < high {
            break;
        }
        let r = a.cut_top(high);
        // What it is, and not its place in the list: it keeps its row while others go.
        ui.within((h.kind, &h.title, &h.sub), |ui| row(ui, rect(r.x, r.y, r.w, ROW), i, h, on));
        if on {
            doing = Some((rect(r.x + 8.0, r.y + ROW + 1.0, r.w - 16.0, 31.0), i, h));
        }
    }
    // Over the rows and by one name: it goes along with the card it lies on.
    if let Some((r, i, h)) = doing {
        actions(ui, r, i, h);
    }
    if let Some(h) = st.results.get(st.selected) {
        aside(ui, side, h);
    }
}
fn row(ui: &mut Ui, line: Rect, i: usize, h: &Hit, on: bool) {
    let c = ui.c;
    let s = ui.spot(line, &format!("{}. {}", h.title, h.kind), CARD, Act::Result(i));
    (s.role, s.alt) = (Role::Radio(on), menu(h));
    s.glow = s.glow.filter(|_| !on);
    ui.begin("row", line);
    let mut q = line.inset(12.0, 0.0);
    ui.picture(&h.icon, q.cut_left(30.0).center(28.0, 28.0));
    q.cut_left(12.0);
    let w = ui.p.measure(h.kind, 12.0, 400).ceil() + 2.0;
    ui.right(h.kind, q.cut_right(w), 12.0, 400, c.dim);
    q.cut_right(10.0);
    two(ui, q, &h.title, &h.sub, 600);
    ui.end();
}
/// What can be done with it, in one row: as much of it as fits, and the rest behind the last sign.
fn actions(ui: &mut Ui, mut a: Rect, i: usize, h: &Hit) {
    let c = ui.c;
    let q = inner(CARD, 8.0);
    let mut all = vec![(word(h), true, Act::Result(i))];
    all.extend(h.more.iter().map(|(_, l, act)| (brief(l, act), false, act.clone())));
    let wide = |ui: &Ui, l: &str| ui.p.measure(l, 13.0, 600).ceil() + 24.0;
    let mut n = 0;
    let mut x = 0.0;
    for (k, (l, ..)) in all.iter().enumerate() {
        x += wide(ui, l) + 4.0;
        if x + if k + 1 < all.len() { 36.0 } else { 0.0 } > a.w {
            break;
        }
        n += 1;
    }
    for (k, (l, first, act)) in all.iter().take(n.max(1)).enumerate() {
        let r = a.cut_left(wide(ui, l).min(a.w));
        a.cut_left(4.0);
        ui.part(("do", k), r, |ui| {
            if *first {
                ui.p.fill(r, q, c.primary);
            }
            ui.center(l, r, 13.0, 600, if *first { c.on_primary } else { c.dim });
        });
        ui.spot(r, l, q, act.clone()).detail = h.title.clone();
    }
    let rest = menu(h);
    if n < all.len() && !matches!(rest, Act::None) {
        let r = a.cut_left(32.0);
        let l = tr("More");
        ui.icon_button(r, g::MORE, l, rest).tip = Some(l.into());
    }
}
/// What choosing it does.
fn word(h: &Hit) -> &'static str {
    match h.act {
        Act::Copy(_) => tr("Copy"),
        Act::Chat(_) => tr("Send"),
        _ if h.kind == tr("Command") => tr("Start it"),
        _ => verb(h),
    }
}
/// The same in fewer words, where the row above says already what it is about.
fn brief(l: &'static str, act: &Act) -> &'static str {
    match act {
        Act::Admin(_) => tr("As administrator"),
        Act::Reveal(_) => tr("Show in folder"),
        _ => l,
    }
}
/// The card beside the list: what the chosen one looks like, and its windows if it is an app that is open.
fn aside(ui: &mut Ui, r: Rect, h: &Hit) {
    let (st, c) = (ui.st, ui.c);
    ui.row_card("aside", r, CARD, c.card);
    let what = (h.kind, &h.title, &h.sub);
    let mut a = r.inset(16.0, 18.0);
    let space = match &h.act {
        Act::Space(Spacing::Open(id)) => st.spaces.get(*id),
        _ => None,
    };
    let (wide, high) = match (&h.icon, space) {
        (IconRef::File(_), _) | (_, Some(_)) => (a.w, 124.0),
        _ => (72.0, 84.0),
    };
    let top = a.cut_top(high);
    ui.part(("shown", what), top, |ui| match (&h.icon, space) {
        (_, Some(s)) => super::spaces::picture(ui, &s.what, top, 18.0),
        (IconRef::File(p), _) => {
            // Until its picture is there, or if there is none.
            let key = format!("preview:{p}");
            let i = if st.icon(&key).is_some() { key } else { p.clone() };
            let pic = if i.starts_with("preview:") { top.center(wide, high) } else { top.center(72.0, 72.0) };
            ui.picture(&IconRef::File(i), pic)
        }
        (i, _) => ui.picture(i, top.center(64.0, 64.0)),
    });
    a.cut_top(12.0);
    // A result of arithmetic is what one came for.
    let size = if matches!(h.icon, IconRef::Glyph(g::CALC)) { 24.0 } else { 16.0 };
    let name = a.cut_top(size * 1.4);
    ui.part(("name", what), name, |ui| ui.center(&h.title, name, size, 600, c.text));
    let sub = a.cut_top(20.0);
    ui.part(("about", what), sub, |ui| ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, sub, 12.5, 400, c.dim));
    let Act::Launch(id) = &h.act else { return };
    let open: Vec<_> = st.tasks.iter().find(|t| t.id == *id).map_or(vec![], |t| t.windows.iter().filter_map(|w| st.wins.iter().find(|x| x.hwnd == *w)).collect());
    if open.is_empty() {
        return;
    }
    a.cut_top(14.0);
    let label = a.cut_top(22.0);
    ui.part("open", label, |ui| ui.text(tr("Open now"), label, 12.5, 600, c.dim));
    for w in open {
        if a.h < 32.0 {
            break;
        }
        let q = a.cut_top(32.0);
        let q = rect(q.x - 8.0, q.y, q.w + 16.0, q.h);
        ui.part(("window", w.hwnd), q, |ui| ui.text(&w.title, q.inset(8.0, 0.0), 13.0, 400, c.text));
        ui.spot(q, &w.title, inner(CARD, 8.0), Act::Window(w.hwnd));
    }
}

#[cfg(test)]
mod tests {
    use super::super::sleeve::tests::page;
    use super::*;

    #[test]
    fn what_there_is_nothing_of_has_no_place() {
        crate::reel::on_stage();
        let count = |o: &Out, f: fn(&Act) -> bool| o.spots.iter().filter(|s| f(&s.act)).count();
        let (space, file, task, calendar) =
            (|a: &Act| matches!(a, Act::Space(_)), |a: &Act| matches!(a, Act::Url(_)), |a: &Act| matches!(a, Act::TodoDone(_)), |a: &Act| matches!(a, Act::Open(What::Home)));
        let mut high = f32::MAX;
        for (name, spaces, files, tasks, days) in [("day", 3, 4, 1, 1), ("day-tasks", 3, 0, 2, 1), ("day-files", 3, 5, 0, 0), ("day-none", 0, 0, 0, 0)] {
            let (st, size, head, body) = page(name, 1080.0);
            assert_eq!((count(&body, space), count(&body, file), count(&body, task), count(&body, calendar)), (spaces, files, tasks, days), "{name}");
            assert_eq!(count(&body, |a| matches!(a, Act::Launch(_))), 14 + st.apps.len(), "{name}");
            // The list is as long as what is in it.
            let end = body.spots.iter().map(|s| s.r.bottom()).fold(0.0, f32::max);
            let (area, tall) = head.body.unwrap();
            assert!(end <= tall && tall - end < 6.0, "{name}: {end} of {tall}");
            assert!(body.spots.iter().chain(&head.spots).all(|s| s.r.x >= 0.0 && s.r.right() <= size.0), "{name}");
            assert!(area.bottom() <= size.1 + 0.5 && size.1 <= high, "{name}: less in it, and higher");
            high = size.1;
        }
    }
    /// With little above them all apps have the room, and with much above, or few apps, nothing is stretched.
    #[test]
    fn with_little_to_show_the_apps_have_the_room() {
        crate::reel::on_stage();
        let gfx = smooth_compose::Gfx::new().unwrap();
        let ctx = |w: f32, h: f32| Ctx {
            docked: false,
            apps: 0,
            monitor: 1,
            w,
            h,
            widths: [smooth_core::config::Width::Wide; smooth_core::config::Island::Tools as usize + 1],
            room: Default::default(),
            lines: 0,
            runs: 0,
            mail: true,
        };
        let tall_on = |st: &State, w: f32, h: f32| crate::views::size(st, &gfx.shared, ctx(w, h), &What::Start).1;
        // As on a PC: far more apps than fit.
        let day = |name: &str| {
            let mut st = page(name, 1080.0).0;
            let like = st.apps[0].clone();
            st.apps.extend((0..60).map(|i| smooth_platform::apps::App { id: format!("app{i}"), ..like.clone() }));
            st
        };
        let above = |st: &State| {
            let p = Plan::new(st, due(st).len());
            PAD + high(st) + FIELD + GAP + p.head + p.pins + p.spaces + p.cards
        };
        // How much of the last row is seen, after the whole ones.
        let cut = |st: &State, h: f32| (h - above(st) - ALL) % TILE;
        let lone = day("day-none-lone");
        let mut none = day("day-none");
        none.cfg.bar.start_pins = Some(vec![]);
        for st in [&lone, &none] {
            for (w, h) in [(1920.0, 1080.0), (960.0, 1707.0), (1440.0, 2560.0)] {
                let high = tall_on(st, w, h);
                assert!((600.0..=680.0).contains(&high), "{high} on {w}x{h}");
                assert!((cut(st, high) - 0.4 * TILE).abs() < 0.1, "{high}: the last row is cut");
            }
            // A small screen: what there is room for, still with a cut row.
            for h in [720.0, 600.0, 560.0] {
                let high = tall_on(st, 960.0, h);
                let room = crate::layout::popover(st, ctx(960.0, h), Rect::default(), (W, f32::MAX)).h;
                assert!(high <= room + 0.1 && (cut(st, high) - 0.4 * TILE).abs() < 0.1, "{high} of {room} on {h}");
            }
        }
        // Much above: as ever.
        let full = day("day");
        assert_eq!(tall_on(&full, 1920.0, 1080.0), above(&full) + ALL + 0.4 * TILE);
        // Few apps, or none listed: it ends where they end.
        let mut few = day("day-none-lone");
        few.apps.truncate(9);
        assert_eq!(tall_on(&few, 1920.0, 1080.0), above(&few) + ALL + 2.0 * TILE + PAD - GAP);
        let mut off = day("day-none-lone");
        off.cfg.search.all_apps = false;
        assert_eq!(tall_on(&off, 1920.0, 1080.0), above(&off) + PAD - GAP);
        // The first letter leaves a Start of the usual height as high as it was.
        let mut typed = day("day-none-lone");
        typed.drafts.insert(Field::Search, smooth_core::edit::TextBox::new("q"));
        assert_eq!(tall_on(&typed, 1920.0, 1080.0), tall_on(&lone, 1920.0, 1080.0));
    }
    /// Switched off, the wallpaper is not behind the time, and the rest is as it was.
    #[test]
    fn the_wallpaper_can_be_left_out() {
        crate::reel::on_stage();
        let gfx = smooth_compose::Gfx::new().unwrap();
        let (mut st, size, ..) = page("day", 1080.0);
        let px: Vec<u8> = [0, 0, 0, 255, 255, 255, 255, 255].repeat(32);
        let ends = smooth_core::cover::ends(&px, 8, 8).unwrap();
        st.scene = Some(Scene { map: smooth_compose::Bitmap::new(8, 8, px), ends, monitor: 1, sharp: true, own: None });
        let ctx = Ctx {
            docked: false,
            apps: 0,
            monitor: 1,
            w: 1920.0,
            h: 1080.0,
            widths: [smooth_core::config::Width::Wide; smooth_core::config::Island::Tools as usize + 1],
            room: Default::default(),
            lines: 0,
            runs: 0,
            mail: true,
        };
        let see = |st: &State| {
            let mut out = Out::default();
            gfx.rehearse(size.0, size.1, 1.0, rect(0.0, 0.0, size.0, size.1), |p| {
                let mut ui = Ui::new(p, st, ctx);
                ui.staged = true;
                crate::views::draw(&mut ui, &What::Start);
                out = ui.done();
            })
            .unwrap();
            out
        };
        let with = see(&st);
        st.cfg.search.band = smooth_core::config::Band::None;
        let without = see(&st);
        assert!(with.behind.is_some() && without.behind.is_none());
        assert_eq!((with.spots.len(), crate::views::size(&st, &gfx.shared, ctx, &What::Start)), (without.spots.len(), size));
    }
    /// The chosen row says what can be done with it, once, and what stands beside it is about the same one.
    #[test]
    fn what_was_found_fits_on_any_screen() {
        crate::reel::on_stage();
        for typed in ["re", "cal", "fact", "12*4,5", "qzxv"] {
            for h in [1080.0, 600.0, 480.0] {
                let (st, (w, tall), out, _) = page(&format!("day-search:{typed}"), h);
                assert!(out.body.is_none() && tall <= h - 24.0);
                let on: Vec<_> = out.spots.iter().filter(|s| s.role == Role::Radio(true)).collect();
                assert_eq!(on.len(), 1, "{typed}");
                assert!(on[0].label.starts_with(&st.results[st.selected].title));
                assert_eq!(out.spots.iter().filter(|s| matches!(s.act, Act::Result(i) if i == st.selected)).count(), 2, "{typed}: the row and its button");
                assert!(out.spots.iter().all(|s| s.r.right() <= w && s.r.bottom() <= tall), "{typed} on {h}");
            }
        }
    }
}
