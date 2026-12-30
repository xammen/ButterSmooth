// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The package from the Microsoft Store asks before it takes the place of the taskbar, and it is not alone: the version that is a file like
//! any other may be there as well. What is asked when is `core::asking`, how it looks `views/ask.rs`, and why `tools/store/README.md`.
//!
//! Until somebody has answered nothing of Windows is touched. All of the bar is there already, unseen, so that a yes leads straight into the
//! very first opening. Outside of a package nothing in here is ever called.
//!
//! There are never two bars that both hide the taskbar. Each version holds a lock and has a window by which others find it. The package holds
//! those of the other version too: whoever starts that one then gets this one, whatever version it is.
use crate::app::{App, Run, Tick};
use crate::jobs::Msg;
use crate::overlay::Show;
use crate::state::*;
use crate::{guard, win};
use smooth_core::asking::{fit, settle, First, Place, Question, Said, Stay};
use smooth_core::config::Config;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::store;
use smooth_platform::{before, contract, package, trace, util};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How it starts itself again to do what was answered. The number of the copy that asked follows.
pub const GO_ON: &str = "--go-on";
static GOES_ON: AtomicBool = AtomicBool::new(false);

/// The card comes when the start is over, looks again after so long where it has to wait, and is gone before the program ends.
const SOON: u64 = 350;
const WAITS: u64 = 700;
const COVERED: u64 = 5000;
/// Between the card and the taskbar of Windows, and how tall that is.
pub const OVER: f32 = 48.0 + 14.0;

fn file() -> PathBuf {
    util::data_dir().join("store.json")
}
fn said() -> Said {
    store::load(&file())
}
fn note(s: &Said) -> io::Result<()> {
    std::fs::create_dir_all(util::data_dir())?;
    store::save(&file(), s)
}

/// Whether the other version is there. One that has only just begun has no window yet, and one that ends none any more: neither takes long.
fn other_runs() -> bool {
    let since = Instant::now();
    while guard::neighbour_runs() {
        if win::neighbour().is_some() || since.elapsed() > Duration::from_secs(5) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    win::neighbour().is_some()
}
/// Ask it to leave, as somebody would who quits it: it gives the taskbar back and writes down what it knows.
fn end_other() -> bool {
    trace::mark("the other version is asked to leave");
    let Some(pid) = win::quit_neighbour() else { return false };
    guard::ended(pid, Duration::from_secs(12))
}
/// Everything that has to be clear before this copy begins. `None`: nothing is left to ask. Only when no other copy of the package runs.
pub fn begin() -> io::Result<Option<Question>> {
    loop {
        let mut s = said();
        match s.first(other_runs()) {
            First::Go => return Ok(None),
            First::Ask(q) => return Ok(Some(q)),
            // It does not want to. Better to ask again than two bars at once.
            First::End if !end_other() => return Ok(Some(Question::Which)),
            First::End => {}
            First::Bring => {
                if let Some(m) = before::from_neighbour() {
                    let old = m.is_old();
                    m.prepare()?;
                    m.finish(old && !util::guest())?;
                    trace::mark("all of the other version is here");
                }
                if let Some(p) = s.place.take() {
                    let f = crate::app::file("config.toml");
                    let mut c = Config::load(&f);
                    settle(&mut c, p, s.stay);
                    c.save(&f)?;
                }
                s.brings = false;
                note(&s)?;
                comes_along();
            }
        }
    }
}
/// What the other version has outside of its folder: it started with Windows, and Claude Code told it about the limits. Both take their time,
/// and nothing waits for them.
fn comes_along() {
    if util::guest() {
        return;
    }
    let starts = crate::install::with_windows();
    util::thread("comes along", move || {
        if starts {
            let _ = package::set_starts(true);
        }
        crate::install::claude_comes();
    });
}
/// The settings as they count in a package.
pub fn fitted(mut c: Config) -> Config {
    if package::inside() {
        fit(&mut c);
    }
    c
}
/// The answer needs a new start: with other settings, or after the other version has ended.
pub fn goes_on() -> bool {
    GOES_ON.load(Relaxed)
}
pub fn go_on() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args([GO_ON, &std::process::id().to_string(), &contract::speaks()]).spawn();
    }
}
/// How a copy starts that has to ask. Beside the other version it is one that is only tried out: that one has the taskbar and the keys.
pub fn how(q: Question, run: Run) -> Run {
    Run { asks: Some(q), show: Show::Full, trial: run.trial || q == Question::Which, first: run.first || q == Question::May, ..run }
}
/// What there is to ask, for the card.
pub fn asked(q: Question) -> Asked {
    let offers = before::from_neighbour().is_some() && (q == Question::May || !said().agreed);
    Asked { question: q, offers, brings: offers, stay: Stay::default() }
}

impl App {
    /// Whether it starts with Windows can change there at any time, so it is looked at when somebody looks at it. Nothing outside of a package.
    pub fn look_at_starts(&self) {
        if self.st.packaged && !self.run.hands_off {
            let link = self.link.clone();
            util::thread("starts", move || link.send(Msg::Starts(Ok(package::starts()))));
        }
    }
    pub fn start_with_windows(&mut self, on: bool) {
        self.st.autostart = on;
        self.dirty |= crate::views::topic::VIEW;
        let link = self.link.clone();
        util::thread("starts", move || link.send(Msg::Starts(package::set_starts(on).map_err(|e| e.message()))));
    }
    pub fn starts_now(&mut self, r: Result<package::Starts, String>) {
        match r {
            Ok(s) => (self.st.starts, self.st.autostart) = (Some(s), s.on()),
            Err(e) => {
                self.st.autostart = self.st.starts.is_some_and(|s| s.on());
                self.say(tr("That did not work"), &e);
            }
        }
        self.dirty |= crate::views::topic::VIEW;
    }
    /// The bar is there, unseen, and so is the taskbar of Windows.
    pub fn asks_first(&mut self) {
        trace::late("nothing goes on before somebody has answered");
        self.after(Tick::Tour, SOON);
    }
    pub fn is_asking(&self) -> bool {
        self.st.asked.is_some() && self.panel() == Some(&What::Asked)
    }
    pub fn asking_goes_on(&mut self) {
        if self.is_asking() {
            return;
        }
        let main = self.st.main;
        if self.covered.contains(&main) || self.game {
            return self.later(Tick::Tour, COVERED);
        }
        let Some((w, h)) = self.screen(main).map(|s| (s.ctx.w, s.ctx.h)) else { return self.later(Tick::Tour, WAITS) };
        self.open(What::Asked, Some(main), Some(rect((w / 2.0 - 80.0).round(), h - OVER, 160.0, 4.0)));
        crate::uia::announce(self, crate::views::ask::title(&self.st));
    }
    pub fn answers(&mut self, a: Answer) {
        let Some(asked) = self.st.asked else { return };
        let mut s = said();
        match a {
            Answer::Bring => {
                self.st.asked = Some(Asked { brings: !asked.brings, ..asked });
                self.dirty |= crate::views::topic::VIEW;
                return;
            }
            Answer::Keys(stay) => {
                self.st.asked = Some(Asked { stay, ..asked });
                self.dirty |= crate::views::topic::VIEW;
                return;
            }
            Answer::Leave => return self.asked_and_gone(false),
            Answer::This => s.prefer(before::from_neighbour().is_some()),
            Answer::There(p) => s.allow(p, asked.stay, asked.offers && asked.brings),
        }
        if let Err(e) = note(&s) {
            // Without it the same would be asked for ever. Nothing has changed yet.
            return crate::install::failed(&crate::install::wrong(e), false);
        }
        match a {
            Answer::There(p) if !s.brings => self.allowed(p, asked.stay),
            _ => self.asked_and_gone(true),
        }
    }
    /// The card goes, and then the program. `again`: and comes back to do what was said.
    fn asked_and_gone(&mut self, again: bool) {
        GOES_ON.store(again, Relaxed);
        self.st.asked = None;
        self.shown.panel = None;
        self.dirty |= crate::views::topic::VIEW;
        self.return_keyboard();
        self.later(Tick::Answered, self.motion.popover().as_millis() as u64 + 120);
    }
    /// Now it may. From here on everything goes as it does without having asked.
    fn allowed(&mut self, p: Place, stay: Stay) {
        self.set(|c| settle(c, p, stay));
        self.st.asked = None;
        self.close(false);
        self.dirty |= crate::views::topic::ALL;
        let places = self.wants_room();
        if self.is_first() {
            return self.first_waits(places);
        }
        self.comes_in_full();
        self.begin_to_come(places, None);
        if !self.st.cfg.general.welcomed {
            self.later(Tick::Tour, 1500);
        }
    }
    /// The keys on the card. To leave it is no answer, and changes nothing.
    pub fn asking_key(&mut self, k: VIRTUAL_KEY, chosen: bool) -> bool {
        if !self.is_asking() {
            return false;
        }
        match k {
            VK_ESCAPE => self.answers(Answer::Leave),
            // A yes takes more than a key that was meant for something else.
            VK_RETURN | VK_SPACE => return !chosen,
            _ => return false,
        }
        true
    }
}
/// Where the card stands: over the taskbar as it is, in the middle.
pub fn place(ctx: crate::ui::Ctx, s: (f32, f32)) -> smooth_core::Rect {
    rect(((ctx.w - s.0) / 2.0).round(), (ctx.h - OVER - s.1).max(8.0).round(), s.0, s.1)
}

#[cfg(test)]
mod live;
#[cfg(test)]
mod pair;
