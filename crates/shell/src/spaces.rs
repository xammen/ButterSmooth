//! Workspaces: saving what is open under a name, opening it again, and changing it. How windows are put where they belong is
//! the same as after a restart (`resume.rs`).
use crate::app::{file, App, Tick};
use crate::resume::Ask;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::places::Stands;
use smooth_core::resume::Arrangement;
use smooth_core::spaces::{chosen, Space, MOST};
use smooth_platform::{places, util};

/// A workspace that is about to be saved or given another name.
#[derive(Clone, Debug, PartialEq)]
pub struct Naming {
    /// The one that is changed. `None`: a new one.
    pub id: Option<u64>,
    pub sign: usize,
    /// What is open now, or what is in it.
    pub what: Arrangement,
    /// Apps that are opened too, although they have no place in it.
    pub more: Vec<String>,
}
/// What a workspace was before somebody did something to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Before {
    /// It is gone, and had this place.
    pub at: Option<usize>,
    pub space: Space,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Spacing {
    Open(u64),
    /// Keep what is open now in it.
    Update(u64),
    Delete(u64),
    /// Take back what was done last.
    Undo,
    /// Give a name to what is open now.
    New,
    Rename(u64),
    Sign(usize),
    /// Open this app with it, or not any more.
    Also(String),
    Save,
    Cancel,
}

/// The panel with all of them.
pub const PANEL: What = What::Widget(Island::Spaces);
/// What was done can be taken back for so long.
const UNDO: u64 = 10_000;
/// The days are written down that often, in minutes, and so often it is seen whether they say something.
const WRITE: u32 = 15;
const LOOK: u32 = 5;

impl App {
    /// `now`: before the program ends.
    pub fn write_spaces(&mut self, now: bool) {
        if !self.keeper.on {
            return;
        }
        let all = self.st.spaces.clone();
        if now {
            places::save(&file("spaces.bin"), &all);
        } else {
            places::save_soon(file("spaces.bin"), all);
        }
    }
    fn spaces_changed(&mut self) {
        self.write_spaces(false);
        self.dirty |= topic::LISTS | topic::VIEW;
    }
    pub fn space(&mut self, s: Spacing) {
        match s {
            Spacing::Open(id) => self.open_space(id),
            Spacing::Update(id) => {
                let (now, was) = (self.arrangement_now(), self.st.spaces.get(id).cloned());
                if let Some(space) = was.filter(|_| self.st.spaces.update(id, now)) {
                    self.can_undo(Before { at: None, space });
                    self.spaces_changed();
                } else {
                    self.say(tr("Workspaces"), tr("No window is open that could be saved"));
                }
            }
            Spacing::Delete(id) => {
                if let Some((at, space)) = self.st.spaces.delete(id) {
                    self.can_undo(Before { at: Some(at), space });
                    self.spaces_changed();
                }
            }
            Spacing::Undo => {
                self.cancel(Tick::Undone);
                match self.st.gone_space.take() {
                    Some(Before { at: Some(at), space }) => self.st.spaces.put_back((at, space)),
                    Some(Before { at: None, space }) => {
                        if let Some(s) = self.st.spaces.all.iter_mut().find(|s| s.id == space.id) {
                            *s = space;
                        }
                    }
                    None => return,
                }
                self.spaces_changed();
            }
            Spacing::New => self.name_space(None),
            Spacing::Rename(id) => self.name_space(Some(id)),
            Spacing::Sign(n) => {
                if let Some(x) = &mut self.st.naming {
                    x.sign = n;
                    self.dirty |= topic::VIEW;
                }
            }
            Spacing::Also(app) => {
                if let Some(x) = &mut self.st.naming {
                    match x.more.iter().position(|a| *a == app) {
                        Some(i) => _ = x.more.remove(i),
                        None => x.more.push(app),
                    }
                    self.dirty |= topic::VIEW;
                }
            }
            Spacing::Save => self.save_space(),
            Spacing::Cancel => {
                self.leave_naming();
                self.dirty |= topic::VIEW;
            }
        }
    }
    fn can_undo(&mut self, b: Before) {
        crate::uia::announce(self, &crate::views::spaces::undone(&b));
        self.st.gone_space = Some(b);
        self.later(Tick::Undone, UNDO);
    }
    /// It cannot be taken back any more.
    pub fn undone(&mut self) {
        self.cancel(Tick::Undone);
        if self.st.gone_space.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The panel closes, or somebody does not want to name it after all.
    pub fn leave_naming(&mut self) {
        if self.st.naming.take().is_some() {
            if self.st.field == Some(Field::Space) {
                self.set_field(None);
            }
            self.st.drafts.remove(&Field::Space);
        }
    }
    fn open_space(&mut self, id: u64) {
        let Some(what) = self.st.spaces.get(id).map(|s| s.what.clone()) else { return };
        self.close(true);
        self.put_back(what, Some(id));
    }
    /// The workspace with this key; without a number the panel with all of them.
    pub fn space_key(&mut self, n: Option<usize>) {
        match n.map(|n| self.st.spaces.all.get(n).map(|s| s.id)) {
            Some(Some(id)) => self.open_space(id),
            Some(None) => {}
            None if self.panel() == Some(&PANEL) => self.close(true),
            None => self.open(PANEL, Some(self.here()), None),
        }
    }
    /// Ask for a name. `None`: for what is open now.
    pub fn name_space(&mut self, id: Option<u64>) {
        let was = id.and_then(|id| self.st.spaces.get(id)).cloned();
        if was.is_none() && self.st.spaces.all.len() >= MOST {
            // The panel shows all of them, and that one of them would have to go.
            return self.open(PANEL, Some(self.here()), None);
        }
        let naming = match &was {
            Some(s) => {
                let (placed, more): (Vec<_>, Vec<_>) = s.what.windows.iter().cloned().partition(|w| w.place.is_some());
                Naming { id, sign: s.sign, what: Arrangement { windows: placed, ..s.what.clone() }, more: more.into_iter().map(|w| w.app).collect() }
            }
            None => Naming { id: None, sign: self.st.spaces.free_sign(), what: self.arrangement_now(), more: vec![] },
        };
        if self.panel() != Some(&PANEL) {
            self.open(PANEL, Some(self.here()), None);
        }
        self.undone();
        let name = was.map_or(String::new(), |s| s.name);
        self.st.naming = Some(naming);
        self.st.drafts.insert(Field::Space, TextBox::new(&name));
        self.set_field(Some(Field::Space));
        self.dirty |= topic::VIEW;
    }
    /// Enter in the field, or the button.
    pub fn save_space(&mut self) {
        let Some(n) = self.st.naming.clone() else { return };
        let mut what = n.what;
        what.windows.extend(
            n.more
                .iter()
                .filter(|a| !what.windows.iter().any(|w| w.app == **a))
                .map(|a| {
                    let exe = self.st.app(a).map_or("", |a| &a.target);
                    chosen(a, &self.st.app_name(a), exe)
                })
                .collect::<Vec<_>>(),
        );
        if what.windows.is_empty() {
            return;
        }
        let (name, plain) = (self.st.draft(Field::Space).to_string(), crate::views::spaces::sign(n.sign).1);
        match n.id {
            Some(id) => {
                if self.st.spaces.rename(id, &name, plain, n.sign) {
                    if let Some(s) = self.st.spaces.all.iter_mut().find(|s| s.id == id) {
                        s.what = what;
                    }
                }
            }
            None => _ = self.st.spaces.save(&name, plain, n.sign, what),
        }
        self.leave_naming();
        self.spaces_changed();
    }

    /// Another minute in which somebody was here: which apps are open together?
    pub fn day_goes_on(&mut self) {
        if !self.may_note() || self.game || !self.visible || util::idle_seconds() >= 180 {
            return;
        }
        let today = self.st.today();
        let open = self.keeper.on_show();
        self.st.spaces.days.add(today, &open.iter().map(String::as_str).collect::<Vec<_>>(), 1);
        self.keeper.minutes += 1;
        if self.keeper.minutes.is_multiple_of(WRITE) {
            self.write_spaces(false);
        }
        if !self.keeper.minutes.is_multiple_of(LOOK) || self.st.guests.first().is_some() || self.shown.panel.is_some() || !self.covered.is_empty() {
            return;
        }
        let Some(apps) = self.st.spaces.days.suggest(today, &self.st.spaces.all) else { return };
        // It is about what can be seen at that moment.
        if !apps.iter().all(|a| open.contains(a)) {
            return;
        }
        self.st.spaces.days.told(&apps);
        self.write_spaces(false);
        let mut a = self.arrangement_now();
        a.windows.retain(|w| apps.contains(&w.app) && w.place.is_some_and(|p| p.stands != Stands::Minimised));
        self.ask_whether(Ask::Space, a);
    }
}
