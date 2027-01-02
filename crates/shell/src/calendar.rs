// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The large calendar: what is open in it, what its keys and the pointer do there, and the bells of what one has written
//! down. What it looks like is in `views/calendar.rs`, and what there is on a day in `core/diary.rs`.
use crate::app::{App, Tick};
use crate::overlay::Slot;
use crate::state::*;
use crate::views::{calendar as view, topic};
use smooth_core::centre::{self, Added};
use smooth_core::date::{minutes, Date};
use smooth_core::diary::{self, Id};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::store::{Often, OwnEvent, Repeat, Todo};
use smooth_platform::util;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;

/// What can be done in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Diary {
    /// The centre opens on that day.
    Show(Date),
    /// Out of the small month, and back into it.
    Grow(Date),
    Shrink,
    /// The day that was chosen in the small month is put away again.
    Close,
    Week(bool),
    Hours(bool),
    /// So many months or weeks further on.
    Turn(i32),
    Today,
    /// Done, or not after all.
    Tick(Id, Date),
    Open(Id, Date),
    Back,
    Save,
    /// On that day only, or altogether.
    Delete(Id, Option<Date>),
    Undo,
    Color(Id, u8),
    /// Rings so many minutes before.
    Remind(Id, Option<i64>),
    Repeat(Id, Often),
    /// What is added now rings.
    Bell,
    /// What is added now belongs to no day.
    Loose(bool),
    /// A day on the clock: what lies in its place goes from one minute to another. Something can be put down there.
    At(Date, i64, i64),
    /// The same for the list without days.
    Shelf,
}

/// Where something would be put down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drop {
    Day(Date),
    /// Local seconds.
    At(i64),
    Loose,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub id: Id,
    pub day: Date,
    pub to: Option<Drop>,
}
/// What there was before the last change, and what is said about that.
pub struct Before {
    pub says: &'static str,
    own: Vec<OwnEvent>,
    todos: Vec<Todo>,
}
#[derive(Default)]
pub struct Cal {
    pub big: bool,
    /// A day of the small month was clicked, and what there is on it stands under the month.
    pub chosen: bool,
    /// The month or week on show, if it is not that of the chosen day.
    pub page: Option<Date>,
    pub open: Option<(Id, Date)>,
    pub loose: bool,
    pub before: Option<Before>,
    pub held: Option<Held>,
}
/// What the program remembers for it.
#[derive(Default)]
pub struct Watch {
    /// Everything that was to ring until then has.
    rung: i64,
    /// The day that was clicked last, when, and where the pointer was.
    clicked: Option<(Date, Instant, (i32, i32))>,
    turned: i32,
}

/// How long something can be taken back.
const UNDO: u64 = 8000;
/// So long before it begins a new entry rings.
pub const EARLY: i64 = 10;
/// Pointer travel that turns a click into a drag.
const DRAG: f32 = 6.0;
/// What is moved by hand begins at a quarter of an hour.
const STEP: i64 = 15;

impl State {
    /// The words of an entry, the way somebody would write them, so that they can be written differently.
    pub fn written(&self, id: Id) -> String {
        match id {
            Id::Own(i) => self.own.get(i).map_or(String::new(), |e| {
                if e.all_day {
                    return e.title.clone();
                }
                let from = minutes(e.start);
                let time = if e.minutes > 0 { format!("{} – {}", self.clock(from), self.clock((from + e.minutes) % 1440)) } else { self.clock(from) };
                format!("{} {time}", e.title)
            }),
            Id::Todo(i) => self.todos.get(i).map_or(String::new(), |t| t.text.clone()),
            Id::Feed(i) => self.events.get(i).map_or(String::new(), |e| e.title.clone()),
        }
    }
    /// What the text in the field of an open entry makes of it. `None`: nothing new.
    pub fn rewritten(&self, id: Id, day: Date, text: &str) -> Option<Added> {
        let text = text.trim();
        if text.is_empty() || text == self.written(id) {
            return None;
        }
        let line = centre::line(text, self.today(), day).filter(|a| !matches!(a, Added::Timer(..)));
        let line = line.unwrap_or(Added::Todo { text: text.into(), day, named: false });
        let Id::Own(i) = id else { return Some(line) };
        let old = self.own.get(i)?;
        // The day that is looked at is one of many, and the first of them stays the first.
        let first = |d: Date| if d == day && old.repeat.on() { Date::of(old.start) } else { d };
        Some(Added::Event(match line {
            Added::Event(e) => {
                let d = first(Date::of(e.start));
                OwnEvent { title: e.title, start: d.at(minutes(e.start)), minutes: e.minutes, all_day: e.all_day, repeat: if e.repeat.on() { e.repeat } else { old.repeat }, ..old.clone() }
            }
            Added::Todo { text, day, .. } => OwnEvent { title: text, start: first(day).at(0), minutes: 0, all_day: true, ..old.clone() },
            Added::Timer(..) => return None,
        }))
    }
}

impl App {
    fn calendar_open(&self) -> bool {
        self.st.cal.big && self.month_open()
    }
    /// A month is on show, the large one or the small one under the clock.
    fn month_open(&self) -> bool {
        self.panel() == Some(&What::Home) && self.shown.menu.is_none() && !self.in_window()
    }
    pub fn diary(&mut self, d: Diary) {
        self.dirty |= topic::VIEW;
        match d {
            Diary::Show(day) => {
                self.open(What::Home, None, None);
                self.day_clicked(day);
            }
            Diary::Grow(day) => {
                self.st.cal = Cal { big: true, chosen: self.st.cal.chosen, ..Default::default() };
                self.st.day = day;
                self.set_field(Some(Field::Add));
            }
            Diary::Shrink => {
                self.st.cal = Cal { chosen: self.st.cal.chosen, ..Default::default() };
                self.set_field(self.home_field());
            }
            Diary::Close => {
                // The month stays where somebody has turned it to.
                let (page, today) = (self.st.cal_page(), self.st.today());
                self.st.cal = Cal { page: Some(page).filter(|p| (p.y, p.m) != (today.y, today.m)), ..Default::default() };
                self.st.day = today;
                self.st.drafts.insert(Field::Add, TextBox::default());
                self.set_field(None);
            }
            Diary::Week(on) => {
                // The week of what is on show, and not of a day that nobody sees.
                self.st.cal.page = self.st.cal.page.filter(|_| on || self.st.cal.page.map(|p| (p.y, p.m)) != Some((self.st.day.y, self.st.day.m)));
                self.set(|c| c.calendar.week = on);
            }
            Diary::Hours(on) => self.set(|c| c.calendar.hours = on),
            Diary::Turn(n) => self.turn_calendar(n),
            Diary::Today => {
                self.st.cal.page = None;
                self.st.day = self.st.today();
            }
            Diary::Tick(Id::Own(i), day) => {
                if let Some(e) = self.st.own.get_mut(i) {
                    diary::tick(e, day);
                    self.events_changed();
                }
            }
            Diary::Tick(Id::Todo(i), _) => {
                let today = self.st.today();
                if let Some(t) = self.st.todos.get_mut(i).filter(|t| t.loose) {
                    // From now on it is known when it was done, and when it may go.
                    t.day = today;
                }
                self.act(Act::TodoDone(i), self.keyboard());
            }
            Diary::Tick(Id::Feed(_), _) => {}
            Diary::Open(id, day) => {
                self.st.cal.open = Some((id, day));
                self.st.drafts.insert(Field::Entry, TextBox::new(&self.st.written(id)));
                self.set_field(None);
                self.show_focus(None);
            }
            Diary::Back => self.close_entry(),
            Diary::Save => self.save_entry(),
            Diary::Delete(id, day) => self.delete_entry(id, day),
            Diary::Undo => {
                self.cancel(Tick::Settled);
                if let Some(b) = self.st.cal.before.take() {
                    (self.st.own, self.st.todos) = (b.own, b.todos);
                    self.entry_lost();
                    self.entries_changed();
                }
            }
            Diary::Color(Id::Feed(i), n) => {
                let Some(feed) = self.st.events.get(i).map(|e| e.feed) else { return };
                self.dirty |= topic::AGENDA;
                self.set(|c| {
                    let colors = &mut c.feeds.colors;
                    colors.resize(colors.len().max(feed + 1), 0);
                    colors[feed] = n;
                });
            }
            Diary::Color(Id::Own(i), n) => {
                if let Some(e) = self.st.own.get_mut(i) {
                    e.color = n;
                    self.events_changed();
                }
            }
            Diary::Color(Id::Todo(i), n) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.color = n;
                    self.todos_changed();
                }
            }
            Diary::Remind(id, when) => {
                if let Id::Own(i) = id {
                    if let Some(e) = self.st.own.get_mut(i) {
                        e.remind = when;
                        self.events_changed();
                    }
                }
            }
            Diary::Repeat(id, often) => {
                let Id::Own(i) = id else { return };
                let Some((e, day)) = self.st.own.get_mut(i).zip(self.st.cal.open.map(|o| o.1)) else { return };
                if often == Often::Once && e.repeat.on() {
                    // The one that is looked at stays.
                    e.start = day.at(0) + e.start.rem_euclid(smooth_core::date::DAY);
                }
                e.repeat = Repeat::new(often, 1);
                e.skip.clear();
                self.events_changed();
            }
            Diary::Bell => self.set(|c| c.calendar.bell ^= true),
            Diary::Loose(on) => {
                self.st.cal.loose = on;
                self.set_field(Some(Field::Add));
            }
            Diary::At(day, ..) => self.day_clicked(day),
            Diary::Shelf => {}
        }
    }
    /// A click on a day. A second one right after it opens the large calendar, and in there leads to what can be added.
    pub fn day_clicked(&mut self, d: Date) {
        if self.st.cal.big && self.st.day == d && self.st.cal.page.is_none() {
            self.set_field(Some(Field::Add));
        }
        if !self.st.cal.big {
            self.st.cal.chosen = true;
            self.set_field(Some(Field::Add));
        }
        self.st.day = d;
        (self.st.cal.page, self.st.cal.open) = (None, None);
        self.watch.clicked = Some((d, Instant::now(), self.last));
        self.dirty |= topic::VIEW;
    }
    /// Whether this press is the second one on a day. What is under the pointer by now does not matter: with another plan the
    /// centre has another height, and the days have moved.
    pub fn second_click(&mut self, at: (i32, i32)) -> bool {
        let Some((day, when, was)) = self.watch.clicked.take() else { return false };
        let near = (at.0 - was.0).abs().max((at.1 - was.1).abs()) <= 6;
        if self.st.cal.big || self.panel() != Some(&What::Home) || !near || when.elapsed() > double_click() {
            return false;
        }
        self.diary(Diary::Grow(day));
        true
    }
    fn turn_calendar(&mut self, n: i32) {
        let p = self.st.cal_page();
        let week = self.st.cal.big && self.st.cfg.calendar.week;
        if self.st.cal.chosen && !self.st.cal.big {
            // Its week is all there is to be turned.
            return self.day_clicked(self.st.day.add(n as i64 * 7));
        }
        let to = if week { p.add(n as i64 * 7) } else { Date::new(p.y, p.m, 1).add_months(n) };
        let here = |d: Date| if week { d.week_start(self.st.cfg.general.week_starts_monday) } else { Date::new(d.y, d.m, 1) };
        self.st.cal.page = Some(to).filter(|p| here(*p) != here(self.st.day));
        self.dirty |= topic::VIEW;
    }
    fn close_entry(&mut self) {
        self.st.cal.open = None;
        if self.st.field == Some(Field::Entry) {
            self.set_field(self.home_field());
        }
        self.show_focus(None);
        self.dirty |= topic::VIEW;
    }

    // What there is.

    /// The calendars out there have been read again. The entry that is looked at may have another number by now.
    pub fn feeds_came(&mut self, new: Vec<smooth_core::ics::Event>, names: Vec<String>) {
        if let Some((Id::Feed(i), day)) = self.st.cal.open {
            match self.st.events.get(i).and_then(|e| new.iter().position(|n| n == e)) {
                Some(n) => self.st.cal.open = Some((Id::Feed(n), day)),
                None => self.close_entry(),
            }
        }
        (self.st.events, self.st.calendars) = (new, names);
        self.dirty |= topic::AGENDA;
    }
    /// One's own entries are other ones, or have other numbers. Whatever is open or in the hand would be another one now.
    pub fn entry_lost(&mut self) {
        self.st.cal.held = None;
        if matches!(self.st.cal.open, Some((Id::Own(_) | Id::Todo(_), _))) {
            self.close_entry();
        }
    }
    fn as_it_was(&self, says: &'static str) -> Before {
        Before { says, own: self.st.own.clone(), todos: self.st.todos.clone() }
    }
    /// The change can be taken back for a while.
    fn changed(&mut self, was: Before) {
        self.entries_changed();
        crate::uia::announce(self, was.says);
        self.st.cal.before = Some(was);
        self.later(Tick::Settled, UNDO);
    }
    fn entries_changed(&mut self) {
        self.todos_changed();
        self.events_changed();
        self.dirty |= topic::VIEW;
    }
    pub fn settled(&mut self) {
        self.st.cal.before = None;
        self.dirty |= topic::VIEW;
    }
    fn delete_entry(&mut self, id: Id, day: Option<Date>) {
        let was = self.as_it_was(tr("Deleted"));
        match (id, day) {
            (Id::Own(i), Some(d)) if self.st.own.get(i).is_some_and(|e| e.repeat.on()) => diary::drop_day(&mut self.st.own[i], d),
            (Id::Own(i), _) if i < self.st.own.len() => drop(self.st.own.remove(i)),
            (Id::Todo(i), _) if i < self.st.todos.len() => drop(self.st.todos.remove(i)),
            _ => return,
        }
        self.close_entry();
        self.changed(was);
    }
    pub fn save_entry(&mut self) {
        let Some((id, day)) = self.st.cal.open else { return };
        let line = self.st.rewritten(id, day, self.st.draft(Field::Entry));
        let was = self.as_it_was(tr("Changed"));
        self.close_entry();
        let Some(line) = line else { return };
        let to = match (id, line) {
            (Id::Own(i), Added::Event(e)) => {
                let Some(old) = self.st.own.get_mut(i) else { return };
                let to = if old.repeat.on() { day } else { Date::of(e.start) };
                let done = if e.repeat.on() || !old.done.contains(&day) { e.done.clone() } else { vec![to] };
                *old = OwnEvent { done, ..e };
                to
            }
            (Id::Todo(i), Added::Event(e)) if i < self.st.todos.len() => {
                let t = self.st.todos.remove(i);
                let to = Date::of(e.start);
                self.st.own.push(OwnEvent { color: t.color, done: if t.done { vec![to] } else { vec![] }, ..e });
                to
            }
            (Id::Todo(i), Added::Todo { text, day: to, named }) => {
                let Some(t) = self.st.todos.get_mut(i) else { return };
                t.text = text;
                if named {
                    (t.day, t.loose) = (to, false);
                }
                if named {
                    to
                } else {
                    day
                }
            }
            _ => return,
        };
        (self.st.day, self.st.cal.page) = (to, None);
        self.changed(was);
    }
    /// Add what the field has understood, and go where it is.
    pub fn add_event(&mut self, mut e: OwnEvent) {
        if self.st.cal.big {
            e.remind = self.st.cfg.calendar.bell.then_some(EARLY);
        }
        // Today's weekday may be the first day of it, and still be over.
        self.st.day = diary::next(&e, self.st.day.max(Date::of(e.start))).unwrap_or(Date::of(e.start));
        self.st.cal.page = None;
        self.st.own.push(e);
        self.events_changed();
        self.dirty |= topic::VIEW;
    }
    pub fn add_todo(&mut self, text: String, day: Date, named: bool) {
        let loose = std::mem::take(&mut self.st.cal.loose) && !named;
        self.st.todos.push(Todo { text, day: if loose { self.st.today() } else { day }, loose, ..Default::default() });
        if !loose {
            (self.st.day, self.st.cal.page) = (day, None);
        }
        self.todos_changed();
        self.dirty |= topic::VIEW;
    }

    // Moving by hand.

    /// What was pressed has been moved far enough: is it an entry that can be picked up? How far the pointer is into it, in
    /// minutes, if it lies on the clock.
    pub fn pick_up(&mut self, n: usize, slot: Slot, act: &Act, (px, py): (f32, f32), far: f32) -> Option<(Id, Date, i64)> {
        let Act::Cal(Diary::Open(id, day)) = act else { return None };
        if far <= DRAG || matches!(id, Id::Feed(_)) || !self.calendar_open() {
            return None;
        }
        let start = match id {
            Id::Own(i) => self.st.own.get(*i).filter(|e| !e.all_day).map(|e| day.at(minutes(e.start))),
            _ => None,
        };
        let at = match self.under(n, slot, px, py, 0) {
            Some(Drop::At(t)) => Some(t),
            _ => None,
        };
        let grip = start.zip(at).map_or(0, |(s, t)| ((t - s) / 60).clamp(0, 1440));
        self.st.cal.held = Some(Held { id: *id, day: *day, to: None });
        self.dirty |= topic::VIEW;
        Some((*id, *day, grip))
    }
    /// What would happen to something that is put down here.
    fn under(&self, n: usize, slot: Slot, x: f32, y: f32, grip: i64) -> Option<Drop> {
        let page = &self.screens[n].surface(slot)?.page;
        let all = page.order().into_iter().rev().filter_map(|p| Some((self.screens[n].spot(slot, p)?, p)));
        all.filter(|((_, r), p)| r.contains(x, y) && (matches!(p, crate::surface::Place::Chrome(_)) || page.in_view(page.place(*p).unwrap_or_default()))).find_map(|((s, r), _)| match s.act {
            Act::Day(d) => Some(Drop::Day(d)),
            Act::Cal(Diary::At(d, from, to)) => {
                let t = from as f32 + (y - r.y) / r.h.max(1.0) * (to - from) as f32;
                let t = ((t as i64 - grip + STEP / 2).div_euclid(STEP) * STEP).clamp(0, 1440 - STEP);
                Some(Drop::At(d.at(t)))
            }
            Act::Cal(Diary::Shelf) => Some(Drop::Loose),
            _ => None,
        })
    }
    pub fn carry_entry(&mut self, n: usize, slot: Slot, x: f32, y: f32, grip: i64) {
        let to = self.under(n, slot, x, y, grip);
        let Some(h) = &mut self.st.cal.held else { return };
        // An appointment has a day.
        let to = to.filter(|t| *t != Drop::Loose || matches!(h.id, Id::Todo(_)));
        if h.to != to {
            h.to = to;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn put_entry(&mut self) {
        let Some(h) = self.st.cal.held.take() else { return };
        self.dirty |= topic::VIEW;
        let Some(to) = h.to else { return };
        let was = self.as_it_was(tr("Moved"));
        match (h.id, to) {
            (Id::Own(i), to) => {
                let Some(e) = self.st.own.get_mut(i) else { return };
                let at = match to {
                    Drop::Day(d) => d.at(minutes(e.start)),
                    Drop::At(t) => t,
                    Drop::Loose => return,
                };
                let same = !e.all_day && at == h.day.at(minutes(e.start)) || e.all_day && to == Drop::Day(h.day);
                if same {
                    return;
                }
                diary::shift(&mut self.st.own, i, h.day, at);
                if let Drop::At(t) = to {
                    // Out of what is all day and onto the clock.
                    let i = if self.st.own[i].repeat.on() { self.st.own.len() - 1 } else { i };
                    (self.st.own[i].all_day, self.st.own[i].start) = (false, t);
                }
            }
            (Id::Todo(i), Drop::At(t)) if i < self.st.todos.len() => {
                let todo = self.st.todos.remove(i);
                self.st.own.push(OwnEvent { title: todo.text, start: t, color: todo.color, done: if todo.done { vec![Date::of(t)] } else { vec![] }, ..Default::default() });
            }
            (Id::Todo(i), to) => {
                let Some(t) = self.st.todos.get_mut(i) else { return };
                let (day, loose) = if let Drop::Day(d) = to { (d, false) } else { (t.day, true) };
                if (day, loose) == (t.day, t.loose) {
                    return;
                }
                (t.day, t.loose) = (day, loose);
            }
            _ => return,
        }
        self.changed(was);
    }
    pub fn drop_entry(&mut self) {
        self.st.cal.held = None;
        self.dirty |= topic::VIEW;
    }

    // The wheel and the keys.

    /// The wheel over the month or the week turns it.
    pub fn calendar_wheel(&mut self, n: usize, slot: Slot, delta: i32, x: f32, y: f32) -> bool {
        if !self.month_open() {
            return false;
        }
        let Some(r) = self.screens[n].surface(slot).filter(|s| s.what == What::Home).map(|s| s.rect) else { return false };
        let ctx = self.screens[n].ctx;
        let month = if self.st.cal.big { view::left(&self.st, ctx) } else { crate::views::home::month_at(&self.st, ctx) };
        if !month.contains(x - r.x, y - r.y) {
            return false;
        }
        // Fine wheels send many small steps, and a full one is a page.
        self.watch.turned += delta;
        let pages = self.watch.turned / 120;
        if pages != 0 {
            self.watch.turned -= pages * 120;
            self.turn_calendar(-pages.signum());
        }
        true
    }
    pub fn calendar_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        if self.month_open() && !self.st.cal.big {
            return self.month_key(k, ctrl);
        }
        if !self.calendar_open() {
            return false;
        }
        if self.st.cal.held.is_some() && k == VK_ESCAPE {
            self.let_go();
            return true;
        }
        let entry = self.st.cal.open;
        let writes = self.st.field == Some(Field::Add) && !self.st.draft(Field::Add).is_empty();
        let marked = self.st.field.and_then(|f| self.st.drafts.get(&f)).is_some_and(|t| !t.text.is_empty());
        let (day, week) = (self.st.day, self.st.cfg.calendar.week);
        let to = match k {
            VK_ESCAPE if entry.is_some() => {
                self.close_entry();
                return true;
            }
            VK_ESCAPE if writes => {
                self.st.drafts.insert(Field::Add, TextBox::default());
                self.dirty |= topic::EDIT;
                return true;
            }
            VK_ESCAPE => {
                self.diary(Diary::Shrink);
                return true;
            }
            VK_Z if ctrl && !marked && self.st.cal.before.is_some() => {
                self.diary(Diary::Undo);
                return true;
            }
            _ if entry.is_some() => return false,
            VK_DELETE if self.focus.is_some() => {
                let Some((id, day)) = self.focused_entry() else { return false };
                if !matches!(id, Id::Feed(_)) {
                    self.delete_entry(id, Some(day));
                }
                return true;
            }
            VK_PRIOR if week => day.add(-7),
            VK_NEXT if week => day.add(7),
            VK_PRIOR => day.add_months(-1),
            VK_NEXT => day.add_months(1),
            _ if self.focus.is_some() || writes || ctrl => return false,
            VK_LEFT => day.add(-1),
            VK_RIGHT => day.add(1),
            VK_UP => day.add(-7),
            VK_DOWN => day.add(7),
            VK_HOME => self.st.today(),
            _ => return false,
        };
        (self.st.day, self.st.cal.page) = (to, None);
        self.dirty |= topic::VIEW;
        // Whoever cannot see it hears where they are.
        crate::uia::announce(self, &view::says(&self.st, to));
        true
    }
    /// The same in the small month. Turning it is looking around; the arrows choose a day.
    fn month_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        let writes = self.st.field == Some(Field::Add) && !self.st.draft(Field::Add).is_empty();
        let day = self.st.day;
        let to = match k {
            VK_ESCAPE if writes => {
                self.st.drafts.insert(Field::Add, TextBox::default());
                self.dirty |= topic::EDIT;
                return true;
            }
            VK_ESCAPE if self.st.cal.chosen => {
                self.diary(Diary::Close);
                return true;
            }
            VK_PRIOR | VK_NEXT => {
                self.turn_calendar(if k == VK_NEXT { 1 } else { -1 });
                crate::uia::announce(self, &smooth_core::i18n::month_year(self.st.cal_page()));
                return true;
            }
            _ if self.focus.is_some() || writes || ctrl => return false,
            VK_LEFT => day.add(-1),
            VK_RIGHT => day.add(1),
            VK_UP => day.add(-7),
            VK_DOWN => day.add(7),
            VK_HOME => self.st.today(),
            _ => return false,
        };
        self.day_clicked(to);
        self.watch.clicked = None;
        crate::uia::announce(self, &view::says(&self.st, to));
        true
    }
    fn focused_entry(&self) -> Option<(Id, Date)> {
        let (n, slot) = self.front()?;
        let (_, _, p) = self.focus?;
        match self.screens[n].spot(slot, p)?.0.act {
            Act::Cal(Diary::Open(id, day)) => Some((id, day)),
            _ => None,
        }
    }

    // Bells.

    /// One timer for the next one, and none if nothing is to ring.
    pub fn bells(&mut self) {
        let now = util::local_now();
        if self.watch.rung == 0 {
            // What was to ring while the program was not there is old news.
            self.watch.rung = now;
        }
        self.cancel(Tick::Bell);
        if let Some(t) = diary::next_bell(&self.st.own, self.watch.rung) {
            // Once a week it looks again, for clocks that were changed meanwhile.
            self.after(Tick::Bell, (t - now).clamp(0, 7 * 86400) as u64 * 1000 + 30);
        }
    }
    pub fn ring(&mut self) {
        self.st.now = util::local_now();
        let now = self.st.now;
        let all = diary::ringing(&self.st.own, self.watch.rung, now);
        // A clock that was put back does not ring twice.
        self.watch.rung = self.watch.rung.max(now);
        if !all.is_empty() && !self.st.hushed() {
            unsafe {
                let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
            }
        }
        for (i, day) in all {
            let (title, body) = view::rings(&self.st, i, day);
            self.say(&title, &body);
            // It is worth a second look, as the end of a timer is.
            if let Some(t) = &mut self.st.toast {
                t.until += Duration::from_secs(10);
            }
        }
        self.bells();
    }
}
fn double_click() -> Duration {
    smooth_platform::tray::double_click_time()
}
impl State {
    /// A day of the month or week on show.
    pub fn cal_page(&self) -> Date {
        self.cal.page.unwrap_or(self.day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Run;
    use crate::win::{self, Button, Ev};
    use smooth_core::config::{Config, Face, Glass};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::WinRT::*;

    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

    fn blank() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Config::default(), look);
        (st.now, st.day) = (Date::new(2026, 9, 23).at(600), Date::new(2026, 9, 23));
        st
    }
    #[test]
    fn an_entry_is_written_again_in_words() {
        let mut st = blank();
        let day = st.day;
        st.own = vec![OwnEvent { title: "Dentist".into(), start: day.at(16 * 60), minutes: 45, color: 3, remind: Some(10), ..Default::default() }];
        let id = Id::Own(0);
        let words = st.written(id);
        assert_eq!(words, "Dentist 16:00 – 16:45");
        assert_eq!(st.rewritten(id, day, &words), None, "nothing new");
        let Some(Added::Event(e)) = st.rewritten(id, day, "Dentist Dr. Lou 17:00 – 17:30") else { panic!() };
        assert_eq!((e.title.as_str(), e.start, e.minutes, e.color, e.remind), ("Dentist Dr. Lou", day.at(17 * 60), 30, 3, Some(10)));
        // Without a time it takes all day.
        let Some(Added::Event(e)) = st.rewritten(id, day, "Dentist") else { panic!() };
        assert!(e.all_day && e.start == day.at(0));
        // Of what comes back every week the first one stays the first, whichever of them is looked at.
        st.own[0].repeat = Repeat::new(Often::Weekly, 1);
        let Some(Added::Event(e)) = st.rewritten(id, day.add(14), "Dentist 9:00") else { panic!() };
        assert_eq!((e.start, e.repeat), (day.at(540), st.own[0].repeat));
        assert_eq!(st.rewritten(Id::Own(7), day, "x"), None);
    }
    #[test]
    fn what_is_gone_is_no_reason_to_end() {
        let mut st = blank();
        let day = st.day;
        st.cal.big = true;
        // Taken back while it is in the hand, or gone at midnight while it is looked at.
        let gfx = picture();
        for (id, to) in [(Id::Own(4), Drop::At(day.at(600))), (Id::Todo(4), Drop::Loose), (Id::Feed(4), Drop::Day(day))] {
            for (open, week) in [(None, true), (None, false), (Some((id, day)), false)] {
                (st.cal.held, st.cal.open, st.cfg.calendar.week) = (Some(Held { id, day, to: Some(to) }), open, week);
                st.drafts.insert(Field::Entry, TextBox::new("something else"));
                paint(&gfx.1, &st, (1200.0, 700.0));
            }
        }
    }
    #[test]
    fn a_whole_night_in_a_low_week_can_be_painted() {
        let mut st = blank();
        let day = st.day;
        (st.cal.big, st.cfg.calendar.week) = (true, true);
        let whole = |t: &str| OwnEvent { title: t.into(), start: day.at(0), all_day: true, ..Default::default() };
        st.own = vec![whole("a"), whole("b"), whole("c"), OwnEvent { title: "Night".into(), start: day.at(1), minutes: 1438, ..Default::default() }];
        let gfx = picture();
        for h in (180..700).step_by(20) {
            for w in [360.0, 640.0, 860.0, 1200.0] {
                paint(&gfx.1, &st, (w, h as f32));
            }
        }
    }
    fn picture() -> (windows::System::DispatcherQueueController, std::rc::Rc<smooth_compose::Gfx>) {
        let queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        (queue, smooth_compose::Gfx::new().unwrap())
    }
    /// The large calendar on a screen of that size.
    fn paint(gfx: &smooth_compose::Gfx, st: &State, (w, h): (f32, f32)) {
        let ctx = crate::ui::Ctx { docked: false, apps: 0, monitor: 1, w, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let of = |(w, h): (f32, f32), draw: fn(&mut crate::ui::Ui)| gfx.rehearse(w, h, 1.0, smooth_core::rect(0.0, 0.0, w, h), |p| draw(&mut crate::ui::Ui::new(p, st, ctx))).unwrap();
        of(view::size(st, ctx), view::draw);
        of((316.0, 700.0), view::body);
    }
    #[test]
    fn it_fits_on_every_screen() {
        for (w, h) in [(1440.0, 2200.0), (1920.0, 1032.0), (1280.0, 672.0), (900.0, 1500.0), (640.0, 900.0), (400.0, 620.0)] {
            for week in [false, true] {
                let mut st = blank();
                st.cfg.calendar.week = week;
                let ctx = crate::ui::Ctx { docked: false, apps: 0, monitor: 1, w, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
                let (a, b) = view::size(&st, ctx);
                assert!(a <= w - 24.0 && b <= h - 24.0 && a >= 370.0, "{a}x{b} on {w}x{h}");
                let l = view::left(&st, ctx);
                assert!(l.h > 300.0 && l.right() <= a && l.bottom() <= b, "{l:?} on {w}x{h}");
            }
        }
    }

    /// A hand on the whole program, on a desktop nobody sees.
    struct Hand(App);
    impl Hand {
        fn find(&self, what: &str, is: impl Fn(&Act) -> bool) -> (i32, i32) {
            let (n, slot) = self.0.front().expect("nothing is open");
            let s = &self.0.screens[n];
            let r = s.surface(slot).unwrap().page.order().into_iter().find_map(|p| s.spot(slot, p).filter(|(s, _)| is(&s.act)).map(|x| x.1)).unwrap_or_else(|| panic!("there is no {what}"));
            (s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
        }
        /// Where the name of a look of the clock is in the settings.
        fn look(&self, f: Face) -> (i32, i32) {
            let (n, slot) = self.0.front().expect("nothing is open");
            let s = &self.0.screens[n];
            let r = s.surface(slot).unwrap().page.order().into_iter().find_map(|p| s.spot(slot, p).filter(|(s, _)| s.over == Some(Over::Face(f))).map(|x| x.1)).expect("a look");
            (s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
        }
        fn send(&mut self, e: Ev) {
            win::push(e);
            self.0.run_for(30);
        }
        fn click(&mut self, at: (i32, i32)) {
            self.click_in(self.0.screens[0].input, at);
        }
        fn click_in(&mut self, w: isize, (x, y): (i32, i32)) {
            self.send(Ev::Move(w, x, y));
            self.send(Ev::Press(w, Button::Left, x, y));
            self.send(Ev::Release(w, Button::Left, x, y));
        }
        fn drag(&mut self, from: (i32, i32), to: (i32, i32)) {
            let w = self.0.screens[0].input;
            self.send(Ev::Move(w, from.0, from.1));
            self.send(Ev::Press(w, Button::Left, from.0, from.1));
            for i in 1..=6 {
                self.send(Ev::Move(w, from.0 + (to.0 - from.0) * i / 6, from.1 + (to.1 - from.1) * i / 6));
            }
            self.send(Ev::Release(w, Button::Left, to.0, to.1));
            self.0.run_for(400);
        }
        fn key(&mut self, k: VIRTUAL_KEY) {
            self.send(Ev::Key(k.0));
        }
        fn write(&mut self, s: &str) {
            s.chars().for_each(|c| win::push(Ev::Char(c)));
            self.0.run_for(60);
        }
    }
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell calendar_by_hand -- --ignored`.
    #[test]
    #[ignore = "the whole program, on a desktop of its own"]
    fn the_calendar_by_hand() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothCalendar"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![smooth_core::config::Island::Status];
        cfg.save(&crate::app::file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        // Nothing that asks the network or reads what belongs to other programs.
        a.timers.retain(|t| matches!(t.0, Tick::Minute));
        (a.st.own, a.st.todos) = (vec![], vec![]);
        let today = a.st.today();
        // Always inside the month that is on show.
        let day = Date::new(today.y, today.m, if today.d == 15 { 16 } else { 15 });
        // A date that was typed into the search, in a month that is not on show.
        let far = day.add(80);
        a.open(What::Start, None, None);
        a.run_for(300);
        a.act(Act::Cal(Diary::Show(far)), a.keyboard());
        a.run_for(300);
        assert!(a.panel() == Some(&What::Home) && a.st.day == far && a.st.cal.chosen && a.st.cal_page().m == far.m);
        a.close(true);
        a.run_for(600);
        a.st.day = day;
        a.open(What::Home, None, None);
        a.run_for(500);
        let mut h = Hand(a);
        let is_day = |d: Date| move |a: &Act| matches!(a, Act::Day(x) if *x == d);

        // Two clicks on a day open it, and Escape leads back.
        let at = h.find("day", is_day(day));
        h.click(at);
        assert!(!h.0.st.cal.big, "one click only chooses");
        h.click(at);
        h.0.run_for(400);
        assert!(h.0.st.cal.big && h.0.st.day == day && h.0.st.field == Some(Field::Add));
        h.key(VK_ESCAPE);
        h.0.run_for(400);
        assert!(!h.0.st.cal.big && h.0.panel() == Some(&What::Home), "back to the clock, which stays open");
        // The day is still there under the month. Escape puts it away, and only the next one closes the panel.
        assert!(h.0.st.cal.chosen && h.0.st.field == Some(Field::Add));
        h.key(VK_ESCAPE);
        assert!(!h.0.st.cal.chosen && h.0.st.day == today && h.0.panel() == Some(&What::Home));
        h.0.run_for(400);
        h.key(VK_NEXT);
        assert_eq!(h.0.st.cal_page(), Date::new(today.y, today.m, 1).add_months(1), "the month is turned, and no day is chosen");
        assert!(!h.0.st.cal.chosen);
        h.click(h.find("name of the month", |a| matches!(a, Act::Cal(Diary::Today))));
        assert_eq!((h.0.st.cal.page, h.0.st.day), (None, today));
        h.0.run_for(400);
        // The line under the month leads to a session, also while one runs, and to what was copied.
        let to = |w: What| move |a: &Act| matches!(a, Act::Open(x) if *x == w);
        h.click(h.find("focus", to(What::Timer)));
        h.0.run_for(400);
        assert!(h.0.panel() == Some(&What::Timer) && h.0.st.timer.is_none());
        h.click(h.find("a length", |a| matches!(a, Act::FocusFor(15))));
        h.0.run_for(400);
        assert!(h.0.st.timer.as_ref().is_some_and(|t| t.focus && t.total == 900));
        h.0.open(What::Home, None, None);
        h.0.run_for(400);
        h.click(h.find("the session", to(What::Timer)));
        h.0.run_for(400);
        h.click(h.find("stop", |a| matches!(a, Act::TimerStop)));
        assert!(h.0.st.timer.is_none());
        h.0.open(What::Home, None, None);
        h.0.run_for(400);
        h.click(h.find("clipboard", to(What::Clips)));
        h.0.run_for(500);
        assert_eq!(h.0.panel(), Some(&What::Clips));
        // What is behind the "…" of Start. The last two would show windows of Windows on the screen of whoever runs this.
        let ways = [Some(crate::spaces::PANEL), None, Some(What::Widget(smooth_core::config::Island::ScreenTime)), Some(What::Notes)];
        for (i, into) in ways.into_iter().enumerate() {
            h.0.open(What::Start, None, None);
            h.0.run_for(400);
            h.click(h.find("more", to(What::Menu(Menu::More))));
            h.0.run_for(300);
            assert!(h.0.shown.menu.is_some());
            let leads = |a: &Act| match i {
                1 => matches!(a, Act::Resume(_)),
                _ => matches!(a, Act::Open(x) if Some(x) == into.as_ref()),
            };
            h.click(h.find("entry", leads));
            h.0.run_for(400);
            assert_eq!(h.0.panel(), into.as_ref(), "entry {i}");
            if i == 1 {
                assert!(h.0.st.toast.take().is_some(), "it says that there is nothing to open again");
            }
        }
        h.0.open(What::Start, None, None);
        h.0.run_for(400);
        h.click(h.find("more", to(What::Menu(Menu::More))));
        h.0.run_for(300);
        for to in ["ms-screenclip:", "shell:Downloads"] {
            h.find(to, |a| matches!(a, Act::Url(u) if u == to));
        }
        h.key(VK_ESCAPE);
        h.0.run_for(300);
        // Somebody who points at a look of the clock in the settings sees it, and a click chooses it.
        h.0.open(What::Settings(crate::state::Page::Home), None, None);
        h.0.run_for(600);
        let (flaps, dial) = (h.look(Face::Flaps), h.look(Face::Dial));
        // They are a window of their own. Windows notices soon that the real pointer is not over it, so nothing may come in between.
        let w = h.0.screens[h.0.front().unwrap().0].input;
        h.0.moved(w, flaps.0, flaps.1);
        assert_eq!((&h.0.st.over, h.0.st.cfg.home.face), (&Some(Over::Face(Face::Flaps)), Face::Dial));
        h.0.run_for(400);
        h.click_in(w, flaps);
        assert_eq!(h.0.st.cfg.home.face, Face::Flaps);
        h.click_in(w, dial);
        h.0.run_for(400);
        assert_eq!(h.0.st.cfg.home.face, Face::Dial);
        // Whoever rests on a day is told that it opens.
        h.0.open(What::Home, None, None);
        h.0.run_for(400);
        let (x, y) = h.find("day", is_day(day));
        let w = h.0.screens[0].input;
        h.send(Ev::Move(w, x, y));
        h.0.run_for(1500);
        assert!(matches!(&h.0.shown.tip, Some(p) if p.what == What::Tip("See or add".into())), "{:?}", h.0.shown.tip.as_ref().map(|p| &p.what));
        h.0.open(What::Home, None, None);
        h.0.run_for(400);
        let sign = h.find("sign to enlarge", |a| matches!(a, Act::Cal(Diary::Grow(_))));
        h.click(sign);
        h.0.run_for(400);
        assert!(h.0.st.cal.big);

        // Keys walk about, and the wheel turns the month.
        h.0.st.day = day;
        h.key(VK_RIGHT);
        h.key(VK_DOWN);
        assert_eq!(h.0.st.day, day.add(8));
        h.key(VK_NEXT);
        assert_eq!(h.0.st.day, day.add(8).add_months(1));
        h.key(VK_HOME);
        assert_eq!(h.0.st.day, today);
        let (x, y) = h.find("day", is_day(day));
        let w = h.0.screens[0].input;
        h.send(Ev::Wheel(w, -120, x, y));
        assert_eq!((h.0.st.cal_page(), h.0.st.day), (Date::new(day.y, day.m, 1).add_months(1), today), "only the page is turned");
        h.send(Ev::Wheel(w, 120, x, y));
        assert_eq!(h.0.st.cal.page, None);
        h.0.run_for(300);

        // Written and understood.
        h.click(h.find("day", is_day(day)));
        h.write("Dentist 16:00-16:45");
        h.key(VK_RETURN);
        h.write("gym every Monday 18:30");
        h.key(VK_RETURN);
        h.0.run_for(300);
        let own = &h.0.st.own;
        assert_eq!((own.len(), own[0].title.as_str(), own[0].start, own[0].minutes), (2, "Dentist", day.at(960), 45));
        assert_eq!((own[1].repeat.often, Date::of(own[1].start).weekday()), (Often::Weekly, 0));

        // To another day by hand, and back with "Undo".
        h.0.st.day = day;
        h.0.dirty |= topic::VIEW;
        h.0.run_for(400);
        let entry = |i| move |a: &Act| matches!(a, Act::Cal(Diary::Open(Id::Own(n), _)) if *n == i);
        let to = day.add(2);
        h.drag(h.find("entry", entry(0)), h.find("day", is_day(to)));
        assert_eq!((h.0.st.own[0].start, h.0.st.cal.held), (to.at(960), None));
        h.click(h.find("undo", |a| matches!(a, Act::Cal(Diary::Undo))));
        assert_eq!(h.0.st.own[0].start, day.at(960));
        // Let go outside of everything it stays where it was.
        let from = h.find("entry", entry(0));
        h.drag(from, (h.0.screens[0].m.x + 3, h.0.screens[0].m.y + 3));
        assert_eq!(h.0.st.own[0].start, day.at(960));

        // On the clock it goes to another hour, by quarters.
        h.click(h.find("hours", |a| matches!(a, Act::Cal(Diary::Hours(true)))));
        h.0.run_for(500);
        let from = h.find("entry", entry(0));
        let hour = 46.0 * h.0.screens[0].scale;
        h.drag(from, (from.0, from.1 - hour as i32));
        assert_eq!(h.0.st.own[0].start, day.at(900));
        assert!(h.0.st.cfg.calendar.hours, "and it is remembered");

        // What comes from a calendar out there stays.
        h.0.st.events = vec![smooth_core::ics::Event { title: "Meeting".into(), place: String::new(), link: None, start: day.at(600), end: day.at(660), all_day: false, feed: 0, unknown_zone: None }];
        h.click(h.find("list", |a| matches!(a, Act::Cal(Diary::Hours(false)))));
        h.0.dirty |= topic::AGENDA;
        h.0.run_for(500);
        let feed = |a: &Act| matches!(a, Act::Cal(Diary::Open(Id::Feed(_), _)));
        h.drag(h.find("meeting", feed), h.find("day", is_day(to)));
        assert_eq!((h.0.st.events[0].start, h.0.st.cal.held), (day.at(600), None));

        // Opened, written differently, deleted, and brought back.
        h.click(h.find("entry", entry(0)));
        h.0.run_for(300);
        assert_eq!(h.0.st.cal.open, Some((Id::Own(0), day)));
        h.click(h.find("field", |a| matches!(a, Act::Field(Field::Entry))));
        h.0.st.drafts.insert(Field::Entry, TextBox::new("Orthodontist 9:30"));
        h.key(VK_RETURN);
        assert_eq!((h.0.st.own[0].title.as_str(), h.0.st.own[0].start, h.0.st.cal.open), ("Orthodontist", day.at(570), None));
        h.0.run_for(300);
        h.click(h.find("entry", entry(0)));
        h.0.run_for(400);
        h.0.act(Act::Cal(Diary::Delete(Id::Own(0), None)), h.0.keyboard());
        assert_eq!(h.0.st.own.len(), 1);
        h.0.diary(Diary::Undo);
        assert_eq!(h.0.st.own.len(), 2);

        // It rings, once, and there is one timer for the next one and no other.
        let now = util::local_now();
        h.0.add_event(OwnEvent { title: "Kettle".into(), start: now + 602, ..Default::default() });
        h.0.st.own.last_mut().unwrap().remind = Some(10);
        h.0.events_changed();
        let bells = |a: &App| a.timers.iter().filter(|t| t.0 == Tick::Bell).count();
        assert_eq!(bells(&h.0), 1);
        h.0.run_for(3500);
        let told = h.0.st.toast.as_ref().map(|t| t.note.title.clone());
        assert_eq!(told.as_deref(), Some("Kettle"));
        h.0.st.toast = None;
        h.0.ring();
        assert!(h.0.st.toast.is_none(), "it does not ring twice");
        h.0.st.own.clear();
        h.0.events_changed();
        assert_eq!(bells(&h.0), 0);
    }
}
