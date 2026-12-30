// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Telling about something that went wrong. The program writes the report and shows all of it; whoever wrote what happened reads it, and
//! sends it themselves on the page of GitHub that opens in their browser. The program has no key to anything, and sends nothing.
//! What may be in it is decided in `core/report.rs`.
use crate::app::{file, App, Tick};
use crate::resume::Ask;
use crate::state::*;
use crate::views::topic;
use smooth_core::i18n::{self, tr};
use smooth_core::report::{self as says, letter, Asked, Crash, Letter};
use smooth_core::store;
use smooth_core::writer::DISK;
use smooth_platform::{report, util};
use std::path::PathBuf;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// After the start there is enough to do, and somebody who comes back from a crash wants to go on first.
const FIRST: u64 = 20_000;
/// When it was no good moment. It is only looked at as long as there is something to ask.
const AGAIN: u64 = 60_000;
/// A trace of a moment ago belongs to the end of the program that comes after it.
const FRESH: u64 = 15;

/// What somebody does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reporting {
    Start,
    Leave,
    /// With the technical part, or without.
    Details,
    Open,
    /// To our own address, in the program somebody writes mails with.
    Mail,
    Copy,
    /// Look whether somebody else has told about this crash.
    Known,
}
/// What came of the last click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Copied,
    Opened,
    Written,
}
/// A report that is being written. The words are in the fields `BugWhat` and `BugDoing`.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// Exactly what is shown and what goes along.
    pub details: String,
    pub with: bool,
    pub crash: Option<Crash>,
    /// It is about something an assistant has said: which one. Its words are the details then.
    pub answer: Option<String>,
    pub done: Option<Done>,
}
impl Report {
    pub fn new(details: String, crash: Option<Crash>) -> Report {
        Report { details, with: true, crash, answer: None, done: None }
    }
    pub fn about(answer: String, by: String) -> Report {
        Report { answer: Some(by), ..Report::new(answer, None) }
    }
    pub fn letter(&self, st: &State) -> Letter {
        let (what, details) = (st.draft(Field::BugWhat), if self.with { self.details.as_str() } else { "" });
        match &self.answer {
            Some(by) => says::about_answer(what, by, details),
            None => letter(what, st.draft(Field::BugDoing), details, self.crash.as_ref()),
        }
    }
    /// What it is called above it, and for those who cannot see it.
    pub fn title(&self) -> &'static str {
        match () {
            _ if self.answer.is_some() => tr("Report an answer"),
            _ if self.crash.is_some() => tr("Report the crash"),
            _ => tr("Report a bug"),
        }
    }
}

pub fn crash_file() -> PathBuf {
    util::data_dir().join("crash.txt")
}
/// The whole program ends with what has just been written there, not only one of its threads.
pub fn panicked() {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(crash_file()) {
        let _ = f.write_all(says::ended("panic").as_bytes());
    }
}
/// The guard has seen the program end with this. If it could say nothing itself, there is at least that.
pub fn stopped(code: u32) {
    if smooth_core::resume::crashed(code) {
        let f = crash_file();
        let fresh = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() < FRESH);
        let left = fresh.then(|| std::fs::read_to_string(&f).ok()).flatten();
        let _ = std::fs::write(&f, says::stopped(code, left.as_deref()));
    }
}

/// In the browser somebody has. Tests put something else in its place, and never open one.
pub fn browser(address: String) {
    util::thread("open", move || {
        util::open(&address);
    });
}

const OWN: &str = env!("CARGO_PKG_VERSION");

impl App {
    /// Did the program crash the last time?
    pub fn begin_report(&mut self) {
        if !self.run.trial && !self.run.hands_off {
            self.look_for_crash();
        }
    }
    fn look_for_crash(&mut self) {
        // A file that is read is not looked at again: from here on it belongs to whatever goes wrong next.
        let crash = std::fs::read_to_string(crash_file()).ok().and_then(|t| Crash::read(&t));
        self.crash = crash.filter(|c| store::load::<Asked>(&file("report.json")).may(c, OWN));
        if self.crash.is_some() {
            self.after(Tick::Report, FIRST);
        }
    }
    /// Ask once, when nobody is in a game, away or in the middle of something.
    pub fn consider_report(&mut self) {
        self.ask_about_crash(util::idle_seconds() > 60);
    }
    fn ask_about_crash(&mut self, away: bool) {
        let Some(c) = &self.crash else { return };
        let busy = self.game || !self.covered.is_empty() || self.welcoming() || self.shown.panel.is_some() || self.st.guests.first().is_some() || away;
        if busy {
            return self.after(Tick::Report, AGAIN);
        }
        // Written down before it is asked: whatever happens now, it is never asked again.
        let mut asked: Asked = store::load(&file("report.json"));
        asked.done(c, OWN);
        let path = file("report.json");
        DISK.keep(path.clone(), asked);
        if !DISK.settle(&path, std::time::Duration::from_millis(500)) {
            return self.crash = None;
        }
        self.ask_about_us(Ask::Report);
    }
    pub fn crash_answered(&mut self, yes: bool) {
        let crash = self.crash.take();
        if yes {
            self.write_report(crash);
        }
    }
    fn details(&self, crash: Option<&Crash>) -> String {
        let (st, cfg) = (&self.st, &self.st.cfg);
        let build = match (cfg!(debug_assertions), cfg!(target_env = "msvc")) {
            (true, _) => "debug",
            (_, true) => "msvc",
            _ => "gnu",
        };
        let mut bar = vec![format!("{:?}", cfg.bar.edge), format!("{:?}", cfg.bar.style)];
        bar.extend(cfg.bar.order.iter().map(|i| format!("{i:?}")));
        let facts =
            says::Facts { version: OWN, build, theme: cfg.look.scheme.clone(), dark: smooth_core::theme::dark(&cfg.look, st.look.dark), bar, language: i18n::language_code(), ..report::facts() };
        facts.text(crash)
    }
    fn write_report(&mut self, crash: Option<Crash>) {
        // Whoever has begun goes on where they were.
        if self.st.report.as_ref().is_none_or(|r| r.answer.is_some()) || crash.is_some() {
            if self.st.report.is_some() {
                self.forget_report();
            }
            self.st.report = Some(Box::new(Report::new(self.details(crash.as_ref()), crash)));
        }
        self.show_report();
    }
    fn show_report(&mut self) {
        self.open(What::Settings(Page::About), None, None);
        self.report_turned();
        self.window_field(Field::BugWhat);
    }
    /// Something an assistant has said is wrong, or worse. Its words are shown, and only go along if whoever tells about it wants that.
    pub fn report_answer(&mut self, m: &smooth_core::chat::Message) {
        let by = if m.model.is_empty() { m.maker.name().to_string() } else { format!("{}, {}", m.maker.name(), m.model) };
        let new = Report::about(m.text.clone(), by);
        if self.st.report.as_ref().is_none_or(|r| (&r.answer, &r.details) != (&new.answer, &new.details)) {
            self.forget_report();
            self.st.report = Some(Box::new(new));
        }
        self.show_report();
    }
    pub fn reporting(&mut self, r: Reporting) {
        match r {
            Reporting::Start => self.write_report(None),
            Reporting::Leave => {
                self.set_field(None);
                let answer = self.st.report.as_ref().is_some_and(|r| r.answer.is_some());
                self.forget_report();
                if answer {
                    // Back to where it was said.
                    return self.open(What::Chat, None, None);
                }
                self.report_turned();
            }
            Reporting::Details => {
                if let Some(r) = &mut self.st.report {
                    (r.with, r.done) = (!r.with, None);
                }
                self.dirty |= topic::VIEW;
            }
            Reporting::Copy => {
                let Some(l) = self.st.report.as_ref().map(|r| r.letter(&self.st)) else { return };
                if self.copy(&l.whole) {
                    self.report_done(Done::Copied, tr("Copied"));
                }
            }
            Reporting::Open => {
                let Some(l) = self.st.report.as_ref().map(|r| r.letter(&self.st)) else { return };
                if l.cut && !self.copy(&l.whole) {
                    return self.say(tr("Could not copy the report"), tr("Another program is using the clipboard. Try again in a moment."));
                }
                self.expect();
                (self.browse)(l.address);
                self.report_done(Done::Opened, tr("Now send it on the page that has opened"));
            }
            Reporting::Mail => {
                let Some((by, r)) = self.st.report.as_ref().and_then(|r| Some((r.answer.as_ref()?, r))) else { return };
                let l = says::mailed(self.st.draft(Field::BugWhat), by, if r.with { &r.details } else { "" });
                if l.cut && !self.copy(&l.whole) {
                    return self.say(tr("Could not copy the report"), tr("Another program is using the clipboard. Try again in a moment."));
                }
                self.expect();
                (self.browse)(l.address);
                self.report_done(Done::Written, tr("Now send the e-mail that has opened"));
            }
            Reporting::Known => {
                if let Some(a) = self.st.report.as_ref().and_then(|r| r.crash.as_ref()).map(says::known) {
                    self.expect();
                    (self.browse)(a);
                }
            }
        }
    }
    fn report_done(&mut self, d: Done, words: &str) {
        if let Some(r) = &mut self.st.report {
            r.done = Some(d);
        }
        self.dirty |= topic::VIEW;
        crate::uia::announce(self, words);
    }
    /// The page in the settings is another one now.
    fn report_turned(&mut self) {
        self.dirty |= topic::VIEW;
        self.st.unfolded.clear();
        self.show_focus(None);
        crate::uia::announce(self, self.st.report.as_ref().map_or(tr("About"), |r| r.title()));
    }
    fn forget_report(&mut self) {
        self.st.report = None;
        for f in [Field::BugWhat, Field::BugDoing] {
            self.st.drafts.remove(&f);
        }
    }
    /// Another page is shown, or none. What somebody has begun to write is still there when they come back.
    pub fn leave_report(&mut self) {
        let written = [Field::BugWhat, Field::BugDoing].iter().any(|f| !self.st.draft(*f).trim().is_empty());
        if !written || self.st.report.as_ref().is_some_and(|r| matches!(r.done, Some(Done::Opened | Done::Written))) {
            self.forget_report();
        }
    }

    // Fields with several lines.

    /// Keys that mean something else in several lines than in one.
    pub fn tall_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        // The one of the chat has a way of its own: Enter sends there.
        let Some(f) = self.st.field.filter(|f| f.tall() && *f != Field::Chat && self.focus.is_none() && self.shown.menu.is_none()) else { return false };
        if ctrl {
            return false;
        }
        if k == VK_RETURN {
            self.st.drafts.entry(f).or_insert_with(|| f.blank()).insert("\n");
            self.dirty |= topic::EDIT;
            self.edited(f);
            return true;
        }
        let Some((n, slot)) = self.front() else { return false };
        let Some((q, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f)) else { return false };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return false };
        let Ok(r) = sh.rich(&t.text, crate::views::report::voice(size), &[], q.w) else { return false };
        t.place(crate::chat::moved(&t.text, &r, t.caret, k), shift);
        self.dirty |= topic::EDIT;
        true
    }
    /// The pointer is at a place of such a field, seen from where its words begin.
    pub fn tall_caret(&mut self, n: usize, slot: crate::overlay::Slot, f: Field, (x, y): (f32, f32), select: bool) {
        let Some((q, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f)) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let Ok(r) = sh.rich(&t.text, crate::views::report::voice(size), &[], q.w) else { return };
        t.place(crate::chat::letters(&t.text, r.at(x, y)), select);
        self.dirty |= topic::EDIT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::Slot;
    use crate::resume::Reply;
    use smooth_core::config::Island;
    use std::sync::Mutex;

    /// What would have been opened. No test ever opens a browser.
    static OPENED: Mutex<Vec<String>> = Mutex::new(vec![]);

    impl App {
        fn types(&mut self, words: &str) {
            for c in words.chars() {
                if c == '\n' {
                    assert!(self.tall_key(VK_RETURN, false, false));
                } else {
                    self.typed(c);
                }
            }
        }
    }

    /// From the crash to the page of GitHub in the whole program, on a desktop nobody sees. `SMOOTH_HOME=<new folder> cargo test -p
    /// smooth-shell report::tests:: -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn from_the_crash_to_the_page() {
        let Some((mut a, _queue)) = crate::chat::tests::stage() else { return };
        a.browse = |url| OPENED.lock().unwrap().push(url);
        a.st.cfg.bar.order.insert(0, Island::Music);
        a.dirty = topic::ALL;
        let left = "ButterSmooth 0.0.0\npanicked at C:\\Users\\Zorglub\\s\\crates\\shell\\src\\app.rs:7:1:\nZorglub's taxes.docx\n".replace("0.0.0", OWN);

        // Only a part of the program ended, or another version did: nothing to ask.
        for text in [left.clone(), format!("{}{}", left.replace(OWN, "0.0.1"), says::ended("panic"))] {
            std::fs::write(crash_file(), text).unwrap();
            a.look_for_crash();
            assert!(a.crash.is_none() && !a.waiting(Tick::Report));
        }
        std::fs::write(crash_file(), &left).unwrap();
        panicked();
        a.look_for_crash();
        assert!(a.crash.is_some() && a.waiting(Tick::Report) && a.st.guests.first().is_none());
        // Not in a game, and it waits for the end of it.
        a.game = true;
        a.ask_about_crash(false);
        assert!(a.st.guests.first().is_none() && a.crash.is_some());
        a.game = false;
        a.covered.clear();
        a.ask_about_crash(true);
        assert!(a.st.guests.first().is_none() && a.waiting(Tick::Report), "there is nobody to answer");
        a.ask_about_crash(false);
        assert!(a.st.guests.hint.is_some());
        a.reply(Reply::No);
        a.run_for(100);
        assert!(a.st.guests.first().is_none() && a.crash.is_none() && a.st.report.is_none());
        // The same one is never asked about again, whether it is the old file or a new crash there.
        a.look_for_crash();
        assert!(a.crash.is_none());

        // Another place, and this time it is a Yes.
        std::fs::write(crash_file(), left.replace("app.rs:7", "app.rs:8")).unwrap();
        panicked();
        a.look_for_crash();
        a.covered.clear();
        a.ask_about_crash(false);
        a.reply(Reply::Yes);
        a.run_for(300);
        assert_eq!((a.settings_page(), a.st.report.as_ref().unwrap().crash.as_ref().unwrap().short()), (Some(Page::About), "app.rs:8"));
        a.enter_window();
        assert_eq!(a.st.field, Some(Field::BugWhat));
        a.types("It went away\nand came back");
        a.run_for(100);
        // Up into the first line, and to its end.
        assert!(a.tall_key(VK_UP, false, false) && a.tall_key(VK_END, false, false));
        a.types("!");
        assert_eq!(a.st.draft(Field::BugWhat), "It went away!\nand came back");
        // Somebody looks at another page and comes back.
        a.open(What::Settings(Page::Look), None, None);
        a.run_for(100);
        a.open(What::Settings(Page::About), None, None);
        a.run_for(300);
        assert!(a.st.report.is_some() && a.st.draft(Field::BugWhat).starts_with("It went"));
        // A screen reader finds everything, and the technical part is said as it is.
        let s = a.screens.own.as_ref().unwrap().surface(Slot::Sheet).unwrap();
        let spots: Vec<_> = s.page.order().into_iter().filter_map(|p| s.page.spot(p)).collect();
        for l in ["What happened?", "Add the technical details", "What goes along", "Open on GitHub", "Copy", "Has it been reported?", "Back"] {
            assert!(spots.iter().any(|s| s.label == l), "no {l}");
        }
        assert!(OPENED.lock().unwrap().is_empty(), "nothing opens by itself");
        a.reporting(Reporting::Open);
        a.reporting(Reporting::Known);
        a.reporting(Reporting::Details);
        a.reporting(Reporting::Open);
        a.run_for(200);
        let all = OPENED.lock().unwrap().clone();
        println!("{all:#?}");
        assert_eq!(all.len(), 3);
        assert!(all[0].contains("title=crash:+app.rs:8&what=It+went+away%21%0Aand") && all[0].contains("&details=crash:+crates/shell/src/app.rs:8"));
        assert!(all[1].contains("/issues?q=") && !all[2].contains("details="));
        assert!(all.iter().all(|u| !u.contains("Zorglub") && !u.contains("taxes") && u.len() <= says::LONGEST));
        a.reporting(Reporting::Leave);
        a.run_for(300);
        assert!(a.st.report.is_none() && a.st.draft(Field::BugWhat).is_empty());
        a.reporting(Reporting::Start);
        assert!(a.st.report.as_ref().unwrap().crash.is_none());
        a.close_window();
        assert!(a.st.report.is_none(), "nothing was written, so nothing is kept");
    }
}
