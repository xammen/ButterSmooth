//! Notification-area icons. Programs send them to whatever window is called `Shell_TrayWnd`;
//! this one stands in front of Explorer's, keeps a copy, and passes every message on.
use crate::before;
use crate::image::{self, Pixels};
use crate::util::{hwnd, id, text};
use crate::Post;
use smooth_core::config::tray_key;
use smooth_core::progress::{self, Load, Loads};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

mod ends;
mod legacy;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Icon {
    pub hwnd: isize,
    pub uid: u32,
    guid: u128,
    /// Window handles, list positions and tooltips can all change during a session.
    pub pin_key: String,
    pub tip: String,
    pub image: Option<std::sync::Arc<Pixels>>,
    pub hidden: bool,
    callback: u32,
    version: u32,
    /// Its words are to be shown the usual way, although it is of the kind that may show something of its own.
    words: bool,
}

impl Icon {
    /// One that was there the last time. Its program will send it again; until then there is nobody to click on.
    pub fn kept(pin_key: String, image: Pixels) -> Icon {
        Icon { pin_key, image: Some(Arc::new(image)), ..Default::default() }
    }
    fn matches(&self, guid: u128, hwnd: isize, uid: u32) -> bool {
        if guid != 0 {
            self.guid == guid
        } else {
            self.guid == 0 && self.hwnd == hwnd && self.uid == uid
        }
    }
    pub fn is_kept(&self) -> bool {
        self.hwnd == 0
    }
    pub fn available(&self) -> bool {
        !self.hidden && !self.of_windows() && self.image.is_some()
    }

    /// Volume, network, battery and notifications, which Windows itself puts there.
    pub fn of_windows(&self) -> bool {
        (0x7820_AE73..=0x7820_AE76).contains(&(self.guid as u32))
    }
}

fn pin_key(r: &Request, by_guid: bool) -> String {
    if by_guid {
        return format!("guid:{:032x}", r.guid);
    }
    let h = hwnd(r.hwnd);
    if let Some(path) = crate::util::process_path(crate::wins::pid(h)) {
        return tray_key(&format!("app:{}", crate::util::file_stem(&path).to_lowercase()), r.uid);
    }
    // A higher-integrity process may not allow a query for its executable.
    let mut name = [0u16; 256];
    let len = unsafe { GetClassNameW(h, &mut name) };
    tray_key(&format!("class:{}", String::from_utf16_lossy(&name[..len as usize])), r.uid)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// This host is in front now, and has all there is from the copy before this one, or has asked for it.
    Here,
    Icons(Vec<Icon>),
    /// The small pictures programs put on their taskbar buttons, most often a number, by window.
    Badges(Badges),
    /// How far programs are, by window, and which windows have ended well since the last time.
    Progress(BTreeMap<isize, Load>, Vec<isize>),
    /// An old-style balloon: icon owner, title, text.
    Balloon {
        hwnd: isize,
        title: String,
        body: String,
        /// Unknown when it was there before us.
        icon: Option<Icon>,
    },
}

pub type Badges = HashMap<isize, Arc<Pixels>>;

/// One request to add, change or remove an icon, as it travels between processes.
#[derive(Clone, Debug, PartialEq)]
struct Request {
    what: u32,
    hwnd: isize,
    uid: u32,
    flags: u32,
    callback: u32,
    hicon: isize,
    tip: String,
    state: u32,
    mask: u32,
    info: String,
    version: u32,
    title: String,
    guid: u128,
}
impl Request {
    /// The GUID, if it says that it names its icon by one.
    fn named(&self) -> u128 {
        if self.flags & NIF_GUID.0 != 0 {
            self.guid
        } else {
            0
        }
    }
}
fn parse(b: &[u8]) -> Option<Request> {
    let u = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let s = |at: usize, n: usize| b.get(at..at + n * 2).map(|x| text(&x.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())).unwrap_or_default();
    if u(0)? != 0x3475_3423 {
        return None;
    }
    const N: usize = 8;
    Some(Request {
        what: u(4)?,
        // Handles travel as 32 bits and are sign-extended.
        hwnd: u(N + 4)? as i32 as isize,
        uid: u(N + 8)?,
        flags: u(N + 12)?,
        callback: u(N + 16)?,
        hicon: u(N + 20)? as i32 as isize,
        tip: s(N + 24, 128),
        state: u(N + 280).unwrap_or(0),
        mask: u(N + 284).unwrap_or(0),
        info: s(N + 288, 256),
        version: u(N + 800).unwrap_or(0),
        title: s(N + 804, 64),
        guid: b.get(N + 936..N + 952).map_or(0, |x| u128::from_le_bytes(x.try_into().unwrap())),
    })
}

/// The icon clicked last and its place on screen.
struct Clicked {
    hwnd: isize,
    uid: u32,
    guid: u128,
    place: RECT,
}
static CLICKED: Mutex<Option<Clicked>> = Mutex::new(None);

/// A program asks where its icon is (`Shell_NotifyIconGetRect`), often to put a menu there. It asks
/// twice, for the corner and for the size. Explorer would name a place on its hidden taskbar.
/// Only the icon clicked last is known. Questions about others still go to Explorer.
fn whereabouts(b: &[u8], clicked: &Clicked) -> Option<isize> {
    let u = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    if u(0)? != 0x3475_3423 {
        return None;
    }
    let guid = u128::from_le_bytes(b.get(24..40)?.try_into().unwrap());
    let same = if guid != 0 { guid == clicked.guid } else { (u(16)? as i32 as isize, u(20)?) == (clicked.hwnd, clicked.uid) };
    let (x, y) = match u(4)? {
        1 => (clicked.place.left, clicked.place.top),
        2 => (clicked.place.right - clicked.place.left, clicked.place.bottom - clicked.place.top),
        _ => return None,
    };
    same.then_some(((y as i16 as i32) << 16 | x as u16 as i32) as isize)
}

const ADD: u32 = 0;
const MODIFY: u32 = 1;
const DELETE: u32 = 2;
const SETVERSION: u32 = 4;

/// Apply a request. Returns whether the list changed, or `None` if there was no such icon.
fn apply(list: &mut Vec<Icon>, r: &Request, image: impl Fn(isize) -> Option<Pixels>) -> Option<bool> {
    let guid = r.named();
    // A program may have an icon named by GUID and one by number, with the same number in both. Only when a change fits none
    // of them is it for the one whose GUID was left out this time.
    let same = |i: &Icon| guid == 0 && r.what != ADD && (i.hwnd, i.uid) == (r.hwnd, r.uid);
    let at = list.iter().position(|i| i.matches(guid, r.hwnd, r.uid)).or_else(|| list.iter().position(same));
    match r.what {
        DELETE => at.map(|i| {
            list.remove(i);
            true
        }),
        SETVERSION => at.map(|i| {
            // Clicks are sent from a copy of the list, which has to learn it too.
            std::mem::replace(&mut list[i].version, r.version) != r.version
        }),
        ADD | MODIFY => {
            if r.what == MODIFY && at.is_none() {
                return None;
            }
            let i = at.unwrap_or_else(|| {
                list.push(Icon { hwnd: r.hwnd, uid: r.uid, guid, pin_key: pin_key(r, guid != 0), ..Default::default() });
                list.len() - 1
            });
            let before = list[i].clone();
            let o = &mut list[i];
            // A program that names its icon by GUID may leave its window out of later requests.
            // Keep the one we know, or the icon is taken for dead and removed.
            if r.hwnd != 0 {
                (o.hwnd, o.uid) = (r.hwnd, r.uid);
            }
            if r.flags & NIF_MESSAGE.0 != 0 {
                o.callback = r.callback;
            }
            if r.flags & NIF_TIP.0 != 0 {
                o.tip = r.tip.clone();
                o.words = r.flags & NIF_SHOWTIP.0 != 0;
            }
            if r.flags & NIF_ICON.0 != 0 {
                if let Some(p) = image(r.hicon) {
                    if o.image.as_deref() != Some(&p) {
                        o.image = Some(p.into());
                    }
                }
            }
            if r.flags & NIF_STATE.0 != 0 && r.mask & NIS_HIDDEN.0 != 0 {
                o.hidden = r.state & NIS_HIDDEN.0 != 0;
            }
            Some(before != list[i] || at.is_none())
        }
        _ => Some(false),
    }
}

/// A program that was running before us sent its icon to Explorer, and may from then on only change it. Such a change can say
/// all there is to know, and then the icon is taken over.
fn adopt(list: &mut Vec<Icon>, r: &Request, image: impl Fn(isize) -> Option<Pixels>) -> bool {
    let all = NIF_MESSAGE.0 | NIF_ICON.0;
    r.hwnd != 0 && r.flags & all == all && apply(list, &Request { what: ADD, ..r.clone() }, image) == Some(true)
}

/// Which of these icons only have another picture or other words than before. `None` if they are not the same ones in the
/// same places any more. Some programs draw theirs anew twenty times a second, and that must not cost a whole bar each time.
pub fn redrawn(was: &[Icon], now: &[Icon]) -> Option<Vec<usize>> {
    let alike = |a: &Option<Arc<Pixels>>, b: &Option<Arc<Pixels>>| a.as_ref().zip(b.as_ref()).is_some_and(|(a, b)| Arc::ptr_eq(a, b) || a == b);
    let mut all = vec![];
    for (i, (a, b)) in was.iter().zip(now).enumerate() {
        if a == b {
            continue;
        }
        if a.image.is_some() != b.image.is_some() || (Icon { image: b.image.clone(), tip: b.tip.clone(), ..a.clone() }) != *b {
            return None;
        }
        if a.tip != b.tip || !alike(&a.image, &b.image) {
            all.push(i);
        }
    }
    (was.len() == now.len()).then_some(all)
}

/// So often a picture that moves is passed on while it is in sight. Some programs have a new one fifty times a second, for
/// something as large as a letter, and each of them is painted on every screen.
const PACE: Duration = Duration::from_millis(60);
/// And while nobody sees it: whoever then opens the list gets the last one at once.
const UNSEEN: Duration = Duration::from_millis(1000);

/// Which icons can be seen: all of them, or these. Before anybody has said so it is all.
static SIGHT: Mutex<(bool, Vec<String>)> = Mutex::new((true, vec![]));
/// Say so. What was held back for being out of sight comes now.
pub fn in_sight(all: bool, pins: &[String]) {
    *SIGHT.lock().unwrap() = (all, pins.to_vec());
    let h = WINDOW.load(SeqCst);
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_TIMER, WPARAM(LATE), LPARAM(0)) };
    }
}

/// What the interface has been told of the icons, and when.
#[derive(Default)]
pub struct Told(Vec<Icon>, Option<Instant>);
impl Told {
    /// How long these may wait until they are passed on. `None`: it knows them already. An icon that comes, goes or is to be
    /// clicked in another way does not wait.
    pub fn due(&self, now: &[Icon]) -> Option<Duration> {
        let Some(news) = redrawn(&self.0, now) else { return Some(Duration::ZERO) };
        let sight = SIGHT.lock().unwrap();
        let seen = |i: &usize| sight.0 || sight.1.contains(&now[*i].pin_key);
        let pace = if news.iter().any(seen) { PACE } else { UNSEEN };
        (!news.is_empty()).then(|| self.1.map_or(Duration::ZERO, |t| pace.saturating_sub(t.elapsed())))
    }
    pub fn tell(&mut self, now: &[Icon]) -> Event {
        *self = Told(now.to_vec(), Some(Instant::now()));
        Event::Icons(now.to_vec())
    }
}

/// Keep the badge of a window, or take it away. Returns whether anything changed.
fn put_badge(all: &mut Badges, window: isize, image: Option<Pixels>) -> bool {
    match image {
        Some(p) if all.get(&window).is_some_and(|old| **old == p) => false,
        Some(p) => {
            all.insert(window, p.into());
            true
        }
        None => all.remove(&window).is_some(),
    }
}

/// While Explorer's window is in front, icons go there and never reach us. Afterwards the programs without an
/// icon here are asked again. Those that have one are left alone: they would take it away and add it again.
fn without_icon(windows: impl IntoIterator<Item = isize>, icons: &[Icon], pid: impl Fn(isize) -> u32) -> Vec<isize> {
    let known: Vec<u32> = icons.iter().map(|i| pid(i.hwnd)).chain([std::process::id()]).collect();
    windows.into_iter().filter(|w| !known.contains(&pid(*w))).collect()
}

/// How often each window was asked for its icon. Most programs never had one, so there has to be an end to it. What is new
/// since is asked like any other.
#[derive(Default)]
struct Asked(HashMap<isize, u8>);
const TRIES: u8 = 5;
impl Asked {
    /// May this one be asked once more?
    fn again(&mut self, w: isize) -> bool {
        let n = self.0.entry(w).or_default();
        let more = *n < TRIES;
        *n += more as u8;
        more
    }
    /// `windows` are all there are; the others are forgotten.
    fn missing(&mut self, windows: Vec<isize>, icons: &[Icon], pid: impl Fn(isize) -> u32) -> Vec<isize> {
        let there: HashSet<isize> = windows.iter().copied().collect();
        self.0.retain(|w, _| there.contains(w));
        without_icon(windows, icons, pid).into_iter().filter(|w| self.again(*w)).collect()
    }
}

/// Icons may have gone to Explorer, and their programs are still to be asked.
#[derive(Default)]
struct Missed {
    owed: bool,
    asked: Option<Instant>,
    times: u32,
}
/// How long to wait before asking again: ten seconds, then twice as long each time, for one that never lets us stay in front.
const APART: u64 = 10;
impl Missed {
    fn away(&mut self) {
        self.owed = true;
    }
    fn due(&mut self, in_front: bool, now: Instant) -> bool {
        let since = self.asked.map(|t| now.saturating_duration_since(t).as_secs());
        if since.is_some_and(|s| s > APART << 7) {
            self.times = 0;
        }
        let due = self.owed && in_front && since.is_none_or(|s| s >= APART << self.times.min(6));
        if due {
            *self = Missed { owed: false, asked: Some(now), times: self.times + 1 };
        }
        due
    }
}

struct Host {
    missed: Missed,
    asked: Asked,
    /// How many of `CALLS` are over.
    calls: usize,
    /// The programs whose icons are here, and the windows of the icons when that was looked at.
    ends: ends::Ends,
    known: Vec<isize>,
    bar: Option<isize>,
    icons: Vec<Icon>,
    told: Told,
    badges: Badges,
    loads: Loads,
    /// When the interface last heard of them.
    loaded: Option<Instant>,
    post: Post<Event>,
}
impl Host {
    /// Icons came or went.
    fn count(&mut self, h: HWND) {
        if self.icons.iter().map(|i| i.hwnd).eq(self.known.iter().copied()) {
            return;
        }
        // A program may have made its window anew and left the icon of the old one.
        if self.icons.iter().any(|i| !self.known.contains(&i.hwnd)) {
            again(h, true);
        }
        self.known = self.icons.iter().map(|i| i.hwnd).collect();
        let mut pids: Vec<u32> = self.known.iter().map(|w| crate::wins::pid(hwnd(*w))).filter(|p| *p != 0).collect();
        pids.sort_unstable();
        pids.dedup();
        self.ends.of(&pids, h);
    }
    /// Say how far everybody is, now or as soon as it is time. `h` is a window of this thread that hears its timers.
    fn load_on(&mut self, h: HWND) -> Option<(Post<Event>, Event)> {
        let wait = self.loaded.map_or(Duration::ZERO, |t| progress::PACE.saturating_sub(t.elapsed()));
        if !wait.is_zero() {
            unsafe { SetTimer(Some(h), LOADED, wait.as_millis() as u32 + 1, None) };
            return None;
        }
        self.loaded = Some(Instant::now());
        // Whoever dies half way does not say so, and has no icon by which it would be missed.
        again(hwnd(WINDOW.load(SeqCst)), true);
        let (all, done) = self.loads.tell();
        Some((self.post.clone(), Event::Progress(all, done)))
    }
    /// Pass the icons on if there is anything new about them, now or as soon as it is time.
    fn pass_on(&mut self, h: HWND) -> Option<(Post<Event>, Event)> {
        let wait = self.told.due(&self.icons)?;
        if wait.is_zero() {
            return Some((self.post.clone(), self.told.tell(&self.icons)));
        }
        // Whatever comes until then goes with it.
        unsafe { SetTimer(Some(h), LATE, wait.as_millis() as u32 + 1, None) };
        None
    }
}
/// Look again every two seconds from now on, or no more. Only while something waits for it: whoever comes in front, or ends, is
/// reported.
fn again(h: HWND, on: bool) {
    thread_local!(static ON: Cell<bool> = const { Cell::new(false) });
    // To set it anew each time would put it off for ever.
    if !h.is_invalid() && ON.replace(on) != on {
        unsafe {
            if on {
                SetTimer(Some(h), RAISE, 2000, None);
            } else {
                let _ = KillTimer(Some(h), RAISE);
            }
        }
    }
}
thread_local!(static HOST: RefCell<Option<Host>> = const { RefCell::new(None) });
static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Explorer's taskbar. Every message that is passed on goes there, some hundred a second, and looking for it means to ask
/// Windows for the program of each window, so it is only looked for when the one known is gone.
fn explorer() -> Option<HWND> {
    #[cfg(test)]
    if let Some(h) = tests::stand_in() {
        return Some(h);
    }
    thread_local!(static KNOWN: Cell<(isize, u32)> = const { Cell::new((0, 0)) });
    let (known, whose) = KNOWN.get();
    // A handle can be given to somebody else's window later on.
    if known != 0 && crate::wins::pid(hwnd(known)) == whose {
        return Some(hwnd(known));
    }
    let h = crate::taskbar::explorer_bars().into_iter().next();
    // While Explorer starts, the taskbar of another screen may be there before the first one.
    let first = h.filter(|h| crate::wins::class(*h) == "Shell_TrayWnd");
    KNOWN.set(first.map_or((0, 0), |h| (id(h), crate::wins::pid(h))));
    h
}
/// Explorer sends this to whichever window is called `Shell_TrayWnd` while it starts its taskbar.
/// Forwarded with `SendMessage`, Explorer runs the startup inside our synchronous send and
/// aborts; posted, Explorer handles it in its own loop, as it expects.
const START_TASKBAR: u32 = 0x574;
fn forward(m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(h) = explorer() else { return LRESULT(0) };
    if m == START_TASKBAR {
        let _ = unsafe { PostMessageW(Some(h), m, w, l) };
        return LRESULT(0);
    }
    pass(h, m, w, l)
}
fn pass(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    heard(h, m, w, l).unwrap_or_default()
}
fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let mut out = 0usize;
    let there = unsafe { SendMessageTimeoutW(h, m, w, l, SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 1500, Some(&mut out)) }.0 != 0;
    there.then_some(LRESULT(out as isize))
}

/// Some programs ask the taskbar the same thing with every picture they draw, a game 360 times a second, and wait for each answer.
/// Explorer is asked again when the last one is this old.
const FRESH: Duration = Duration::from_millis(100);
/// Whether somebody may be disturbed now (`SHQueryUserNotificationState`).
const BUSY: u32 = WM_USER + 239;
/// Which message, and all it says.
type Question = (u32, [u8; 64]);
/// What is asked, if asking changes nothing and the answer is all there is to it.
fn question(m: u32, w: WPARAM, l: LPARAM, data: Option<(usize, &[u8])>) -> Option<Question> {
    let mut all = [0; 64];
    let says = match (m, data) {
        (BUSY, _) if w.0 == 0 && l.0 == 0 => &[],
        (WM_COPYDATA, Some((3, b))) => b,
        // `SHAppBarMessage`. Where the taskbar is goes into the memory of whoever asks, and nobody here opens another program,
        // least of all a game.
        (WM_COPYDATA, Some((0, b))) if matches!(u32::from_le_bytes(b.get(40..44)?.try_into().unwrap()), ABM_GETSTATE | ABM_GETAUTOHIDEBAR | ABM_GETAUTOHIDEBAREX) => b,
        _ => return None,
    };
    all.get_mut(..says.len())?.copy_from_slice(says);
    Some((m + data.map_or(0, |d| d.0 as u32), all))
}
/// Windows Terminal asks whether a bar that hides itself waits at the edge, and leaves a gap for it when maximised. Explorer then names its
/// own taskbar, which is set to hide while it is `ours` to stand in for and never comes back there. Bars of other programs do.
fn without_hidden(q: &Question, answer: LRESULT, ours: bool, bars: impl FnOnce() -> Vec<HWND>) -> LRESULT {
    let message = u32::from_le_bytes([q.1[40], q.1[41], q.1[42], q.1[43]]);
    let asked = q.0 == WM_COPYDATA && matches!(message, ABM_GETAUTOHIDEBAR | ABM_GETAUTOHIDEBAREX);
    // Only the lower half of a handle counts, and an answer may bring no more along.
    if asked && ours && answer.0 != 0 && bars().iter().any(|b| id(*b) as u32 == answer.0 as u32) {
        return LRESULT(0);
    }
    answer
}
thread_local!(static ANSWERS: RefCell<Vec<(Question, Instant, LRESULT)>> = const { RefCell::new(vec![]) });
/// The answer of Explorer to a question, or what it said a moment ago.
fn ask(q: Question, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let known = ANSWERS.with_borrow_mut(|all| {
        all.retain(|a| a.1.elapsed() < FRESH);
        all.iter().find(|a| a.0 == q).map(|a| a.2)
    });
    known.unwrap_or_else(|| {
        let (at, Some(answer)) = (Instant::now(), explorer().and_then(|h| heard(h, m, w, l))) else { return LRESULT(0) };
        let answer = without_hidden(&q, answer, crate::taskbar::is_ours(), crate::taskbar::explorer_bars);
        ANSWERS.with_borrow_mut(|all| all.push((q, at, answer)));
        answer
    })
}

/// Programs look on the first taskbar for the window that keeps the list of tasks. Without it `ITaskbarList` refuses to
/// work at all, which some programs do not survive.
const TASKS: PCWSTR = w!("TaskbandHWND");
/// `ITaskbarList3::SetOverlayIcon`: a window and its icon. Not documented; from the notes of ManagedShell.
const OVERLAY: u32 = WM_USER + 79;

/// Explorer's own list of tasks. It has a new one whenever it starts again.
fn real_tasks() -> Option<HWND> {
    if let Some(h) = heir() {
        let theirs = unsafe { GetPropW(h, TASKS) };
        return (!theirs.is_invalid()).then_some(HWND(theirs.0));
    }
    thread_local!(static KNOWN: Cell<isize> = const { Cell::new(0) });
    let known = hwnd(KNOWN.get());
    unsafe {
        if IsWindow(Some(known)).as_bool() {
            return Some(known);
        }
        let real = GetPropW(explorer()?, TASKS);
        KNOWN.set(real.0 as isize);
        (!real.is_invalid()).then_some(HWND(real.0))
    }
}

/// Stands in for Explorer's list of tasks: looks at the badges and passes everything on, so Explorer has them too.
unsafe extern "system" fn tasks_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_TIMER && w.0 == LOADED {
            let _ = KillTimer(Some(h), LOADED);
            if let Some((p, e)) = HOST.with_borrow_mut(|host| host.as_mut()?.load_on(h)) {
                p(e);
            }
            return LRESULT(0);
        }
        if m < WM_USER {
            return DefWindowProcW(h, m, w, l);
        }
        if matches!(m, progress::VALUE | progress::STATE) {
            // Some report a hundred times a second. Those who do not wait for an answer do not have us wait for one either.
            let news = HOST.with_borrow_mut(|host| {
                let host = host.as_mut()?;
                let there = IsWindow(Some(HWND(w.0 as _))).as_bool();
                (there && host.loads.hear(m, w.0 as isize, l.0)).then(|| host.load_on(h)).flatten()
            });
            if let Some((p, e)) = news {
                p(e);
            }
            if !InSendMessage().as_bool() {
                if let Some(real) = real_tasks() {
                    let _ = PostMessageW(Some(real), m, w, l);
                }
                return LRESULT(0);
            }
        }
        if m == OVERLAY {
            // The icon belongs to the program and may be gone once it has its answer.
            let image = if l.0 != 0 && wanted() { image::from_hicon(HICON(l.0 as _)) } else { None };
            let news = HOST.with_borrow_mut(|host| {
                let host = host.as_mut()?;
                put_badge(&mut host.badges, w.0 as isize, image).then(|| (host.post.clone(), host.badges.clone()))
            });
            if let Some((p, b)) = news {
                p(Event::Badges(b));
            }
        }
        real_tasks().map_or(LRESULT(0), |real| pass(real, m, w, l))
    }
}
/// "Show badges on taskbar apps" in the settings of Windows.
fn wanted() -> bool {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    crate::util::reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "TaskbarBadges") != Some(0)
}

const RAISE: usize = 1;
/// The icons that were held back are due.
const LATE: usize = 2;
/// It is time to say how far programs are.
const LOADED: usize = 4;
/// Those without an icon are asked once more.
const CALL: usize = 3;
/// Not every program hears the first call, above all while Windows is still starting. Seconds between the ones after it.
const CALLS: [u32; 3] = [3, 12, 40];

/// Windows of other programs that may have an icon. Many keep it in a window that only takes messages, which no broadcast
/// reaches. Explorer has none that we would miss.
fn owners() -> Vec<isize> {
    let mut all = crate::wins::all();
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(Some(HWND_MESSAGE), last, None, None) } {
        all.push(h);
        last = Some(h);
        // The order can change while we walk through it.
        if all.len() > 20_000 {
            break;
        }
    }
    let shell = explorer().map(crate::wins::pid);
    all.into_iter().filter(|h| Some(crate::wins::pid(*h)) != shell).map(id).collect()
}

fn needs_icons(previous: &mut Option<isize>, current: Option<isize>, in_front: bool) -> bool {
    if !in_front || current.is_none() || current == *previous {
        return false;
    }
    *previous = current;
    true
}

/// All programs are to send their icons, or only what they show on their buttons. One after the other and not in one
/// broadcast: some hundred windows hear it, many programs then draw their icons anew, and at the same moment that is felt.
fn ask_for_icons(all: bool) {
    crate::trace::late(if all { "all programs are asked for their icons (TaskbarCreated)" } else { "all programs are asked for their badges" });
    crate::util::urgent_thread("asker", move || unsafe {
        let mut to: Vec<HWND> = vec![];
        let _ = EnumWindows(Some(note), LPARAM(&mut to as *mut _ as isize));
        // WPF sets the badges again when it hears of a new button; others wait until theirs changes.
        let what = [RegisterWindowMessageW(w!("TaskbarCreated")), RegisterWindowMessageW(w!("TaskbarButtonCreated"))];
        for m in &what[!all as usize..] {
            for some in to.chunks(4) {
                for h in some {
                    let _ = SendNotifyMessageW(*h, *m, WPARAM(0), LPARAM(0));
                }
                std::thread::sleep(Duration::from_millis(4));
            }
        }
    });
}
/// Only these windows are to send their icons.
fn ask_some(to: Vec<isize>) {
    if to.is_empty() {
        return;
    }
    crate::trace::late(&format!("{} windows of programs without an icon are asked for one", to.len()));
    crate::util::urgent_thread("asker", move || unsafe {
        let what = RegisterWindowMessageW(w!("TaskbarCreated"));
        for some in to.chunks(4) {
            for h in some {
                let _ = SendNotifyMessageW(hwnd(*h), what, WPARAM(0), LPARAM(0));
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    });
}
unsafe extern "system" fn note(h: HWND, all: LPARAM) -> BOOL {
    unsafe { &mut *(all.0 as *mut Vec<HWND>) }.push(h);
    true.into()
}

/// The host of the next copy, once that has everything. Whatever still arrives here is for that one.
static HEIR: AtomicIsize = AtomicIsize::new(0);
fn heir() -> Option<HWND> {
    let h = hwnd(HEIR.load(SeqCst));
    (!h.is_invalid() && unsafe { IsWindow(Some(h)) }.as_bool()).then_some(h)
}
/// Sent to the host of the copy before: this window takes over. Answered with 1 when it has been given everything.
/// `old`: to one before 0.1.0.
fn succeed(old: bool) -> u32 {
    unsafe { RegisterWindowMessageW(if old { before::TRAY_FOLLOWS } else { w!("ButterSmoothTrayHandover") }) }
}
/// What `WM_COPYDATA` says about it. Nobody else uses that number.
const LEGACY: usize = 0x534d_5452;
/// The host of the copy before this one, if that is still there.
/// And whether it is one before 0.1.0.
fn elder() -> Option<(HWND, bool)> {
    let (me, mut after) = (std::process::id(), None);
    while let Ok(h) = unsafe { FindWindowExW(None, after, w!("Shell_TrayWnd"), None) } {
        let pid = crate::wins::pid(h);
        let mark = [OURS, before::TRAY].iter().position(|mark| !unsafe { GetPropW(h, *mark) }.is_invalid());
        if let Some(n) = mark.filter(|_| pid != me) {
            return Some((h, n == 1));
        }
        after = Some(h);
    }
    None
}
/// The mark on a host of ours.
const OURS: PCWSTR = w!("ButterSmoothTray");
/// The next copy is gone before it was ready: everything is ours again.
pub fn come_back() {
    look();
}
/// Something of Explorer's may be in front of us, or its taskbar is another one.
pub(crate) fn look() {
    let h = WINDOW.load(SeqCst);
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_TIMER, WPARAM(RAISE), LPARAM(0)) };
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if let Some(next) = heir() {
            match m {
                WM_COPYDATA | WM_USER..0xC000 => return pass(next, m, w, l),
                WM_TIMER => return LRESULT(0),
                _ => {}
            }
        }
        match m {
            _ if m >= 0xC000 && m == succeed(false) => {
                let all = HOST.with_borrow(|host| host.as_ref().map(|host| legacy::write(&host.icons, &host.badges)));
                let Some(all) = all else { return LRESULT(0) };
                let c = COPYDATASTRUCT { dwData: LEGACY, cbData: all.len() as u32, lpData: all.as_ptr() as _ };
                if pass(HWND(w.0 as _), WM_COPYDATA, WPARAM(h.0 as usize), LPARAM(&c as *const _ as isize)).0 != 1 {
                    return LRESULT(0);
                }
                HEIR.store(w.0 as isize, SeqCst);
                // In case that one does not live.
                again(h, true);
                LRESULT(1)
            }
            WM_COPYDATA => {
                let c = &*(l.0 as *const COPYDATASTRUCT);
                if c.dwData == LEGACY {
                    if c.lpData.is_null() || elder().is_none_or(|e| e.0 .0 as usize != w.0) {
                        crate::trace::late("    icons of somebody else are not taken");
                        return LRESULT(0);
                    }
                    let Some((icons, badges)) = legacy::read(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize)) else {
                        crate::trace::late(&format!("    the icons of the copy before cannot be read, {} bytes", c.cbData));
                        return LRESULT(0);
                    };
                    let news = HOST.with_borrow_mut(|host| {
                        let host = host.as_mut()?;
                        (host.icons, host.badges) = (icons, badges);
                        host.count(h);
                        Some((host.post.clone(), host.told.tell(&host.icons), host.badges.clone()))
                    });
                    if let Some((p, e, b)) = news {
                        p(e);
                        p(Event::Badges(b));
                    }
                    return LRESULT(1);
                }
                if c.dwData == 3 && !c.lpData.is_null() {
                    let bytes = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                    if let Some(at) = CLICKED.lock().unwrap().as_ref().and_then(|i| whereabouts(bytes, i)) {
                        return LRESULT(at);
                    }
                }
                let says = (!c.lpData.is_null()).then(|| (c.dwData, std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize)));
                if let Some(q) = question(m, w, l, says) {
                    return ask(q, m, w, l);
                }
                // This may be what makes another answer of it.
                ANSWERS.take();
                let through = forward(m, w, l);
                if c.dwData != 1 || c.lpData.is_null() {
                    return through;
                }
                let bytes = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                let Some(r) = parse(bytes) else { return through };
                let mut ok = through;
                let mut events = vec![];
                let mut ask = vec![];
                HOST.with_borrow_mut(|host| {
                    let Some(host) = host else { return };
                    let image = |i| image::from_hicon(HICON(i as _));
                    match apply(&mut host.icons, &r, image) {
                        Some(changed) => {
                            ok = LRESULT(1);
                            if changed {
                                host.count(h);
                                events.extend(host.pass_on(h));
                            }
                        }
                        // Explorer knows this icon, so it is a real one that we missed. Its program hears that there is none, and
                        // may add it in the proper way, with all we cannot learn from a change.
                        None if r.what == MODIFY && through.0 != 0 => {
                            ok = LRESULT(0);
                            if adopt(&mut host.icons, &r, image) {
                                host.count(h);
                                events.extend(host.pass_on(h));
                            }
                            if host.asked.again(r.hwnd) {
                                ask.push(r.hwnd);
                            }
                        }
                        None => {}
                    }
                    if r.what <= MODIFY && r.flags & NIF_INFO.0 != 0 && !r.info.is_empty() {
                        let icon = host.icons.iter().find(|i| i.matches(r.named(), r.hwnd, r.uid)).cloned();
                        // Without a window, it is the one that came with the icon.
                        let hwnd = if r.hwnd != 0 { r.hwnd } else { icon.as_ref().map_or(0, |i| i.hwnd) };
                        events.push((host.post.clone(), Event::Balloon { hwnd, title: r.title.clone(), body: r.info.clone(), icon }));
                    }
                });
                for (p, e) in events {
                    p(e);
                }
                ask_some(ask);
                ok
            }
            WM_TIMER if w.0 == CALL => {
                let windows = owners();
                let ask = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    host.calls += 1;
                    let _ = match CALLS.get(host.calls) {
                        Some(s) => SetTimer(Some(h), CALL, s * 1000, None) != 0,
                        None => KillTimer(Some(h), CALL).is_ok(),
                    };
                    Some(host.asked.missing(windows, &host.icons, |h| crate::wins::pid(hwnd(h))))
                });
                ask_some(ask.unwrap_or_default());
                LRESULT(0)
            }
            WM_TIMER if w.0 == LATE => {
                let _ = KillTimer(Some(h), LATE);
                let news = HOST.with_borrow_mut(|host| host.as_mut()?.pass_on(h));
                if let Some((p, e)) = news {
                    p(e);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                let left = HEIR.swap(0, SeqCst) != 0;
                // Explorer raises its own window now and then; whoever is in front gets the icons.
                let first = || FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|f| f == h);
                let mut in_front = first();
                if !in_front {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    in_front = first();
                    HOST.with_borrow_mut(|host| host.iter_mut().for_each(|host| host.missed.away()));
                }
                let mut all = left;
                if left {
                    // The next copy is no more, and nobody knows what it has been told.
                    crate::trace::late("the tray is ours again");
                    ask_for_icons(true);
                }
                let old = HOST.with_borrow(|host| host.as_ref().and_then(|host| host.bar));
                if !old.is_some_and(|bar| IsWindow(Some(hwnd(bar))).as_bool()) {
                    let current = explorer().map(id);
                    if HOST.with_borrow_mut(|host| host.as_mut().is_some_and(|host| needs_icons(&mut host.bar, current, in_front))) {
                        ask_for_icons(true);
                        all = true;
                    }
                }
                let bare = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    if all {
                        host.missed.owed = false;
                        // A new Explorer, or a copy of ours that is gone again: everything from the beginning.
                        (host.asked, host.calls) = (Asked::default(), 0);
                        SetTimer(Some(h), CALL, CALLS[0] * 1000, None);
                    }
                    host.missed.due(in_front, Instant::now()).then(|| host.asked.missing(owners(), &host.icons, |h| crate::wins::pid(hwnd(h))))
                });
                if let Some(list) = bare {
                    ask_some(list);
                }
                let dead = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    let n = host.icons.len();
                    host.icons.retain(|i| IsWindow(Some(hwnd(i.hwnd))).as_bool());
                    host.count(h);
                    (n != host.icons.len()).then(|| host.pass_on(h)).flatten()
                });
                if let Some((p, e)) = dead {
                    p(e);
                }
                let bare = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    let n = host.badges.len();
                    host.badges.retain(|w, _| IsWindow(Some(hwnd(*w))).as_bool());
                    (n != host.badges.len()).then(|| (host.post.clone(), host.badges.clone()))
                });
                if let Some((p, b)) = bare {
                    p(Event::Badges(b));
                }
                // A program that has died half way does not say so.
                let lost = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    host.loads.keep(|w| IsWindow(Some(hwnd(w))).as_bool()).then(|| {
                        let (all, done) = host.loads.tell();
                        (host.post.clone(), Event::Progress(all, done))
                    })
                });
                if let Some((p, e)) = lost {
                    p(e);
                }
                again(h, !in_front || HOST.with_borrow(|host| host.as_ref().is_some_and(|host| host.missed.owed || !host.loads.is_empty())));
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(h);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = RemovePropW(h, TASKS);
                let _ = RemovePropW(h, OURS);
                PostQuitMessage(0);
                LRESULT(0)
            }
            // Everything else that programs ask of the taskbar goes to the real one.
            _ if m >= WM_USER => match question(m, w, l, None) {
                Some(q) => ask(q, m, w, l),
                None => forward(m, w, l),
            },
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

/// Start collecting icons. Programs are asked to send theirs again.
/// How often it was started and stopped. It runs, or is about to, while this is odd.
static TURN: AtomicU32 = AtomicU32::new(0);
pub fn start(post: Post<Event>) {
    let turn = TURN.load(SeqCst) + 1;
    if turn % 2 == 0 {
        return;
    }
    TURN.store(turn, SeqCst);
    crate::util::urgent_thread("tray", move || unsafe {
        // Every program that changes its icon waits for this thread, and some have the pointer wait for them. It has little to do,
        // and goes before everything, also while the rest of the program gives way (`util::stand_back`).
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        // Better after everything Explorer has to do for the bar, but not at any price: every program then gives this host its
        // icons, and Explorer hears of nothing else until all of them have.
        crate::room::finish(std::time::Duration::from_millis(2500));
        if TURN.load(SeqCst) != turn {
            return;
        }
        if crate::stage::on() {
            crate::stage::tray();
            return post(Event::Here);
        }
        let Ok(hi) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&wc);
        HOST.set(Some(Host {
            missed: Missed::default(),
            ends: Default::default(),
            known: vec![],
            asked: Asked::default(),
            calls: 0,
            bar: explorer().map(id),
            icons: vec![],
            told: Told::default(),
            badges: Badges::new(),
            loads: Loads::default(),
            loaded: None,
            post,
        }));
        // Behind the one that is there until that has handed everything over.
        let before = elder();
        let ex = if before.is_some() { WINDOW_EX_STYLE(0) } else { WS_EX_TOPMOST };
        let Ok(h) = CreateWindowExW(ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None) else { return };
        // Programs look for the notification area inside.
        let _ = CreateWindowExW(Default::default(), w!("Static"), None, WS_CHILD, 0, 0, 0, 0, Some(h), None, Some(hi.into()), None);
        // Programs running as administrator are allowed to talk to us, and so are the ones below.
        let _ = ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, None);
        let tasks = WNDCLASSW { lpfnWndProc: Some(tasks_proc), hInstance: hi.into(), lpszClassName: w!("ButterSmoothTasks"), ..Default::default() };
        RegisterClassW(&tasks);
        let tasks = CreateWindowExW(Default::default(), w!("ButterSmoothTasks"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi.into()), None).ok();
        if let Some(t) = tasks.or_else(real_tasks) {
            let _ = SetPropW(h, TASKS, Some(HANDLE(t.0)));
        }
        let _ = SetPropW(h, OURS, Some(HANDLE(1 as _)));
        let given = before.is_some_and(|(b, old)| pass(b, succeed(old), WPARAM(h.0 as usize), LPARAM(0)).0 == 1);
        match before {
            Some(_) if given => crate::trace::late("the tray of the copy before is ours, with all icons"),
            Some((b, _)) => crate::trace::late(&format!("    the copy before does not hand over its tray, {:x}", id(b))),
            None => {}
        }
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        WINDOW.store(id(h), SeqCst);
        if TURN.load(SeqCst) != turn {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        // Once by itself. After that Explorer's windows, and the ends of programs, are heard of.
        again(h, true);
        crate::explorer::watch();
        // A program may have kept the window that had its badges until now.
        ask_for_icons(!given);
        if !given {
            SetTimer(Some(h), CALL, CALLS[0] * 1000, None);
        }
        HOST.with_borrow(|host| host.as_ref().map(|host| host.post.clone())).inspect(|p| p(Event::Here));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        // Not left to the end of the thread, where nobody may wait for another.
        drop(HOST.take());
        if let Some(t) = tasks {
            let _ = DestroyWindow(t);
        }
        let _ = UnregisterClassW(w!("ButterSmoothTasks"), Some(hi.into()));
        // Explorer may have kept this one waiting for so long that there is another by now.
        let _ = WINDOW.compare_exchange(id(h), 0, SeqCst, SeqCst);
        let _ = UnregisterClassW(w!("Shell_TrayWnd"), Some(hi.into()));
    });
}
pub fn stop() {
    if TURN.load(SeqCst) % 2 == 1 {
        TURN.fetch_add(1, SeqCst);
    }
    let h = WINDOW.load(SeqCst);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        for _ in 0..100 {
            if WINDOW.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    Left,
    /// The second click; the first was already sent.
    Double,
    Right,
    Middle,
}

/// How the icon's owner is told what happened to it, which depends on the version it asked for.
fn wording(i: &Icon, msg: u32, x: i32, y: i32) -> (WPARAM, LPARAM) {
    if i.version >= 4 {
        (WPARAM(((y as u16 as usize) << 16) | x as u16 as usize), LPARAM(((i.uid << 16) | msg) as isize))
    } else {
        (WPARAM(i.uid as usize), LPARAM(msg as isize))
    }
}
/// Tell the icon's owner that its message was clicked. False if there is nobody to tell.
pub fn balloon_clicked(i: &Icon) -> bool {
    let there = i.callback != 0 && crate::wins::exists(i.hwnd);
    if there {
        let (x, y) = crate::util::cursor();
        let (w, l) = wording(i, NIN_BALLOONUSERCLICK, x, y);
        unsafe {
            let _ = AllowSetForegroundWindow(owner_pid(i));
            let _ = SendNotifyMessageW(hwnd(i.hwnd), i.callback, w, l);
        }
    }
    there
}
/// The pointer rests on it, as Windows says it: older programs hear of a pointer that moves, newer ones that it is time for whatever
/// they show there. `true` if that takes the place of the words. `place`: where the icon itself is.
pub fn rest(i: &Icon, (x, y): (i32, i32), place: RECT) -> bool {
    if i.callback == 0 || !crate::wins::exists(i.hwnd) {
        return false;
    }
    // It will ask where to put it.
    *CLICKED.lock().unwrap() = Some(Clicked { hwnd: i.hwnd, uid: i.uid, guid: i.guid, place });
    let own = i.version >= 4 && !i.words;
    tell(i, WM_MOUSEMOVE, x, y);
    if own {
        tell(i, NIN_POPUPOPEN, x, y);
    }
    own
}
/// The pointer is gone again.
pub fn leave(i: &Icon, (x, y): (i32, i32)) {
    if i.version >= 4 && !i.words && i.callback != 0 && crate::wins::exists(i.hwnd) {
        tell(i, NIN_POPUPCLOSE, x, y);
    }
}
fn tell(i: &Icon, msg: u32, x: i32, y: i32) {
    let (w, l) = wording(i, msg, x, y);
    unsafe {
        let _ = SendNotifyMessageW(hwnd(i.hwnd), i.callback, w, l);
    }
}
/// Tell the icon's owner it was clicked at a point on screen. `place`: where the icon itself is.
pub fn click(i: &Icon, c: Click, x: i32, y: i32, place: RECT) {
    unsafe {
        if i.callback == 0 || !IsWindow(Some(hwnd(i.hwnd))).as_bool() {
            return;
        }
        *CLICKED.lock().unwrap() = Some(Clicked { hwnd: i.hwnd, uid: i.uid, guid: i.guid, place });
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd(i.hwnd), Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let send = |msg: u32| tell(i, msg, x, y);
        send(WM_MOUSEMOVE);
        match c {
            Click::Left => {
                send(WM_LBUTTONDOWN);
                send(WM_LBUTTONUP);
                if i.version >= 3 {
                    send(NIN_SELECT);
                }
            }
            Click::Double => {
                send(WM_LBUTTONDBLCLK);
                send(WM_LBUTTONUP);
            }
            Click::Right => {
                send(WM_RBUTTONDOWN);
                send(WM_RBUTTONUP);
                if i.version >= 3 {
                    send(WM_CONTEXTMENU);
                }
            }
            Click::Middle => {
                send(WM_MBUTTONDOWN);
                send(WM_MBUTTONUP);
            }
        }
    }
}
/// One of a window of ours, for tests.
#[cfg(test)]
pub(crate) fn icon_of(w: isize, callback: u32) -> Icon {
    Icon { hwnd: w, uid: 1, callback, version: 4, ..Default::default() }
}
pub fn window_pid(w: isize) -> u32 {
    crate::wins::pid(hwnd(w))
}
pub fn owner_pid(i: &Icon) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd(i.hwnd), Some(&mut pid)) };
    pid
}
pub fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(unsafe { GetDoubleClickTime() } as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_that_went_to_explorer_are_asked_for() {
        let icon = |hwnd| Icon { hwnd, ..Default::default() };
        // Two windows of each program; 10 has its icon here, ours never has one.
        let pid = |h: isize| if h == 1 { std::process::id() } else { h as u32 / 10 };
        assert_eq!(without_icon([1, 100, 101, 200, 201], &[icon(101)], pid), [200, 201]);
        let (start, s) = (Instant::now(), Duration::from_secs);
        let mut m = Missed::default();
        assert!(!m.due(true, start), "nothing was missed");
        m.away();
        assert!(!m.due(false, start), "they would go to Explorer again");
        assert!(m.due(true, start + s(2)) && !m.due(true, start + s(4)));
        // Another program that wants to be in front as well, every other second for a day.
        let mut n = 0;
        for t in (4..86_400).step_by(2) {
            m.away();
            n += m.due(true, start + s(t)) as u32;
        }
        assert!((100..200).contains(&n), "{n} times");
    }
    #[test]
    fn an_icon_that_moves_waits_its_turn_and_one_that_is_new_does_not() {
        let icon = |k: &str, v: u8| Icon { hwnd: 1, pin_key: k.into(), image: Some(Arc::new(Pixels { w: 1, h: 1, bgra: vec![v; 4] })), ..Default::default() };
        let (first, moved) = ([icon("a", 1), icon("b", 1)], [icon("a", 1), icon("b", 2)]);
        let mut told = Told::default();
        assert_eq!(told.due(&first), Some(Duration::ZERO));
        told.tell(&first);
        assert_eq!(told.due(&first), None, "nothing is new");
        let waits = |t: &Told, now: &[Icon]| t.due(now).unwrap();
        assert!((PACE / 2..=PACE).contains(&waits(&told, &moved)), "all are in sight");
        in_sight(false, &["a".into()]);
        assert!(waits(&told, &moved) > PACE, "nobody sees this one");
        in_sight(false, &["b".into()]);
        assert!(waits(&told, &moved) <= PACE);
        // What has gone, or is clicked in another way, is known at once.
        assert_eq!(told.due(&first[..1]), Some(Duration::ZERO));
        assert_eq!(told.due(&[icon("a", 1), Icon { version: 4, ..icon("b", 2) }]), Some(Duration::ZERO));
        // And after a while there is nothing to wait for.
        std::thread::sleep(PACE);
        assert_eq!(told.due(&moved), Some(Duration::ZERO));
        assert_eq!(told.due(&first), None, "it is again what it was");
    }

    #[test]
    fn only_the_hidden_taskbar_is_no_bar_that_waits() {
        let asks = |message: u32| {
            let mut b = [0u8; 64];
            b[40..44].copy_from_slice(&message.to_le_bytes());
            question(WM_COPYDATA, WPARAM(0), LPARAM(0), Some((0, &b))).unwrap()
        };
        let bars = || vec![hwnd(0x1_04D2), hwnd(-0x7FFF_FF00)];
        let hears = |message, answer, ours| without_hidden(&asks(message), LRESULT(answer), ours, bars).0;
        for m in [ABM_GETAUTOHIDEBAR, ABM_GETAUTOHIDEBAREX] {
            assert_eq!(hears(m, 0x1_04D2, true), 0);
            assert_eq!(hears(m, 0x8000_0100, true), 0, "without the sign");
            assert_eq!(hears(m, 0x1_04D3, true), 0x1_04D3, "the bar of another program");
            assert_eq!(hears(m, 0x1_04D2, false), 0x1_04D2, "it can come back while it is not ours");
        }
        assert_eq!(hears(ABM_GETSTATE, 0x1_04D2, true), 0x1_04D2, "another question");
    }
    #[test]
    fn an_icon_by_number_leaves_the_one_by_guid_alone() {
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, what: u32, guid: u128, tip: &str| {
            let flags = NIF_TIP.0 | if guid != 0 { NIF_GUID.0 } else { 0 };
            apply(l, &Request { guid, ..parse(&wire(what, 7, flags, tip)).unwrap() }, |_| None)
        };
        go(&mut l, ADD, 5, "Named");
        go(&mut l, MODIFY, 0, "Renamed");
        assert_eq!((l.len(), l[0].tip.as_str()), (1, "Renamed"), "it left out the GUID");
        go(&mut l, ADD, 0, "Numbered");
        assert_eq!(l.len(), 2);
        go(&mut l, DELETE, 0, "");
        assert_eq!((l.len(), l[0].tip.as_str()), (1, "Renamed"));
    }
    /// Its program was there before us, and only ever changes it.
    #[test]
    fn a_change_that_says_everything_brings_the_icon() {
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, flags| adopt(l, &parse(&wire(MODIFY, 7, flags, "x")).unwrap(), |_| None);
        assert!(!go(&mut l, NIF_TIP.0 | NIF_MESSAGE.0), "no picture");
        assert!(!go(&mut l, NIF_TIP.0 | NIF_ICON.0), "nobody to tell about clicks");
        assert!(l.is_empty());
        assert!(go(&mut l, 7));
        assert_eq!((l[0].uid, l[0].callback, l[0].tip.as_str()), (7, 1234, "x"));
        assert_eq!(apply(&mut l, &parse(&wire(ADD, 7, 7, "x")).unwrap(), |_| None), Some(false), "added properly later, it stays one icon");
    }
    #[test]
    fn nobody_is_asked_for_an_icon_forever() {
        let mut asked = Asked::default();
        let owner = |h| h as u32 + 1_000_000;
        for _ in 0..TRIES {
            assert_eq!(asked.missing(vec![1, 2], &[], owner), [1, 2]);
        }
        assert!(asked.missing(vec![1, 2], &[], owner).is_empty());
        assert_eq!(asked.missing(vec![2, 3], &[], owner), [3], "a program that has just started");
        assert_eq!(asked.missing(vec![1, 2], &[], owner), [1], "another window by the same name");
    }
    #[test]
    fn a_click_is_told_in_the_way_that_was_asked_for() {
        let icon = |version| Icon { uid: 7, version, ..Default::default() };
        assert_eq!(wording(&icon(3), NIN_BALLOONUSERCLICK, 5, 6), (WPARAM(7), LPARAM(0x405)));
        assert_eq!(wording(&icon(4), NIN_BALLOONUSERCLICK, 5, -1), (WPARAM(0xFFFF_0005), LPARAM(0x7_0405)));
    }
    #[test]
    fn an_icon_hears_that_the_pointer_rests_on_it() {
        thread_local!(static HEARD: RefCell<Vec<u32>> = const { RefCell::new(vec![]) });
        unsafe extern "system" fn hears(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_APP {
                HEARD.with_borrow_mut(|v| v.push(l.0 as u32 & 0xFFFF));
            }
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(hears), lpszClassName: w!("ButterSmoothTestHears"), ..Default::default() };
            RegisterClassW(&class);
            let h = CreateWindowExW(Default::default(), class.lpszClassName, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            let meet = |version, words, gone: bool| {
                let i = Icon { hwnd: if gone { 1 } else { id(h) }, uid: 7, callback: WM_APP, version, words, ..Default::default() };
                let own = rest(&i, (5, 6), RECT::default());
                leave(&i, (5, 6));
                (own, HEARD.take())
            };
            assert_eq!(meet(4, false, false), (true, vec![WM_MOUSEMOVE, NIN_POPUPOPEN, NIN_POPUPCLOSE]));
            // With the usual words nothing opens, and an old program does not know these messages.
            assert_eq!(meet(4, true, false), (false, vec![WM_MOUSEMOVE]));
            assert_eq!(meet(3, false, false), (false, vec![WM_MOUSEMOVE]));
            assert_eq!(meet(4, false, true), (false, vec![]), "its program has ended");
            let _ = DestroyWindow(h);
        }
        let mut l = vec![];
        for (flags, words) in [(NIF_TIP, false), (NIF_TIP | NIF_SHOWTIP, true), (NIF_ICON, true)] {
            apply(&mut l, &parse(&wire(ADD, 7, flags.0, "Name")).unwrap(), |_| None);
            assert_eq!(l[0].words, words);
        }
    }
    #[test]
    #[ignore = "needs a desktop; measures"]
    fn what_passing_on_costs() {
        let each = |f: &dyn Fn()| {
            let t = std::time::Instant::now();
            (0..500).for_each(|_| f());
            t.elapsed().as_secs_f64() * 1e6 / 500.0
        };
        assert_eq!(explorer(), crate::taskbar::explorer_bars().first().copied());
        println!("looking for the taskbar {:.2} µs, knowing it {:.2} µs", each(&|| drop(crate::taskbar::explorer_bars())), each(&|| _ = explorer()));
    }
    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);
    /// The window that is taken for the taskbar of Explorer, and how often it was asked.
    static STAND_IN: AtomicIsize = AtomicIsize::new(0);
    static ASKED: AtomicU32 = AtomicU32::new(0);
    /// There is one stand-in for all tests.
    static TURNS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    pub fn stand_in() -> Option<HWND> {
        Some(hwnd(STAND_IN.load(SeqCst))).filter(|h| !h.is_invalid())
    }
    /// A game that asks with every picture, on a desktop nobody sees: Explorer hears of it now and then, and always when it matters.
    #[test]
    fn the_same_question_is_not_asked_all_the_time() {
        let _turn = TURNS.lock();
        unsafe extern "system" fn taskbar(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            static STATE: AtomicIsize = AtomicIsize::new(1);
            if m != WM_COPYDATA && m < WM_USER {
                return unsafe { DefWindowProcW(h, m, w, l) };
            }
            ASKED.fetch_add(1, SeqCst);
            if m == BUSY {
                return LRESULT(QUNS_BUSY.0 as isize);
            }
            let c = unsafe { &*(l.0 as *const COPYDATASTRUCT) };
            let says = unsafe { std::slice::from_raw_parts(c.lpData as *const u32, c.cbData as usize / 4) };
            match (c.dwData, says) {
                (0, s) if s[10] == ABM_SETSTATE => STATE.store(s[8] as isize, SeqCst),
                (0, s) if s[10] == ABM_GETSTATE => return LRESULT(STATE.load(SeqCst)),
                (3, s) => return LRESULT((s[5] << 16 | s[1]) as isize),
                _ => {}
            }
            LRESULT(0)
        }
        // One of its own for every run: they would find each other's windows.
        let name = HSTRING::from(format!("ButterSmoothAsks{}", std::process::id()));
        let desk = unsafe { CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null()) }.0 as usize;
        let window = move |class: PCWSTR, does: WNDPROC| {
            let (tx, rx) = std::sync::mpsc::channel();
            let class = class.0 as usize;
            std::thread::spawn(move || unsafe {
                SetThreadDesktop(HANDLE(desk as _)).unwrap();
                let class = PCWSTR(class as _);
                RegisterClassW(&WNDCLASSW { lpfnWndProc: does, lpszClassName: class, ..Default::default() });
                tx.send(id(CreateWindowExW(Default::default(), class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap())).unwrap();
                let mut m = MSG::default();
                while GetMessageW(&mut m, None, 0, 0).as_bool() {
                    DispatchMessageW(&m);
                }
            });
            rx.recv().unwrap()
        };
        STAND_IN.store(window(w!("RealOne"), Some(taskbar)), SeqCst);
        window(w!("Shell_TrayWnd"), Some(proc));
        let game = std::thread::spawn(move || unsafe {
            SetThreadDesktop(HANDLE(desk as _)).unwrap();
            let bar = |m, l| {
                let mut a = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, lParam: LPARAM(l), ..Default::default() };
                SHAppBarMessage(m, &mut a)
            };
            let place = |uid| Shell_NotifyIconGetRect(&NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: HWND(0x1234 as _), uID: uid, ..Default::default() }).unwrap();
            let round = || {
                assert_eq!(SHQueryUserNotificationState().unwrap(), QUNS_BUSY);
                assert_eq!((bar(ABM_GETSTATE, 0), place(5).top, place(6).top), (1, 5, 6));
            };
            let begun = Instant::now();
            (0..200).for_each(|_| round());
            // Six questions, two of them for each place, and each as often as it had become old: that is more on a slow computer.
            let (asked, old) = (ASKED.swap(0, SeqCst), begun.elapsed().div_duration_f32(FRESH) as u32);
            assert!((6..=6 * (old + 1)).contains(&asked), "{asked} times in {old}");
            std::thread::sleep(FRESH);
            round();
            assert_eq!(ASKED.swap(0, SeqCst), 6, "nothing is remembered for long");
            // What changes something always gets there, and is known at once.
            bar(ABM_SETSTATE, 2);
            assert_eq!((bar(ABM_GETSTATE, 0), ASKED.swap(0, SeqCst)), (2, 2));
            (0..50).for_each(|_| _ = bar(ABM_ACTIVATE, 0));
            assert_eq!(ASKED.load(SeqCst), 50);
        });
        let done = game.join();
        STAND_IN.store(0, SeqCst);
        done.unwrap();
    }
    /// A program that says a hundred times a second how far it is, through `ITaskbarList3` as Windows has it, on a desktop nobody sees.
    #[test]
    fn progress_is_heard_now_and_then_and_passed_on_always() {
        use std::sync::mpsc::channel;
        use windows::Win32::System::Com::*;
        static PASSED: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn counts(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if matches!(m, progress::VALUE | progress::STATE) {
                PASSED.fetch_add(1, SeqCst);
            }
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let _turn = TURNS.lock();
        let name = HSTRING::from(format!("SmoothFar{}", std::process::id()));
        let desk = unsafe { CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null()) }.0 as usize;
        let window = |class: PCWSTR, does: WNDPROC| unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: does, lpszClassName: class, ..Default::default() });
            CreateWindowExW(Default::default(), class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap()
        };
        let run = || unsafe {
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        };
        // Explorer first, then we.
        let (tx, there) = channel();
        std::thread::spawn(move || unsafe {
            SetThreadDesktop(HANDLE(desk as _)).unwrap();
            let bar = window(w!("RealBar"), Some(counts));
            SetPropW(bar, TASKS, Some(HANDLE(window(w!("RealTasks"), Some(counts)).0))).unwrap();
            tx.send(id(bar)).unwrap();
            run();
        });
        STAND_IN.store(there.recv().unwrap(), SeqCst);
        let ((tx, there), (says, heard)) = (channel(), channel());
        std::thread::spawn(move || unsafe {
            SetThreadDesktop(HANDLE(desk as _)).unwrap();
            let post: Post<Event> = Arc::new(move |e| {
                if let Event::Progress(all, done) = e {
                    let _ = says.send((all, done));
                }
            });
            HOST.set(Some(Host {
                missed: Missed::default(),
                asked: Asked::default(),
                ends: Default::default(),
                known: vec![],
                calls: 0,
                bar: explorer().map(id),
                icons: vec![],
                told: Told::default(),
                badges: Badges::new(),
                loads: Loads::default(),
                loaded: None,
                post,
            }));
            let bar = window(w!("Shell_TrayWnd"), Some(proc));
            SetPropW(bar, TASKS, Some(HANDLE(window(w!("OurTasks"), Some(tasks_proc)).0))).unwrap();
            SetTimer(Some(bar), RAISE, 300, None);
            tx.send(()).unwrap();
            run();
        });
        there.recv().unwrap();
        let copy = std::thread::spawn(move || unsafe {
            SetThreadDesktop(HANDLE(desk as _)).unwrap();
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
            let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).unwrap();
            list.HrInit().unwrap();
            let make = || CreateWindowExW(Default::default(), w!("Static"), None, WS_POPUP, 0, 0, 9, 9, None, None, None, None).unwrap();
            let (ends, dies) = (make(), make());
            let begun = Instant::now();
            for i in 1..=200u64 {
                list.SetProgressValue(ends, i, 200).unwrap();
                std::thread::sleep((begun + Duration::from_millis(10 * i)).saturating_duration_since(Instant::now()));
            }
            list.SetProgressState(ends, TBPF_NOPROGRESS).unwrap();
            list.SetProgressState(dies, TBPF_ERROR).unwrap();
            list.SetProgressValue(dies, 3, 10).unwrap();
            // Long enough to be heard. Then the thread ends and its windows go, and nobody has said so.
            std::thread::sleep(PACE * 3);
            (id(ends), id(dies), begun.elapsed())
        });
        let (ends, dies, took) = copy.join().unwrap();
        std::thread::sleep(Duration::from_millis(900));
        STAND_IN.store(0, SeqCst);
        let all: Vec<_> = heard.try_iter().collect();
        println!("203 reports in {took:?}: heard {} times", all.len());
        assert!(all.len() as u32 <= took.div_duration_f32(progress::PACE) as u32 + 3, "{} times", all.len());
        assert_eq!(PASSED.load(SeqCst), 203, "Explorer has them all");
        let far: Vec<u8> = all.iter().filter_map(|(all, _)| all.get(&ends).map(|l| l.percent)).collect();
        assert!(far.len() >= 5 && far.is_sorted(), "{far:?}");
        assert_eq!(all.iter().filter(|(_, done)| *done == [ends]).count(), 1, "it has ended well, once");
        assert!(all.iter().any(|(all, _)| all.get(&dies) == Some(&progress::Load { kind: progress::Kind::Failed, percent: 30 })));
        assert_eq!(all.last(), Some(&Default::default()), "nothing is left of a program that is gone");
    }
    fn wire(what: u32, uid: u32, flags: u32, tip: &str) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0, 0x3475_3423);
        put(4, what);
        put(8 + 4, 0xFFFF_FF00);
        put(8 + 8, uid);
        put(8 + 12, flags);
        put(8 + 16, 1234);
        for (i, u) in tip.encode_utf16().enumerate() {
            b[8 + 24 + i * 2..][..2].copy_from_slice(&u.to_le_bytes());
        }
        b
    }
    #[test]
    fn life_of_an_icon() {
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, b: Vec<u8>| apply(l, &parse(&b).unwrap(), |_| None);
        assert_eq!(go(&mut l, wire(MODIFY, 7, 5, "x")), None, "changing an unknown icon fails");
        assert_eq!(go(&mut l, wire(ADD, 7, 5, "Zażółć")), Some(true));
        assert_eq!((l[0].tip.as_str(), l[0].hwnd, l[0].callback), ("Zażółć", -256, 1234));
        assert_eq!(go(&mut l, wire(MODIFY, 7, 4, "Zażółć")), Some(false), "same tip, nothing to redraw");
        let mut version = wire(SETVERSION, 7, 0, "");
        version[8 + 800] = 4;
        assert_eq!(go(&mut l, version.clone()), Some(true), "clicks are sent differently now");
        assert_eq!((l[0].version, go(&mut l, version)), (4, Some(false)));
        assert_eq!(go(&mut l, wire(DELETE, 7, 0, "")), Some(true));
        assert!(l.is_empty());
    }
    /// As Proton VPN does it: the window comes with the icon and is left out afterwards.
    #[test]
    fn an_icon_named_by_guid_keeps_its_window() {
        let named = |what: u32, window: u32, state: u32| {
            let mut b = wire(what, 0, NIF_GUID.0 | NIF_STATE.0, "");
            let mut put = |at: usize, v: u32| b[8 + at..][..4].copy_from_slice(&v.to_le_bytes());
            put(4, window);
            put(280, state);
            put(284, NIS_HIDDEN.0);
            put(936, 0x5048_7227);
            b
        };
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, b: Vec<u8>| apply(l, &parse(&b).unwrap(), |_| None);
        assert_eq!(go(&mut l, named(ADD, 67296, NIS_HIDDEN.0)), Some(true));
        let key = l[0].pin_key.clone();
        assert_eq!(go(&mut l, named(MODIFY, 0, 0)), Some(true), "it comes out of hiding");
        assert_eq!((l.len(), l[0].hwnd, l[0].hidden), (1, 67296, false));
        go(&mut l, named(DELETE, 67296, 0));
        go(&mut l, named(ADD, 72951, 0));
        assert_eq!(l[0].pin_key, key);
    }
    #[test]
    fn a_program_learns_where_its_icon_was_clicked() {
        let ask = |what: u32, window: u32, uid: u32, guid: u128| {
            let mut b: Vec<u8> = [0x3475_3423, what, 40, 0, window, uid].iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
            b.extend(guid.to_le_bytes());
            b
        };
        // On a screen to the left of the main one.
        let mut i = Clicked { hwnd: -256, uid: 7, guid: 0, place: RECT { left: -300, top: 1030, right: -268, bottom: 1062 } };
        let corner = |v: Option<isize>| v.map(|v| (v as i16, (v >> 16) as i16));
        assert_eq!(corner(whereabouts(&ask(1, 0xFFFF_FF00, 7, 0), &i)), Some((-300, 1030)));
        assert_eq!(corner(whereabouts(&ask(2, 0xFFFF_FF00, 7, 0), &i)), Some((32, 32)), "the size and not the other corner");
        assert_eq!(whereabouts(&ask(1, 0xFFFF_FF00, 8, 0), &i), None, "another icon");
        assert_eq!(whereabouts(&ask(1, 0, 0, 5), &i), None);
        i.guid = 5;
        assert_eq!(corner(whereabouts(&ask(1, 0, 0, 5), &i)), Some((-300, 1030)));
        assert_eq!(whereabouts(&ask(1, 0, 0, 5)[..30], &i), None);
        assert_eq!(whereabouts(&[], &i), None);
    }
    #[test]
    fn refresh_only_after_the_replacement_tray_is_behind_us() {
        let mut bar = Some(10);
        assert!(!needs_icons(&mut bar, Some(10), true));
        assert!(!needs_icons(&mut bar, None, true));
        assert!(!needs_icons(&mut bar, Some(11), false));
        assert!(needs_icons(&mut bar, Some(11), true));
        assert!(!needs_icons(&mut bar, Some(11), true));
        assert!(needs_icons(&mut bar, Some(12), true));
    }
    #[test]
    fn badges_come_change_and_go() {
        let mut all = Badges::new();
        let number = |n: u8| Some(Pixels { w: 1, h: 1, bgra: vec![n; 4] });
        assert!(!put_badge(&mut all, 7, None), "there was none");
        assert!(put_badge(&mut all, 7, number(1)));
        assert!(!put_badge(&mut all, 7, number(1)), "the same one again, nothing to redraw");
        assert!(put_badge(&mut all, 7, number(2)));
        assert_eq!(all[&7].bgra[0], 2);
        assert!(put_badge(&mut all, 7, None));
        assert!(all.is_empty());
    }
    #[test]
    fn rubbish_is_refused() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[1; 40]), None);
        assert!(parse(&wire(ADD, 1, 0, "a")[..40]).is_some_and(|r| r.tip.is_empty()));
    }
    #[test]
    fn an_icon_that_moves_is_only_another_picture() {
        let icon = |key: &str, v, tip: &str| Icon { hwnd: 5, tip: tip.into(), ..Icon::kept(key.into(), Pixels { w: 1, h: 1, bgra: vec![v; 4] }) };
        let was = [icon("a", 1, ""), icon("b", 2, "")];
        assert_eq!(redrawn(&was, &was), Some(vec![]));
        assert_eq!(redrawn(&was, &[icon("a", 1, ""), icon("b", 3, "")]), Some(vec![1]));
        assert_eq!(redrawn(&was, &[icon("a", 1, "12 %"), icon("b", 2, "")]), Some(vec![0]));
        // Another place, one more, one less, one that hides: the bar has to look at all of it.
        assert_eq!(redrawn(&was, &[icon("b", 2, ""), icon("a", 1, "")]), None);
        assert_eq!(redrawn(&was[..1], &was), None);
        assert_eq!(redrawn(&was, &was[..1]), None);
        assert_eq!(redrawn(&was, &[icon("a", 1, ""), Icon { hidden: true, ..icon("b", 2, "") }]), None);
        assert_eq!(redrawn(&was, &[icon("a", 1, ""), Icon { image: None, ..icon("b", 2, "") }]), None);
    }
}
