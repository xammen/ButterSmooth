// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The pins of Start and the folders among them, the same for each of its looks. Where everything stands is worked out in one
//! place (`lay`), so that what the pointer means is what is painted. A folder opens as a card under its row: the card is the
//! ground of the folder, grown, and what is below makes room.
use super::start::pinned;
use crate::pins::Pin;
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Palette;
use smooth_core::config::Start;
use smooth_core::folders::{Board, Cell, Folder, Key, Place, Suggestion};
use smooth_core::i18n::{plural, tr};
use smooth_core::{inner, rect, Rect};

/// How one of the looks sets its apps.
pub struct Set {
    pub cols: usize,
    pub tile: f32,
    /// Around the light of a tile.
    pub inset: (f32, f32),
    /// From there to its icon and to its name.
    pub icon: f32,
    pub name: f32,
    /// A name may have two lines.
    pub two: bool,
}
pub const PLAIN: Set = Set { cols: 6, tile: 92.0, inset: (4.0, 3.0), icon: 12.0, name: 58.0, two: false };
pub const BAND: Set = Set { cols: 7, tile: 96.0, inset: (3.0, 2.0), icon: 9.0, name: 54.0, two: true };
pub fn set(st: &State) -> &'static Set {
    match st.cfg.look.start {
        Start::Plain => &PLAIN,
        Start::Band => &BAND,
    }
}

/// An icon, the ground of a folder in its place, and one of the four icons on that.
pub const ICON: f32 = 40.0;
pub const GROUND: f32 = 48.0;
/// The ground under something that is to go in there. It keeps clear of the name.
const READY: f32 = 54.0;
pub const MINI: f32 = 16.0;
const MINI_GAP: f32 = 4.0;
const ROUND: f32 = 14.0;
/// The head of the open card, and what is left under its apps.
const HEAD: f32 = 44.0;
const TAIL: f32 = 6.0;
/// The card has grown for so many milliseconds before what is in it comes: that would stand beside it otherwise.
const FILLS: u16 = 120;
/// The question whether to bring over what is pinned in Windows.
const OFFER: f32 = 52.0;

pub struct Lay {
    pub cells: Vec<Cell>,
    pub card: Option<(u32, Rect)>,
    /// All of it but the card, and how high it is with that.
    pub grid: Rect,
    pub high: f32,
}
impl Lay {
    pub fn cell(&self, k: &Key) -> Option<&Cell> {
        self.cells.iter().find(|c| c.key.as_ref() == Some(k))
    }
}

/// What Start shows at the moment: without what is in the hand.
pub fn board(st: &State) -> Board {
    let mut b = st.board();
    if let Some(h) = &st.pins.held {
        b.take(&h.key);
    }
    b
}
/// The places of all pins from `y` on.
pub fn lay(st: &State, set: &Set, y: f32, w: f32) -> Lay {
    let b = board(st);
    let gap = st.pins.held.as_ref().and_then(|h| h.gap);
    let spread = |n: usize, gap: Option<usize>, key: &dyn Fn(usize) -> Key, at: &dyn Fn(usize) -> Place| -> Vec<(Place, Option<Key>)> {
        let mut v: Vec<_> = (0..n).map(|i| (at(i), Some(key(i)))).collect();
        if let Some(g) = gap {
            v.insert(g.min(n), (at(g.min(n)), None));
        }
        v
    };
    let top = spread(b.0.len(), if let Some(Place::Top(i)) = gap { Some(i) } else { None }, &|i| b.0[i].key(), &Place::Top);
    let mut a = rect(0.0, y, w, f32::MAX);
    let (mut cells, mut card) = (vec![], None);
    for row in top.chunks(set.cols) {
        for ((at, key), r) in row.iter().zip(a.cut_top(set.tile).columns(set.cols, 0.0)) {
            cells.push(Cell { r, at: *at, key: key.clone() });
        }
        let open = row.iter().find_map(|(_, k)| if let Some(Key::Folder(id)) = k { b.folder(*id).filter(|_| st.pins.open == Some(*id)) } else { None });
        if let Some(f) = open {
            let gap = if let Some(Place::In(id, i)) = gap { (id == f.id).then_some(i) } else { None };
            let inside = spread(f.apps.len(), gap, &|i| Key::App(f.apps[i].clone()), &|i| Place::In(f.id, i));
            let mut r = a.cut_top(HEAD + inside.len().div_ceil(set.cols) as f32 * set.tile + TAIL);
            card = Some((f.id, r.inset(2.0, 0.0)));
            r.cut_top(HEAD);
            for row in inside.chunks(set.cols) {
                for ((at, key), r) in row.iter().zip(r.cut_top(set.tile).inset(6.0, 0.0).columns(set.cols, 0.0)) {
                    cells.push(Cell { r, at: *at, key: key.clone() });
                }
            }
            a.cut_top(TAIL);
        }
    }
    if top.is_empty() {
        a.cut_top(set.tile);
    }
    let high = a.y - y;
    Lay { cells, card, grid: rect(0.0, y, w, high), high }
}
/// How high the pins are with no folder open, and how much of the list has to be seen at once while one is.
pub fn high(st: &State, set: &Set) -> (f32, f32) {
    let l = lay(st, set, 0.0, 600.0);
    let card = l.card.map_or(0.0, |c| c.1.h + TAIL);
    (l.high - card + if st.pins.offer { OFFER } else { 0.0 }, if card > 0.0 { set.tile + card + TAIL } else { 0.0 })
}
/// How high they are in the list, with what is open.
pub fn whole(st: &State, set: &Set) -> f32 {
    lay(st, set, 0.0, 600.0).high + if st.pins.offer { OFFER } else { 0.0 }
}
/// Where the pins begin in the scrolled part.
pub fn from(st: &State) -> f32 {
    match st.cfg.look.start {
        Start::Plain => super::start::OVER,
        Start::Band => super::band::over(st),
    }
}
/// The middle of the icon in a tile.
pub fn middle(set: &Set, r: Rect) -> (f32, f32) {
    (r.cx(), r.y + set.inset.1 + set.icon + ICON / 2.0)
}
/// Where the small icon with this number is on the ground of a folder around `c`.
fn mini(c: (f32, f32), n: usize) -> Rect {
    let far = MINI + MINI_GAP;
    let at = |i: usize| i as f32 * far - far / 2.0 - MINI / 2.0;
    rect(c.0 + at(n % 2), c.1 + at(n / 2), MINI, MINI)
}
/// Where something that is let go comes to rest: its middle, and how large it is there. `None`: it is nowhere to be seen.
pub fn rests(st: &State, w: f32, k: &Key) -> Option<((f32, f32), f32)> {
    let (set, b) = (set(st), board(st));
    let l = lay(st, set, from(st), w);
    if let Some(c) = l.cell(k) {
        return Some((middle(set, c.r), 1.0));
    }
    let Some(Place::In(f, n)) = b.place(k) else { return None };
    let m = middle(set, l.cell(&Key::Folder(f))?.r);
    // What finds no place among the four goes into the folder all the same.
    let small = MINI / ICON;
    Some(if n < 4 { (mini(m, n).center_point(), small) } else { (m, small * 0.5) })
}

impl State {
    /// The pins and their folders.
    pub fn board(&self) -> Board {
        Board::new(&pinned(self), &self.pins.folders)
    }
    pub fn folder_name(&self, f: &Folder) -> String {
        if f.name.is_empty() {
            self.suggested(&f.apps)
        } else {
            f.name.clone()
        }
    }
    pub fn suggested(&self, apps: &[String]) -> String {
        let all: Vec<_> = apps.iter().map(|a| (a.clone(), self.app_name(a))).collect();
        match smooth_core::folders::suggest(&all) {
            Suggestion::Kind(k) => tr(k).into(),
            Suggestion::Word(w) => w,
        }
    }
    pub fn pin_name(&self, k: &Key) -> String {
        match k {
            Key::App(id) => self.app_name(id),
            Key::Folder(id) => self.board().folder(*id).map_or(String::new(), |f| self.folder_name(f)),
        }
    }
}

fn face(st: &State, id: &str) -> IconRef {
    IconRef::App(st.cfg.bar.icons.get(id).cloned().unwrap_or_else(|| id.into()))
}
fn name(ui: &mut Ui, set: &Set, r: Rect, q: Rect, name: &str) {
    let t = rect(q.x + 3.0, q.y + set.name, q.w - 6.0, if set.two { 34.0 } else { 20.0 });
    // Most of all the apps are out of sight.
    let wrap = set.two && ui.p.sees(r) && ui.p.measure(name, 12.0, 400) > t.w;
    let style = TextStyle { size: 12.0, weight: 400, align: Align::Center, color: ui.c.text, wrap };
    ui.p.text(name, if wrap || !set.two { t } else { rect(t.x, t.y, t.w, 17.0) }, style);
}
/// An app: its icon with its name under it.
pub fn app(ui: &mut Ui, set: &Set, r: Rect, id: &str, says: &str, list: &str) {
    let q = r.inset(set.inset.0, set.inset.1);
    ui.spot(q, says, CARD, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    ui.begin((list, id), r);
    // While it is on its way here it is seen there.
    if list != "pin" || !matches!(&ui.st.pins.lands, Some(Key::App(l)) if l == id) {
        ui.picture(&face(ui.st, id), rect(q.cx() - ICON / 2.0, q.y + set.icon, ICON, ICON));
    }
    name(ui, set, r, q, says);
    ui.end();
}
fn folder(ui: &mut Ui, set: &Set, r: Rect, f: &Folder) {
    let (st, c) = (ui.st, ui.c);
    let (open, says) = (st.pins.open == Some(f.id), st.folder_name(f));
    let q = r.inset(set.inset.0, set.inset.1);
    let m = middle(set, r);
    let over = matches!(&st.pins.held, Some(h) if h.onto == Some(Key::Folder(f.id)));
    let ground = if over { READY } else { GROUND };
    let at = rect(m.0 - ground / 2.0, m.1 - ground / 2.0, ground, ground);
    // The ground that is grown to the card leaves this one behind.
    ui.grown((if open { "base" } else { "folder" }, f.id), at, ROUND * ground / GROUND, c.track);
    let s = ui.spot(q, &says, CARD, Act::Pins(Pin::Open(f.id)));
    s.alt = Act::Open(What::Menu(Menu::Folder(f.id)));
    s.role = Role::Fold(open);
    s.detail = format!("{}, {}", tr("Folder"), plural(f.apps.len() as u64, "app", "apps"));
    s.help = f.apps.iter().map(|a| st.app_name(a)).collect::<Vec<_>>().join(", ");
    // Another name than that of its ground, which would count as the second one otherwise.
    ui.begin(("tile", f.id), r);
    if st.pins.lands != Some(Key::Folder(f.id)) {
        for (n, id) in f.apps.iter().take(4).enumerate() {
            if !matches!(&st.pins.lands, Some(Key::App(l)) if l == id) {
                ui.picture(&face(st, id), mini(m, n));
            }
        }
    }
    name(ui, set, r, q, &says);
    ui.end();
}
/// What the hand holds, around the middle of `r`.
pub fn held(p: &Painter, st: &State, k: &Key, r: Rect) {
    let at = |r: Rect, id: &str| {
        if let Some(b) = st.icon(st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str())) {
            p.image_fit(&b, r, 1.0);
        } else {
            crate::ui::letter(p, &st.pal, &st.app_name(id), r);
        }
    };
    let c: &Palette = &st.pal;
    match k {
        Key::App(id) => at(r.center(ICON, ICON), id),
        Key::Folder(id) => {
            let g = r.center(GROUND, GROUND);
            p.fill(g, ROUND, c.solid);
            p.fill(g, ROUND, c.track);
            if let Some(f) = st.board().folder(*id) {
                f.apps.iter().take(4).enumerate().for_each(|(n, a)| at(mini(r.center_point(), n), a));
            }
        }
    }
}

/// All pins, in what is cut off `a`.
pub fn grid(ui: &mut Ui, a: &mut Rect, set: &Set) {
    let (st, c) = (ui.st, ui.c);
    let (b, l) = (board(st), lay(st, set, a.y, a.w));
    let top = a.cut_top(l.high);
    if b.0.is_empty() && l.cells.is_empty() {
        let says = tr("Right-click an app to pin it here");
        ui.part("none", top, |ui| if set.two { ui.center(says, top, 13.0, 400, c.dim) } else { ui.text(says, top.inset(6.0, 0.0), 13.0, 400, c.faint) });
    }
    if let Some(Key::App(id)) = st.pins.held.as_ref().and_then(|h| h.onto.as_ref()) {
        // This is what the ground of the folder will be, and it has its name already.
        if let Some(r) = l.cell(&Key::App(id.clone())).map(|x| x.r) {
            let m = middle(set, r);
            ui.grown(("folder", b.next()), rect(m.0 - READY / 2.0, m.1 - READY / 2.0, READY, READY), ROUND * READY / GROUND, c.track);
        }
    }
    let part = |ui: &mut Ui, x: &Cell| match &x.key {
        Some(Key::App(id)) => app(ui, set, x.r, id, &st.app_name(id), "pin"),
        Some(Key::Folder(f)) => {
            if let Some(f) = b.folder(*f) {
                folder(ui, set, x.r, f)
            }
        }
        None => {}
    };
    let row = |r: Rect| ((r.y - l.grid.y) / set.tile).round() as i32;
    let after = l.card.map(|c| row(c.1));
    let (inside, outside): (Vec<_>, Vec<_>) = l.cells.iter().partition(|x| matches!(x.at, Place::In(..)));
    let (before, behind): (Vec<_>, Vec<_>) = outside.into_iter().partition(|x| after.is_none_or(|n| row(x.r) < n));
    // In the order in which they are read, and in which the Tab key goes through them.
    before.into_iter().for_each(|x| part(ui, x));
    if let Some((id, r)) = l.card {
        if let Some(f) = b.folder(id) {
            card(ui, r, f);
        }
        let was = ui.unfold(("card", id));
        // They come along with the card, but are who they are outside of it.
        let now = ui.enter(());
        ui.leave((was.0, now.1));
        ui.out.opened = Some(rect(r.x, r.y - set.tile, r.w, r.h + set.tile));
        ui.arriving(FILLS, |ui| inside.into_iter().for_each(|x| part(ui, x)));
        ui.leave(was);
    }
    behind.into_iter().for_each(|x| part(ui, x));
    if st.pins.offer {
        offer(ui, a.cut_top(OFFER));
    }
}
/// The card of an open folder with its name, which is a field while somebody writes in it.
fn card(ui: &mut Ui, r: Rect, f: &Folder) {
    let (st, c) = (ui.st, ui.c);
    // On a light page it is a card like the others. On a dark one it has to be told from them.
    ui.grown(("folder", f.id), r, CARD, if c.dark { c.track } else { c.card });
    let mut a = r;
    let mut head = a.cut_top(HEAD).inset(8.0, 6.0);
    let q = inner(CARD, 6.0);
    let shut = head.cut_right(32.0);
    let title = st.folder_name(f);
    ui.arriving(FILLS, |ui| head_of(ui, f, head, shut, q, title));
}
fn head_of(ui: &mut Ui, f: &Folder, head: Rect, shut: Rect, q: f32, title: String) {
    let (st, c) = (ui.st, ui.c);
    if st.field == Some(Field::Folder) {
        let r = rect(head.x, head.y, (head.w * 0.6).min(300.0), head.h);
        ui.plate("name", r, q, c.well);
        ui.begin(("title", f.id), r);
        ui.live();
        let s = ui.spot(r, tr("Name of the folder"), q, Act::Field(Field::Folder));
        (s.role, s.glow) = (Role::Field, None);
        ui.edit(r.inset(10.0, 0.0), Field::Folder, &st.suggested(&f.apps), 14.0);
        ui.end();
    } else {
        let w = (ui.p.measure(&title, 14.0, 600).ceil() + 20.0).min(head.w - 8.0);
        let r = rect(head.x, head.y, w, head.h);
        ui.part(("title", f.id), r, |ui| ui.text(&title, r.inset(10.0, 0.0), 14.0, 600, c.text));
        ui.spot(r, tr("Rename"), q, Act::Pins(Pin::Rename(f.id))).detail = title;
    }
    ui.icon_button(shut, g::UP, tr("Close the folder"), Act::Pins(Pin::Open(f.id)));
}
fn offer(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    let mut a = rect(r.x + 2.0, r.y + 2.0, r.w - 4.0, OFFER - 12.0);
    ui.row_card("offer", a, CARD, c.card);
    a = a.inset(12.0, 5.0);
    let q = inner(CARD, 5.0);
    for (says, first, act) in [(tr("Bring over"), true, Pin::Import), (tr("No"), false, Pin::Decline)] {
        let w = ui.p.measure(says, 13.0, 600).ceil() + 24.0;
        let r = a.cut_right(w);
        a.cut_right(4.0);
        ui.part(("offer", first), r, |ui| {
            if first {
                ui.p.fill(r, q, c.track);
            }
            ui.center(says, r, 13.0, 600, if first { c.text } else { c.dim })
        });
        ui.spot(r, says, q, Act::Pins(act));
    }
    let says = tr("Bring over the pins of the Windows Start?");
    ui.part("offer", a, |ui| ui.text(says, a, 13.0, 400, c.text));
}
