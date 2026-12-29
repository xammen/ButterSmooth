// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The pins of Start in the hand and under the keys: put in order, put together to folders, and taken apart again. What becomes
//! of them is worked out in `core/folders.rs`, where they stand in `views/pins.rs`.
use crate::app::{App, Tick};
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::Place as Spot;
use crate::uia::announce;
use crate::views::{pins as view, topic};
use smooth_core::edit::TextBox;
use smooth_core::folders::{aim, Board, Drop, Folders, Key, Place, Way};
use smooth_core::i18n::{plural, tr};
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Pin {
    /// Open the folder, or close it again.
    Open(u32),
    Rename(u32),
    Dissolve(u32),
    /// Out of its folder.
    Out(String),
    Undo,
    /// What is pinned in the Start of Windows.
    Import,
    Decline,
}

/// What hangs on the pointer.
pub struct Held {
    pub key: Key,
    /// How far the pointer is from its middle.
    grip: (f32, f32),
    slot: Slot,
    /// Where it would stand.
    pub gap: Option<Place>,
    /// With what it would be put together.
    pub onto: Option<Key>,
    /// Where it would stand if the pointer stays there.
    next: Option<Place>,
}
impl Held {
    /// For pictures.
    pub fn new(key: Key, gap: Option<Place>, onto: Option<Key>) -> Held {
        Held { key, grip: (0.0, 0.0), slot: Slot::Pop, gap, onto, next: None }
    }
}
#[cfg(test)]
impl Held {
    pub fn next_to(&mut self, p: Place) {
        self.next = Some(p);
    }
}
/// What there was before the last change.
struct Before {
    pins: Option<Vec<String>>,
    folders: Folders,
}
#[derive(Default)]
pub struct Pins {
    pub folders: Folders,
    pub open: Option<u32>,
    pub held: Option<Held>,
    /// It has been let go and is on its way to its place. Until then it is not painted there.
    pub lands: Option<Key>,
    lands_in: Option<Slot>,
    /// The folder that has come of that, to be opened and named.
    made: Option<u32>,
    before: Option<Before>,
    /// Whether to ask about the Start of Windows.
    pub offer: bool,
    /// The keyboard goes to this one once it is painted.
    focus: Option<Key>,
    /// Whoever writes the name came with the keys. Nobody else is shown where the keyboard is afterwards.
    keys: bool,
}
impl Pins {
    pub fn can_undo(&self) -> bool {
        self.before.is_some()
    }
}

/// How long something hangs over a place before the others make room there. Whoever is on the way to an app does not push
/// it away.
const STAYS: u64 = 170;
/// And over a folder before that opens.
const OPENS: u64 = 700;
/// How long until it has arrived, and until the page shows it.
const LANDS: u64 = 230;
const SHOWN: Duration = Duration::from_millis(220);
/// So close to the edge of the list it rolls on.
const EDGE: f32 = 34.0;

impl App {
    pub fn pin(&mut self, p: Pin) {
        self.dirty |= topic::VIEW;
        match p {
            Pin::Open(id) if self.st.pins.open == Some(id) => self.close_folder(true),
            Pin::Open(id) => {
                self.leave_name();
                self.st.pins.open = Some(id);
                self.reveal = true;
                // Whoever came with the keys goes on in it.
                if self.focus.is_some() {
                    self.st.pins.focus = self.st.board().folder(id).and_then(|f| f.apps.first()).map(|a| Key::App(a.clone()));
                }
            }
            Pin::Rename(id) => {
                self.st.pins.open = Some(id);
                self.reveal = true;
                self.write_name(id);
            }
            Pin::Dissolve(id) => {
                let first = self.st.board().folder(id).and_then(|f| f.apps.first().cloned());
                let mut b = self.st.board();
                b.dissolve(id);
                self.st.pins.open = None;
                self.follow_focus(first.map(Key::App));
                self.put_board(b);
                announce(self, tr("The folder is dissolved"));
            }
            Pin::Out(id) => {
                let mut b = self.st.board();
                b.take_out(&id);
                self.follow_focus(Some(Key::App(id)));
                self.put_board(b);
                announce(self, tr("Taken out of the folder"));
            }
            Pin::Undo => {
                if let Some(b) = self.st.pins.before.take() {
                    self.leave_name();
                    self.st.pins.folders = Folders { offered: self.st.pins.folders.offered, ..b.folders };
                    self.keep_folders();
                    self.set(|c| c.bar.start_pins = b.pins);
                    self.whole_folder();
                    announce(self, tr("Taken back"));
                }
            }
            Pin::Import => {
                self.offered();
                crate::jobs::start_of_windows(&self.link);
            }
            Pin::Decline => self.offered(),
        }
    }
    fn offered(&mut self) {
        self.st.pins.offer = false;
        if !std::mem::replace(&mut self.st.pins.folders.offered, true) {
            self.keep_folders();
        }
    }
    /// The folders have been read. Whoever has never pinned anything here may want what is pinned in Windows.
    pub fn folders_read(&mut self, f: Folders) {
        self.st.pins.offer = !f.offered && self.st.cfg.bar.start_pins.is_none();
        self.st.pins.folders = f;
    }
    /// What is pinned in Windows has been read.
    pub fn brought_over(&mut self, found: Option<Vec<smooth_core::tasks::Shortcut>>) {
        let Some(found) = found else { return self.say(tr("That did not work"), "") };
        let all: Vec<String> = found.iter().map(|s| s.id.clone()).collect();
        let mut b = self.st.board();
        let mut n = 0;
        for id in self.mended(&all, &found) {
            if b.place(&Key::App(id.clone())).is_none() {
                b.put(smooth_core::folders::Entry::App(id), Place::Top(usize::MAX));
                n += 1;
            }
        }
        if n > 0 {
            self.put_board(b);
        }
        let says = if n > 0 { plural(n, "app is now in Start", "apps are now in Start") } else { tr("All of it is in Start already").into() };
        // With Start open one sees it.
        if self.panel() == Some(&What::Start) {
            announce(self, &says);
        } else {
            self.say(tr("Pins of the Windows Start"), &says);
        }
    }
    fn keep_folders(&mut self) {
        self.unsaved.folders = true;
        self.after(Tick::Save, 1000);
    }
    /// This is what is pinned now. It can be taken back until Start is closed.
    pub fn put_board(&mut self, b: Board) {
        let (pins, all) = b.parts();
        let st = &mut self.st;
        if pins == crate::views::start::pinned(st) && all == st.pins.folders.all {
            return;
        }
        st.pins.before = Some(Before { pins: st.cfg.bar.start_pins.clone(), folders: st.pins.folders.clone() });
        st.pins.folders.all = all;
        self.keep_folders();
        self.set(|c| c.bar.start_pins = Some(pins));
        self.whole_folder();
        self.dirty |= topic::VIEW;
    }
    /// The open folder may be none any more.
    fn whole_folder(&mut self) {
        if self.st.pins.open.is_some_and(|id| self.st.board().folder(id).is_none()) {
            self.leave_name();
            self.st.pins.open = None;
        }
    }
    /// Pinned or not. It does not come back into a folder it was in once.
    pub fn start_pin(&mut self, id: String, on: bool) {
        let mut b = self.st.board();
        let k = Key::App(id.clone());
        match b.take(&k) {
            Some(_) if on => return,
            None if on => b.put(smooth_core::folders::Entry::App(id), Place::Top(usize::MAX)),
            _ => {}
        }
        b.tidy();
        self.put_board(b);
    }
    /// It is not on this PC any more.
    pub fn gone_from_folders(&mut self, id: &str) {
        let mut b = self.st.board();
        if b.home(id).is_some() {
            b.take(&Key::App(id.into()));
            b.tidy();
            self.st.pins.folders.all = b.parts().1;
            self.keep_folders();
            self.whole_folder();
        }
        self.st.pins.before = None;
    }
    /// Start is closed.
    pub fn leave_pins(&mut self) {
        if self.st.pins.offer {
            // Asked once, and not answered.
            self.offered();
        }
        let Pins { folders, .. } = std::mem::take(&mut self.st.pins);
        self.st.pins.folders = folders;
        [Tick::PinStays, Tick::PinOpens, Tick::PinRolls, Tick::PinLands].into_iter().for_each(|t| self.cancel(t));
    }

    // Folders.

    /// `back`: the keyboard goes back to the folder.
    fn close_folder(&mut self, back: bool) {
        self.leave_name();
        if let Some(id) = self.st.pins.open.take().filter(|_| back) {
            self.follow_focus(Some(Key::Folder(id)));
        }
        self.dirty |= topic::VIEW;
    }
    fn write_name(&mut self, id: u32) {
        let Some(name) = self.st.board().folder(id).map(|f| self.st.folder_name(f)) else { return };
        self.st.pins.keys = self.focus.is_some();
        self.show_focus(None);
        let mut t = TextBox::new(&name);
        t.select_all();
        self.st.drafts.insert(Field::Folder, t);
        self.set_field(Some(Field::Folder));
        self.dirty |= topic::VIEW;
    }
    fn leave_name(&mut self) {
        if self.st.field == Some(Field::Folder) {
            self.set_field(self.home_field());
            self.dirty |= topic::VIEW;
        }
    }
    /// The field with the name is left, and what is in it counts.
    pub fn name_folder(&mut self, name: &str) {
        let Some(id) = self.st.pins.open else { return };
        let mut b = self.st.board();
        let Some(f) = b.folder(id) else { return };
        let name = if name.is_empty() { self.st.suggested(&f.apps) } else { name.to_string() };
        self.dirty |= topic::VIEW;
        if f.name != name {
            b.rename(id, &name);
            // Its name is no reason to forget how it came to be.
            let was = self.st.pins.before.take();
            self.put_board(b);
            self.st.pins.before = was.or(self.st.pins.before.take());
        }
    }
    /// Enter: that is its name, and the keyboard is on the folder.
    pub fn folder_named(&mut self) {
        self.st.pins.focus = self.st.pins.open.filter(|_| self.st.pins.keys).map(Key::Folder);
        self.leave_name();
    }
    /// If the keyboard is on something it goes along.
    fn follow_focus(&mut self, k: Option<Key>) {
        if self.focus.is_some() || self.st.field == Some(Field::Folder) {
            self.st.pins.focus = k;
        }
    }

    // In the hand.

    fn start_open(&self) -> bool {
        self.panel() == Some(&What::Start) && self.st.draft(Field::Search).trim().is_empty()
    }
    /// What was pressed has been moved far enough: is it something that can be put elsewhere?
    pub fn lift_pin(&mut self, n: usize, slot: Slot, place: Spot, (px, py): (f32, f32)) -> bool {
        if !self.start_open() || self.shown.menu.is_some() || !matches!(place, Spot::Body(_)) {
            return false;
        }
        let Some((spot, r)) = self.screens[n].spot(slot, place) else { return false };
        let key = match &spot.act {
            Act::Launch(id) => Key::App(id.clone()),
            Act::Pins(Pin::Open(id)) if matches!(spot.alt, Act::Open(What::Menu(Menu::Folder(_)))) => Key::Folder(*id),
            _ => return false,
        };
        let set = view::set(&self.st);
        let mid = (r.cx(), r.y + set.icon + view::ICON / 2.0);
        self.leave_name();
        self.hide_tip();
        self.show_focus(None);
        if matches!(key, Key::Folder(id) if self.st.pins.open == Some(id)) {
            self.st.pins.open = None;
        }
        self.landed();
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let at = (mid.0 - s.rect.x, mid.1 - s.rect.y);
            s.page.lift(cx, &key, at)
        });
        let gap = self.st.board().place(&key);
        self.st.pins.held = Some(Held { key, grip: (px - mid.0, py - mid.1), slot, gap, onto: None, next: None });
        self.dirty |= topic::VIEW;
        true
    }
    pub fn carry_pin(&mut self, n: usize, x: f32, y: f32) {
        let Some(h) = &self.st.pins.held else { return };
        let (slot, at) = (h.slot, (x - h.grip.0, y - h.grip.1));
        let on = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let p = (at.0 - s.rect.x, at.1 - s.rect.y);
            let _ = s.page.carry_pin(cx, p);
            s.page.list().map(|(area, scroll)| ((p.0 - area.x, p.1 - area.y + scroll), area, p.1 - area.y))
        });
        let Some((p, area, seen)) = on.flatten() else { return };
        if (seen < EDGE || seen > area.h - EDGE) && !self.waiting(Tick::PinRolls) {
            self.after(Tick::PinRolls, 60);
        }
        let l = view::lay(&self.st, view::set(&self.st), view::from(&self.st), area.w);
        let Some(h) = &self.st.pins.held else { return };
        let now = h.onto.clone().map(Drop::Onto).or(h.gap.map(Drop::At));
        // What is out of sight is not meant.
        let to = if (0.0..area.h).contains(&seen) { aim(&l.cells, l.card, l.grid, &h.key, p, h.gap.map(Drop::At).as_ref()) } else { now.clone() };
        if to == now {
            self.st.pins.held.as_mut().unwrap().next = None;
            return self.cancel(Tick::PinStays);
        }
        match to {
            Some(Drop::Onto(k)) => {
                self.cancel(Tick::PinStays);
                let says = tr("Put together with {}").replace("{}", &self.st.pin_name(&k));
                let folder = matches!(k, Key::Folder(id) if self.st.pins.open != Some(id));
                let h = self.st.pins.held.as_mut().unwrap();
                (h.onto, h.next) = (Some(k), None);
                self.dirty |= topic::VIEW;
                if folder {
                    self.later(Tick::PinOpens, OPENS);
                }
                announce(self, &says);
            }
            Some(Drop::At(p)) => {
                self.cancel(Tick::PinOpens);
                let h = self.st.pins.held.as_mut().unwrap();
                if h.onto.take().is_some() {
                    self.dirty |= topic::VIEW;
                }
                if h.gap == Some(p) {
                    h.next = None;
                    self.cancel(Tick::PinStays);
                } else if h.next.replace(p) != Some(p) {
                    self.later(Tick::PinStays, STAYS);
                }
            }
            None => {}
        }
    }
    /// The hand has stayed: the others make room.
    pub fn pin_stays(&mut self) {
        if let Some(h) = &mut self.st.pins.held {
            if let Some(p) = h.next.take() {
                h.gap = Some(p);
                self.dirty |= topic::VIEW;
            }
        }
    }
    /// It has stayed over a folder, which opens.
    pub fn pin_opens(&mut self) {
        if let Some(Key::Folder(id)) = self.st.pins.held.as_ref().and_then(|h| h.onto.clone()) {
            self.st.pins.open = Some(id);
            self.reveal = true;
            self.dirty |= topic::VIEW;
        }
    }
    /// At the edge of the list it rolls on as long as the hand is there.
    pub fn pin_rolls(&mut self) {
        let Some(h) = &self.st.pins.held else { return };
        let (slot, grip) = (h.slot, h.grip);
        let Some(n) = (0..self.screens.len()).find(|n| self.screens[*n].surface(slot).is_some_and(|s| s.what == What::Start)) else { return };
        let (x, y) = self.screens[n].desktop_point(self.last.0, self.last.1);
        let rolled = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let (area, was) = s.page.list()?;
            let seen = y - grip.1 - s.rect.y - area.y;
            let by = if seen < EDGE {
                seen - EDGE
            } else if seen > area.h - EDGE {
                seen - area.h + EDGE
            } else {
                return None;
            };
            let _ = s.page.scroll(cx, &What::Start, by.clamp(-EDGE, EDGE) * 1.6);
            (s.page.scrolled() != was).then_some(())
        });
        if rolled.flatten().is_some() {
            self.carry_pin(n, x, y);
            self.later(Tick::PinRolls, 60);
        }
    }
    /// The hand opens.
    pub fn put_pin(&mut self) {
        let Some(h) = self.st.pins.held.take() else { return };
        // Whoever lets go at once means the place under the hand.
        let to = h.onto.map(Drop::Onto).or(h.next.or(h.gap).map(Drop::At));
        self.let_down(h.key, h.slot, to);
    }
    /// It goes back to where it was.
    pub fn drop_pin(&mut self) {
        let Some(h) = self.st.pins.held.take() else { return };
        self.let_down(h.key, h.slot, None);
    }
    fn let_down(&mut self, key: Key, slot: Slot, to: Option<Drop>) {
        [Tick::PinStays, Tick::PinOpens, Tick::PinRolls].into_iter().for_each(|t| self.cancel(t));
        self.dirty |= topic::VIEW;
        let mut b = self.st.board();
        let made = to.as_ref().and_then(|t| b.drop(&key, t));
        if let Some(id) = made {
            let name = b.folder(id).map(|f| self.st.suggested(&f.apps)).unwrap_or_default();
            b.rename(id, &name);
        }
        if to.is_some() {
            let says = self.where_is(&b, &key);
            self.put_board(b);
            announce(self, &says);
        }
        self.st.pins.made = made;
        // Where it belongs now.
        for s in self.screens.all_mut() {
            let st = &self.st;
            let _ = s.with(st, self.motion, slot, |cx, s| {
                let Some((area, scroll)) = s.page.list().filter(|_| s.what == What::Start) else { return Ok(()) };
                match view::rests(st, area.w, &key) {
                    Some(((x, y), size)) => s.page.land_pin(cx, (x + area.x, y + area.y - scroll), size),
                    None => s.page.leave_pin(cx, Duration::ZERO),
                }
            });
        }
        (self.st.pins.lands, self.st.pins.lands_in) = (Some(key), Some(slot));
        self.later(Tick::PinLands, if self.motion.reduced { 0 } else { LANDS });
    }
    /// It is where it belongs, and from here on the page shows it.
    pub fn landed(&mut self) {
        self.cancel(Tick::PinLands);
        if self.st.pins.lands.take().is_none() {
            return;
        }
        self.dirty |= topic::VIEW;
        for s in self.screens.all_mut() {
            if let Some(slot) = self.st.pins.lands_in {
                let _ = s.with(&self.st, self.motion, slot, |cx, s| s.page.leave_pin(cx, SHOWN));
            }
        }
        if let Some(id) = self.st.pins.made.take() {
            self.pin(Pin::Rename(id));
        }
    }
    /// What somebody who cannot see it is told about where something is.
    fn where_is(&self, b: &Board, k: &Key) -> String {
        match b.place(k) {
            Some(Place::Top(i)) => format!("{}, {}", self.st.pin_name(k), tr("Place {} of {}").replacen("{}", &(i + 1).to_string(), 1).replacen("{}", &b.0.len().to_string(), 1)),
            Some(Place::In(f, _)) => tr("In the folder {}").replace("{}", &b.folder(f).map_or(String::new(), |f| self.st.folder_name(f))),
            None => String::new(),
        }
    }

    // Under the keys.

    /// The pin the keyboard is on.
    fn focused_pin(&self) -> Option<Key> {
        let (w, slot, p) = self.focus?;
        let s = self.screens[self.screens.of_window(w)?].surface(slot)?;
        let r = s.page.spot(p).filter(|_| matches!(p, Spot::Body(_)))?.r;
        let l = view::lay(&self.st, view::set(&self.st), view::from(&self.st), s.page.list()?.0.w);
        l.cells.into_iter().find(|c| c.r.contains(r.cx(), r.cy())).and_then(|c| c.key).filter(|k| match (k, &s.page.spot(p).unwrap().act) {
            (Key::App(a), Act::Launch(b)) => a == b,
            (Key::Folder(a), Act::Pins(Pin::Open(b))) => a == b,
            _ => false,
        })
    }
    pub fn pins_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool) -> bool {
        if self.panel() != Some(&What::Start) || self.shown.menu.is_some() {
            return false;
        }
        if self.st.pins.held.is_some() {
            if k == VK_ESCAPE {
                crate::win::capture(None);
                self.let_go();
            }
            return k == VK_ESCAPE;
        }
        if !self.start_open() {
            return false;
        }
        let naming = self.st.field == Some(Field::Folder);
        match k {
            VK_ESCAPE if naming => {
                // As it was.
                let was = self.st.pins.open.and_then(|id| self.st.board().folder(id).map(|f| f.name.clone())).unwrap_or_default();
                self.st.drafts.insert(Field::Folder, TextBox::new(&was));
                self.st.pins.focus = self.st.pins.open.filter(|_| self.st.pins.keys).map(Key::Folder);
                self.leave_name();
                return true;
            }
            VK_ESCAPE if self.st.pins.open.is_some() => {
                self.close_folder(true);
                return true;
            }
            VK_Z if ctrl && !naming && self.st.pins.can_undo() => {
                self.pin(Pin::Undo);
                return true;
            }
            VK_F2 => {
                let id = match self.focused_pin() {
                    Some(Key::Folder(id)) => Some(id),
                    _ => self.st.pins.open,
                };
                id.into_iter().for_each(|id| self.pin(Pin::Rename(id)));
                return true;
            }
            _ => {}
        }
        let way = match k {
            VK_LEFT => Way::Left,
            VK_RIGHT => Way::Right,
            VK_UP => Way::Up,
            VK_DOWN => Way::Down,
            _ => return false,
        };
        // The keys of Windows for that: one pair moves, the other puts together.
        if !shift || ctrl == alt {
            return false;
        }
        let Some(key) = self.focused_pin() else { return false };
        let (mut b, cols) = (self.st.board(), view::set(&self.st).cols);
        let to = if alt { b.step(&key, way, cols).map(Drop::At) } else { b.beside(&key, way, cols).filter(|_| matches!(key, Key::App(_))).map(Drop::Onto) };
        let Some(to) = to else { return true };
        let made = b.drop(&key, &to);
        if let Some(id) = made {
            let name = b.folder(id).map(|f| self.st.suggested(&f.apps)).unwrap_or_default();
            b.rename(id, &name);
        }
        // Into a folder that is closed it cannot be followed.
        let home = if let Key::App(id) = &key { b.home(id).filter(|f| self.st.pins.open != Some(*f)) } else { None };
        self.st.pins.focus = Some(home.map_or(key.clone(), Key::Folder));
        let says = self.where_is(&b, &key);
        self.put_board(b);
        self.reveal = true;
        announce(self, &says);
        if let Some(id) = made {
            self.st.pins.focus = None;
            self.pin(Pin::Rename(id));
        }
        true
    }
    /// The keyboard goes along with what it was on.
    pub fn focus_pin(&mut self) -> bool {
        let Some(k) = self.st.pins.focus.take() else { return false };
        let Some((n, slot)) = self.front() else { return false };
        let is = |a: &Act| match (a, &k) {
            (Act::Launch(a), Key::App(b)) => a == b,
            (Act::Pins(Pin::Open(a)), Key::Folder(b)) => a == b,
            _ => false,
        };
        let p = self.screens[n].surface(slot).and_then(|s| s.page.order().into_iter().find(|p| s.page.spot(*p).is_some_and(|s| is(&s.act))));
        if let Some(p) = p {
            self.focus_on(n, slot, p);
        }
        p.is_some()
    }
}
