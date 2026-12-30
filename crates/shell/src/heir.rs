// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! One copy of the program takes over from another without a moment in which there is no bar.
//!
//! The next one is started with `--take-over` while the one before still runs (`update::take_over`). They talk through the window
//! that hears about the system, and the next one asks, step by step:
//!
//! 1. *Begin*: the one before writes down all it knows, as soon as nobody has a panel open or anything in the hand.
//! 2. The next one reads that, makes its windows and paints its bar where it belongs, over the one before. The room for the bar
//!    stays as it is: the strips belong to the guard (`platform/keeper.rs`).
//! 3. *Keys*: once its bar has come to light and no key is held, the one before lets go of the keyboard, and the next one takes it.
//! 4. The tray of the next one is given all icons by the tray of the one before (`platform/tray.rs`).
//! 5. *Done*: the one before fades away under it and ends.
//!
//! Until the last step the one before can go on as if nothing had happened, and does so if the next one ends or gets nowhere.
//!
//! The two may be of different versions, so numbers and meaning of the steps have to stay as they are. A version that does not know
//! them answers 0, and then everything goes as before: `--make-way`, with a picture of the bar in between (`hold.rs`).
use crate::app::{App, End, Tick};

use crate::state::{Page, Stage, What};
use crate::{guard, win};
use smooth_platform::{keys, taskbar, trace, tray, util, wins};
use std::time::{Duration, Instant};

/// How the next copy is started.
pub const TAKE_OVER: &str = "--take-over";

/// What the next copy asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Begin = 1,
    /// Only how far it is.
    Look = 2,
    Keys = 3,
    Done = 4,
}
/// How far the one before is. Whoever does not know any of this says 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd)]
pub enum Far {
    Unknown = 0,
    /// It has heard it, and waits for a good moment.
    Waits = 1,
    Written = 2,
    /// The keyboard is free.
    Keyless = 3,
}
/// Above that is the page of the settings that somebody has in front of them, counted from one.
const PAGE: isize = 256;
fn answer(far: Far, page: Option<Page>) -> isize {
    far as isize + PAGE * page.and_then(|p| Page::ALL.iter().position(|q| *q == p)).map_or(0, |n| n as isize + 1)
}
fn understood(n: isize) -> (Far, Option<Page>) {
    let far = [Far::Waits, Far::Written, Far::Keyless].into_iter().find(|f| *f as isize == n % PAGE).unwrap_or(Far::Unknown);
    (far, (n / PAGE - 1).try_into().ok().and_then(|n: usize| Page::ALL.get(n).copied()))
}

/// So long somebody may use the bar before it goes on all the same.
const POLITE: Duration = Duration::from_secs(30);
/// The next copy has that long from when all is written down until its bar is there.
const PATIENCE: Duration = Duration::from_secs(15);
/// And a held key puts it off for that long.
const HELD: Duration = Duration::from_secs(3);

/// The copy before this one, as the next one sees it.
#[derive(Clone, Copy, Debug)]
pub struct Elder {
    pub host: isize,
    pid: u32,
    page: Option<Page>,
}
#[cfg(test)]
impl Elder {
    pub fn of_a_test() -> Elder {
        Elder { host: 0, pid: 0, page: None }
    }
}
/// Ask the copy that runs to hand over. `None`: there is none, or none any more, and the start goes as always.
pub fn follow(trial: bool) -> Option<Elder> {
    let (host, pid) = win::other()?;
    let since = Instant::now();
    let mut step = Step::Begin;
    while since.elapsed() < POLITE + Duration::from_secs(10) {
        let (far, page) = understood(win::ask(host, step));
        match far {
            Far::Written | Far::Keyless => {
                trace::mark("the copy before has written everything down");
                return Some(Elder { host, pid, page });
            }
            Far::Waits => step = Step::Look,
            // It has ended by itself.
            Far::Unknown if !wins::exists(host) => return None,
            Far::Unknown => break,
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    trace::mark("the copy before does not know how to hand over");
    let kept = if trial { vec![] } else { taskbar::kept_now() };
    if !trial {
        guard::start();
    }
    crate::hold::begin();
    win::call(win::Call::MakeWay);
    if !guard::ended(pid, Duration::from_secs(10)) {
        wins::end(pid);
    }
    taskbar::keep_early(kept, win::STRIP);
    None
}

/// Whether this can be a copy of this program: the same file, or one that is called like it.
fn is_ours(path: &str) -> bool {
    let name = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let path = std::path::Path::new(path);
    name(path).contains("smooth") || std::env::current_exe().is_ok_and(|e| e.as_os_str().eq_ignore_ascii_case(path))
}

/// The next copy, as the one before sees it.
pub struct Heir {
    pid: u32,
    since: Instant,
    far: Far,
}

impl App {
    // The one before.

    pub fn asked_to_follow(&mut self, step: Step, pid: u32) {
        match step {
            Step::Begin if self.heir.is_none() => {
                trace::late(&format!("another copy takes over: {pid}"));
                self.heir = Some(Heir { pid, since: Instant::now(), far: Far::Waits });
                self.after(Tick::Heir, 0);
            }
            Step::Keys => {
                if let Some(h) = &mut self.heir {
                    h.far = Far::Keyless;
                    keys::stop();
                    win::answer(answer(Far::Keyless, None));
                    // Its welcome stands over ours by now, and takes the paper off the block.
                    if self.st.tour.take().is_some() {
                        self.shown.panel = self.shown.panel.take().filter(|p| !matches!(p.what, What::Welcome(_)));
                        self.screens.iter_mut().for_each(crate::overlay::Overlay::clear_table);
                    }
                }
            }
            Step::Done if self.heir.is_some() => {
                self.end = End::Relieved;
                self.quit();
            }
            _ => {}
        }
    }
    pub fn look_after_heir(&mut self) {
        let Some(h) = &self.heir else {
            // Told that a new version is there, and nobody came for it.
            if self.st.update.stage == Stage::Ready {
                self.stay();
            }
            return;
        };
        let (pid, since, far) = (h.pid, h.since, h.far);
        if guard::ended(pid, Duration::ZERO) {
            return self.stay();
        }
        if far != Far::Waits {
            if since.elapsed() > PATIENCE {
                trace::late("the next copy gets nowhere, and is ended");
                // Any program may send us such a message, with the number of any other in it.
                if util::process_path(pid).is_some_and(|p| is_ours(&p)) {
                    wins::end(pid);
                }
                return self.stay();
            }
            return self.after(Tick::Heir, 100);
        }
        if self.in_use() && since.elapsed() < POLITE {
            return self.after(Tick::Heir, 50);
        }
        self.write_all();
        self.heir = Some(Heir { pid, since: Instant::now(), far: Far::Written });
        win::answer(answer(Far::Written, self.page_in_front()));
        self.after(Tick::Heir, 100);
    }
    /// Somebody has something open, or in the hand. The window with the settings may stay: it comes again. Whoever has clicked
    /// "Install" waits for the next copy, in front of what they have clicked on.
    fn in_use(&self) -> bool {
        !self.st.installing && self.panel().is_some_and(|p| *p != What::Update)
            || self.shown.menu.is_some()
            || self.shown.hand.is_some()
            || !matches!(self.grab, crate::input::Grab::None)
            || self.st.chat.answering()
    }
    /// The settings, if somebody has them in front of them.
    fn page_in_front(&self) -> Option<Page> {
        self.settings_page().filter(|_| self.in_window())
    }
    /// The next copy did not make it. This one goes on as before.
    fn stay(&mut self) {
        trace::late("the next copy is gone, and this one stays");
        win::answer(0);
        if !self.st.cfg.general.welcomed {
            // It goes on here, where it was.
            self.later(Tick::Tour, 220);
        }
        let far = self.heir.take().map_or(Far::Unknown, |h| h.far);
        for f in ["timer.json", crate::awake::KEPT] {
            let _ = std::fs::remove_file(crate::app::file(f));
        }
        if self.st.update.stage == Stage::Ready {
            self.new_one_failed();
        }
        if far >= Far::Written {
            tray::come_back();
            self.screens.iter_mut().for_each(crate::overlay::Overlay::forget_strip);
            self.take_over();
        }
    }
    /// The last thing it does: the bar of the next copy lies over it, all there is.
    pub fn fade_under(&mut self) {
        util::last_in_line();
        let time = self.motion.soft();
        self.screens.iter().for_each(|s| _ = s.fade_away(time));
        tray::stop();
        self.screens.iter_mut().for_each(crate::overlay::Overlay::forget_strip);
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.wait(Some(end));
            while win::next().is_some() {}
        }
        taskbar::finish(Duration::from_millis(200));
    }

    // The next one.

    /// Its bar has come to light, over the one before.
    pub fn succeed(&mut self) {
        let Some(e) = self.elder else { return };
        let since = *self.settled.get_or_insert_with(Instant::now);
        // Whoever has seen a key go down has to see it come up again.
        if keys::held() && since.elapsed() < HELD {
            return self.after(Tick::LetGo, 20);
        }
        win::ask(e.host, Step::Keys);
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_millis(150) && understood(win::ask(e.host, Step::Look)).0 == Far::Written {
            std::thread::sleep(Duration::from_millis(1));
        }
        trace::mark("the keyboard is ours");
        self.elder = None;
        self.leaving = Some(e);
        self.take_over();
        self.tour_unwraps();
        let has_tray = !self.run.trial && self.st.cfg.general.replace_taskbar;
        // The tray says when it has everything (`tray::Event::Here`).
        self.after(Tick::Follow, if has_tray { 4000 } else { 0 });
    }
    /// Everything has passed over.
    pub fn succeeded(&mut self) {
        let Some(e) = self.leaving.take() else { return };
        self.cancel(Tick::Follow);
        trace::mark("everything is ours, the copy before may go");
        win::ask(e.host, Step::Done);
        self.newer.before = Some((e.pid, Instant::now()));
        if let Some(p) = e.page {
            self.open(What::Settings(p), None, None);
        }
        // Should it not find its end by itself.
        util::urgent_thread("elder", move || {
            if !guard::ended(e.pid, Duration::from_secs(5)) {
                wins::end(e.pid);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_copy_of_ours_is_ended() {
        let own = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        assert!(is_ours(&own) && is_ours(&own.to_uppercase()));
        assert!(is_ours(r"D:\Tools\ButterSmooth.exe") && is_ours(r"C:\x\smooth.old1.exe"));
        assert!(!is_ours(r"C:\Windows\explorer.exe") && !is_ours(r"C:\smooth\notepad.exe") && !is_ours(""));
    }
    #[test]
    fn what_the_two_say_to_each_other_stays_as_it_is() {
        assert_eq!([Step::Begin, Step::Look, Step::Keys, Step::Done].map(|s| s as usize), [1, 2, 3, 4]);
        assert_eq!([Far::Waits, Far::Written, Far::Keyless].map(|f| answer(f, None)), [1, 2, 3]);
        assert_eq!(answer(Far::Written, Some(Page::General)), 258);
        for f in [Far::Waits, Far::Written, Far::Keyless] {
            for p in [None, Some(Page::General), Some(Page::About)] {
                assert_eq!(understood(answer(f, p)), (f, p));
            }
        }
        // An earlier version, and one that knows more pages than this one.
        assert_eq!(understood(0), (Far::Unknown, None));
        assert_eq!(understood(2 + 256 * 200), (Far::Written, None));
    }
}
