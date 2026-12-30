// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The welcome: which steps there are is `core::tour`, how they look is `views/welcome`, and the ground they lie on is
//! `overlay/table.rs`.
//!
//! It stays until somebody has come to its end or passes it, whatever window has the keyboard. While something else is opened from
//! the bar, or while a film or a game fills the screen, it is folded into the bar, and comes back at the same step. For the window
//! of the settings it makes room: then only the block is left on the bar, and a click on that brings it back.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::resume::Ask;
use crate::state::*;
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::store;
use smooth_core::theme;
use smooth_core::tour::{self, Download, Here, Left, Moment};
use smooth_core::writer::DISK;
use smooth_platform::{downloads, swap, trace, util, wins};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[cfg(test)]
mod live;

/// How long after a step has come the code is copied, and how much later the popper goes off. In milliseconds.
const COPIES: u64 = 760;
const FIRES: u64 = 320;
/// How long a line of the song is sung.
const SINGS: u64 = 2100;
/// How long after a theme has come the clocks of the next step are painted in its colours, and how long between two of them.
pub const PREPARES: u64 = 1100;
const EACH: u64 = 24;
/// How long after butter has begun to run over the panel the bar is tried in the new colours.
pub const REHEARSES: u64 = 60;
/// How long what was downloaded may still be in use.
const LETS_GO: Duration = Duration::from_secs(20);
/// How long after something else has closed the card is back, and how often to look where it has to wait.
const BACK: u64 = 220;
const WAITS: u64 = 700;
const COVERED: u64 = 5000;
/// How loud the three apps are that are not there.
const LEVELS: [f32; 3] = [0.72, 0.4, 0.92];
/// How long the last word stays.
const SAYS: u64 = 4500;
/// Nobody is reminded of anything while the computer still starts, nor in the middle of something. In milliseconds.
const CALM: u64 = 10 * 60_000;
const AGAIN: u64 = 60_000;

fn left() -> PathBuf {
    crate::app::file("tour.json")
}
/// What has become of the download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cleared {
    Gone,
    Failed,
    /// Another file is in its place, or none, or nobody can say. Nothing was touched.
    Another,
}
/// What there is to know about the program at `path`, if it is one of ours. It reads all of it.
fn download(path: &Path) -> Option<Download> {
    let number = swap::number(path)?;
    let b = std::fs::read(path).ok().filter(|b| smooth_core::release::ours(b))?;
    let sum = util::sha256(&b);
    (!sum.is_empty() && swap::number(path) == Some(number)).then(|| Download { path: path.into(), number, size: b.len() as u64, sum })
}
/// Whether that file still lies there, as far as can be said without reading it.
fn lies(d: &Download) -> bool {
    !d.sum.is_empty() && d.path.metadata().is_ok_and(|m| m.is_file() && m.len() == d.size) && swap::number(&d.path) == Some(d.number)
}
/// Have `throw` take the download away, once the copy that ran from it has ended, and only if it is still the very same file.
fn clear(d: &Download, time: Duration, throw: impl Fn(&Path) -> bool) -> Cleared {
    let end = Instant::now() + time;
    while lies(d) && std::fs::OpenOptions::new().write(true).open(&d.path).is_err() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(200));
    }
    if !lies(d) || download(&d.path).as_ref() != Some(d) {
        return Cleared::Another;
    }
    if throw(&d.path) {
        Cleared::Gone
    } else {
        Cleared::Failed
    }
}
impl State {
    pub fn who(&self) -> Here {
        // Whoever goes through it again has this copy already, and is not asked where it belongs.
        Here { adrift: self.adrift && !self.tour.is_some_and(|t| t.again), fresh: self.tour.is_some_and(|t| t.fresh) }
    }
}

impl App {
    /// A card of the start is there that waits for an answer.
    pub fn on_tour(&self) -> bool {
        self.st.tour.is_some() && matches!(self.panel(), Some(What::Welcome(_))) || self.is_asking()
    }
    /// Somebody is still being welcomed, or once more.
    pub fn welcoming(&self) -> bool {
        !self.st.cfg.general.welcomed || self.st.tour.is_some_and(|t| t.again)
    }
    /// Once more, out of the notes. It waits in the bar like a card that has made room, and comes as soon as what is open has closed.
    pub fn tour_again(&mut self) {
        // First, since nothing is closed that way while it is there.
        self.close(false);
        if self.st.tour.is_none() && self.st.asked.is_none() && self.st.cfg.general.welcomed {
            let source = tour::source(&self.st.cfg.music.source, self.spotify_app().as_deref());
            self.st.tour = Some(Tour { again: true, folded: true, opened: true, boot: self.st.autostart, source, levels: LEVELS, ..Default::default() });
        }
        self.tour_may_come();
    }
    fn spotify_app(&self) -> Option<String> {
        self.st.apps.iter().find(|a| a.name.eq_ignore_ascii_case("Spotify")).map(|a| a.id.clone())
    }
    /// Show the card, for the first time or again.
    pub fn tour_goes_on(&mut self) {
        if self.st.asked.is_some() {
            return self.asking_goes_on();
        }
        if !self.welcoming() {
            return self.tour_said();
        }
        let main = self.st.main;
        let busy = self.first_covers() || self.st.arranging.is_some() || self.coming.is_some() || self.shown.menu.is_some() || self.panel().is_some_and(|p| !matches!(p, What::Welcome(_)));
        if self.covered.contains(&main) || self.game {
            // It would bring the bar back over it.
            return self.later(Tick::Tour, COVERED);
        }
        if busy {
            return self.later(Tick::Tour, WAITS);
        }
        if self.st.tour.is_none() {
            self.tour_begins();
        }
        if self.screens.iter_mut().find(|s| s.m.id == main).is_some_and(|s| s.warms(&self.st)) {
            // One thing in each turn.
            return self.later(Tick::Tour, 1);
        }
        let Some(mut t) = self.st.tour.filter(|t| !t.away) else { return };
        // Nobody loses the keyboard to something that comes back by itself.
        t.quiet = std::mem::take(&mut t.folded) && !self.screens.is_own(wins::foreground());
        let here = self.st.who();
        if !t.at.applies(here) {
            t.at = t.at.next(here).unwrap_or(Moment::Ready);
        }
        self.st.tour = Some(t);
        let what = What::Welcome(t.at as u8);
        if self.panel() == Some(&what) {
            return;
        }
        self.dirty |= crate::views::topic::VIEW;
        self.open(what, Some(main), None);
        self.tour_keeps(None);
        crate::uia::announce(self, crate::views::welcome::title_of(&self.st, t.at));
        self.tour_shows(t.at);
    }
    /// Whoever ends the program in the middle goes on where they were. `file`: what is being installed.
    fn tour_keeps(&self, file: Option<PathBuf>) {
        let Some(t) = self.st.tour.filter(|t| !t.again) else { return };
        let was = Left { at: t.at as u8, download: self.st.leftover.clone(), boot: t.said.then_some(t.boot) };
        match file {
            None => DISK.keep(left(), was),
            // To read it takes a moment, and the step counts even if that does not work.
            Some(f) => DISK.put(left(), move || {
                store::save(&left(), &was)?;
                match download(&f) {
                    Some(d) => store::save(&left(), &Left { at: was.at, download: Some(d), boot: was.boot }),
                    None => Ok(()),
                }
            }),
        }
    }
    fn tour_begins(&mut self) {
        let was: Option<Left> = left().exists().then(|| store::load(&left())).flatten();
        let said = was.as_ref().and_then(|w| w.boot);
        let boot = tour::boots(said, self.st.autostart, !self.st.packaged && !self.st.adrift, crate::install::is_switched_off());
        let mut t = Tour { at: Moment::Install, boot, said: said.is_some(), levels: LEVELS, ..Default::default() };
        if let Some(was) = was {
            t.at = Moment::from(was.at);
            // It says so where it was asked.
            t.fresh = t.at == Moment::Install && !self.st.adrift;
            self.st.leftover = was.download.filter(|d| lies(d) && d.path != crate::install::installed());
            t.file = if self.st.leftover.is_some() { Leftover::There } else { Leftover::None };
        }
        t.opened = self.elder.is_none();
        self.st.tour = Some(t);
    }
    /// The copy this one was installed from has let go of everything, and its block is gone.
    pub fn tour_unwraps(&mut self) {
        let Some(t) = &mut self.st.tour else { return };
        t.opened = true;
        self.dirty |= crate::views::topic::VIEW;
        if self.on_tour() {
            self.take_keyboard(self.st.main);
        }
    }
    /// What goes on by itself on a step that has just come.
    fn tour_shows(&mut self, at: Moment) {
        self.cancel(Tick::Shows);
        let still = self.motion.reduced;
        let Some(t) = &mut self.st.tour else { return };
        match at {
            Moment::Extras if still => (t.copied, t.fired) = (true, true),
            Moment::Extras => {
                (t.copied, t.fired) = (false, false);
                self.later(Tick::Shows, COPIES);
            }
            Moment::Music if !still && t.source.is_some() => self.later(Tick::Shows, SINGS),
            Moment::Style => self.later(Tick::Shows, PREPARES),
            _ => {}
        }
    }
    /// Butter is on its way to the bar.
    pub fn pours_over(&self) -> bool {
        self.pouring.is_some()
    }
    pub fn tour_plays(&mut self) {
        let shown = matches!(self.panel(), Some(What::Welcome(_)));
        if self.st.tour.is_some_and(|t| t.at == Moment::Style) {
            if self.pours_over() {
                let (main, motion) = (self.st.main, self.motion);
                let more = self.screens.iter_mut().find(|s| s.m.id == main).is_some_and(|s| s.rehearses(&self.st, motion));
                return self.later(Tick::Shows, if more { EACH } else { PREPARES });
            }
            // The pictures of the next step, one at a time.
            let more = self.screen(self.st.main).is_some_and(|s| s.prepares(&self.st));
            return if more {
                self.later(Tick::Shows, EACH)
            };
        }
        let Some(t) = &mut self.st.tour else { return };
        match t.at {
            Moment::Extras if !t.copied => {
                t.copied = true;
                self.later(Tick::Shows, FIRES);
            }
            Moment::Extras => t.fired = true,
            Moment::Music if t.source.is_some() => {
                t.line = if shown { t.line.wrapping_add(1) } else { t.line };
                self.later(Tick::Shows, SINGS);
            }
            _ => return,
        }
        self.dirty |= crate::views::topic::VIEW;
    }
    /// Into the bar with it, until what is in its place now has gone.
    pub fn tour_folds(&mut self) {
        let Some(t) = self.st.tour.as_mut().filter(|t| t.stands()) else { return };
        trace::late("the welcome is folded");
        t.folded = true;
        self.tour_leaves();
    }
    fn tour_leaves(&mut self) {
        if matches!(self.panel(), Some(What::Welcome(_))) {
            self.shown.panel = None;
            self.focus = None;
        }
        self.cancel(Tick::Shows);
        self.dirty |= crate::views::topic::VIEW;
    }
    /// All of it goes but the block.
    pub fn tour_aside(&mut self) {
        let Some(t) = self.st.tour.as_mut().filter(|t| !t.away) else { return };
        trace::late("the welcome makes room");
        t.away = true;
        self.tour_leaves();
    }
    /// And back.
    pub fn tour_returns(&mut self) {
        let Some(t) = self.st.tour.as_mut().filter(|t| !t.stands()) else { return };
        t.away = false;
        if t.folded {
            self.close(false);
        }
        self.tour_goes_on();
    }

    pub fn tour(&mut self, go: Go, from: At) {
        let Some(t) = self.st.tour else { return };
        let n = self.st.who();
        let to = match go {
            Go::Next => match t.at.next(n) {
                Some(m) => Some(m),
                None => return self.tour_over(true),
            },
            Go::Back => t.at.back(n),
            Go::To(m) => Some(m).filter(|m| m.applies(n)),
            Go::Skip => return self.tour_over(false),
            Go::Put(i, on) => {
                let had = self.st.cfg.bar.row.has(i);
                self.set(|c| {
                    tour::put(&mut c.bar, i, on);
                    c.mail.offered |= i == Island::Mail;
                    c.bar.trumpet_offered |= i == Island::Trumpet;
                });
                if on && !had && from.slot == crate::overlay::Slot::Table {
                    self.falls.push((i, from.from));
                }
                self.st.tour = Some(Tour { size: on.then_some(i), ..t });
                None
            }
            Go::Size(size) => {
                self.st.tour = Some(Tour { size, ..t });
                None
            }
            Go::More => {
                self.st.tour = Some(Tour { more: true, ..t });
                None
            }
            Go::Source(n) => {
                let to = [smooth_core::sites::TUBE.to_string(), self.spotify_app().unwrap_or_default(), String::new()][n.min(2) as usize].clone();
                self.set(|c| c.music.source = to);
                self.st.tour = Some(Tour { source: Some(n), line: 0, ..t });
                self.tour_shows(Moment::Music);
                None
            }
            Go::Connect => {
                let act = if t.source == Some(1) { Act::Connecting(Connecting::Start) } else { Act::Tubing(Tubing::Start) };
                self.act(act, from);
                return;
            }
            Go::Code => {
                self.st.tour = Some(Tour { copied: !t.copied, ..t });
                None
            }
            Go::Fire => {
                self.st.tour = Some(Tour { fired: !t.fired, ..t });
                None
            }
            // Their mails are here already, and nobody means a second mailbox by that.
            Go::Mailbox if t.again && !self.st.cfg.mail.accounts.is_empty() => {
                return self.open(What::Mail, Some(self.st.main), None);
            }
            Go::Mailbox => {
                self.tour(Go::Put(Island::Mail, true), from);
                self.open(What::Mail, Some(self.st.main), None);
                if self.st.guide.is_none() {
                    self.post(crate::post::Post::Begin);
                }
                return;
            }
            Go::Site => return self.act(Act::Url(smooth_core::trumpet::HOME.into()), from),
            Go::Others(to) => {
                let plugs = self.st.plugs.clone();
                self.set(|c| tour::choose(&mut c.bar, &plugs, to));
                None
            }
            // This one is no plan for later but how it is, so it counts at once like all the others.
            Go::Boot if t.again => return self.act(Act::Autostart(!self.st.autostart), from),
            Go::Boot => {
                self.st.tour = Some(Tour { boot: !t.boot, said: true, ..t });
                self.tour_keeps(None);
                None
            }
            Go::Install => {
                let file = std::env::current_exe().ok().filter(|_| self.st.adrift);
                self.tour_keeps(file);
                self.act(Act::Install, from);
                None
            }
            Go::Bin => {
                self.tour_clears();
                None
            }
        };
        self.dirty |= crate::views::topic::VIEW;
        if let Some(m) = to.filter(|m| *m != t.at) {
            if let Some(t) = &mut self.st.tour {
                (t.at, t.size) = (m, None);
            }
            self.tour_goes_on();
        }
    }
    /// What was downloaded goes to the recycle bin, once the copy that ran from it has ended.
    fn tour_clears(&mut self) {
        let (Some(file), Some(t)) = (self.st.leftover.take(), &mut self.st.tour) else { return };
        t.file = Leftover::Going;
        let link = self.link.clone();
        util::thread("clear away", move || {
            let what = clear(&file, LETS_GO, |f| downloads::throw_away(&f.to_string_lossy()));
            link.send(crate::jobs::Msg::Cleared(file, what));
        });
    }
    pub fn tour_cleared(&mut self, file: Download, what: Cleared) {
        let failed = what == Cleared::Failed;
        if failed {
            self.say(tr("That did not work"), &file.path.to_string_lossy());
        }
        if let Some(t) = &mut self.st.tour {
            t.file = if failed { Leftover::There } else { Leftover::None };
            self.st.leftover = failed.then_some(file);
            self.tour_keeps(None);
            self.dirty |= crate::views::topic::VIEW;
        }
    }
    /// It was switched on or off in the settings meanwhile, and that counts here as well.
    pub fn tour_hears(&mut self, boot: bool) {
        if let Some(t) = &mut self.st.tour {
            (t.boot, t.said) = (boot, true);
            self.tour_keeps(None);
        }
    }
    /// `done`: to the end. Either way it is not shown again, and everything stays as it was left.
    fn tour_over(&mut self, done: bool) {
        let Some(t) = self.st.tour.take() else { return };
        if done {
            self.screens.iter_mut().for_each(crate::overlay::Overlay::cheers);
        }
        [Tick::Tour, Tick::Shows].into_iter().for_each(|t| self.cancel(t));
        crate::views::welcome::clock::forget();
        if !t.again {
            DISK.put(left(), || {
                let _ = std::fs::remove_file(left());
                Ok(())
            });
            let later = if self.st.adrift { util::now() + tour::REMINDS } else { 0 };
            self.set(|c| (c.general.welcomed, c.general.install_asks) = (true, later));
            self.think_of_installing();
            // This was the new one, so the notes need not ask.
            self.rewelcomed();
        }
        self.tips_after_welcome();
        // It may have to look into a whole program, so it is asked last.
        let may = || t.said || self.st.packaged || crate::install::undecided(windows::Win32::System::Registry::HKEY_CURRENT_USER);
        if done && !t.again && t.boot != self.st.autostart && !crate::install::borrowed() && may() {
            self.act(Act::Autostart(t.boot), self.keyboard());
        }
        self.close(true);
        if !done {
            let main = self.st.main;
            let from = self.screen(main).and_then(|s| s.island(smooth_core::config::Island::Status)).unwrap_or_default();
            self.shown.tip = Some(crate::overlay::Panel { what: What::Tip(last_word().into()), monitor: main, from });
            self.later(Tick::Tour, SAYS);
        }
    }
    /// Whoever only tries it hears of it one single time.
    pub fn think_of_installing(&mut self) {
        let at = self.st.cfg.general.install_asks;
        if at > 0 && !self.st.packaged {
            let wait = (at - util::now()).clamp(0, 6 * 3600) as u64 * 1000;
            self.after(Tick::Install, wait.max(CALM));
        }
    }
    pub fn consider_installing(&mut self) {
        if self.st.cfg.general.install_asks > util::now() {
            return self.think_of_installing();
        }
        self.ask_to_install(util::idle_seconds() > 60);
    }
    fn ask_to_install(&mut self, away: bool) {
        if self.st.cfg.general.install_asks == 0 {
            return;
        }
        if self.st.adrift {
            let busy = away || self.game || !self.covered.is_empty() || self.shown.panel.is_some() || self.shown.menu.is_some() || self.st.guests.first().is_some() || self.st.arranging.is_some();
            if busy || !self.st.cfg.general.welcomed {
                return self.after(Tick::Install, AGAIN);
            }
        }
        // Once is once, also if the computer is shut down now.
        self.set(|c| c.general.install_asks = 0);
        if self.st.adrift {
            self.ask_about_us(Ask::Install);
        }
    }
    /// It did not work, and this copy goes on.
    pub fn not_installed(&mut self) {
        self.tour_keeps(None);
    }

    /// The last word has been read.
    fn tour_said(&mut self) {
        if self.shown.tip.as_ref().is_some_and(|p| p.what == What::Tip(last_word().into())) {
            self.shown.tip = None;
            self.dirty |= crate::views::topic::VIEW;
        }
    }

    /// The keys that mean something on the card. Says whether this was one.
    pub fn tour_key(&mut self, k: VIRTUAL_KEY, chosen: bool) -> bool {
        let Some(t) = self.st.tour.filter(|_| self.on_tour()) else { return false };
        let at = self.keyboard();
        let step = |now: usize, n: usize, right: bool| if right { (now + 1).min(n - 1) } else { now.saturating_sub(1) };
        match k {
            VK_ESCAPE => self.tour(Go::Skip, at),
            VK_BACK => self.tour(Go::Back, at),
            VK_RETURN if !chosen => self.tour(if t.at == Moment::Install && self.st.adrift { Go::Install } else { Go::Next }, at),
            // The arrows choose as long as nothing is chosen with Tab.
            VK_LEFT | VK_RIGHT if !chosen && t.at == Moment::Style => {
                self.wear(step(crate::gallery::now(&self.st.cfg.look), theme::ALL.len(), k == VK_RIGHT), None);
            }
            VK_LEFT | VK_RIGHT if !chosen && t.at == Moment::Clock => {
                let all = crate::clock::offered();
                let now = all.iter().position(|f| *f == self.st.cfg.home.face).unwrap_or(0);
                let face = all[step(now, all.len(), k == VK_RIGHT)];
                self.set(|c| c.home.face = face);
                self.dirty |= crate::views::topic::VIEW;
            }
            VK_LEFT | VK_RIGHT if !chosen => self.tour(
                if k == VK_RIGHT && t.at != Moment::Ready {
                    Go::Next
                } else if k == VK_LEFT {
                    Go::Back
                } else {
                    return true;
                },
                at,
            ),
            _ => return false,
        }
        true
    }
    /// Something is closed, or the screens are other ones now: the card has its place again.
    pub fn tour_may_come(&mut self) {
        if self.st.tour.is_some() || self.st.asked.is_some() {
            self.later(Tick::Tour, BACK);
        }
    }
}
fn last_word() -> &'static str {
    tr("You can change all of this in the settings")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing goes to a recycle bin here: what would is written down.
    #[test]
    fn only_the_very_file_that_was_downloaded_goes() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-download-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (path, other) = (dir.join("ButterSmooth.exe"), dir.join("other.exe"));
        let ours = |more: &str| format!("MZ {} {more}", smooth_core::release::REPO);
        std::fs::write(&path, "MZ of somebody else").unwrap();
        assert_eq!(download(&path), None, "not a program of ours");
        std::fs::write(&path, ours("a")).unwrap();
        let d = download(&path).unwrap();
        // It is still known after it was written down.
        let d: Download = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        let thrown = std::cell::Cell::new(0);
        let bin = |to: bool| {
            let what = clear(&d, Duration::from_millis(300), |f| {
                assert_eq!(f, path);
                thrown.set(thrown.get() + 1);
                to
            });
            (what, thrown.replace(0))
        };
        assert!(lies(&d));
        assert_eq!((bin(false), bin(true)), ((Cleared::Failed, 1), (Cleared::Gone, 1)));
        // The same file with other bytes in it, as many as before.
        std::fs::write(&path, ours("b")).unwrap();
        assert_eq!(bin(true), (Cleared::Another, 0));
        // Another file under its name, even with the same bytes.
        std::fs::write(&other, ours("a")).unwrap();
        std::fs::rename(&other, &path).unwrap();
        assert!(!lies(&d));
        assert_eq!(bin(true), (Cleared::Another, 0));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(bin(true), (Cleared::Another, 0));
        std::fs::create_dir(&path).unwrap();
        assert_eq!(bin(true), (Cleared::Another, 0));
        // What an earlier version has written down knows only the path. The step stays, and nothing is offered.
        let old: Left = serde_json::from_str(r#"{ "at": 3, "file": "C:\\Downloads\\ButterSmooth.exe" }"#).unwrap();
        assert_eq!((old.at, old.download), (3, None));
        assert!(!lies(&Download { sum: String::new(), ..d.clone() }));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
