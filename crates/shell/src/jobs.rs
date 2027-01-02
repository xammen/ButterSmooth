//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use crate::shoot::{Shot, Snip};
use smooth_core::agents::Agent;
use smooth_core::closing::{Program, Rows};
use smooth_core::color::Color;
use smooth_core::date::{self, Date};
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::{self, Event};
use smooth_core::removal::Remove;
use smooth_core::stash::{is_shot, Picture, Source, StashKind};
use smooth_core::usage::{self, Plan};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use smooth_platform::util::{data_dir, hwnd, thread, to_local};
use smooth_platform::Post;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Which of several answers to the same question counts. A slow one may arrive after a newer one, or after what it is
/// about was removed from the settings. Each answer carries the number of its question.
pub struct Turn(AtomicU64);
impl Turn {
    /// Another question: answers to the ones before no longer count.
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, SeqCst) + 1
    }
    pub fn counts(&self, turn: u64) -> bool {
        self.0.load(SeqCst) == turn
    }
}
pub static WEATHER: Turn = Turn(AtomicU64::new(0));
pub static TOWNS: Turn = Turn(AtomicU64::new(0));
pub static CALENDARS: Turn = Turn(AtomicU64::new(0));
pub static GITHUB: Turn = Turn(AtomicU64::new(0));

/// Everything that arrives from other threads. A number in front is the turn it belongs to.
pub enum Msg {
    /// The package is being removed, or has to end for an update.
    Leaving,
    StartOfWindows(Option<Vec<smooth_core::tasks::Shortcut>>),
    Key(os::keys::Key),
    Track(Option<os::media::Track>),
    /// The words of the song somebody asked about, by the number it was asked with.
    Lyrics(u64, crate::lyrics::Found),
    Chat(crate::chat::News),
    Players(Vec<os::media::Player>),
    /// The two switches of Discord, and for which preview they were asked.
    Discord(u64, os::discord::News),
    /// The call in Discord, for its widget.
    Call(os::calls::Tell),
    /// And who is in it.
    /// The sound of the call.
    Line(smooth_platform::line::Tell),
    Company(os::company::Event),
    /// What is heard of this dictation, how its text has landed, and what becomes of the files for it.
    Dictation(u64, os::dictate::Tell),
    Landed(u64, Result<(), os::landing::Left>),
    Voice(u64, crate::dictation::fetch::Step),
    VoiceFiles,
    /// The words in a picture of the list.
    Read(u64, Result<String, os::ocr::Failed>),
    Levels(os::audio::Levels),
    /// For picking up where somebody left off.
    Resume(crate::resume::News),
    /// An answer that has kept us waiting is there.
    Then(crate::later::Then),
    /// The next picture on the screens begins.
    Beat,
    Sound(os::audio::Sound),
    /// How loud the app is that was asked about.
    Heard(os::audio::Heard),
    /// How loud each of them is right now, for the mixer.
    Peaks(os::audio::Peaks),
    Trumpet(os::trumpet::Event),
    Net(os::net::Net),
    /// VPNs, the shared connection, the radios.
    Links(os::links::Event),
    Devices(Vec<os::devices::Device>),
    Mail((u64, os::mail::Event)),
    /// Who takes the mail of a domain, if anybody could be asked.
    Exchanges(String, Option<Vec<String>>),
    Spotify(os::spotify::Event),
    /// Our extension in the browser, about YouTube Music.
    Tube(os::tube::Event),
    Screens(Vec<os::power::Screen>),
    Schemes((Option<os::power::Mode>, Vec<os::power::Plan>)),
    InUse(os::privacy::InUse),
    /// What is typed with now.
    Keyboard(os::keyboard::Now),
    Notes(os::notify::Event),
    /// The program behind a notification has not taken the click. The app it belongs to.
    Unheard(String),
    Tray(os::tray::Event),
    /// The tasks and files of an app whose menu was opened.
    Jumps(String, Vec<os::jumps::Section>),
    /// One of them led nowhere.
    NotOpened(String),
    Windows(os::wins::Change),
    /// All open windows, and how many times the interface had looked itself when it asked.
    List(u64, Vec<os::wins::Win>),
    /// The pictures and the sound of the very first opening are ready.
    Poured(Box<crate::first::Poured>),
    /// The taskbar of Windows is out of sight.
    Gone,
    /// Explorer has done all it was asked for at the start, and there is room for every bar.
    Settled,
    /// There is room for a bar now, or none any more.
    Room,
    /// And the hungriest programs, `true` by memory.
    Stats(os::stats::Stats, Option<(bool, Vec<Program>)>),
    Programs(crate::hungry::News),
    Copied(Copied),
    /// The emojis, and for which opening of theirs.
    Emoji(u64, crate::emoji::Drawn),
    /// The files of our extension for the browser are where they belong, or why not.
    TubeFiles(Result<(), String>),
    /// Why this copy could not be installed. If it could, another one is there instead.
    NotInstalled(String),
    /// The file this copy was installed from is in the recycle bin, or it could not be put there.
    Cleared(smooth_core::tour::Download, crate::tour::Cleared),
    /// Whether the package starts with Windows.
    Starts(Result<os::package::Starts, String>),
    /// This code was put into the clipboard without a click, or it did not work.
    CodeCopied(String, bool),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    /// A download is finished, or something has happened to one.
    Download(smooth_platform::downloads::News),
    Icon(String, Option<Pixels>),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    Apps(Vec<os::apps::App>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<smooth_core::tasks::Shortcut>),
    Name(String, String),
    Recent(Vec<(String, String)>),
    Settings(smooth_core::search::Catalog),
    Near(Vec<os::files::Near>),
    Files(os::files::Found),
    Weather(u64, Option<Weather>),
    Towns(u64, Vec<Town>),
    /// What is in the calendars, and what each of them is called.
    Events(u64, Vec<Event>, Vec<String>),
    Github(u64, Vec<(Date, u8, u32)>),
    Limits(Vec<Plan>, Found),
    Release(crate::update::Answer),
    /// What is heard of the new version that is being fetched, and which attempt it was.
    Fetched(u64, crate::update::Step),
    /// It is in place, or what went wrong.
    Updated(Result<(), smooth_core::release::Trouble>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    Wallpaper(Pixels, Option<Color>, Vec<(isize, Pixels)>),
    /// A strip of the wallpaper of a screen, with its darkest and its lightest part. None if it is one colour.
    Scene(isize, Option<(Pixels, smooth_core::cover::Ends)>),
    Wallpapers(Vec<String>),
    ChosenIcon(String, String),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
    /// The fingerprint of the certificate in a file somebody chose: no file, no certificate, or the sum.
    Certificate(Option<Option<String>>),
    /// About what somebody puts over Start.
    Back(crate::backs::Word),
}

impl Msg {
    /// For the table of how long the start takes: those that change what the bar looks like.
    pub fn name(&self) -> Option<&'static str> {
        Some(match self {
            Msg::Track(_) => "song",
            Msg::Sound(_) | Msg::Heard(_) => "volume",
            Msg::Trumpet(_) => "BetterTrumpet",
            Msg::Net(_) => "network",
            Msg::Devices(_) => "devices",
            Msg::Mail(_) => "mail",
            Msg::InUse(_) => "microphone and camera",
            Msg::Notes(_) => "notifications",
            Msg::Tray(_) => "notification area",
            Msg::Icon(..) => "icon",
            Msg::Apps(_) => "list of apps",
            Msg::Pins(_) => "pins",
            Msg::Room => "room for the bar",
            Msg::Weather(..) => "weather",
            Msg::Limits(..) => "AI limits",
            Msg::Agents(_) => "agents",
            Msg::List(..) => "open windows",
            Msg::Wallpaper(..) => "wallpaper",
            Msg::Scene(..) => "scene",
            Msg::Stats(..) => "measurements",
            Msg::Release(_) => "a new version",
            Msg::Name(..) => "a name",
            Msg::Screens(_) | Msg::Schemes(_) => "power",
            _ => return None,
        })
    }
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Go on right after this turn, as something is left.
    pub fn again(&self) {
        unsafe {
            let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap().send(wrap(v)))
    }
}

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
/// Those that come from the internet have threads of their own, so that a slow line holds up no icon.
pub struct Loader(Sender<(String, Option<isize>)>, Sender<(String, Option<isize>)>, Sender<String>);
impl Loader {
    pub fn new(link: &Link) -> Loader {
        Loader(Self::threads(link, 4), Self::threads(link, 2), Self::cover(link))
    }
    /// The large cover does not queue behind the small ones, and of songs that were skipped nobody wants it any more.
    fn cover(link: &Link) -> Sender<String> {
        let (tx, rx) = channel::<String>();
        let link = link.clone();
        thread("cover", move || {
            while let Ok(first) = rx.recv() {
                let key = rx.try_iter().last().unwrap_or(first);
                let p = crate::icons::load(&key, None);
                link.send(Msg::Icon(key, p));
            }
        });
        tx
    }
    fn threads(link: &Link, n: usize) -> Sender<(String, Option<isize>)> {
        let (tx, rx) = channel::<(String, Option<isize>)>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..n {
            let (rx, link) = (rx.clone(), link.clone());
            thread("pictures", move || loop {
                let Ok((key, window)) = rx.lock().unwrap().recv() else { return };
                let p = crate::icons::load(&key, window);
                link.send(Msg::Icon(key, p));
            });
        }
        tx
    }
    pub fn load(&self, key: String, window: Option<isize>) {
        if key.starts_with(crate::icons::ART) {
            let _ = self.2.send(key);
            return;
        }
        let _ = if [crate::icons::COVER, crate::icons::PIN, crate::icons::PERSON].iter().any(|p| key.starts_with(p)) { &self.1 } else { &self.0 }.send((key, window));
    }
}

pub struct Copied {
    /// The program it was copied in.
    pub source: Option<Source>,
    pub kind: StashKind,
    pub picture: Option<Picture>,
}

pub enum Copying {
    /// Something was copied.
    Look,
    /// Put this there. `true`: read what is there now before it goes.
    Put(String, bool),
}
/// Reads what was copied, when told that something was. Programs may take their time to hand it over,
/// and a big picture takes a while to save.
pub fn clips(link: &Link) -> Sender<Copying> {
    let (tx, rx) = channel::<Copying>();
    let link = link.clone();
    thread("clipboard", move || {
        let (reader, mut sequence) = (os::clipboard::reader(), 0);
        let mut look = |link: &Link, rest: &mut dyn FnMut(Duration) -> bool| {
            let at = SystemTime::now();
            // Some programs clear it first and open it again to fill it, and would find us in the way.
            std::thread::sleep(Duration::from_millis(20));
            // What we copied ourselves is already where it belongs.
            if os::clipboard::owner() == link.host {
                return;
            }
            // Asked first: the program may be gone once its picture has been read.
            let mut from = os::clipboard::owner_program().unwrap_or_default();
            let (found, mut rested) = (Instant::now(), None);
            if is_shot(&from, os::keys::since_snip()) {
                os::clipboard::settle(rest);
                rested = Some(found.elapsed());
                // Something else may have been copied meanwhile, also by us.
                if os::clipboard::owner() == link.host {
                    return;
                }
                from = os::clipboard::owner_program().unwrap_or(from);
            }
            let (plain, mut shot) = (|kind| Some(Copied { source: None, kind, picture: None }), false);
            // Many programs are described at length: what one says of itself is good to have, and is read here because it is slow.
            let source = || (!from.is_empty()).then(|| Source { name: os::wins::describe(&from), program: from.clone() });
            let mut picture = |(p, png): (Pixels, Option<Vec<u8>>)| {
                shot = is_shot(&from, os::keys::since_snip());
                if shot {
                    keep_snip(link, p, png, at, source);
                    return None;
                }
                let png = png.or_else(|| os::image::png(&p).ok())?;
                keep_as(&p, &png, false)
            };
            let c = os::clipboard::read_changed(reader, &mut sequence).and_then(|c| match c {
                os::clipboard::Clip::Text(t) => plain(StashKind::Text(t)),
                os::clipboard::Clip::Files(f) => plain(StashKind::Files(f)),
                os::clipboard::Clip::Image(p) => Some((p, None)).and_then(&mut picture),
                os::clipboard::Clip::Png(b) => Some((os::image::decode(&b, 0).ok()?, Some(b))).and_then(&mut picture),
            });
            if let Some(mut c) = c {
                c.source = source();
                link.send(Msg::Copied(c));
            }
            if let Some(r) = rested.filter(|_| shot) {
                let all = found.elapsed();
                os::trace::late(&format!(
                    "screenshot by Windows: copied {} ms after the keys, left alone for {} ms, read, shown and kept in {} ms",
                    os::keys::snip_ms().map_or(0, |t| t.saturating_sub(all.as_millis() as u64)),
                    r.as_millis(),
                    (all - r).as_millis()
                ));
            }
        };
        while let Ok(first) = rx.recv() {
            // Of several in a row only the last is still there.
            let mut all: Vec<Copying> = std::iter::once(first).chain(rx.try_iter()).collect();
            if all.iter().any(|c| matches!(c, Copying::Look | Copying::Put(_, true))) {
                look(&link, &mut |time| rests(&rx, &mut all, time));
            }
            if let Some(Copying::Put(text, _)) = all.into_iter().rfind(|c| matches!(c, Copying::Put(..))) {
                let done = os::clipboard::write_secret(link.host, &text).wait();
                link.send(Msg::CodeCopied(text, done));
            }
        }
    });
    tx
}
/// Nothing is done for this long, unless a login code is to be copied: somebody wants to paste it now. Says whether to go on waiting.
fn rests(rx: &Receiver<Copying>, all: &mut Vec<Copying>, time: Duration) -> bool {
    let (end, puts) = (Instant::now() + time, |all: &[Copying]| all.iter().any(|c| matches!(c, Copying::Put(..))));
    while !puts(all) {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(c) => all.push(c),
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
    false
}
/// A screenshot of another program. It is shown at once, as it is, and packed and written down for the list only then. There may be no
/// room for it there, but it is shown all the same.
pub fn keep_snip(link: &Link, p: Pixels, png: Option<Vec<u8>>, at: SystemTime, source: impl FnOnce() -> Option<Source>) {
    let picture = Arc::new(p);
    let keeps = Shot::shown(link, picture.clone(), Snip::new(at, &picture));
    let png = png.or_else(|| os::image::png(&picture).ok());
    let kept = png.as_ref().and_then(|png| keep_as(&picture, png, true)).map(|k| Copied { source: source(), ..k });
    keeps.done(link, png, kept);
}
/// For the list, a screenshot of our own.
pub fn keep_shot(p: &Pixels, png: &[u8]) -> Option<Copied> {
    keep_as(p, png, true)
}
/// It gets a name that says something wherever it is dragged to, in a folder of its own.
fn keep_as(p: &Pixels, png: &[u8], shot: bool) -> Option<Copied> {
    let all = crate::pictures::ours();
    // The same picture gets the same name, so copying it twice keeps it once.
    let sum = p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95));
    let own = all.folder().join(format!("{sum:016x}"));
    let path = match all.find(&own) {
        Some(p) => p,
        None => {
            let what = if shot { tr("Screenshot") } else { tr("Picture") };
            let path = own.join(format!("{what} {}.png", date::stamp(os::util::local_now())));
            all.write(&path, png).ok()?;
            path
        }
    };
    Some(Copied { source: None, picture: Some(Picture { w: p.w, h: p.h, bytes: png.len() as u64, shot }), kind: StashKind::Image(path.to_string_lossy().into_owned()) })
}

/// For the thread that measures.
pub enum Work {
    Measure(StatsAsk),
    /// Ask a program to close, see what has become of some, end one by force.
    Ask(Program),
    Look(Vec<Program>),
    End(Program),
}
pub struct StatsAsk {
    pub disks: bool,
    pub disk_activity: bool,
    /// The hungriest programs, `true` by memory, and those that are on show already.
    pub top: Option<(bool, Vec<String>)>,
}

/// Measures the computer when asked, and closes programs.
pub fn stats(link: &Link) -> Sender<Work> {
    let (tx, rx) = channel::<Work>();
    let link = link.clone();
    thread("stats", move || {
        let mut s = os::stats::Sampler::default();
        while let Ok(first) = rx.recv() {
            // Of several measurements the last one is enough.
            let mut last = None;
            for w in std::iter::once(first).chain(rx.try_iter()) {
                match w {
                    Work::Measure(ask) => last = Some(ask),
                    w => crate::hungry::work(w).into_iter().for_each(|m| link.send(m)),
                }
            }
            let Some(ask) = last else { continue };
            let now = s.sample(ask.disks, ask.disk_activity);
            let list = match ask.top {
                Some((m, keep)) => Some((m, s.top(Rows::MOST, m, &keep))),
                None => {
                    s.clear_top();
                    None
                }
            };
            link.send(Msg::Stats(now, list));
        }
    });
    tx
}

static APPS: AtomicU64 = AtomicU64::new(0);
/// What the user keeps in files, and what else is asked of Windows once.
#[derive(Default)]
pub struct Lists {
    pub user: String,
    pub portrait: Option<String>,
    pub todos: Vec<smooth_core::store::Todo>,
    pub own: Vec<smooth_core::store::OwnEvent>,
    pub stash: smooth_core::stash::Stash,
    pub screen: smooth_core::store::ScreenTime,
    pub habits: smooth_core::habits::Habits,
    pub folders: smooth_core::folders::Folders,
    pub memory: smooth_core::release::Memory,
    pub tips: smooth_core::tips::Memory,
    pub claude_ready: bool,
    pub autostart: bool,
    /// What Windows says about it in a package, and whether the other version is still there.
    pub starts: Option<os::package::Starts>,
    pub neighbour: bool,
    /// It could be installed, and none is.
    pub loose: bool,
    pub adrift: bool,
    pub backs: Vec<smooth_core::backdrop::Own>,
}
/// Which windows are open, and the bar of the last time.
pub type Open = (os::wins::Lister, Vec<os::wins::Win>);
/// The bar needs all of this, and all of it takes a while, so it is looked up beside the thread of the interface, which has
/// enough to do meanwhile.
pub struct Before {
    pub lists: Receiver<Lists>,
    pub open: Receiver<Open>,
    pub bar: Receiver<crate::kept::Bar>,
}
pub fn before() -> Before {
    let ((lists, a), (open, b), (bar, c)) = (channel(), channel(), channel());
    os::util::urgent_thread("open windows", move || {
        let lister = os::wins::Lister::default();
        let all = lister.list();
        let _ = open.send((lister, all));
    });
    os::util::urgent_thread("files", move || {
        use smooth_core::store::load;
        let _ = bar.send(crate::kept::read());
        let file = |name: &str| data_dir().join(name);
        let starts = crate::install::starts();
        let _ = lists.send(Lists {
            user: os::util::user_name(),
            portrait: os::util::session::portrait(),
            todos: load(&file("todos.json")),
            own: load(&file("events.json")),
            // Here, so that nothing has to be looked at when the list opens.
            stash: {
                let mut s = crate::sealed::load();
                s.judge(true);
                s
            },
            screen: load(&file("screen.json")),
            habits: load(&file("habits.json")),
            folders: load(&file("folders.json")),
            memory: load::<smooth_core::release::Memory>(&crate::update::memory_file()).renumbered(),
            tips: load(&file("tips.json")),
            claude_ready: crate::install::claude_ready(),
            autostart: starts.map_or_else(crate::install::autostart, |s| s.on()),
            starts,
            neighbour: crate::install::neighbour(),
            loose: crate::install::offered(),
            adrift: crate::install::adrift(),
            backs: smooth_core::backdrop::sound(load(&crate::backs::list())),
        });
    });
    Before { lists: a, open: b, bar: c }
}

/// Lists the open windows when asked. All of them have to be looked at, one by one, and while Windows moves some of them every
/// look takes its time.
pub fn windows(link: &Link) -> Sender<u64> {
    let (tx, rx) = channel::<u64>();
    let link = link.clone();
    os::util::urgent_thread("list of windows", move || {
        let lister = os::wins::Lister::default();
        while let Ok(first) = rx.recv() {
            let turn = rx.try_iter().last().unwrap_or(first);
            link.send(Msg::List(turn, lister.list()));
        }
    });
    tx
}

pub fn apps(link: &Link) {
    let link = link.clone();
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    thread("apps", move || {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        link.send(Msg::Pins(os::apps::taskbar_pins()));
        let mut v = os::apps::installed();
        let games = os::apps::steam();
        fn key(a: &os::apps::App) -> (&str, &str) {
            (&a.id, &a.name)
        }
        let shortcuts = smooth_core::tasks::steam_shortcuts(v.iter().map(key), games.iter().map(key));
        for (g, shortcut) in games.into_iter().zip(shortcuts) {
            // Keep the Start shortcut and let the manifest supply the game folder.
            if let Some(i) = shortcut {
                let a = &mut v[i];
                if a.id == g.id && a.place.is_empty() {
                    a.place = g.place;
                }
            } else {
                v.push(g);
            }
        }
        v.sort_by_cached_key(|a| a.name.chars().map(smooth_core::search::fold).collect::<String>());
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            link.send(Msg::Apps(v));
        }
    });
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}
pub fn describe(link: &Link, exe: String) {
    let link = link.clone();
    thread("name", move || {
        let name = os::wins::describe(&exe);
        link.send(Msg::Name(exe, name));
    });
}
pub fn recent(link: &Link) {
    let link = link.clone();
    thread("recent", move || link.send(Msg::Recent(os::apps::recent(6))));
}
/// What is pinned in the Start of Windows. Windows writes that down itself when it is asked to.
pub fn start_of_windows(link: &Link) {
    let link = link.clone();
    thread("start", move || link.send(Msg::StartOfWindows(os::apps::start_pins())));
}
/// What can be found without asking the index.
pub fn near(link: &Link, recent: bool) {
    let link = link.clone();
    thread("near", move || link.send(Msg::Near(os::files::near(recent))));
}
/// Once is enough: what Windows can do and its language change with a restart. It takes Windows seconds to say, so it is kept.
pub fn settings(link: &Link) {
    static READ: std::sync::Once = std::sync::Once::new();
    READ.call_once(|| {
        let link = link.clone();
        thread("settings", move || {
            use smooth_core::store::{load, save};
            let (file, now) = (crate::app::file("windows-settings.json"), os::settings::stamp());
            let (stamp, mut list): (String, Vec<_>) = load(&file);
            if stamp != now || list.is_empty() {
                list = os::settings::all();
                // Next time it is read again if it cannot be kept.
                let _ = save(&file, &(now, &list));
            }
            link.send(Msg::Settings(smooth_core::search::Catalog::new(list)));
        });
    });
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

static QUERY: AtomicU64 = AtomicU64::new(0);
pub fn files(link: &Link, query: String) {
    let link = link.clone();
    let turn = QUERY.fetch_add(1, SeqCst) + 1;
    thread("files", move || {
        // The newest of them. Which fit best is seen here.
        const MAX: usize = 40;
        // Something else may be typed in the meantime.
        let current = || QUERY.load(SeqCst) == turn;
        let say = |hits: &[os::files::Hit], all| link.send(Msg::Files(os::files::Found { query: query.clone(), hits: hits.to_vec(), all }));
        let (mut hits, mut all) = os::files::search(&query, MAX).unwrap_or_default();
        if !current() {
            return;
        }
        // Nothing takes the place of what is there before it is certain.
        if !hits.is_empty() {
            say(&hits, false);
        }
        // The rest is more work for the index, and only worth it once the fingers rest.
        std::thread::sleep(Duration::from_millis(150));
        for more in [os::files::accented, os::files::elsewhere] {
            if hits.len() < MAX && current() {
                let more = more(&query, MAX - hits.len());
                hits.extend(more.0);
                all &= more.1;
            }
        }
        if hits.is_empty() && current() {
            hits = os::files::alike(&query, MAX);
            // With another letter it may be something else.
            all = false;
        }
        if current() {
            say(&hits, all);
        }
    });
}

pub fn weather(link: &Link, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    let (link, turn) = (link.clone(), WEATHER.next());
    thread("weather", move || link.send(Msg::Weather(turn, os::web::get(&url).ok().and_then(|j| feeds::weather(&j)))));
}
/// Somebody is waiting for it.
pub fn read_picture(link: &Link, id: u64, path: String) {
    let link = link.clone();
    os::util::urgent_thread("read", move || {
        let bytes = crate::pictures::ours().read(&path).map_err(|e| os::ocr::Failed::Unreadable(e.to_string()));
        link.send(Msg::Read(id, bytes.and_then(|b| os::ocr::read(&b))));
    });
}
pub fn towns(link: &Link, name: &str) {
    // It knows `zh`, but not `zh-tw`.
    let lang = smooth_core::i18n::language_code().split('-').next().unwrap_or("en");
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language={lang}&name={}", smooth_core::search::encode(name));
    let (link, turn) = (link.clone(), TOWNS.next());
    thread("towns", move || link.send(Msg::Towns(turn, os::web::get(&url).map(|j| feeds::towns(&j)).unwrap_or_default())));
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    ics::ZONES.get_or_init(|| os::zones::changes);
    let (link, turn) = (link.clone(), CALENDARS.next());
    thread("calendars", move || {
        let today = Date::of(os::util::local_now());
        let dir = data_dir().join("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let (mut all, mut names) = (vec![], vec![]);
        for (feed, u) in urls.iter().enumerate() {
            let text = calendar(&copy_of(&dir, u), os::web::fetch(u, CALENDAR, Duration::from_secs(180)).ok());
            all.extend(ics::events(&text, today.add(-60), today.add(370), &to_local).into_iter().map(|e| ics::Event { feed, ..e }));
            names.push(ics::name(&text).unwrap_or_default());
        }
        all.sort_by_key(|e| e.start);
        link.send(Msg::Events(turn, all, names));
    });
}
/// Somebody's whole life may be in it, over many years.
const CALENDAR: usize = 48 << 20;
fn copy_of(dir: &std::path::Path, url: &str) -> PathBuf {
    dir.join(format!("{:016x}.ics", hash(url)))
}
/// What to read: the calendar as it came, or the copy of the last time if this is none or has no end.
fn calendar(copy: &std::path::Path, came: Option<Vec<u8>>) -> String {
    let came = came.map(|b| ics::text(&b)).filter(|t| t.to_ascii_uppercase().contains("BEGIN:VCALENDAR"));
    match came {
        Some(t) if ics::whole(&t) => {
            let _ = smooth_core::store::write_atomic(copy, t.as_bytes());
            t
        }
        t => std::fs::read(copy).map(|b| ics::text(&b)).ok().or(t).unwrap_or_default(),
    }
}
/// The copies of calendars that were removed go with them.
pub fn forget_calendars(urls: &[String]) {
    keep_only(&data_dir().join("calendars"), urls);
}
fn keep_only(dir: &std::path::Path, urls: &[String]) {
    let kept: Vec<PathBuf> = urls.iter().map(|u| copy_of(dir, u)).collect();
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if f.extension().is_some_and(|e| e == "ics") && !kept.contains(&f) {
            let _ = std::fs::remove_file(f);
        }
    }
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    let (link, turn) = (link.clone(), GITHUB.next());
    thread("github", move || {
        // Every profile has a year of days, so a page without any is another page, such as the one of a hotel's network.
        let days = os::web::get(&url).map(|t| feeds::contributions(&t)).unwrap_or_default();
        if !days.is_empty() {
            link.send(Msg::Github(turn, days));
        }
    });
}

/// Where the status line command leaves what Claude Code told it.
pub fn claude_file() -> PathBuf {
    data_dir().join("claude.json")
}
fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// A change to local sign-in state can mean a different account.
    pub codex_since: Option<i64>,
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// The Claude app writes its limits down here.
    pub claude: bool,
    /// Somebody has looked at all.
    pub read: bool,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
/// Whoever reads the threads of T3 Code. That happens every two seconds while something goes on there, so it is always the same
/// one, from the first time on.
#[derive(Default)]
pub struct Threads(Option<Sender<()>>);
impl Threads {
    pub fn ask(&mut self, link: &Link) {
        let tx = self.0.get_or_insert_with(|| {
            let (tx, rx) = channel();
            let link = link.clone();
            thread("agents", move || {
                let mut open = None;
                loop {
                    let wait = if open.is_some() { rx.recv_timeout(os::agents::Reader::LINGER) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
                    match wait {
                        Ok(()) => {
                            open = open.or_else(|| os::agents::root().map(os::agents::Reader::new));
                            let rows = open.as_mut().and_then(os::agents::Reader::read);
                            link.send(Msg::Agents(rows.map(|r| smooth_core::agents::agents(&r))));
                        }
                        Err(RecvTimeoutError::Timeout) => open = None,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            });
            tx
        });
        let _ = tx.send(());
    }
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &smooth_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("limits", move || {
        let f = claude_file();
        let app = claude_app_file();
        let claude = app.is_some();
        let mut all = vec![];
        if cfg.claude {
            all.extend(std::fs::read_to_string(&f).ok().and_then(|t| usage::claude(&t, age(&f)?)));
            all.extend(app.and_then(claude_app));
        }
        let home = cfg.codex.then(codex_home).flatten();
        let codex_since = home.as_ref().and_then(|p| age(&p.join("auth.json")));
        if let Some(home) = &home {
            all.extend(codex(home.join("sessions"), codex_since));
        }
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { codex_since, t3: files.map(|_| t3.iter().filter(|p| !p.windows.is_empty()).count()), claude, read: true, own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => fetched(s).map(|(t, at)| usage::own(&t, s, at)).unwrap_or_default(),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        // A slow custom source may have kept this worker alive across an account switch.
        if home.as_ref().and_then(|p| age(&p.join("auth.json"))) == codex_since {
            link.send(Msg::Limits(all, found));
        }
    });
}
/// A page, asked for at most every five minutes, and when it came. If it does not answer, that is the last one it gave.
fn fetched(url: &str) -> Option<(String, i64)> {
    type Kept = (String, Option<Instant>, Option<(String, i64)>);
    static KEPT: Mutex<Vec<Kept>> = Mutex::new(vec![]);
    let mut kept = KEPT.lock().unwrap();
    let i = kept.iter().position(|k| k.0 == url).unwrap_or_else(|| {
        kept.push((url.into(), None, None));
        kept.len() - 1
    });
    let k = &mut kept[i];
    if k.1.is_none_or(|t| t.elapsed().as_secs() >= 290) {
        k.1 = Some(Instant::now());
        if let Ok(t) = os::web::get(url) {
            k.2 = Some((t, os::util::now()));
        }
    }
    k.2.clone()
}
type Dated = (std::time::SystemTime, PathBuf);
/// In the folder of the Claude app: there is one for each edition of it, including MSIX packages.
fn claude_app_file() -> Option<Dated> {
    if os::util::guest() {
        return None;
    }
    let dir = |v: &str| std::env::var_os(v).map(PathBuf::from);
    claude_app_file_in(dir("LOCALAPPDATA").as_deref(), dir("APPDATA").as_deref())
}
fn claude_app_file_in(local: Option<&std::path::Path>, roaming: Option<&std::path::Path>) -> Option<Dated> {
    const NAME: &str = "plan-usage-history.json";
    let editions = local.into_iter().flat_map(|d| std::fs::read_dir(d.join("Claude-Data")).into_iter().flatten().flatten().map(|e| e.path()));
    let msix = local.into_iter().flat_map(|d| {
        std::fs::read_dir(d.join("Packages"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("claude_"))
            .map(|e| e.path().join(r"LocalCache\Roaming\Claude"))
    });
    let files = editions.chain(msix).chain(roaming.map(|d| d.join("Claude"))).map(|d| d.join(NAME));
    files.filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f))).max_by_key(|f| f.0)
}
fn claude_app(f: Dated) -> Option<Plan> {
    // It is written a few times an hour and looked at more often.
    static KEPT: Mutex<Option<(Dated, String)>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap();
    if kept.as_ref().is_none_or(|k| k.0 != f) {
        let text = std::fs::read_to_string(&f.1).ok()?;
        *kept = Some((f, text));
    }
    usage::claude_app(&kept.as_ref()?.1, os::util::now())
}
fn codex_home() -> Option<PathBuf> {
    if os::util::guest() {
        return None;
    }
    std::env::var_os("CODEX_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".codex")))
}
fn codex(root: PathBuf, since: Option<i64>) -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.truncate(12);
    // Nothing has to be read again while none of them has grown.
    type Seen = (Option<i64>, Vec<(PathBuf, u64)>);
    static KEPT: Mutex<Option<(Seen, Option<Plan>)>> = Mutex::new(None);
    let seen = (since, files.iter().map(|(_, f)| (f.clone(), f.metadata().map_or(0, |m| m.len()))).collect());
    let mut kept = KEPT.lock().unwrap();
    if let Some((_, plan)) = kept.as_ref().filter(|k| k.0 == seen) {
        return plan.clone();
    }
    let plan = usage::newest_codex(&files, since, |f| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.take(512 << 10).read_to_end(&mut b).ok()?;
        Some(b)
    });
    *kept = Some((seen, plan.clone()));
    plan
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height.
pub fn wallpaper(link: &Link, main: (i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>) {
    let link = link.clone();
    thread("wallpaper", move || {
        let small = os::wallpaper::pixels(&os::wallpaper::current(main.0, main.1), 320, 180);
        let accent = smooth_core::color::accent(&small.rgba());
        let blurred = screens
            .into_iter()
            .map(|(id, x, y, w, h)| {
                let mut p = os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / 8).max(1) as u32, (h / 8).max(1) as u32);
                p.blur(9);
                (id, p)
            })
            .collect();
        link.send(Msg::Wallpaper(small, accent, blurred));
    });
}

/// The middle of the wallpaper at a point of the desktop, `size` in pixels.
pub fn scene(link: &Link, screen: isize, at: (i32, i32), size: (u32, u32)) {
    let link = link.clone();
    thread("scene", move || {
        let strip = os::wallpaper::strip(&os::wallpaper::current(at.0, at.1), size.0, size.1);
        link.send(Msg::Scene(screen, strip.and_then(|p| smooth_core::cover::ends(&p.bgra, p.w as usize, p.h as usize).map(|e| (p, e)))));
    });
}

/// Let the user choose a picture for an app.
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file(smooth_core::i18n::tr("Picture"), windows::core::w!("*.png;*.ico;*.jpg;*.jpeg;*.webp;*.bmp")) {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}
/// Ask for the file Bridge has saved, and work out its fingerprint. It is only read, and never kept.
pub fn exchanges(link: &Link, domain: String) {
    let link = link.clone();
    thread("exchanges", move || {
        let found = os::mail::exchanges(&domain);
        link.send(Msg::Exchanges(domain, found));
    });
}
pub fn certificate(link: &Link) {
    let link = link.clone();
    thread("certificate", move || {
        let file = crate::pick::file(smooth_core::i18n::tr("Certificate"), windows::core::w!("*.cer;*.crt;*.pem"));
        link.send(Msg::Certificate(file.map(|path| {
            use std::io::Read;
            let mut bytes = vec![];
            // No certificate is as long as this; whatever is gets cut off and does not count.
            std::fs::File::open(path).ok()?.take(64 * 1024).read_to_end(&mut bytes).ok()?;
            smooth_core::guide::certificate(&bytes).map(|c| os::util::sha256(&c)).filter(|sum| sum.len() == 64)
        })));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_login_code_does_not_wait_for_a_screenshot() {
        let (tx, rx) = channel();
        let mut all = vec![Copying::Look];
        let step = Duration::from_millis(40);
        let begun = Instant::now();
        tx.send(Copying::Look).unwrap();
        assert!(rests(&rx, &mut all, step) && begun.elapsed() >= step && all.len() == 2, "being told once more is no reason to hurry");
        let begun = Instant::now();
        tx.send(Copying::Put("123456".into(), true)).unwrap();
        assert!(!rests(&rx, &mut all, Duration::from_secs(5)) && begun.elapsed() < Duration::from_secs(1));
        assert!(matches!(all.last(), Some(Copying::Put(t, true)) if t == "123456"));
        // It is there already, so there is no wait at all.
        assert!(!rests(&rx, &mut all, Duration::from_secs(5)) && begun.elapsed() < Duration::from_secs(1));
    }
    #[test]
    fn a_calendar_keeps_its_last_whole_copy() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-ics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (one, two) = ("https://one/a.ics".to_string(), "https://two/b.ics".to_string());
        let copy = copy_of(&dir, &one);
        let whole = "BEGIN:VCALENDAR\nX-WR-CALNAME:Café\nEND:VCALENDAR\n";
        // Broken, but better than nothing. It is not kept.
        assert_eq!(calendar(&copy, Some(b"BEGIN:VCALENDAR\n".to_vec())), "BEGIN:VCALENDAR\n");
        assert!(!copy.exists());
        assert_eq!(calendar(&copy, Some(whole.into())), whole);
        for worse in [None, Some(b"<html>Sign in to the hotel</html>".to_vec()), Some(b"BEGIN:VCALENDAR\nX-WR-CAL".to_vec())] {
            assert_eq!(calendar(&copy, worse), whole);
        }
        calendar(&copy_of(&dir, &two), Some(whole.into()));
        keep_only(&dir, std::slice::from_ref(&two));
        assert!(!copy.exists() && copy_of(&dir, &two).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn claude_app_file_finds_msix_and_picks_newest() {
        let base = std::env::temp_dir().join(format!("buttersmooth-claude-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let local = base.join("Local");
        let roaming = base.join("Roaming");
        let old = roaming.join("Claude");
        let msix = local.join("Packages").join("Claude_pzs8sxrjxfjjc").join("LocalCache").join("Roaming").join("Claude");
        let other = local.join("Packages").join("Other_abc").join("LocalCache").join("Roaming").join("Claude");
        for d in [&old, &msix, &other] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(old.join("plan-usage-history.json"), "{}").unwrap();
        // Ensure a distinct newer timestamp for the MSIX file.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let expected = msix.join("plan-usage-history.json");
        std::fs::write(&expected, "{}").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(other.join("plan-usage-history.json"), "{}").unwrap();

        let found = claude_app_file_in(Some(&local), Some(&roaming)).map(|(_, p)| p);
        assert_eq!(found, Some(expected));

        let _ = std::fs::remove_dir_all(&base);
    }
}
