// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Picking up where somebody left off: what is open is noted as it changes, after a restart it is offered to put it back, and
//! then that is done. What may be noted, when to ask and which window is which is decided in `core/resume.rs` and
//! `core/putback.rs`; here Windows is asked, and told. A workspace is put back in the same way (`spaces.rs`).
use crate::app::{file, App, Tick};
use crate::jobs::{Link, Msg};
use crate::state::{Act, State, SETTINGS};
use crate::views::topic;
use smooth_core::guest::{self, Guest, Steps};
use smooth_core::i18n::{plural, tr};
use smooth_core::places::{area, desk, fit_all, homecoming, Goal, Screen, Stands};
use smooth_core::putback::{Do, End, Open, Putting, Why};
use smooth_core::resume::{ask, browser, crash, give_back, missing, note, remembers, terminal, words, Answer, Arrangement, Chance, Journal, Kept, Lost, Noted, Seen, Verdict, PUSHY, WORTH};
use smooth_platform::{apps, places, util, wins};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// What somebody is asked in the place of the music.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Go on where they left off before the restart?
    Before,
    /// Open again what has just crashed?
    Crash,
    /// Keep what is open every day as a workspace?
    Space,
    /// Only the apps and the clock on the other screens?
    Others,
    /// Tell that ButterSmooth itself has crashed?
    Report,
    /// Keep what is only tried out?
    Install,
}
/// The question, with the apps it is about: their ids and names.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub what: Ask,
    pub apps: Vec<(String, String)>,
    pub steps: Steps,
}
/// Windows are being put back, or that is over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    /// The workspace they belong to.
    pub space: Option<String>,
    pub done: usize,
    pub of: usize,
    pub opening: Option<String>,
    pub end: Option<End>,
}
/// Who wants the place of the music.
#[derive(Clone, Debug, Default)]
pub struct Guests {
    pub work: Option<Work>,
    pub offer: Option<Asked>,
    pub hint: Option<Asked>,
    /// And on which screen that is asked.
    pub others: Option<(isize, Asked)>,
    /// The apps that were open before the restart.
    pub before: Vec<String>,
}
impl Guests {
    /// The most important of those that are there on every screen.
    pub fn first(&self) -> Option<Guest> {
        let there = [(Guest::Work, self.work.is_some()), (Guest::Offer, self.offer.is_some()), (Guest::Hint, self.hint.is_some())];
        guest::first(there.into_iter().filter(|g| g.1).map(|g| g.0))
    }
    pub fn asked(&self, g: Guest) -> Option<&Asked> {
        match g {
            Guest::Offer => self.offer.as_ref(),
            Guest::Hint => self.hint.as_ref(),
            Guest::Others => self.others.as_ref().map(|o| &o.1),
            Guest::Work => None,
        }
    }
}

/// What somebody does about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Yes,
    No,
    /// Put no more windows back, or take away how it went.
    Stop,
    /// Somebody asks for it: open what was there before the restart and is not now.
    Again,
}

/// From other threads.
pub enum News {
    /// What Explorer shows in its windows, and the documents Windows remembers.
    Shown(HashMap<isize, String>, Vec<String>),
    /// That program could not be started, by its place in what is being put back in this turn.
    Failed(u64, usize, Why),
}

/// So long a question stands there while somebody is at the computer, in seconds.
const STAYS: f32 = 45.0;
/// It is looked at that often whether they are.
const LOOK: f32 = 3.0;
/// Written down so long after something has changed, in milliseconds: not with every click.
const WRITE: u64 = 10_000;
/// How many documents Windows remembers are looked through.
const DOCUMENTS: usize = 40;
/// Windows itself brings some windows back when a screen returns. That is over by then.
const SETTLED: u64 = 3000;
/// So long how it went stands there: if all went well one look is enough, otherwise there is something to read.
const TOLD: (u64, u64) = (2200, 8000);
/// The ring closes before it turns into a tick.
const CLOSES: u64 = 320;
/// So often, in milliseconds, the documents Windows remembers are looked through at most: some programs write into their title
/// how far they are.
const DOCUMENTS_AGAIN: u64 = 60_000;
/// While nobody is there to be asked, it is enough to look that often whether they are back, in milliseconds.
const AWAY: u64 = 10_000;
/// When Windows shuts down one program after the other goes, and that can take a while. So long what was open when it began
/// counts, in seconds.
const ENDS: u64 = 120;
/// Several are started one right after the other. A name stands there long enough to be read.
const NAMED: Duration = Duration::from_millis(800);

/// Windows on their way back.
struct Running {
    put: Putting,
    began: Instant,
    turn: u64,
    space: Option<u64>,
    /// Who had the keyboard last that did not just come to the front by itself.
    front: isize,
    /// The windows that have appeared since it began, and when.
    came: HashMap<isize, Instant>,
    /// Those that were there before, and those the keyboard has been taken back from: that is done once.
    there: HashSet<isize>,
    /// Since when that app is named.
    named: Option<Instant>,
}
pub struct Keeper {
    journal: Journal,
    pub kept: Kept,
    /// What was written last.
    written: Arrangement,
    /// Whether there is anything to write to and to read from.
    pub on: bool,
    screens: Vec<Screen>,
    /// They may be other ones, or have another space for windows.
    stale: bool,
    began: Instant,
    /// When a window last appeared.
    fresh: Instant,
    known: HashSet<isize>,
    folders: HashMap<isize, String>,
    documents: Vec<String>,
    /// What the titles were when those were asked for.
    asked: Vec<(isize, String)>,
    /// When that was, and whether the answer is still to come.
    looked: Instant,
    looking: bool,
    /// Windows has said that it will shut down.
    ended: Option<Instant>,
    ends: places::Ends,
    pids: HashMap<isize, u32>,
    rights: HashMap<u32, bool>,
    lost: Vec<(u32, Lost)>,
    /// Where all windows were with each set of screens, and which set there is.
    desks: HashMap<String, Vec<(isize, Goal)>>,
    /// Screens come or go: what is where now says nothing.
    unsettled: bool,
    rounds: u8,
    /// What a yes puts back, and how much longer it is asked.
    offered: Option<Arrangement>,
    left: f32,
    running: Option<Running>,
    turn: u64,
    pub minutes: u32,
}
impl Default for Keeper {
    fn default() -> Self {
        let now = Instant::now();
        Keeper {
            journal: Journal::default(),
            kept: Kept::default(),
            written: Arrangement::default(),
            on: false,
            screens: vec![],
            stale: true,
            began: now,
            fresh: now,
            known: HashSet::new(),
            folders: HashMap::new(),
            documents: vec![],
            asked: vec![],
            looked: now,
            looking: false,
            ended: None,
            ends: places::Ends::default(),
            pids: HashMap::new(),
            rights: HashMap::new(),
            lost: vec![],
            desks: HashMap::new(),
            unsettled: false,
            rounds: 0,
            offered: None,
            left: 0.0,
            running: None,
            turn: 0,
            minutes: 0,
        }
    }
}

fn look_up(link: &Link, documents: bool) {
    let link = link.clone();
    util::thread("what is open", move || {
        let files = if documents { apps::recent(DOCUMENTS).into_iter().map(|d| d.1).collect() } else { vec![] };
        link.send(Msg::Resume(News::Shown(places::folders(), files)));
    });
}

impl State {
    /// Was something open before the restart that is not now?
    pub fn left_off(&self) -> bool {
        self.guests.before.iter().any(|a| !self.owner.values().any(|o| o == a))
    }
    /// The apps of an arrangement, each once.
    pub fn apps_of(&self, a: &Arrangement) -> Vec<(String, String)> {
        a.apps().into_iter().map(|n| (n.app.clone(), if n.name.is_empty() { self.app_name(&n.app) } else { n.name.clone() })).collect()
    }
}

impl Keeper {
    /// The apps with a window that can be seen, each once.
    pub fn on_show(&self) -> Vec<String> {
        let mut all: Vec<String> = self.journal.open.iter().filter(|w| w.1.place.is_some_and(|p| p.stands != Stands::Minimised)).map(|w| w.1.app.clone()).collect();
        all.sort();
        all.dedup();
        all
    }
    /// Whether the screens are still those that are known. Windows moves the windows first and says why later.
    fn same_screens(&self) -> bool {
        let now = util::monitors();
        self.screens.is_empty() || now.len() == self.screens.len() && now.iter().all(|m| self.screens.iter().any(|s| s.all == area(m.x, m.y, m.w, m.h)))
    }
    /// Windows is shutting down, and what was open is written down already.
    fn ends_now(&self) -> bool {
        self.ended.is_some_and(|t| t.elapsed().as_secs() < ENDS)
    }
}

impl App {
    /// Checks see nothing of the windows of whoever runs them, and write nothing.
    pub fn may_note(&self) -> bool {
        self.keeper.on && self.st.cfg.resume.on
    }
    /// Read what was kept, and see whether somebody has signed in since.
    pub fn begin_resume(&mut self) {
        if !self.run.hands_off && !self.run.trial {
            self.begin_noting();
        }
    }
    fn begin_noting(&mut self) {
        self.keeper.on = true;
        self.keeper.kept = places::load(&file("resume.bin")).unwrap_or_default();
        self.st.spaces = places::load(&file("spaces.bin")).unwrap_or_default();
        // A workspace that was open before the restart is not open now.
        let news = self.keeper.kept.begin(&places::session());
        if self.keeper.kept.session != self.st.spaces.session {
            self.st.spaces.session.clone_from(&self.keeper.kept.session);
            self.st.spaces.here = None;
        }
        if news {
            self.after(Tick::Consider, 3000);
        }
        self.before_changed();
        self.look_what_is_open();
        self.windows_seen();
    }

    fn before_changed(&mut self) {
        self.st.guests.before = self.keeper.kept.before.as_ref().map_or(vec![], |b| b.apps().into_iter().map(|w| w.app.clone()).collect());
    }

    // Noting.

    /// All windows there are, front to back, as they may be written down. `all`: for a workspace also with the switch off.
    fn noted(&mut self) -> Vec<(isize, Goal, Noted)> {
        if std::mem::take(&mut self.keeper.stale) || self.keeper.screens.is_empty() {
            self.keeper.screens = places::screens();
        }
        let (st, k) = (&self.st, &mut self.keeper);
        let mine = std::process::id();
        k.rights.retain(|p, _| st.wins.iter().any(|w| w.pid == *p));
        let mut out = vec![];
        for w in st.wins.iter().filter(|w| w.pid != mine) {
            let Some(app) = st.owner.get(&w.hwnd).filter(|a| *a != SETTINGS) else { continue };
            let Some(look) = places::look(w.hwnd, &k.screens) else { continue };
            let exe = w.exe.to_lowercase();
            let seen = Seen {
                app: app.clone(),
                name: st.app_name(app),
                exe: w.exe.clone(),
                title: w.title.clone(),
                place: look.place,
                fixed: look.fixed,
                // No store app is, also while nobody can tell which process it is.
                elevated: w.pid != 0 && *k.rights.entry(w.pid).or_insert_with(|| wins::elevated(w.pid)),
                game: exe.contains("\\steamapps\\common\\") || st.cfg.games.exes.iter().any(|e| exe.ends_with(&e.to_lowercase())),
                folder: k.folders.get(&w.hwnd).cloned(),
                files: k.documents.clone(),
            };
            if let Some(n) = note(&seen, &st.cfg.resume.without) {
                out.push((w.hwnd, look.goal, n));
            }
        }
        out
    }
    /// The windows have changed: one has come or gone, was moved, or another one is in front.
    pub fn windows_seen(&mut self) {
        if self.keeper.running.is_some() {
            self.put_on();
        }
        if !self.may_note() || self.game {
            return;
        }
        if self.keeper.unsettled {
            // A game was in the way when it was time to look.
            if !self.waiting(Tick::Home) {
                self.after(Tick::Home, SETTLED);
            }
            return;
        }
        if !self.keeper.same_screens() {
            return self.screens_moved();
        }
        let fresh = self.st.wins.iter().filter(|w| !self.keeper.known.contains(&w.hwnd)).map(|w| w.hwnd).collect::<Vec<_>>();
        if !fresh.is_empty() {
            self.keeper.fresh = Instant::now();
            self.began_to_work(&fresh);
        }
        self.keeper.known = self.st.wins.iter().map(|w| w.hwnd).collect();
        let list = self.noted();
        let now = util::now();
        let k = &mut self.keeper;
        k.desks.insert(desk(&k.screens), list.iter().map(|w| (w.0, w.1)).collect());
        let list = list.into_iter().map(|w| (w.0, w.2)).collect();
        let gone = k.journal.update(now, k.screens.clone(), list, places::elsewhere);
        if !gone.is_empty() && k.running.is_none() {
            let at = k.began.elapsed().as_secs_f32();
            k.lost.extend(gone.into_iter().filter_map(|(h, noted)| Some((*k.pids.get(&h)?, Lost { at, noted, crashed: false }))));
            // Until then it is known how the program has ended.
            self.after(Tick::Lost, 1500);
        }
        let k = &mut self.keeper;
        k.pids = self.st.wins.iter().filter(|w| w.pid != 0).map(|w| (w.hwnd, w.pid)).collect();
        k.ends.follow(k.journal.open.iter().filter_map(|o| k.pids.get(&o.0).copied()).collect::<HashSet<_>>().into_iter());
        // Folders and documents have to be asked for, and only when a window is about another one.
        let explorer = |n: &Noted| n.exe.to_lowercase().ends_with("explorer.exe");
        let named = |n: &Noted| explorer(n) || !remembers(&n.exe) && !terminal(&n.exe);
        let titles: Vec<(isize, String)> = k.journal.open.iter().filter(|o| named(&o.1)).filter_map(|o| Some((o.0, self.st.wins.iter().find(|w| w.hwnd == o.0)?.title.clone()))).collect();
        let mut now = titles;
        now.sort();
        let other: Vec<isize> = now.iter().filter(|w| !k.asked.contains(w)).map(|w| w.0).collect();
        k.asked = now;
        if !other.is_empty() {
            let folder = k.journal.open.iter().any(|o| other.contains(&o.0) && explorer(&o.1));
            let wait = if folder { 0 } else { DOCUMENTS_AGAIN.saturating_sub(k.looked.elapsed().as_millis() as u64) };
            self.after(Tick::Titles, wait.max(2000));
        }
        self.after(Tick::Keepsake, WRITE);
    }
    pub fn ask_what_is_open(&mut self) {
        if self.may_note() && !self.game {
            self.look_what_is_open();
        }
    }
    /// One at a time: Explorer may take as long as it likes to answer.
    fn look_what_is_open(&mut self) {
        if self.keeper.looking {
            return self.after(Tick::Titles, AWAY);
        }
        (self.keeper.looking, self.keeper.looked) = (true, Instant::now());
        look_up(&self.link, self.st.cfg.search.recent);
    }
    /// Write it down, if it is news.
    pub fn keep_arrangement(&mut self) {
        if !self.may_note() || self.game {
            return;
        }
        if self.keeper.ends_now() {
            // Unless it does not shut down after all.
            return self.after(Tick::Keepsake, WRITE);
        }
        let k = &mut self.keeper;
        let now = k.journal.arrangement(util::now());
        if (&now.windows, &now.screens) == (&k.written.windows, &k.written.screens) {
            return;
        }
        (k.kept.now, k.written) = (now.clone(), now);
        self.write_resume();
    }
    fn write_resume(&self) {
        if self.keeper.on {
            places::save_soon(file("resume.bin"), self.keeper.kept.clone());
        }
    }
    /// Somebody signs out: programs may have closed already, one after the other. `out`: Windows has said so.
    pub fn keep_the_end(&mut self, out: bool) {
        if self.may_note() && !self.keeper.ends_now() {
            if out {
                self.keeper.ended = Some(Instant::now());
            }
            self.keeper.kept.now = self.keeper.journal.ending(util::now());
            places::save_soon(file("resume.bin"), self.keeper.kept.clone());
        }
        self.write_spaces();
    }
    /// The switch in the settings.
    pub fn resume_switched(&mut self) {
        if !self.keeper.on {
            return;
        }
        if self.st.cfg.resume.on {
            // What was left out is forgotten at once, also what was written down before.
            let without = &self.st.cfg.resume.without;
            let kept = &mut self.keeper.kept;
            kept.now.windows.retain(|w| !without.contains(&w.app));
            if let Some(b) = &mut kept.before {
                b.windows.retain(|w| !without.contains(&w.app));
            }
            self.before_changed();
            self.write_resume();
            self.windows_seen();
            return;
        }
        // What nobody wants to be kept is not kept.
        self.keeper.kept = Kept { session: self.keeper.kept.session.clone(), learn: self.keeper.kept.learn, ..Kept::default() };
        (self.keeper.journal, self.keeper.written) = Default::default();
        (self.keeper.desks, self.keeper.folders, self.keeper.documents, self.keeper.asked, self.keeper.lost) = Default::default();
        self.keeper.ends.keep(&[]);
        self.keeper.unsettled = false;
        for t in [Tick::Consider, Tick::Titles, Tick::Keepsake, Tick::Lost, Tick::Home] {
            self.cancel(t);
        }
        (self.st.guests.offer, self.st.guests.hint, self.keeper.offered) = (None, None, None);
        self.dirty |= topic::PILL;
        self.before_changed();
        self.write_resume();
    }

    // Screens.

    /// One has gone or come, or all of them are waking up. Until that is over nothing is noted.
    pub fn screens_moved(&mut self) {
        self.keeper.stale = true;
        if self.may_note() {
            (self.keeper.unsettled, self.keeper.rounds) = (true, 0);
            self.later(Tick::Home, SETTLED);
        }
    }
    pub fn room_moved(&mut self) {
        self.keeper.stale = true;
    }
    /// These screens have been here before: whatever Windows has pushed together goes back to where it was.
    pub fn come_home(&mut self) {
        if !self.may_note() || self.game {
            // Nothing moves behind a game. Once that is over it is still time for it, see `windows_seen`.
            return;
        }
        let k = &mut self.keeper;
        k.screens = places::screens();
        let was = k.desks.get(&desk(&k.screens)).cloned().unwrap_or_default();
        // A video that fills the screen by now goes on filling it.
        let now: Vec<(isize, Goal)> = self.st.wins.iter().filter(|w| wins::fullscreen(w.hwnd).is_none()).filter_map(|w| Some((w.hwnd, places::look(w.hwnd, &k.screens)?.goal))).collect();
        let back = if k.running.is_some() { vec![] } else { homecoming(&was, &now) };
        k.rounds += 1;
        for (h, g) in &back {
            places::put(*h, g, &k.screens);
        }
        // On a screen with another scale a window finds its size first, so it is looked at again.
        if !back.is_empty() && k.rounds < 3 {
            return self.later(Tick::Home, 700);
        }
        k.unsettled = false;
        self.windows_seen();
    }

    // Asking.

    fn open_apps(&self) -> Vec<String> {
        self.st.wins.iter().filter_map(|w| self.st.owner.get(&w.hwnd).cloned()).collect()
    }
    /// Is it time to ask?
    pub fn consider(&mut self) {
        if !self.may_note() {
            return;
        }
        // Nobody is asked who is not there, and that time does not count.
        let away = util::idle_seconds() > 60;
        if away {
            self.keeper.began = Instant::now();
        }
        let open = self.open_apps();
        let busy = away || self.game || !self.covered.is_empty() || self.welcoming() || self.shown.panel.is_some() || self.keeper.running.is_some();
        let k = &mut self.keeper;
        let c = Chance {
            before: k.kept.before.as_ref(),
            now: util::now(),
            since: k.began.elapsed().as_secs_f32(),
            quiet: k.fresh.elapsed().as_secs_f32(),
            open: open.iter().map(String::as_str).collect(),
            busy,
        };
        match ask(&c) {
            Verdict::Wait(s) => self.later(Tick::Consider, if away { AWAY } else { (s * 1000.0) as u64 + 50 }),
            Verdict::Never => {}
            Verdict::Ask => {
                let (yes, before) = (k.kept.learn.may_ask(), k.kept.before.clone());
                self.write_resume();
                if let Some(b) = before.filter(|_| yes) {
                    self.ask_whether(Ask::Before, b);
                }
            }
        }
    }
    /// Ask in the place of the music.
    pub fn ask_whether(&mut self, what: Ask, a: Arrangement) {
        // What has come back by itself is not worth a picture.
        let open = self.open_apps();
        let open: Vec<&str> = open.iter().map(String::as_str).collect();
        let not = missing(&a, &open);
        let apps = if what == Ask::Space { self.st.apps_of(&a) } else { self.st.apps_of(&Arrangement { windows: not.iter().map(|i| a.windows[*i].clone()).collect(), ..a.clone() }) };
        let steps = if self.motion.reduced { Steps::all() } else { Steps::default() };
        let asked = Asked { what, apps, steps };
        crate::uia::announce(self, &crate::views::resume::question(what));
        (self.keeper.offered, self.keeper.left) = (Some(a), STAYS);
        if what == Ask::Space {
            self.st.guests.hint = Some(asked);
        } else {
            self.st.guests.offer = Some(asked);
        }
        self.later(Tick::Steps, Steps::begins());
        self.later(Tick::Offered, (LOOK * 1000.0) as u64);
        self.dirty |= topic::PILL;
    }
    /// Ask about the program itself. There is nothing to put back then.
    pub fn ask_about_us(&mut self, what: Ask) {
        let steps = if self.motion.reduced { Steps::all() } else { Steps::default() };
        self.st.guests.hint = Some(Asked { what, apps: vec![], steps });
        crate::uia::announce(self, &crate::views::resume::question(what));
        self.keeper.left = STAYS;
        self.later(Tick::Steps, Steps::begins());
        self.later(Tick::Offered, (LOOK * 1000.0) as u64);
        self.dirty |= topic::PILL;
    }
    /// The next picture or answer joins the question.
    pub fn next_step(&mut self) {
        let g = &mut self.st.guests;
        let Some(a) = g.offer.as_mut().or(g.hint.as_mut()).or(g.others.as_mut().map(|o| &mut o.1)) else { return };
        let next = a.steps.next(crate::views::resume::pictures(a.apps.len()));
        self.dirty |= topic::PILL;
        if let Some(ms) = next {
            self.after(Tick::Steps, ms);
        }
    }
    /// Time goes by for a question only while somebody could answer it.
    pub fn still_offered(&mut self) {
        if self.st.guests.offer.is_none() && self.st.guests.hint.is_none() {
            return;
        }
        let here = util::idle_seconds() < 20;
        if here && !self.on_guest() {
            self.keeper.left -= LOOK;
        }
        if self.keeper.left <= 0.0 {
            return self.answered(Answer::Passed);
        }
        self.after(Tick::Offered, if here { (LOOK * 1000.0) as u64 } else { AWAY });
    }
    fn on_guest(&self) -> bool {
        matches!(self.hover, Some((_, crate::overlay::Slot::Bar(smooth_core::config::Island::Music), _)))
    }
    /// Windows have appeared while it is asked whether to open some. If they are others, somebody has begun to work.
    fn began_to_work(&mut self, fresh: &[isize]) {
        let Some(o) = self.st.guests.offer.as_ref().filter(|o| o.what == Ask::Before) else { return };
        let theirs = |h: &isize| self.st.owner.get(h).is_some_and(|a| a != SETTINGS && !o.apps.iter().any(|x| x.0 == *a));
        if fresh.iter().any(theirs) {
            return self.answered(Answer::Passed);
        }
        let open = self.open_apps();
        let open: Vec<&str> = open.iter().map(String::as_str).collect();
        let Some(a) = &self.keeper.offered else { return };
        let not = missing(a, &open);
        if not.len() < WORTH {
            // They come by themselves, so nobody has said anything.
            (self.st.guests.offer, self.keeper.offered) = (None, None);
        } else {
            let left = self.st.apps_of(&Arrangement { windows: not.iter().map(|i| a.windows[*i].clone()).collect(), ..a.clone() });
            if let Some(o) = &mut self.st.guests.offer {
                o.apps = left;
            }
        }
        self.dirty |= topic::PILL;
    }
    fn answered(&mut self, how: Answer) {
        self.cancel(Tick::Offered);
        self.cancel(Tick::Steps);
        let a = self.keeper.offered.take();
        self.dirty |= topic::PILL;
        if self.st.guests.offer.is_none() {
            match self.st.guests.hint.take_if(|h| matches!(h.what, Ask::Report | Ask::Install)).map(|h| h.what) {
                Some(Ask::Report) => return self.crash_answered(how == Answer::Yes),
                Some(_) if how == Answer::Yes => return self.act(Act::Install, self.keyboard()),
                Some(_) => return,
                None => {}
            }
        }
        if self.st.guests.hint.is_some() && self.st.guests.offer.is_some() {
            // The other question is the one that is seen now.
            self.keeper.left = STAYS;
            self.after(Tick::Offered, (LOOK * 1000.0) as u64);
            self.after(Tick::Steps, Steps::begins());
        }
        if self.st.guests.offer.take().is_some() {
            self.keeper.kept.learn.answered(how);
            self.write_resume();
            if let (Answer::Yes, Some(a)) = (how, a) {
                self.put_back(a, None);
            }
        } else if self.st.guests.hint.take().is_some() && how != Answer::Passed {
            self.st.spaces.days.answered(how == Answer::Yes);
            self.write_spaces();
            if how == Answer::Yes {
                self.name_space(None);
            }
        }
    }
    pub fn reply(&mut self, r: Reply) {
        match r {
            Reply::Yes => self.answered(Answer::Yes),
            Reply::No => self.answered(Answer::No),
            Reply::Stop => {
                if let Some(r) = &mut self.keeper.running {
                    r.put.stop();
                    self.put_on();
                } else {
                    self.cancel(Tick::Told);
                    self.st.guests.work = None;
                    self.dirty |= topic::PILL;
                }
            }
            Reply::Again => {
                self.close(true);
                if let Some(a) = self.left_off() {
                    (self.st.guests.offer, self.keeper.offered) = (None, None);
                    self.put_back(a, None);
                } else {
                    // Asked for by name, so it says why nothing happens.
                    self.say(tr("Nothing to open again"), tr("Everything from before the restart is open already."));
                }
            }
        }
    }
    /// What was open before the restart and is not now.
    pub fn left_off(&self) -> Option<Arrangement> {
        let b = self.keeper.kept.before.as_ref()?;
        let open = self.open_apps();
        let not = missing(b, &open.iter().map(String::as_str).collect::<Vec<_>>());
        (!not.is_empty()).then(|| Arrangement { windows: not.iter().map(|i| b.windows[*i].clone()).collect(), ..b.clone() })
    }
    /// Windows went a moment ago. Did their programs crash?
    pub fn look_at_lost(&mut self) {
        let k = &mut self.keeper;
        let lost: Vec<Lost> = std::mem::take(&mut k.lost).into_iter().map(|(p, l)| Lost { crashed: k.ends.crashed(p), ..l }).collect();
        let pids: Vec<u32> = k.pids.values().copied().collect();
        k.ends.keep(&pids);
        let windows = crash(&lost);
        // One that opens itself again needs nobody's help, and it had the time for that.
        let open = self.open_apps();
        let a = Arrangement { at: util::now(), screens: self.keeper.screens.clone(), windows };
        let not = missing(&a, &open.iter().map(String::as_str).collect::<Vec<_>>());
        if not.len() >= WORTH && self.st.guests.first().is_none() && !self.game {
            self.ask_whether(Ask::Crash, a);
        }
    }

    // Putting back.

    fn open_windows_now(&self) -> Vec<Open> {
        let (held, front) = (places::held(), wins::foreground());
        let one = |w: &wins::Win| {
            let app = self.st.owner.get(&w.hwnd)?;
            let look = places::look(w.hwnd, &self.keeper.screens)?;
            let words = if browser(&w.exe) { vec![] } else { words(&w.title) };
            Some(Open { hwnd: w.hwnd, app: app.clone(), words, folder: self.keeper.folders.get(&w.hwnd).cloned(), fixed: look.fixed, goal: look.goal, held: held && w.hwnd == front })
        };
        self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|a| a != SETTINGS)).filter_map(one).collect()
    }
    /// Open what is not open, and lay everything where it was. `space`: the workspace it is; then all else steps back.
    pub fn put_back(&mut self, a: Arrangement, space: Option<u64>) {
        if self.run.hands_off || a.windows.is_empty() {
            return;
        }
        if let Some(mut r) = self.keeper.running.take() {
            // Somebody wants something else now.
            r.put.stop();
        }
        self.keeper.screens = places::screens();
        let at: Vec<_> = a.windows.iter().map(|w| w.place).collect();
        let goals = fit_all(&at, &a.screens, &self.keeper.screens);
        let open = self.open_windows_now();
        let put = Putting::new(a.windows, goals, &open);
        if space.is_some() {
            let away: Vec<isize> = put.others().to_vec();
            open.iter().filter(|o| away.contains(&o.hwnd) && o.goal.stands != Stands::Minimised).for_each(|o| places::tuck_away(o.hwnd));
        }
        self.keeper.turn += 1;
        self.cancel(Tick::Told);
        let there = self.st.wins.iter().map(|w| w.hwnd).collect();
        self.keeper.running = Some(Running { put, began: Instant::now(), turn: self.keeper.turn, space, front: wins::foreground(), came: HashMap::new(), there, named: None });
        let name = space.and_then(|id| self.st.spaces.get(id)).map(|s| s.name.clone());
        self.st.guests.work = Some(Work { space: name, ..Work::default() });
        self.dirty |= topic::PILL;
        self.put_on();
    }
    /// See how far it is and do what is next.
    pub fn put_on(&mut self) {
        let open = self.open_windows_now();
        let Some(mut r) = self.keeper.running.take() else { return };
        if self.game {
            // Nothing opens in front of it, nor moves behind it. What is missing can still be had in Start.
            r.put.stop();
        }
        for o in open.iter().filter(|o| !r.there.contains(&o.hwnd)) {
            r.came.entry(o.hwnd).or_insert_with(Instant::now);
        }
        for d in r.put.step(r.began.elapsed().as_secs_f32(), &open) {
            match d {
                Do::Start(i) => {
                    let n = r.put.noted()[i].clone();
                    self.starts(&n.app);
                    let (link, turn) = (self.link.clone(), r.turn);
                    util::thread("open again", move || {
                        if let Err(why) = places::start(&n) {
                            link.send(Msg::Resume(News::Failed(turn, i, why)));
                        }
                    });
                }
                Do::Put(h, g) => _ = places::put(h, &g, &self.keeper.screens),
            }
        }
        // A window that has come to the front by itself does not get what somebody is typing.
        let front = wins::foreground();
        let age = r.came.get(&front).filter(|_| r.put.owns(front)).map(|t| t.elapsed().as_secs_f32());
        if give_back(r.front, front, age, util::idle_seconds() as f32) && wins::exists(r.front) {
            r.came.remove(&front);
            r.there.insert(front);
            wins::activate(r.front);
        } else if age.is_none_or(|a| a > PUSHY) {
            r.front = front;
        }
        let (p, end) = (r.put.progress(), r.put.end());
        let opening = p.opening.and_then(|n| r.put.apps().nth(n)).map(|n| if n.name.is_empty() { self.st.app_name(&n.app) } else { n.name.clone() });
        if let Some(w) = self.st.guests.work.as_mut().filter(|w| w.end.is_none()) {
            let held = p.done < p.of && w.opening.is_some() && r.named.is_some_and(|t| t.elapsed() < NAMED);
            let next = Work { done: p.done, of: p.of, opening: if held { w.opening.clone() } else { opening.or(w.opening.clone()) }, ..w.clone() };
            if next.opening != w.opening {
                r.named = Some(Instant::now());
            }
            if *w != next {
                *w = next;
                self.dirty |= topic::PILL;
            }
        }
        if let (Some(_), false) = (&end, self.waiting(Tick::Told) || self.st.guests.work.as_ref().is_none_or(|w| w.end.is_some())) {
            self.after(Tick::Told, if self.motion.reduced { 0 } else { CLOSES });
        }
        if r.put.busy() {
            self.after(Tick::Putting, 120);
            self.keeper.running = Some(r);
        } else if let Some(e) = end {
            self.put_down_all(r, e);
        }
    }
    /// All windows are where they belong.
    fn put_down_all(&mut self, r: Running, e: End) {
        let windows = r.put.windows();
        places::order(&windows);
        if let Some(id) = r.space.filter(|_| !e.stopped) {
            self.st.spaces.here = Some(id);
            self.write_spaces();
            // Whoever switches wants to go on in there, unless they already do something else.
            if let (Some(h), true) = (windows.first(), util::idle_seconds() >= 1) {
                wins::activate(*h);
            }
        }
        self.keeper.known.extend(windows);
        self.keeper.fresh = Instant::now();
        // What was before is back, so there is nothing more to offer.
        if r.space.is_none() && e.failed.is_empty() && !e.stopped {
            self.keeper.kept.before = None;
            self.before_changed();
            self.write_resume();
        }
        self.dirty |= topic::PILL | topic::VIEW | topic::LISTS;
        self.after(Tick::Windows, 40);
    }
    /// Say how it went, and later no more.
    pub fn told(&mut self) {
        let end = self.keeper.running.as_ref().and_then(|r| r.put.end());
        let Some(w) = &mut self.st.guests.work else { return };
        self.dirty |= topic::PILL;
        if w.end.is_some() {
            let read = w.end.as_ref().is_some_and(|e| !e.failed.is_empty()) && self.on_guest();
            if read {
                return self.after(Tick::Told, 1000);
            }
            self.st.guests.work = None;
            return;
        }
        let e = end.unwrap_or(End { done: w.done, of: w.of, ..End::default() });
        let well = e.failed.is_empty() && !e.stopped;
        w.end = Some(e);
        let says = crate::views::resume::outcome(w);
        crate::uia::announce(self, &says);
        self.later(Tick::Told, if well { TOLD.0 } else { TOLD.1 });
    }
    pub fn resume_news(&mut self, n: News) {
        match n {
            News::Shown(folders, documents) => {
                let k = &mut self.keeper;
                k.looking = false;
                if (&k.folders, &k.documents) == (&folders, &documents) {
                    return;
                }
                (k.folders, k.documents) = (folders, documents);
                self.windows_seen();
            }
            News::Failed(turn, i, why) => {
                if let Some(r) = self.keeper.running.as_mut().filter(|r| r.turn == turn) {
                    r.put.failed(i, why);
                    self.put_on();
                }
            }
        }
    }
    /// What is open now, for a workspace: what somebody has put away does not belong to it.
    pub fn arrangement_now(&mut self) -> Arrangement {
        let windows = self.noted().into_iter().map(|w| w.2).filter(|n| n.place.is_some_and(|p| p.stands != Stands::Minimised)).collect();
        Arrangement { at: util::now(), screens: self.keeper.screens.clone(), windows }
    }
}

/// The names of what did not open, as far as there is room for them.
pub fn failed(e: &End) -> String {
    match &e.failed[..] {
        [] => String::new(),
        [one] => tr("{} did not open").replace("{}", one),
        [a, b] => tr("{} and {} did not open").replacen("{}", a, 1).replacen("{}", b, 1),
        all => plural(all.len() as u64, "app did not open", "apps did not open"),
    }
}
/// The command in Start.
pub fn again() -> Act {
    Act::Resume(Reply::Again)
}

#[cfg(test)]
mod tests {
    //! The whole program among windows of our own, in processes of our own, all of them on a desktop nobody sees.
    //! `SMOOTH_HOME=<new folder outside of Temp> cargo test -p smooth-shell beginning_again -- --ignored --nocapture`.
    use super::*;
    use crate::app::Run;
    use smooth_core::config::{Config, Island};
    use std::process::{Child, Command};
    use windows::core::{w, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Console::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::System::WinRT::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    windows_core::link!("user32.dll" "system" fn GetThreadDesktop(thread: u32) -> HANDLE);
    windows_core::link!("user32.dll" "system" fn GetUserObjectInformationW(object: HANDLE, what: i32, into: *mut u16, size: u32, needed: *mut u32) -> windows_core::BOOL);
    const DESK: &str = "ButterSmoothBeginning";
    const PART: &str = "SMOOTH_PART";

    /// Whether this process is on that desktop. If it is not, it must not do anything.
    fn alone() -> bool {
        let (mut name, mut n) = ([0u16; 64], 0);
        let _ = unsafe { GetUserObjectInformationW(GetThreadDesktop(GetCurrentThreadId()), 2, name.as_mut_ptr(), 128, &mut n) };
        String::from_utf16_lossy(&name).trim_end_matches('\0') == DESK
    }
    /// This very test once more, there. Returns how it ended.
    fn there(part: &str) -> u32 {
        let me = std::env::current_exe().unwrap();
        let mut line: Vec<u16> = format!("\"{}\" --exact resume::tests::beginning_again --ignored --nocapture", me.display()).encode_utf16().chain([0]).collect();
        let mut desk: Vec<u16> = DESK.encode_utf16().chain([0]).collect();
        std::env::set_var(PART, part);
        unsafe {
            let (out, err) = (GetStdHandle(STD_OUTPUT_HANDLE).unwrap_or_default(), GetStdHandle(STD_ERROR_HANDLE).unwrap_or_default());
            [out, err].into_iter().for_each(|h| _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT));
            let how = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desk.as_mut_ptr()), dwFlags: STARTF_USESTDHANDLES, hStdOutput: out, hStdError: err, ..Default::default() };
            let mut p = PROCESS_INFORMATION::default();
            CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, true, CREATE_NO_WINDOW, None, None, &how, &mut p).unwrap();
            assert_eq!(WaitForSingleObject(p.hProcess, 60_000), WAIT_OBJECT_0, "{part} hangs");
            let mut code = 0;
            GetExitCodeProcess(p.hProcess, &mut code).unwrap();
            code
        }
    }
    /// A program with one window, for a while.
    fn act(at: &str) -> ! {
        let n: Vec<i32> = at.split(',').map(|n| n.parse().unwrap()).collect();
        unsafe {
            let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE | if n[4] == 1 { WS_MAXIMIZE } else { Default::default() };
            CreateWindowExW(Default::default(), w!("STATIC"), &HSTRING::from(format!("Letter {at}")), style, n[0], n[1], n[2], n[3], None, None, None, None).unwrap();
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(50));
                std::process::exit(0);
            });
            let mut m = MSG::default();
            loop {
                let _ = GetMessageW(&mut m, None, 0, 0);
                DispatchMessageW(&m);
            }
        }
    }
    fn program() -> App {
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            std::mem::forget(
                CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })
                    .unwrap(),
            );
        }
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.bar.order = vec![Island::Apps, Island::Music, Island::Status];
        cfg.save(&file("config.toml")).unwrap();
        App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap()
    }
    /// All windows but ours, front to back, and where they are.
    fn all(a: &App) -> Vec<(isize, Goal)> {
        let screens = places::screens();
        a.st.wins.iter().filter(|w| w.pid != std::process::id()).filter_map(|w| Some((w.hwnd, places::look(w.hwnd, &screens)?.goal))).collect()
    }

    /// Everything is open, and the program begins: for the very first time, after it made way for a new version, and after it
    /// crashed. Nothing is offered, nothing opens and no window moves.
    #[test]
    #[ignore = "needs a desktop"]
    fn beginning_again() {
        let Some(home) = std::env::var_os("SMOOTH_HOME").map(std::path::PathBuf::from) else { return };
        let Ok(part) = std::env::var(PART) else {
            let desk = unsafe { CreateDesktopW(w!("ButterSmoothBeginning"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null()) };
            assert!(!desk.is_invalid());
            assert_eq!(there("all"), 0);
            return;
        };
        assert!(alone(), "this must never happen in front of anybody");
        if let Some(at) = part.strip_prefix("act ") {
            act(at);
        }
        if part == "all" {
            let _ = (std::fs::remove_file(home.join("resume.bin")), std::fs::remove_file(home.join("spaces.bin")));
            let mut children: Vec<Child> = vec![];
            unsafe { _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            for (n, s) in places::screens().iter().enumerate() {
                for large in [0, 1] {
                    let exe = home.join(format!("letters{}.exe", n % 2));
                    let _ = std::fs::copy(std::env::current_exe().unwrap(), &exe);
                    let at = format!("act {},{},700,500,{large}", s.work.x + 90 + 50 * large, s.work.y + 70);
                    children.push(Command::new(&exe).args(["--exact", "resume::tests::beginning_again", "--ignored", "--nocapture"]).env(PART, at).spawn().unwrap());
                }
            }
            std::thread::sleep(Duration::from_millis(1500));
            let codes = ["first", "relieved", "crashed"].map(there);
            children.iter_mut().for_each(|c| _ = c.kill());
            assert_eq!(codes, [0, 0, 0]);
            return;
        }
        let mut a = program();
        a.begin_noting();
        let was = all(&a);
        println!("{part}: {} windows on {} screens", was.len(), a.keeper.screens.len());
        assert_eq!(was.len(), 2 * a.keeper.screens.len());
        // Windows says that something is different with the screens, as it does all the time.
        crate::win::push(crate::win::Ev::Display);
        crate::win::push(crate::win::Ev::Visible(true));
        a.run_for(4500);
        assert_eq!(all(&a), was, "nothing has moved, and nothing has opened");
        assert!(a.st.guests.first().is_none() && !a.waiting(Tick::Consider) && a.keeper.running.is_none() && a.left_off().is_none());
        assert_eq!((a.keeper.unsettled, a.keeper.journal.open.len()), (false, was.len()), "and all of it is noted");
        a.keep_arrangement();
        a.keep_the_end(false);
        crate::disk::finish();
        let kept: Kept = places::load(&file("resume.bin")).unwrap();
        assert!(kept.before.is_none() && kept.now.windows.len() == was.len() && !kept.session.is_empty());
        if part == "crashed" {
            // Another sign-in: now there is something to come back to, but all of it is open already.
            a.keeper.kept.session = "yesterday".into();
            assert!(a.keeper.kept.begin(&places::session()));
            assert!(a.left_off().is_none());
            // The screens lose their windows and come back, once with a game in front and then without.
            let (h, g) = was[0];
            let away = Goal { at: g.at.by(60, 60), stands: Stands::Normal, ..g };
            a.game = true;
            a.screens_moved();
            places::put(h, &away, &a.keeper.screens);
            a.run_for(SETTLED + 600);
            assert!(a.keeper.unsettled, "it waits for the end of the game");
            a.game = false;
            a.windows_seen();
            a.run_for(SETTLED + 2600);
            assert_eq!(places::look(h, &a.keeper.screens).unwrap().goal, g, "and then it goes back");
            std::process::exit(0);
        }
        std::process::exit(0);
    }
}
