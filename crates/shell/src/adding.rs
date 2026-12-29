// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Adding our extension to the browser by hand, with a guide beside the browser: type the address of the page with the
//! extensions, turn on the developer mode there, drop our block. How it looks is in `views/tube.rs` and `peek.rs`.
//!
//! The guide knows three things for sure: the title of a window says that the page is open, or that the browser only listed our
//! files, and the extension speaks up when it is there. Everything else it leaves to whoever looks at the screen, and
//! never says that something is done when it cannot know.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::take::{self, Load};
use crate::views::{topic, tube as page};
use crate::{clips::Taking, music, win};
use smooth_compose::painter::Bitmap;
use smooth_core::browsers::{self, Browser};
use smooth_core::i18n::tr;
use smooth_core::music::{Link, Tab, Word};
use smooth_core::peek::{self, Scene};
use smooth_core::{sites, tube};
use smooth_platform::{util, wins};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};

/// The page of the extension in the store of Chrome. There is none, so everybody takes the way by hand.
const STORE: Option<&str> = None;
/// What is dragged is the folder with the extension, and nothing of the stash.
pub const BLOCK: u64 = u64::MAX;
/// How large the block on the pointer is.
const SIDE: f32 = 52.0;

/// So long nothing happens before the guide offers help, in milliseconds.
const PATIENCE: u64 = 25_000;
/// The extension speaks up well within a second once the browser has it, and so does the page.
const SOON: u64 = 4000;
/// So long the good news can be read before the search takes its place.
const MET: u64 = 2300;
const COPIED: u64 = 1400;
/// Whoever does not want it reads where it is, and the row is gone.
const REFUSED: u64 = 2400;
/// The extension hears that it is to go before the line is cut.
const GOING: u64 = 700;

/// What happens in the guide after a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// The next moment of the small picture.
    Beat,
    Help,
    /// The block was dropped, and no extension has come of it.
    Missed,
    /// The extension is there, and the page says nothing.
    Deaf,
    Search,
    Copied,
    Refused,
    Undo,
}

impl State {
    /// The browser that plays YouTube Music, if it takes our extension.
    pub fn web_browser(&self) -> Option<(Browser, String)> {
        let t = self.track.as_ref()?;
        let own = || self.wins.iter().filter(|w| sites::is_browser(&music::page(w)) && sites::may_be(&t.app, &music::page(w)));
        let w = own().find(|w| sites::shown(&music::page(w)) == Some(sites::TUBE)).or_else(|| own().next())?;
        Some((Browser::of(&w.exe)?, w.exe.clone()))
    }
}
/// What Windows opens links with.
fn usual_browser() -> Option<String> {
    let id = util::reg_text(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", "ProgId")?;
    let line = util::reg_text(HKEY_CLASSES_ROOT, &format!(r"{id}\shell\open\command"), "")?;
    let line = line.trim();
    Some(line.strip_prefix('"').and_then(|l| l.split('"').next()).unwrap_or_else(|| line.split(' ').next().unwrap_or_default()).to_string())
}

impl App {
    /// The guide can be seen.
    pub fn guide_open(&self) -> bool {
        self.st.web_guide.is_some() && self.panel() == Some(&What::Player)
    }
    pub fn tubing(&mut self, t: Tubing) {
        match t {
            Tubing::Start => self.guide_begin(),
            Tubing::Next => self.guide_step(Step::Drop),
            Tubing::Leave => self.guide_leave(),
            Tubing::Help => {
                if let Some(g) = &mut self.st.web_guide {
                    g.help = if g.help.is_some() { None } else { Some(Stuck::Asked) };
                    crate::uia::announce(self, &page::helps(&self.st));
                }
            }
            Tubing::Copy(what) => return self.guide_copy(what),
            Tubing::Music => {
                if let Some(exe) = self.st.web_guide.as_ref().map(|g| g.exe.clone()) {
                    self.guide_open_page(exe, sites::HOME.into());
                }
            }
            Tubing::Refresh => {
                self.tube_all(&tube::refresh());
                if let Some(g) = &mut self.st.web_guide {
                    g.step = Step::Met(Met::Wait);
                }
                self.later(Tick::Adding(Due::Deaf), 3 * SOON);
            }
            Tubing::Refuse => {
                self.set(|c| c.music.tube_offer = false);
                self.st.web_no = true;
                self.later(Tick::Adding(Due::Refused), REFUSED);
                crate::uia::announce(self, tr("All right. You will find it in the settings."));
            }
            Tubing::Remove => {
                // One that cannot go by itself is left for them, and they are told.
                self.st.web_left = !self.tube_obeys();
                self.tube_all(&tube::remove());
                self.later(Tick::Adding(Due::Undo), if self.st.web_left { 0 } else { GOING });
            }
        }
        self.dirty |= topic::VIEW;
    }
    fn guide_begin(&mut self) {
        let open = || self.st.wins.iter().find_map(|w| Some((Browser::of(&w.exe)?, w.exe.clone())));
        let usual = || usual_browser().and_then(|exe| Some((Browser::of(&exe)?, exe)));
        let Some((browser, exe)) = self.st.web_browser().or_else(|| if self.run.hands_off { None } else { usual() }).or_else(open) else {
            return self.say(tr("This needs another browser"), tr("The extension works in Chrome, in Edge and in others of their family."));
        };
        self.st.web_left = false;
        self.st.web_wait = true;
        self.st.web_guide = Some(WebGuide { browser, exe: exe.clone(), ..Default::default() });
        self.tube_switched();
        if self.st.web.link == Link::On {
            return self.guide_met(Met::Yes);
        }
        if let Some(link) = STORE {
            self.guide_open_page(exe, link.into());
            return self.guide_step(Step::Store);
        }
        // The page may be there already, and a new tab would only hide it.
        if self.guide_sees(browsers::lists_extensions) {
            return self.guide_step(Step::Drop);
        }
        self.copy(browser.address());
        // No program may open that page. What comes of it is an empty tab, with the caret where the address goes.
        self.guide_open_page(exe, browser.address().into());
        self.guide_step(Step::Paste);
    }
    fn guide_open_page(&self, exe: String, page: String) {
        if !self.run.hands_off {
            util::thread("browser", move || _ = util::run(&exe, &page, false));
        }
    }
    /// Does a window of that browser have such a title?
    fn guide_sees(&self, is: impl Fn(&str) -> bool) -> bool {
        let Some(g) = &self.st.web_guide else { return false };
        self.st.wins.iter().any(|w| w.exe.eq_ignore_ascii_case(&g.exe) && is(&w.title))
    }
    pub fn guide_step(&mut self, step: Step) {
        let Some(g) = &mut self.st.web_guide else { return };
        (g.step, g.help, g.copied, g.beat) = (step, None, None, 0);
        for d in [Due::Help, Due::Missed, Due::Deaf, Due::Copied] {
            self.cancel(Tick::Adding(d));
        }
        if matches!(step, Step::Store | Step::Paste | Step::Drop) {
            self.after(Tick::Adding(Due::Help), PATIENCE);
        }
        self.guide_show();
        self.guide_plays();
        self.dirty |= topic::VIEW;
        crate::uia::announce(self, &page::speech(&self.st));
    }
    /// Beside the browser, and without the keyboard: that belongs to the browser now. Another panel that is open stays.
    fn guide_show(&mut self) {
        if self.shown.panel.is_some() || self.game {
            return;
        }
        let m = self.here();
        if self.covered.contains(&m) {
            return;
        }
        let from = self.origin(&What::Player, m).unwrap_or_default();
        self.open_soft(What::Player, m, from);
        self.soft = false;
        self.open_songs();
        self.set_field(None);
        self.guide_plays();
    }
    /// Something fills the screen, or does not any more.
    pub fn guide_aside(&mut self) {
        let Some(m) = self.shown.panel.as_ref().map(|p| p.monitor) else {
            if self.st.web_guide.as_ref().is_some_and(|g| g.aside) && !self.game && !self.covered.contains(&self.here()) {
                self.st.web_guide.as_mut().unwrap().aside = false;
                self.guide_show();
            }
            return;
        };
        if self.guide_open() && self.covered.contains(&m) && !self.active {
            self.st.web_guide.as_mut().unwrap().aside = true;
            self.close(false);
        }
    }
    /// The small picture goes on to its next moment, as long as somebody can see it.
    pub fn guide_plays(&mut self) {
        let t = Tick::Adding(Due::Beat);
        self.cancel(t);
        let Some(g) = self.st.web_guide.as_ref().filter(|_| self.guide_open()) else { return };
        let Some(scene) = g.step.scene() else { return };
        if self.motion.flight().is_zero() {
            return;
        }
        let (n, rests) = peek::at(scene, g.beat);
        if !rests {
            let ms = peek::beats(scene, g.browser == Browser::Edge)[n].ms;
            self.after(t, ms);
        }
    }
    /// It is pointed at, and plays once more if it had come to rest.
    pub fn guide_again(&mut self) {
        let Some(g) = &mut self.st.web_guide else { return };
        if g.step.scene().is_some_and(|s| peek::at(s, g.beat).1) {
            g.beat = 0;
            self.dirty |= topic::VIEW;
            self.guide_plays();
        }
    }
    pub fn guide_due(&mut self, d: Due) {
        match d {
            Due::Beat => {
                if let Some(g) = &mut self.st.web_guide {
                    g.beat += 1;
                }
                self.guide_plays();
            }
            Due::Help | Due::Missed => {
                let Some(g) = self.st.web_guide.as_mut().filter(|g| g.help.is_none() && !matches!(g.step, Step::Met(_))) else { return };
                g.help = Some(if d == Due::Missed { Stuck::Missed } else { Stuck::Slow });
                self.guide_show();
                crate::uia::announce(self, &page::helps(&self.st));
            }
            Due::Deaf => {
                if self.st.web.link != Link::On {
                    self.guide_met(Met::Deaf);
                }
            }
            Due::Search => self.guide_done(),
            Due::Copied => {
                if let Some(g) = &mut self.st.web_guide {
                    g.copied = g.copied.filter(|c| *c == Copied::Folder);
                }
            }
            Due::Refused => self.st.web_no = false,
            Due::Undo => {
                self.st.web_wait = false;
                self.set(|c| c.music.tube = false);
                if !self.run.hands_off {
                    util::thread("tube-undo", crate::tube::undo);
                }
            }
        }
        self.dirty |= topic::VIEW;
    }
    /// The windows have changed: is the page there, or a list of our files where the extension should be?
    pub fn guide_look(&mut self) {
        let Some(g) = &self.st.web_guide else { return };
        match g.step {
            Step::Paste if self.guide_sees(browsers::lists_extensions) => self.guide_step(Step::Drop),
            Step::Drop if g.help != Some(Stuck::Off) => {
                let folder = smooth_platform::tube::extension().to_string_lossy().into_owned();
                if self.guide_sees(|t| browsers::lists_folder(t, &folder)) {
                    self.cancel(Tick::Adding(Due::Missed));
                    self.st.web_guide.as_mut().unwrap().help = Some(Stuck::Off);
                    self.dirty |= topic::VIEW;
                    self.guide_show();
                    crate::uia::announce(self, &page::helps(&self.st));
                }
            }
            _ => {}
        }
    }
    fn guide_copy(&mut self, what: Copied) {
        let Some(g) = &self.st.web_guide else { return };
        let text = match what {
            Copied::Address => g.browser.address().to_string(),
            Copied::Folder => smooth_platform::tube::extension().to_string_lossy().into_owned(),
        };
        if self.copy(&text) {
            let g = self.st.web_guide.as_mut().unwrap();
            g.copied = Some(what);
            // From here on the browser may have it at any moment.
            g.tried |= what == Copied::Folder;
            self.later(Tick::Adding(Due::Copied), COPIED);
            crate::uia::announce(self, tr("Copied"));
        }
        self.dirty |= topic::VIEW;
    }

    // The block.

    /// It hangs on the pointer. The guide stays: it says what to do.
    pub fn take_block(&mut self, scale: f32) {
        let px = (SIDE * scale).ceil() as u32;
        let Ok(bgra) = self.gfx.offscreen(px, px, scale, |p| crate::logo::icon(p, p.area())) else { return };
        win::capture(None);
        if let Some(g) = &mut self.st.web_guide {
            g.held = true;
        }
        self.dirty |= topic::VIEW;
        let at = self.pointer();
        self.taking = Some(Taking::new(BLOCK, Bitmap::new(px, px, bgra), (SIDE, SIDE), at));
        self.aside();
        self.hang();
        let folder = smooth_platform::tube::extension().to_string_lossy().into_owned();
        if self.run.hands_off || !take::start(&self.link, Load::Files(vec![folder])) {
            self.taken(false);
        }
    }
    /// It was let go of. That somebody took it does not say that it was the right page.
    pub fn block_dropped(&mut self, yes: bool) {
        let Some(g) = &mut self.st.web_guide else { return };
        g.held = false;
        if yes && g.step == Step::Drop {
            g.tried = true;
            // If they need another try, the guide is about that one.
            g.help = g.help.filter(|h| *h == Stuck::Asked);
            self.later(Tick::Adding(Due::Missed), SOON);
        }
        self.dirty |= topic::VIEW;
    }

    // What the extension says.

    /// It speaks for the first time, and knows in how many tabs YouTube Music is open.
    pub fn guide_hello(&mut self, tabs: Option<u64>) {
        if !self.st.cfg.music.tube {
            self.set(|c| c.music.tube = true);
        }
        if self.st.web_guide.as_ref().is_none_or(|g| matches!(g.step, Step::Met(_))) {
            return;
        }
        if self.st.web.link == Link::On {
            return self.guide_met(Met::Yes);
        }
        for d in [Due::Help, Due::Missed] {
            self.cancel(Tick::Adding(d));
        }
        match tabs {
            Some(0) => self.guide_met(Met::Shut),
            _ => self.after(Tick::Adding(Due::Deaf), SOON),
        }
    }
    pub fn guide_met(&mut self, met: Met) {
        if self.st.web_guide.as_ref().is_none_or(|g| g.step == Step::Met(Met::Yes)) {
            return;
        }
        self.guide_step(Step::Met(met));
        if met == Met::Yes {
            self.after(Tick::Adding(Due::Search), MET);
        }
    }
    /// The search takes the place of the guide, with the caret in it if nobody is typing anywhere else.
    fn guide_done(&mut self) {
        let seen = self.guide_open();
        let Some(g) = self.st.web_guide.take() else { return };
        if !seen {
            return;
        }
        self.open_songs();
        if !self.st.at_web {
            return self.close(true);
        }
        let front = wins::foreground();
        let ours = self.screens.iter().any(|s| s.input == front);
        if ours || self.st.wins.iter().any(|w| w.hwnd == front && w.exe.eq_ignore_ascii_case(&g.exe)) {
            if let Some(m) = self.shown.panel.as_ref().map(|p| p.monitor) {
                self.take_keyboard(m);
            }
        }
        self.song(Act::SongTab(Tab::Search));
        self.dirty |= topic::VIEW | topic::SONGS;
    }
    fn guide_leave(&mut self) {
        let Some(g) = self.st.web_guide.take() else { return };
        for d in [Due::Beat, Due::Help, Due::Missed, Due::Deaf, Due::Search, Due::Copied] {
            self.cancel(Tick::Adding(d));
        }
        // Nothing has got to the browser, so nothing of it stays here either.
        if !self.st.cfg.music.tube && !g.tried {
            self.st.web_wait = false;
            self.tube_switched();
            if !self.run.hands_off {
                util::thread("tube-undo", crate::tube::undo);
            }
        }
        if self.panel() == Some(&What::Player) {
            self.close(true);
        }
    }
    /// The files are on the disk, or could not be put there.
    pub fn tube_filed(&mut self, r: Result<(), String>) {
        match r {
            Ok(()) => {
                self.tube_are_filed();
                self.tube_renew();
            }
            Err(e) => {
                if self.st.web_guide.is_some() {
                    self.guide_leave();
                }
                self.say(tr("That did not work"), &e);
            }
        }
    }
    /// A newer extension has taken the place of the older one, all by itself. Said once, to whoever looks at the panel.
    pub fn tell_renewed(&mut self) {
        let seen = self.st.at_web && self.panel() == Some(&What::Player) && self.st.web_guide.is_none() && !crate::views::sleeve::shown(&self.st);
        if seen && std::mem::take(&mut self.st.web_new) {
            self.st.web.word = Some(Word::Renewed);
            self.later(Tick::Said, 4000);
            self.dirty |= topic::SONGS;
            crate::uia::announce(self, tr("Extension up to date"));
        }
    }
}
impl Step {
    /// What the small picture shows.
    pub fn scene(self) -> Option<Scene> {
        match self {
            Step::Paste => Some(Scene::Paste),
            Step::Drop => Some(Scene::Drop),
            _ => None,
        }
    }
}
/// The files of the extension, written where they belong. The answer is `Msg::TubeFiles`.
pub fn file(link: &crate::jobs::Link) {
    let link = link.clone();
    util::thread("tube-files", move || link.send(Msg::TubeFiles(crate::tube::put_files().map_err(|e| e.to_string()))));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{file, Run};
    use smooth_core::config::{Config, Glass, Island};
    use smooth_platform::{media::Track, wins::Win};
    use std::time::Instant;
    use windows::Win32::System::WinRT::*;

    /// The whole way with a browser that is made up; nothing is started, copied or written outside of `SMOOTH_HOME`.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_guide_knows -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_guide_knows_only_what_it_can_see() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![Island::Music, Island::Status];
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let (tx, _told) = std::sync::mpsc::channel();
        a.to.media = tx;
        a.run_for(300);
        let song = "One | YouTube Music - Google Chrome";
        // The program looks at the real windows now and then, so the one that is made up is put back each time.
        let titled = |a: &mut App, title: &str| {
            a.st.wins = vec![Win { hwnd: 9_000_001, title: title.into(), aumid: "Chrome".into(), exe: r"C:\Chrome\chrome.exe".into(), pid: 1, minimized: false, monitor: 1, size: (800.0, 600.0) }]
        };
        titled(&mut a, song);
        let mut made = crate::render::demo(true, None, None);
        crate::render::film(&mut made);
        let mut t: Track = made.track.clone().unwrap();
        (t.key, t.app, t.title, t.artist, t.position, t.duration, t.at) = (1, "Chrome".into(), "One".into(), "Ada".into(), 5.0, 200.0, Instant::now());
        a.heard = Some(t.clone());
        a.find_sites();
        let t = a.st.dressed(&t);
        a.track(Some(t));
        a.run_for(100);
        assert!(a.st.tube() && page::offered(&a.st));

        let step = |a: &App| a.st.web_guide.as_ref().map(|g| g.step);
        let help = |a: &App| a.st.web_guide.as_ref().and_then(|g| g.help);
        let begin = |a: &mut App| {
            titled(a, song);
            a.tubing(Tubing::Start);
            a.run_for(50);
        };

        // Another page is there, and nothing says that anything has been done.
        begin(&mut a);
        assert!(a.guide_open() && step(&a) == Some(Step::Paste) && help(&a).is_none());
        assert!(!a.st.cfg.music.tube, "nothing is on before the browser has it");
        a.guide_look();
        assert_eq!(step(&a), Some(Step::Paste));
        // The small picture goes on by itself, and comes to rest.
        a.run_for(1500);
        assert!(a.st.web_guide.as_ref().unwrap().beat > 0);
        // The page with the extensions.
        titled(&mut a, "Extensions - Google Chrome");
        a.guide_look();
        assert_eq!(step(&a), Some(Step::Drop));
        // The block was let go of on something, and nothing has come of it.
        a.take_block(1.0);
        a.run_for(50);
        a.block_dropped(true);
        assert!(a.guide_open() && help(&a).is_none());
        a.run_for(SOON + 200);
        assert_eq!(help(&a), Some(Stuck::Missed));
        // The browser lists the folder: the developer mode is off, and that is what it says.
        let folder = smooth_platform::tube::extension().to_string_lossy().into_owned();
        titled(&mut a, &format!("Index of {folder}\\ - Google Chrome"));
        a.guide_look();
        assert_eq!(help(&a), Some(Stuck::Off));
        // A film fills the screen, and is over again.
        let m = a.shown.panel.as_ref().unwrap().monitor;
        a.covered = vec![m];
        a.guide_aside();
        a.run_for(400);
        assert!(!a.guide_open() && step(&a) == Some(Step::Drop));
        a.covered.clear();
        a.guide_aside();
        assert!(a.guide_open() && help(&a) == Some(Stuck::Off));
        // It speaks up, without a tab of YouTube Music.
        a.guide_hello(Some(0));
        assert!(a.st.cfg.music.tube && step(&a) == Some(Step::Met(Met::Shut)));
        // The page does, a while later: good news, and then the search.
        a.st.web.link = Link::On;
        a.guide_met(Met::Yes);
        assert_eq!(step(&a), Some(Step::Met(Met::Yes)));
        a.run_for(MET + 200);
        assert!(step(&a).is_none() && a.st.at_web && a.st.web.tab == Tab::Search && a.panel() == Some(&What::Player));
        assert!(!page::offered(&a.st));
        a.close(false);
        a.run_for(400);

        // A page that stays silent is told apart from a browser that is.
        a.st.web.link = smooth_core::music::Music::web().link;
        a.set(|c| c.music.tube = false);
        begin(&mut a);
        a.guide_step(Step::Drop);
        a.guide_hello(Some(2));
        assert_eq!(step(&a), Some(Step::Drop));
        a.run_for(SOON + 200);
        assert_eq!(step(&a), Some(Step::Met(Met::Deaf)));
        a.tubing(Tubing::Leave);
        a.run_for(400);
        assert!(a.panel().is_none() && a.st.cfg.music.tube, "the browser has it, whatever the page says");

        // Whoever leaves before anything was tried leaves nothing behind, and is offered it again.
        a.set(|c| c.music.tube = false);
        a.st.web_wait = false;
        begin(&mut a);
        assert!(a.st.web_wait);
        a.tubing(Tubing::Leave);
        a.run_for(400);
        titled(&mut a, song);
        assert!(!a.st.web_wait && !a.guide_open() && page::offered(&a.st));
        // It is offered once: a no is for good, and says where it can be found.
        a.tubing(Tubing::Refuse);
        assert!(page::offered(&a.st) && a.st.web_no);
        a.run_for(REFUSED + 200);
        titled(&mut a, song);
        assert!(!page::offered(&a.st) && !a.st.cfg.music.tube_offer);
        // The page is open already: no new tab, and the first step is done.
        titled(&mut a, "Extensions - Google Chrome");
        a.tubing(Tubing::Start);
        assert_eq!(step(&a), Some(Step::Drop));
        // Nothing goes on once it is closed.
        a.tubing(Tubing::Leave);
        a.run_for(1500);
        let before = smooth_compose::tally::sums();
        a.run_for(3000);
        println!("closed: {} layers painted in 3 s", smooth_compose::tally::sums()[0] - before[0]);
    }
}
