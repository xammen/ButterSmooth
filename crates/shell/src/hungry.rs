// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The list of the hungriest programs while it is open: new numbers, and closing what is on it. What may be closed
//! and which row stands where is decided in `core/closing.rs`; the work is done on the thread that measures.
use crate::app::{App, Tick};
use crate::jobs::{self, Msg, Work};
use crate::state::{Act, What};
use crate::surface::Place;
use crate::views::topic;
use smooth_core::closing::{Program, Rows, Seen, Step, Why};
use smooth_core::config::Island;
use smooth_platform::programs;
use std::sync::OnceLock;
use std::time::Instant;

/// What came of a request, by the program it was for.
pub enum News {
    Asked(String, Result<(u64, isize), Why>),
    Looked(Vec<(String, Seen)>),
    Refused(String),
}
/// How long a pointer that has stopped still counts as aiming, in milliseconds.
const AIM: u64 = 3000;

/// Where the pointer was at the last look, and until when it is aiming.
#[derive(Default)]
pub struct Aim {
    at: (i32, i32),
    until: u64,
}

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}
/// On the thread that measures.
pub fn work(w: Work) -> Option<Msg> {
    let seen = |p: &Program| (p.exe.clone(), programs::look(p));
    Some(Msg::Programs(match w {
        Work::Ask(p) => News::Asked(p.exe.clone(), programs::ask(&p)),
        Work::Look(v) => News::Looked(v.iter().map(seen).collect()),
        Work::End(p) if programs::end(&p) => News::Looked(vec![seen(&p)]),
        Work::End(p) => News::Refused(p.exe),
        Work::Measure(_) => return None,
    }))
}

impl App {
    /// Whether the list is open: `Some(true)` by memory, `Some(false)` by processor.
    pub fn hungry(&self) -> Option<bool> {
        match self.panel() {
            Some(What::Widget(Island::Memory)) => Some(true),
            Some(What::Widget(Island::Cpu)) => Some(false),
            _ => None,
        }
    }
    /// A new list. The load of a program needs two looks, so the first order by processor is a guess.
    pub fn start_hungry(&mut self) {
        self.st.top = Rows { early: self.hungry() == Some(false), ..Rows::default() };
        self.cancel(Tick::Programs);
    }
    /// Somebody is about to click in the list, or the keyboard is there.
    fn aiming(&mut self) -> bool {
        let moved = std::mem::replace(&mut self.aim.at, self.last) != self.last;
        if moved {
            self.aim.until = now() + AIM;
        }
        if matches!(self.focus, Some((_, _, Place::Body(_)))) {
            return true;
        }
        let Some((win, slot, place)) = self.hover else { return false };
        let Some(s) = self.screens.iter().find(|s| s.input == win) else { return false };
        let on_button = place.and_then(|p| s.spot(slot, p)).is_some_and(|(s, _)| matches!(s.act, Act::Program(..)));
        let on_panel = s.surface(slot).is_some_and(|f| Some(&f.what) == self.panel());
        on_button || on_panel && now() < self.aim.until
    }
    pub fn measured(&mut self, by_memory: bool, list: Vec<Program>) {
        // It may have been asked for by another panel.
        if self.hungry() != Some(by_memory) {
            return;
        }
        // The helper of OpenAI is a part of this program, and gone again after the answer.
        let list: Vec<Program> = list.into_iter().filter(|p| !smooth_platform::helper::is_ours(&p.exe)).collect();
        for p in &list {
            if self.st.app(&p.exe).is_none() && !self.st.names.contains_key(&p.exe) {
                jobs::describe(&self.link, p.exe.clone());
            }
        }
        let first = self.st.top.list.is_empty();
        let held = self.aiming() && !self.st.top.early;
        self.st.top.update(list, held, now());
        self.st.top.early = !by_memory && first;
    }
    pub fn program(&mut self, step: Step, exe: String) {
        let sent = match step {
            Step::Close => self.st.top.close(&exe, now()).map(Work::Ask),
            Step::Force => self.st.top.force(&exe, now()).map(Work::End),
            Step::Leave => {
                self.st.top.leave(&exe);
                None
            }
            Step::Show => {
                let window = self.st.top.row(&exe).map_or(0, |r| r.window);
                if window != 0 {
                    self.act(Act::Window(window), self.keyboard());
                }
                return;
            }
        };
        if let Some(w) = sent {
            let _ = self.to.stats.send(w);
        }
        // The button that was pressed goes away; the one at the end of the row is always there.
        if let (Some((win, slot, _)), Some(i)) = (self.focus, self.st.top.list.iter().position(|r| r.program.exe == exe)) {
            self.focus = Some((win, slot, Place::Body(i)));
        }
        self.after(Tick::Programs, 300);
        self.dirty |= topic::STATS;
    }
    /// Look after what is being closed, as long as the list is open.
    pub fn watch_programs(&mut self) {
        if self.hungry().is_none() {
            self.st.top = Rows::default();
            return;
        }
        let list: Vec<Program> = self.st.top.watched().map(|r| r.program.clone()).collect();
        if !list.is_empty() {
            let _ = self.to.stats.send(Work::Look(list));
            self.after(Tick::Programs, if self.st.top.hurried() { 300 } else { 1000 });
        }
    }
    pub fn programs(&mut self, n: News) {
        match n {
            News::Asked(exe, r) => self.st.top.asked(&exe, r, now()),
            News::Looked(v) => v.into_iter().for_each(|(exe, s)| self.st.top.saw(&exe, s, now())),
            News::Refused(exe) => self.st.top.refused(&exe, now()),
        }
        self.dirty |= topic::STATS;
    }
    /// The buttons of single rows come after all the crosses, so that a cross keeps its number. Theirs change with
    /// every row that has some: the keyboard stays with the button it was on, never with its number.
    pub fn keep_focus(&mut self) {
        let Some((win, slot, Place::Body(i))) = self.focus.filter(|_| self.hungry().is_some()) else { return };
        let Some(s) = self.screens.iter().find(|s| s.input == win).and_then(|s| s.surface(slot)) else { return };
        let is = |p: Place| s.page.spot(p).is_some_and(|s| s.label == self.focus_name);
        if i < self.st.top.list.len() || is(Place::Body(i)) {
            return;
        }
        let to = s.page.order().into_iter().find(|p| is(*p));
        self.show_focus(to.map(|p| (win, slot, p)));
    }
    /// Whether the keyboard is on a cross.
    pub fn on_cross(&self) -> bool {
        let Some((win, slot, p)) = self.focus else { return false };
        self.screens.iter().find(|s| s.input == win).and_then(|s| s.spot(slot, p)).is_some_and(|(s, _)| matches!(s.act, Act::Program(Step::Close, _)))
    }
}
