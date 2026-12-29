// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The room for the bar: Explorer keeps windows off it, and this sees to it that it really does.
//!
//! What Explorer says to a request is not enough. For a while after its own taskbar has begun to hide itself it may still count
//! that on some of the screens, and answers with a strip that is empty or lies elsewhere; or a strip that was right is lost
//! later, and nobody says so. So what counts is the room itself, screen by screen. Where it is missing Explorer is asked again,
//! after longer and longer pauses, for as long as it takes. As a rule that only puts a question, which moves nothing: the strip
//! itself is placed when the answer is right.
use crate::taskbar::{ask, data, explorer_bars, set_state, tell, Place, RETURNED, TAKEN};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::{GetCurrentProcessId, CREATE_NO_WINDOW};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

/// What Explorer answered.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Said {
    /// Just there.
    Right,
    /// Somewhere else: something is in the way.
    Elsewhere,
    /// Nowhere, or nothing at all.
    Nowhere,
}
struct Wish {
    place: Place,
    said: Said,
    /// How often it has been asked for in vain.
    tries: usize,
    /// When to look after it. Never, while all is well: then `look` keeps an eye on it.
    due: Option<Instant>,
    /// When it was right, and how often it has been lost since then without having held for long.
    since: Instant,
    losses: usize,
}
static WISHES: Mutex<Vec<Wish>> = Mutex::new(vec![]);
type Then = Box<dyn FnOnce() + Send>;
static WAITING: Mutex<Vec<Then>> = Mutex::new(vec![]);
type Hear = Box<dyn Fn() + Send>;
static HEARS: Mutex<Option<Hear>> = Mutex::new(None);
/// What our windows are told by Explorer when something about the strips changes.
pub(crate) static MESSAGE: AtomicU32 = AtomicU32::new(0);

/// So long after each attempt. The last one again and again.
const PAUSES: [u64; 13] = [40, 80, 120, 200, 300, 500, 700, 1000, 2000, 4000, 8000, 15_000, 30_000];
/// From here on a makeshift will do, or something else that has the edge is let have it. That is after two seconds.
const PATIENT: usize = 7;
const ONCE: usize = 12;
/// So long until a strip that was lost is asked for again, each time it happens within a minute: whatever takes it away must
/// not have all windows jump up and down.
const LOST: [u64; 5] = [150, 1000, 5000, 20_000, 60_000];
const HELD: Duration = Duration::from_secs(60);
/// Without Explorer, in case nobody says that it is there again.
const NOBODY: Duration = Duration::from_secs(10);

fn pause(all: &[u64], n: usize) -> Duration {
    Duration::from_millis(all[n.min(all.len() - 1)])
}

/// Put strips where they belong, those of all screens at once.
pub fn reserve(all: Vec<Place>) {
    if all.is_empty() {
        return;
    }
    let mut w = WISHES.lock().unwrap();
    for place in all {
        w.retain(|w| w.place[0] != place[0]);
        w.push(Wish { place, said: Said::Nowhere, tries: 0, due: Some(Instant::now()), since: Instant::now(), losses: 0 });
    }
    drop(w);
    crate::explorer::watch();
    wake();
}
/// That strip is no more, or somebody else's.
pub(crate) fn forget(hwnd: isize) {
    WISHES.lock().unwrap().retain(|w| w.place[0] != hwnd as i64);
}
/// The bars themselves are there, so nobody has to keep places for them any more (`taskbar::keep_early`).
pub(crate) fn early_is_over() {
    WISHES.lock().unwrap().retain(|w| w.place[0] > crate::taskbar::EARLY as i64);
}
/// The bar of this window has no room of its own yet.
pub fn lacks(hwnd: isize) -> bool {
    WISHES.lock().unwrap().iter().any(|w| w.place[0] == hwnd as i64 && w.due.is_some())
}
/// Called, on another thread, whenever `lacks` may say something else than before.
pub fn hear(f: impl Fn() + Send + 'static) {
    *HEARS.lock().unwrap() = Some(Box::new(f));
}
/// Do this once all that was asked so far is done and every bar has its room.
pub fn then(what: impl FnOnce() + Send + 'static) {
    ask(move || WAITING.lock().unwrap().push(Box::new(what)));
}
/// Wait for that, but not for longer than `time`.
pub fn finish(time: Duration) -> bool {
    let (tx, rx) = channel();
    then(move || {
        let _ = tx.send(());
    });
    rx.recv_timeout(time).is_ok()
}
/// Is the room still there? Asks Windows only, takes some microseconds, and may be called as often as one likes.
pub fn look() {
    let now = Instant::now();
    let mut lost = false;
    for w in WISHES.lock().unwrap().iter_mut().filter(|w| w.due.is_none()) {
        if room(&w.place).is_some_and(|r| r < height(&w.place)) {
            if now - w.since > HELD {
                w.losses = 0;
            }
            (w.due, w.tries) = (Some(now + pause(&LOST, w.losses)), 0);
            w.losses += 1;
            lost = true;
        }
    }
    if lost {
        wake();
    }
}
/// Something has changed that Explorer may have waited for: a new taskbar, another screen, the end of a sleep. What is still
/// missing is asked for soon, and everything is looked at.
pub fn again() {
    let soon = Instant::now() + pause(&LOST, 0);
    for w in WISHES.lock().unwrap().iter_mut().filter(|w| w.due.is_some_and(|d| d > soon)) {
        (w.due, w.tries) = (Some(soon), w.tries.min(PATIENT - 1));
    }
    look();
    wake();
}
/// Have the thread that asks find out what is due.
fn wake() {
    ask(|| {});
}

/// Whether windows are kept off that place now, by whatever.
pub(crate) fn is_free(p: &Place) -> bool {
    room(p).is_some_and(|r| r >= height(p))
}
/// How tall the strip is.
fn height(p: &Place) -> i64 {
    p[5] - p[3]
}
/// What windows leave free at that edge now. `None` if there is no such screen, or it is another one by now.
fn room(p: &Place) -> Option<i64> {
    let (above, below) = if let Some(all) = crate::stage::monitors() {
        crate::stage::work(all.iter().find(|m| m.x as i64 == p[2])?.id)?
    } else {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !unsafe { GetMonitorInfoW(MonitorFromRect(&rect(p), MONITOR_DEFAULTTONULL), &mut i) }.as_bool() {
            return None;
        }
        let (m, w) = (i.rcMonitor, i.rcWork);
        let edge = if p[1] == ABE_TOP as i64 { m.top as i64 == p[3] } else { m.bottom as i64 == p[5] };
        if !edge || (m.left as i64, m.right as i64) != (p[2], p[4]) {
            return None;
        }
        (w.top - m.top, m.bottom - w.bottom)
    };
    Some(if p[1] == ABE_TOP as i64 { above } else { below } as i64)
}
fn rect(p: &Place) -> RECT {
    RECT { left: p[2] as i32, top: p[3] as i32, right: p[4] as i32, bottom: p[5] as i32 }
}

/// How a strip is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct How {
    /// Place it without putting the question first.
    straight: bool,
    /// If there is no other way, a strip as thin as a line where Explorer's own taskbar would end. It keeps windows off the
    /// bar as well, if a little further than they need to be.
    makeshift: bool,
}
/// `None`: it is as it should be.
fn next(w: &Wish, room: i64) -> Option<How> {
    let enough = room >= height(&w.place);
    let taken = w.said == Said::Elsewhere && w.tries > PATIENT;
    if enough && (w.said == Said::Right || taken) {
        return None;
    }
    // A strip can be on Explorer's list and not count. Or something else has the edge, and it is to lie beside that.
    let straight = !enough && (w.said == Said::Right && w.tries > 1 || w.tries == 3 || w.tries > PATIENT && w.tries % 4 == 0)
        // Once, in case the question is what Explorer gets wrong. For that moment there is no room again.
        || w.said == Said::Nowhere && w.tries == ONCE;
    Some(How { straight, makeshift: (!enough || straight) && w.tries >= PATIENT })
}
/// When there is something to do next.
pub(crate) fn due() -> Option<Instant> {
    WISHES.lock().unwrap().iter().filter_map(|w| w.due).min()
}
/// Look after all strips that are due. Only on the thread that asks, when nothing else waits there.
pub(crate) fn tend() {
    let now = Instant::now();
    let nobody = explorer_bars().is_empty();
    let off = RETURNED.load(SeqCst) || nobody;
    let mut all: Vec<(Place, How)> = vec![];
    let mut alone = vec![];
    for w in WISHES.lock().unwrap().iter_mut().filter(|w| w.due.is_some_and(|d| d <= now)) {
        match room(&w.place).filter(|_| !off) {
            // Nobody to ask, and `explorer` says when there is. Or another screen: whoever hears of that asks for another strip.
            None => w.due = Some(now + if nobody { NOBODY } else { Duration::from_secs(1) }),
            Some(r) => {
                if w.said == Said::Nowhere && crate::keeper::already(&w.place) {
                    // The copy before this one has asked for it.
                    w.said = Said::Right;
                }
                match next(w, r) {
                    None => well(w),
                    Some(how) => {
                        if w.tries == PATIENT && w.said != Said::Elsewhere {
                            alone.push(w.place[0] as isize);
                        }
                        all.push((w.place, how));
                    }
                }
            }
        }
    }
    if !all.is_empty() {
        // Nothing has come of it for two seconds. In case Explorer minds whose window it is, ours stands for itself from now on.
        alone.into_iter().for_each(crate::taskbar::stand_alone);
        for (p, _) in all.iter().filter(|a| a.1.straight) {
            renew(p[0] as isize);
        }
        if all.iter().any(|a| a.1.straight && a.1.makeshift) && TAKEN.load(SeqCst) {
            // It may have missed that its taskbar hides itself.
            set_state(ABS_AUTOHIDE);
        }
        let said = send(&all);
        let now = Instant::now();
        for w in WISHES.lock().unwrap().iter_mut() {
            let Some(n) = all.iter().position(|a| a.0 == w.place) else { continue };
            w.said = said[n];
            crate::keeper::lies(&w.place, w.said == Said::Right);
            w.tries += 1;
            let r = room(&w.place).unwrap_or(0);
            if next(w, r).is_none() {
                well(w);
            } else {
                let wait = pause(&PAUSES, w.tries - 1);
                w.due = Some(now + wait);
                crate::trace::late(&format!("    no room yet for {:x}: {:?}, {r} pixels, attempt {}, again in {} ms", w.place[0], w.said, w.tries, wait.as_millis()));
            }
        }
    }
}
fn well(w: &mut Wish) {
    crate::trace::late(&format!("    there is room for {:x}, after {} attempts", w.place[0], w.tries));
    (w.due, w.tries, w.since) = (None, 0, Instant::now());
}
/// Nothing else waits: tell those who want to know.
pub(crate) fn report() {
    static LACKED: Mutex<Vec<i64>> = Mutex::new(vec![]);
    let lack: Vec<i64> = WISHES.lock().unwrap().iter().filter(|w| w.due.is_some()).map(|w| w.place[0]).collect();
    let done = lack.is_empty();
    let mut was = LACKED.lock().unwrap();
    if *was != lack {
        *was = lack;
        if let Some(f) = &*HEARS.lock().unwrap() {
            f();
        }
    }
    drop(was);
    if done {
        let all = std::mem::take(&mut *WAITING.lock().unwrap());
        all.into_iter().for_each(|f| f());
    }
}

/// Have Explorer forget it and take note of it anew.
fn renew(h: isize) {
    let mut d = data(crate::util::hwnd(h));
    d.uCallbackMessage = MESSAGE.load(SeqCst);
    tell(ABM_REMOVE, &mut d);
    tell(ABM_NEW, &mut d);
}

/// How a second copy of the program is told to place a strip, see `place`.
pub const PLACE: &str = "--strip";
/// What it ends with, and the answers below that. Everything else means that something went wrong.
const DONE: i32 = 0x4000_0000;
/// So many fit in there.
const MOST: usize = 15;

fn send(all: &[(Place, How)]) -> Vec<Said> {
    // While the program starts Explorer is asked directly, and that is over before the first helper would run.
    let ours = || crate::stage::TRAY.load(SeqCst) || unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok_and(|h| crate::wins::pid(h) == unsafe { GetCurrentProcessId() });
    if !ours() {
        let said = put_all(all);
        // It may have come in between just now. Asking twice for the same does no harm.
        if !ours() {
            return said;
        }
    }
    all.chunks(MOST).flat_map(send_out).collect()
}
/// Windows gives the rectangle of a strip to the process that owns `Shell_TrayWnd`, in shared memory. But where our tray
/// host is in front that is ourselves, and to its own process it gives a mere address, which means nothing to Explorer when
/// the host passes it on. So another process has to ask.
fn send_out(all: &[(Place, How)]) -> Vec<Said> {
    let sent = Instant::now();
    let known = |p: &Place| [crate::keeper::stands_for(p[0] as isize) as i64, p[1], p[2], p[3], p[4], p[5]];
    let args = all.iter().flat_map(|(p, how)| known(p).into_iter().chain([how.straight as i64 + 2 * how.makeshift as i64])).map(|n| n.to_string());
    let child = std::env::current_exe().and_then(|exe| Command::new(exe).arg(PLACE).args(args).arg(crate::contract::speaks()).creation_flags(CREATE_NO_WINDOW.0).spawn());
    let Ok(mut child) = child else { return vec![Said::Nowhere; all.len()] };
    // If Explorer hangs, so does whoever asks it, and the next request must not wait for that.
    let code = loop {
        match child.try_wait() {
            Ok(None) if sent.elapsed() > Duration::from_secs(3) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Ok(Some(s)) => break s.code(),
            Err(_) => break None,
        }
    };
    crate::trace::late(&format!("    a helper has asked for {} strips, took {:.1} ms", all.len(), sent.elapsed().as_secs_f64() * 1000.0));
    if crate::stage::on() {
        // The pretended Explorer lives in here.
        return put_all(all);
    }
    unpack(code, all.len())
}
fn pack(said: &[Said]) -> i32 {
    said.iter().enumerate().fold(DONE, |c, (n, s)| c | (*s as i32) << (2 * n))
}
fn unpack(code: Option<i32>, n: usize) -> Vec<Said> {
    let one = |code: i32, n: usize| [Said::Right, Said::Elsewhere][..].get((code >> (2 * n) & 3) as usize).copied().unwrap_or(Said::Nowhere);
    (0..n).map(|n| code.filter(|c| c & DONE != 0 && *c > 0).map_or(Said::Nowhere, |c| one(c, n))).collect()
}
/// The other process. The windows must have their `Strip` already. Returns what it has to end with.
pub fn place(args: &[String]) -> i32 {
    let n: Vec<i64> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let all: Vec<(Place, How)> = n.as_chunks::<7>().0.iter().map(|&[a, b, c, d, e, f, how]| ([a, b, c, d, e, f], How { straight: how & 1 != 0, makeshift: how & 2 != 0 })).collect();
    if crate::stage::on() {
        return DONE;
    }
    pack(&put_all(&all))
}
/// All at once: Explorer lays out one screen after the other, and the next request is there already when it is done with one.
fn put_all(all: &[(Place, How)]) -> Vec<Said> {
    std::thread::scope(|s| {
        let each: Vec<_> = all.iter().map(|(p, how)| s.spawn(|| put(p, *how))).collect();
        each.into_iter().map(|t| t.join().unwrap_or(Said::Nowhere)).collect()
    })
}
fn put(place: &Place, how: How) -> Said {
    let to = rect(place);
    let say = |what: u32, r: RECT| {
        let mut d = data(crate::util::hwnd(place[0] as isize));
        (d.uEdge, d.rc) = (place[1] as u32, r);
        tell(what, &mut d);
        d.rc
    };
    let mut got = say(if how.straight { ABM_SETPOS } else { ABM_QUERYPOS }, to);
    if !how.straight && got == to {
        got = say(ABM_SETPOS, to);
    }
    if got == to {
        return Said::Right;
    }
    if got.top < got.bottom && got.left < got.right {
        return Said::Elsewhere;
    }
    if how.makeshift {
        if let Some(line) = line(place, got) {
            say(ABM_SETPOS, line);
        }
    }
    Said::Nowhere
}
/// Explorer has cut off so much that nothing is left, up to where it believes its taskbar to be. A line of one pixel there.
fn line(p: &Place, got: RECT) -> Option<RECT> {
    let to = rect(p);
    let near = 3 * (to.bottom - to.top);
    if p[1] == ABE_TOP as i64 {
        (got.top > to.top && got.top - to.top <= near).then_some(RECT { top: got.top, bottom: got.top + 1, ..to })
    } else {
        (got.bottom < to.bottom && to.bottom - got.bottom <= near).then_some(RECT { top: got.bottom - 1, bottom: got.bottom, ..to })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: Place = [5, ABE_BOTTOM as i64, 0, 1398, 2560, 1440];
    fn wish(said: Said, tries: usize) -> Wish {
        Wish { place: P, said, tries, due: Some(Instant::now()), since: Instant::now(), losses: 0 }
    }
    #[test]
    fn only_the_room_itself_counts() {
        assert!(next(&wish(Said::Right, 1), 42).is_none() && next(&wish(Said::Right, 1), 90).is_none());
        // On the list, and yet it does not count: it has to be a new one.
        assert_eq!(next(&wish(Said::Right, 1), 0), Some(How::default()));
        assert_eq!(next(&wish(Said::Right, 2), 0), Some(How { straight: true, makeshift: false }));
        // The room is that of Explorer's own taskbar, and will be gone with it.
        assert_eq!(next(&wish(Said::Nowhere, 0), 48), Some(How::default()));
        assert_eq!(next(&wish(Said::Elsewhere, 2), 48), Some(How::default()));
        // With a makeshift in place all it does is ask, but for one time.
        let straight = |n: &usize| next(&wish(Said::Nowhere, *n), 49).is_some_and(|h| h.straight);
        assert_eq!((0..500).filter(straight).collect::<Vec<_>>(), [ONCE]);
        // Something else has the edge, and stays.
        assert!(next(&wish(Said::Elsewhere, 8), 82).is_none());
    }
    #[test]
    fn it_never_gives_up_and_asks_less_and_less() {
        assert!((0..500).all(|n| next(&wish(Said::Nowhere, n), 0).is_some()));
        assert!(PAUSES.is_sorted() && LOST.is_sorted() && pause(&PAUSES, 500) == Duration::from_secs(30));
        assert_eq!(PAUSES[..PATIENT].iter().sum::<u64>(), 1940);
    }
    #[test]
    fn a_makeshift_ends_where_explorer_believes_its_taskbar_to_be() {
        let r = |top, bottom| RECT { left: 0, top, right: 2560, bottom };
        assert_eq!(line(&P, r(1398, 1392)), Some(r(1391, 1392)));
        assert_eq!(line(&P, r(1398, 1440)), None);
        assert_eq!(line(&P, r(0, 0)), None);
        let top = [5, ABE_TOP as i64, 0, 0, 2560, 42];
        assert_eq!(line(&top, r(48, 42)), Some(r(48, 49)));
    }
    #[test]
    fn a_helper_brings_the_answers_home() {
        let all = [Said::Right, Said::Nowhere, Said::Elsewhere];
        assert_eq!(unpack(Some(pack(&all)), 3), all);
        let full = [Said::Nowhere; MOST];
        assert_eq!(unpack(Some(pack(&full)), MOST), full);
        for wrong in [None, Some(0), Some(1), Some(-1073741819)] {
            assert_eq!(unpack(wrong, 2), [Said::Nowhere; 2]);
        }
    }
}
