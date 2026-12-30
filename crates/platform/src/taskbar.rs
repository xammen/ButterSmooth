//! Hiding the Windows taskbar, and always being able to bring it back.
//!
//! Before anything is hidden the original state is written to a file. As long as that file
//! exists the taskbar is ours to restore: on exit, by the guard process, or on the next start.
use crate::before;
use crate::util::data_dir;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn note() -> PathBuf {
    data_dir().join("taskbar.txt")
}
/// The strips Explorer knows of, for whoever comes after this copy: the window of Explorer's taskbar, and ours.
fn strips_note() -> PathBuf {
    data_dir().join("strips.txt")
}

/// Explorer's taskbars. The tray host of this app has the same class name and must not be touched.
pub fn explorer_bars() -> Vec<HWND> {
    if crate::stage::on() {
        // One that is there, and not to be seen.
        return vec![HWND(1 as _)];
    }
    let mut out = vec![];
    unsafe {
        for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let mut after = None;
            while let Ok(h) = FindWindowExW(None, after, class, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid != GetCurrentProcessId() && crate::util::process_path(pid).is_some_and(|p| p.to_lowercase().ends_with("\\explorer.exe")) {
                    out.push(h);
                }
                after = Some(h);
            }
        }
    }
    out
}

// Commands of Explorer's taskbar. Microsoft does not document the numbers. The official ways look for the first taskbar and may find
// ours, or end in a message that no program can open this.
const RUN: usize = 401;
const SHOW_DESKTOP: usize = 407;

fn command(bar: HWND, id: usize) -> bool {
    unsafe { PostMessageW(Some(bar), WM_COMMAND, WPARAM(id), LPARAM(0)).is_ok() }
}
/// Hide all windows, or bring back those that were hidden. Explorer keeps track of them.
pub fn toggle_desktop() -> bool {
    explorer_bars().first().is_some_and(|b| command(*b, SHOW_DESKTOP))
}
/// Close the Start menu of Windows. The same would open it, so only for when it is open.
pub fn close_start() {
    if let Some(b) = explorer_bars().first() {
        let _ = unsafe { PostMessageW(Some(*b), WM_SYSCOMMAND, WPARAM(SC_TASKLIST as usize), LPARAM(0)) };
    }
}
/// Open the window that runs a command, and bring it to the front. Waits for it, so not for the interface.
pub fn run_dialog() -> bool {
    let Some(bar) = explorer_bars().first().copied() else { return false };
    let mut explorer = 0;
    unsafe { GetWindowThreadProcessId(bar, Some(&mut explorer)) };
    let dialogs = || {
        let (mut out, mut after) = (vec![], None);
        while let Ok(h) = unsafe { FindWindowExW(None, after, w!("#32770"), None) } {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if pid == explorer && unsafe { IsWindowVisible(h) }.as_bool() {
                out.push(h);
            }
            after = Some(h);
        }
        out
    };
    let before = dialogs();
    if !command(bar, RUN) {
        return false;
    }
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(20));
        if let Some(h) = dialogs().into_iter().find(|h| !before.contains(h)) {
            crate::util::foreground(h);
            return true;
        }
    }
    false
}

pub(crate) fn data(h: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() }
}
/// Every request to Explorer. What it is asked for one of our bars it is asked for the window that stands for it.
pub(crate) fn tell(what: u32, d: &mut APPBARDATA) -> usize {
    d.hWnd = crate::util::hwnd(crate::keeper::stands_for(d.hWnd.0 as isize));
    let since = Instant::now();
    let said = if crate::stage::on() { crate::stage::ask(what, d) } else { unsafe { SHAppBarMessage(what, d) } };
    if crate::trace::on() {
        let name = match what {
            ABM_NEW => "ABM_NEW",
            ABM_REMOVE => "ABM_REMOVE",
            ABM_SETPOS => "ABM_SETPOS",
            ABM_QUERYPOS => "ABM_QUERYPOS",
            ABM_GETSTATE => "ABM_GETSTATE",
            ABM_SETSTATE => "ABM_SETSTATE",
            _ => "ABM",
        };
        let (h, r) = (d.hWnd.0 as isize, d.rc);
        let more = match what {
            ABM_SETPOS | ABM_QUERYPOS => format!(" {h:x}: {} {} {} {}", r.left, r.top, r.right, r.bottom),
            ABM_SETSTATE => format!(" {}", d.lParam.0),
            ABM_GETSTATE => format!(": {said}"),
            _ => format!(" {h:x}"),
        };
        crate::trace::late(&format!("    {name}{more}, took {:.1} ms", since.elapsed().as_secs_f64() * 1000.0));
    }
    said
}
pub(crate) fn set_state(state: u32) {
    if let Some(h) = explorer_bars().first() {
        let mut d = data(*h);
        d.lParam = LPARAM(state as isize);
        tell(ABM_SETSTATE, &mut d);
    }
}

/// Whoever asks Explorer for something waits for its answer, and on some computers that takes very long. So a thread
/// of its own does the asking, one thing after the other, and the interface never stands still for it.
pub(crate) fn ask(what: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    static ASKER: OnceLock<Sender<Job>> = OnceLock::new();
    let asker = ASKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        crate::util::urgent_thread("taskbar", move || loop {
            // The strips have their turn when there is nothing else to do, so everything keeps its order.
            let wait = crate::room::due().map(|d| d.saturating_duration_since(Instant::now()));
            match wait.map_or_else(|| rx.recv().map_err(|_| RecvTimeoutError::Disconnected), |w| rx.recv_timeout(w)) {
                Ok(job) => job(),
                Err(RecvTimeoutError::Timeout) => crate::room::tend(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
            crate::room::report();
        });
        tx
    });
    let _ = asker.send(Box::new(what));
}
/// Do this once all that was asked so far is done.
pub fn then(what: impl FnOnce() + Send + 'static) {
    ask(what);
}
/// Wait until all that was asked so far is done, but not for longer than that.
pub fn finish(time: Duration) -> bool {
    let (tx, rx) = channel();
    ask(move || {
        let _ = tx.send(());
    });
    let since = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(()) => return true,
            Err(RecvTimeoutError::Timeout) if since.elapsed() < time => unsafe {
                // Explorer may be waiting for one of our windows itself. This lets them answer, and nothing else.
                let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
            },
            Err(_) => return false,
        }
    }
}

/// It is being given back, so nobody may hide it again.
pub(crate) static RETURNED: AtomicBool = AtomicBool::new(false);
/// This copy has taken its place, or is about to. One that is only tried out never does, also when a copy before it has left
/// its note behind.
static OURS: AtomicBool = AtomicBool::new(false);
/// This copy has seen to it that it is hidden, so there is nothing to ask Explorer for.
pub(crate) static TAKEN: AtomicBool = AtomicBool::new(false);

/// This copy has hidden it, and has not given it back since.
pub fn is_ours() -> bool {
    TAKEN.load(SeqCst)
}
pub fn hidden() -> bool {
    note().exists()
}
/// A copy before this one has hidden it, and it still is.
pub fn is_gone() -> bool {
    hidden() && in_sight().1 == 0
}
/// What a copy before this one has hidden stays hidden: it is not given back only to be taken away again.
///
/// It fades within `time`. On the screens in `under` something of ours lies over it by the end of that, so there it stays as
/// it is until then, or one would see through both. Only then is Explorer asked for anything: it is busy for a while after
/// that and shows its taskbars again and again, which nobody can see any more.
///
/// `gone` is called as soon as nothing is seen of them any more, or cannot be helped.
pub fn hide(under: Vec<isize>, time: Duration, gone: impl FnOnce() + Send + 'static) {
    ask(move || take(under, time, gone));
}
fn take(under: Vec<isize>, time: Duration, gone: impl FnOnce()) {
    if crate::leaving::is() {
        // It has just been given back for good.
        return gone();
    }
    if TAKEN.load(SeqCst) {
        cover();
        return gone();
    }
    let bars = explorer_bars();
    if bars.is_empty() && !hidden() {
        // Nobody can say how somebody has set it, and what is guessed now they would get back. `cover_again` sees to it once it comes.
        RETURNED.store(false, SeqCst);
        OURS.store(true, SeqCst);
        crate::trace::late("    Windows has no taskbar yet");
        return gone();
    }
    let state = tell(ABM_GETSTATE, &mut data(HWND::default())) as u32;
    if !hidden() && smooth_core::store::write_atomic(&note(), state.to_string().as_bytes()).is_err() {
        return gone();
    }
    RETURNED.store(false, SeqCst);
    OURS.store(true, SeqCst);
    let (mine, others): (Vec<HWND>, Vec<HWND>) = bars.iter().partition(|h| veil(**h));
    if others.is_empty() {
        crate::trace::late("    the taskbars of Windows fade");
    } else {
        crate::trace::late(&format!("    {} taskbars of Windows cannot be made to fade", others.len()));
    }
    if crate::stage::on() || bars.iter().any(|h| unsafe { IsWindowVisible(*h) }.as_bool()) {
        let free: Vec<HWND> = mine.iter().copied().filter(|h| !under.contains(&unsafe { MonitorFromWindow(*h, MONITOR_DEFAULTTONEAREST).0 as isize })).collect();
        let since = Instant::now();
        while since.elapsed() < time {
            let t = since.elapsed().as_secs_f32() / time.as_secs_f32();
            let left = 1.0 - t * t * (3.0 - 2.0 * t);
            free.iter().for_each(|h| opacity(*h, (left * 255.0) as u8));
            std::thread::sleep(Duration::from_millis(6));
        }
    }
    mine.iter().for_each(|h| opacity(*h, 0));
    cover();
    let since = Instant::now();
    // Those that did not fade go when Explorer gets to it.
    while in_sight().1 > 0 && since.elapsed() < Duration::from_millis(300) {
        std::thread::sleep(Duration::from_millis(4));
    }
    crate::trace::late(if in_sight().1 == 0 { "    nothing is seen of them any more" } else { "    some of them can still be seen" });
    gone();
    if state & ABS_AUTOHIDE == 0 {
        set_state(ABS_AUTOHIDE);
        cover();
    }
    TAKEN.store(true, SeqCst);
}

/// The mark on a window of Explorer that we have made see-through, so that everybody knows what to undo: this copy, the
/// guard, `--restore`. It lives as long as the window, and a new Explorer has new windows.
const VEILED: PCWSTR = w!("ButterSmoothVeiled");
fn is_veiled(h: HWND) -> bool {
    [VEILED, before::VEILED].into_iter().any(|mark| !unsafe { GetPropW(h, mark) }.is_invalid())
}
/// Make it possible to see through this window. Explorer has a say in that once, now, while it has nothing else to do. From
/// then on `opacity` needs nobody, and however often Explorer shows the window, nothing is seen of it.
fn veil(h: HWND) -> bool {
    unsafe {
        if crate::stage::on() || is_veiled(h) {
            return true;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        // Somebody else sees to that already, and it is not ours to undo.
        if ex & WS_EX_LAYERED.0 as isize != 0 || IsHungAppWindow(h).as_bool() || SetPropW(h, VEILED, Some(HANDLE(1 as _))).is_err() {
            return false;
        }
        // The guard of an earlier version has to know what to undo, too.
        if crate::keeper::is_old() {
            let _ = SetPropW(h, before::VEILED, Some(HANDLE(1 as _)));
        }
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        let ok = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).is_ok();
        if !ok {
            unveil(h);
        }
        ok
    }
}
fn opacity(h: HWND, a: u8) {
    let _ = unsafe { SetLayeredWindowAttributes(h, COLORREF(0), a, LWA_ALPHA) };
}
fn come_to_light(bars: &[HWND], time: Duration) {
    let since = Instant::now();
    while since.elapsed() < time {
        let t = since.elapsed().as_secs_f32() / time.as_secs_f32();
        bars.iter().for_each(|h| opacity(*h, (t * t * (3.0 - 2.0 * t) * 255.0) as u8));
        std::thread::sleep(Duration::from_millis(6));
    }
}
/// Just as it was before `veil`.
fn unveil(h: HWND) {
    if is_veiled(h) {
        unsafe {
            // This one needs nobody, so it is seen again whatever Explorer does with the rest.
            opacity(h, 255);
            SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) & !(WS_EX_LAYERED.0 as isize));
            for mark in [VEILED, before::VEILED] {
                let _ = RemovePropW(h, mark);
            }
        }
    }
}
/// One that Explorer has only just made.
fn conceal(h: HWND) {
    if !RETURNED.load(SeqCst) && hidden() && veil(h) {
        opacity(h, 0);
    }
}
/// How tall the taskbar of Windows on this screen is, in pixels.
pub fn height(monitor: isize) -> Option<i32> {
    let h = explorer_bars().into_iter().find(|h| unsafe { MonitorFromWindow(*h, MONITOR_DEFAULTTONEAREST).0 as isize == monitor })?;
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    Some(r.bottom - r.top)
}

/// Whether Explorer has another taskbar than the last time somebody asked. `TaskbarCreated` says so, but we send that
/// ourselves to have the icons of all programs, and Windows does when the size of things on the screen changes.
pub fn is_new() -> bool {
    static KNOWN: Mutex<Option<isize>> = Mutex::new(None);
    let now = explorer_bars().first().map_or(0, |h| h.0 as isize);
    changed(&mut KNOWN.lock().unwrap(), now)
}
/// The first look only remembers it, or that there was none, which is 0. While there is none, there is nothing new either.
fn changed(known: &mut Option<isize>, now: isize) -> bool {
    if now == 0 && known.is_some() {
        false
    } else {
        known.replace(now).is_some_and(|k| k != now)
    }
}
/// Hide what Explorer has shown again.
pub fn cover() {
    if RETURNED.load(SeqCst) || !hidden() {
        return;
    }
    for h in explorer_bars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                // Not waiting: if Explorer hangs, the bar must not hang with it.
                let _ = ShowWindowAsync(h, SW_HIDE);
                crate::trace::late(&format!("    a taskbar of Windows was in sight and is hidden: {:x}", h.0 as isize));
            }
        }
    }
}
/// Explorer has shown one of its windows again, which it does several times while its taskbar learns to hide itself. Called
/// at once, by whoever hears of it, so that nobody gets to see it. Not for ever, in case Explorer insists: `cover` looks
/// again a little later anyway.
pub fn shown(h: HWND) {
    static LAST: Mutex<Vec<Instant>> = Mutex::new(vec![]);
    if !OURS.load(SeqCst) || RETURNED.load(SeqCst) || !hidden() || !explorer_bars().contains(&h) {
        return;
    }
    if !is_veiled(h) {
        let h = h.0 as isize;
        ask(move || conceal(crate::util::hwnd(h)));
    }
    if patience(&mut LAST.lock().unwrap(), Instant::now()) {
        let _ = unsafe { ShowWindowAsync(h, SW_HIDE) };
        crate::trace::late(&format!("    a taskbar of Windows has come back and is hidden at once: {:x}", h.0 as isize));
    }
}
/// Up to thirty times in two seconds.
fn patience(last: &mut Vec<Instant>, now: Instant) -> bool {
    last.retain(|t| now - *t < Duration::from_secs(2));
    let ok = last.len() < 30;
    if ok {
        last.push(now);
    }
    ok
}
/// How many of Explorer's taskbars are shown, and how many of those have more than an edge on the screen and can be seen.
pub(crate) fn in_sight() -> (usize, usize) {
    let bars = explorer_bars();
    let shown = bars.iter().filter(|h| unsafe { IsWindowVisible(**h).as_bool() });
    let there = |h: &&HWND| unsafe {
        let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        let ok = GetWindowRect(**h, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(**h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool();
        let s = m.rcMonitor;
        let mut a = 255u8;
        let clear = GetLayeredWindowAttributes(**h, None, Some(&mut a), None).is_ok() && a == 0;
        ok && !clear && (r.right.min(s.right) - r.left.max(s.left)).min(r.bottom.min(s.bottom) - r.top.max(s.top)) > 4
    };
    (shown.clone().count(), shown.filter(there).count())
}
/// Look whether all of it is still hidden. After Explorer has restarted its new taskbar knows nothing of the old one.
pub fn cover_again() {
    cover();
    ask(|| {
        if RETURNED.load(SeqCst) && OURS.load(SeqCst) && hidden() {
            // It was given back while there was none. This one still does what the last one was told.
            return restore();
        }
        if OURS.load(SeqCst) && !RETURNED.load(SeqCst) && !hidden() {
            // There was none when it was to be hidden.
            return take(vec![], Duration::ZERO, || {});
        }
        explorer_bars().into_iter().for_each(conceal);
        // Only if it has to be: Explorer has everything on all screens find its place again, for up to a quarter of a second.
        let knows = || tell(ABM_GETSTATE, &mut data(HWND::default())) as u32 & ABS_AUTOHIDE != 0;
        if !RETURNED.load(SeqCst) && hidden() && !knows() {
            set_state(ABS_AUTOHIDE);
            cover();
        }
    });
}
/// Put everything back, without waiting for Explorer longer than that. The guard does what is not done by then.
pub fn give_back(time: Duration) {
    ask(restore);
    if !time.is_zero() {
        finish(time);
    }
}
/// Put everything back while the bar goes: Explorer makes room for its taskbars and shows them while nobody can see them yet, so
/// all windows move once and at once, and `wait` from now they come to light within `time`.
pub fn give_back_softly(wait: Duration, time: Duration) {
    let at = Instant::now() + wait;
    ask(move || put_back(Some((at, time))));
}
/// Put everything back. Safe to call at any time, from any process, but it waits for Explorer.
pub fn restore() {
    put_back(None);
}
fn put_back(softly: Option<(Instant, Duration)>) {
    TAKEN.store(false, SeqCst);
    let bars = explorer_bars();
    let Ok(t) = std::fs::read_to_string(note()) else {
        // Never leave one behind that nobody can see.
        return bars.into_iter().for_each(unveil);
    };
    RETURNED.store(true, SeqCst);
    if bars.is_empty() {
        // Explorer is not running; it will start with a visible taskbar and the note stays for later, see `cover_again`.
        return;
    }
    let softly = softly.filter(|_| crate::stage::on() || bars.iter().all(|h| is_veiled(*h)));
    if softly.is_none() {
        bars.iter().for_each(|h| unveil(*h));
    }
    let show = || {
        for h in &bars {
            unsafe {
                let _ = ShowWindowAsync(*h, SW_SHOWNA);
            }
        }
    };
    show();
    set_state(t.trim().parse().unwrap_or(ABS_ALWAYSONTOP));
    if let Some((at, time)) = softly {
        show();
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
        crate::trace::late("    the taskbars of Windows come to light");
        come_to_light(&bars, time);
    }
    // Not before Explorer has answered. If it never does, there still is something for the guard to go by.
    let _ = std::fs::remove_file(note());
    // Another copy that is still running may have hidden it in the meantime.
    bars.iter().for_each(|h| unveil(*h));
    show();
}

/// A taskbar that hides itself can come back stuck in view, until the pointer passes over it.
/// Called once things have calmed down after `restore`.
pub fn settle() {
    let stuck = || unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        explorer_bars().into_iter().any(|h| {
            let mut r = RECT::default();
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let ok = IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool();
            let s = m.rcMonitor;
            let inside = (r.right.min(s.right) - r.left.max(s.left)).max(0) * (r.bottom.min(s.bottom) - r.top.max(s.top)).max(0);
            // In use, or meant to be there: not stuck.
            ok && inside * 2 > (r.right - r.left) * (r.bottom - r.top) && !PtInRect(&r, p).as_bool()
        })
    };
    let state = tell(ABM_GETSTATE, &mut data(HWND::default())) as u32;
    if state & ABS_AUTOHIDE != 0 && !hidden() && stuck() {
        set_state(ABS_ALWAYSONTOP);
        set_state(state);
    }
}

/// Reserves a strip along the screen edge, so maximised windows do not go under the bar.
pub struct Strip {
    hwnd: isize,
    /// Where it was asked for last.
    last: Option<Place>,
}
impl Strip {
    /// For the bar in this window. If the copy before this one has left a strip just at `place`, that is the one.
    pub fn new(place: Place, message: u32) -> Strip {
        crate::room::MESSAGE.store(message, SeqCst);
        let hwnd = place[0] as isize;
        ask(move || {
            crate::room::early_is_over();
            if crate::room::is_free(&place) && crate::keeper::adopt(&place) {
                return crate::trace::late(&format!("    the strip of {hwnd:x} is there already"));
            }
            let kept = crate::keeper::make(hwnd);
            let mut d = data(crate::util::hwnd(hwnd));
            d.uCallbackMessage = message;
            tell(ABM_NEW, &mut d);
            if !kept {
                remember(|v| v.push(hwnd));
            }
        });
        Strip { hwnd, last: None }
    }
    /// For `room::reserve`, unless that has been asked for already: every request has Explorer lay out all maximised windows.
    pub fn moved(&mut self, to: Place) -> Option<Place> {
        (self.last.replace(to) != Some(to)).then_some(to)
    }
    /// Explorer has forgotten it, or another copy sees to it.
    pub fn forget(self) {
        crate::room::forget(self.hwnd);
        std::mem::forget(self);
    }
}
/// The bars of a copy that is only just beginning have these numbers instead of windows.
pub(crate) const EARLY: isize = 32;
/// Where the copy that runs keeps windows away, on all screens. To be asked before it goes.
pub fn kept_now() -> Vec<Place> {
    if !hidden() {
        // Whatever is kept there is not ours alone.
        return vec![];
    }
    let free = |m: &crate::util::Monitor| crate::stage::work(m.id).or_else(|| crate::util::margins(m.id)).unwrap_or_default();
    let all = crate::util::monitors().into_iter().flat_map(|m| {
        let (above, below) = free(&m);
        [(true, above), (false, below)].into_iter().filter(|x| x.1 > 0).map(|(top, height)| place(0, &m, top, height)).collect::<Vec<_>>()
    });
    all.zip(1..=EARLY as i64).map(|(p, n)| [n, p[1], p[2], p[3], p[4], p[5]]).collect()
}
fn make_early(p: Place, message: u32) {
    crate::room::MESSAGE.store(message, SeqCst);
    ask(move || {
        if crate::room::is_free(&p) || !crate::keeper::make(p[0] as isize) {
            return;
        }
        let mut d = data(crate::util::hwnd(p[0] as isize));
        d.uCallbackMessage = message;
        tell(ABM_NEW, &mut d);
    });
}
/// It is gone, and its strips with it. An earlier version takes them along. Until this copy has windows it is most of a second,
/// and all that time others would have the whole screen, so somebody keeps the places at once. The bar then finds them as they were.
pub fn keep_early(all: Vec<Place>, message: u32) {
    for p in &all {
        make_early(*p, message);
    }
    crate::room::reserve(all);
}
/// Window, edge, left, top, right, bottom.
pub type Place = [i64; 6];
/// Where the strip for the bar in this window is to be.
pub fn place(hwnd: isize, m: &crate::util::Monitor, top: bool, height: i32) -> Place {
    let (from, to) = if top { (m.y, m.y + height) } else { (m.y + m.h - height, m.y + m.h) };
    let edge = if top { ABE_TOP } else { ABE_BOTTOM };
    [hwnd as i64, edge as i64, m.x as i64, from as i64, (m.x + m.w) as i64, to as i64]
}
impl Drop for Strip {
    fn drop(&mut self) {
        let h = self.hwnd;
        crate::room::forget(h);
        ask(move || {
            tell(ABM_REMOVE, &mut data(crate::util::hwnd(h)));
            crate::keeper::gone(h);
            remember(|v| v.retain(|x| *x != h));
        });
    }
}
/// The strip of this window is no longer kept by anybody, but its own. Only on the thread that asks.
pub(crate) fn stand_alone(h: isize) {
    if crate::keeper::stands_for(h) != h {
        crate::trace::late(&format!("    the strip of {h:x} is not kept any more"));
        tell(ABM_REMOVE, &mut data(crate::util::hwnd(h)));
        crate::keeper::gone(h);
        let mut d = data(crate::util::hwnd(h));
        d.uCallbackMessage = crate::room::MESSAGE.load(SeqCst);
        tell(ABM_NEW, &mut d);
        remember(|v| v.push(h));
    }
}
/// Write down which strips are there.
fn remember(change: impl FnOnce(&mut Vec<isize>)) {
    static NOW: Mutex<Vec<isize>> = Mutex::new(vec![]);
    let mut v = NOW.lock().unwrap();
    change(&mut v);
    let of = explorer_bars().first().map_or(0, |h| h.0 as isize);
    let _ = if v.is_empty() { std::fs::remove_file(strips_note()) } else { std::fs::write(strips_note(), v.iter().fold(of.to_string(), |t, h| format!("{t} {h}"))) };
}
/// The strips no bar of this copy has: left by one before it that is gone. Explorer drops one by itself when its window is no
/// more, but not always at once, and those of the keeper stay until somebody says so.
pub fn clear_old_strips() {
    clear_kept_strips();
    ask(|| {
        let Ok(t) = std::fs::read_to_string(strips_note()) else { return };
        let _ = std::fs::remove_file(strips_note());
        for h in left_behind(&t, explorer_bars().first().map(|h| h.0 as isize)) {
            // The number may belong to somebody else by now.
            if !unsafe { IsWindow(Some(crate::util::hwnd(h))) }.as_bool() {
                tell(ABM_REMOVE, &mut data(crate::util::hwnd(h)));
            }
        }
    });
}
/// Only those of the keeper.
pub fn clear_kept_strips() {
    ask(|| {
        crate::room::early_is_over();
        (1..=EARLY).for_each(crate::keeper::leave);
        crate::keeper::strangers(|h| {
            tell(ABM_REMOVE, &mut data(crate::util::hwnd(h)));
        });
    });
}
/// Only if it is still the same Explorer. Another one has never heard of them.
fn left_behind(note: &str, explorer: Option<isize>) -> Vec<isize> {
    let mut n = note.split_whitespace().filter_map(|n| n.parse().ok());
    if n.next() == explorer.filter(|h| *h != 0) {
        n.collect()
    } else {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "shows the real desktop twice, run with ButterSmooth replacing the taskbar"]
    fn show_desktop_minimizes_and_restores_a_window() {
        unsafe {
            let h = CreateWindowExW(WS_EX_APPWINDOW, w!("STATIC"), w!("ButterSmooth test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 80, 80, 240, 100, None, None, None, None).unwrap();
            let settle = || {
                let until = Instant::now() + Duration::from_millis(800);
                while Instant::now() < until {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            };
            settle();
            for minimized in [true, false] {
                assert!(toggle_desktop());
                settle();
                assert_eq!(IsIconic(h).as_bool(), minimized);
            }
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    #[ignore = "opens a window of Windows for a moment"]
    fn the_run_window_comes_to_the_front() {
        assert!(run_dialog());
        std::thread::sleep(Duration::from_millis(200));
        unsafe {
            let h = GetForegroundWindow();
            let mut name = [0; 20];
            let n = GetClassNameW(h, &mut name) as usize;
            assert_eq!(String::from_utf16_lossy(&name[..n]), "#32770");
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
        }
    }
    #[test]
    fn only_another_taskbar_is_new() {
        let mut known = None;
        assert_eq!([7, 7, 0, 7, 9, 9].map(|now| changed(&mut known, now)), [false, false, false, false, true, false]);
        // At log-on it may come after us.
        let mut known = None;
        assert_eq!([0, 0, 7, 7].map(|now| changed(&mut known, now)), [false, false, true, false]);
    }
    #[test]
    fn a_taskbar_that_insists_is_not_fought_for_ever() {
        let (mut last, t) = (vec![], Instant::now());
        assert_eq!((0..50).filter(|n| patience(&mut last, t + Duration::from_millis(n * 10))).count(), 30);
        assert!(patience(&mut last, t + Duration::from_secs(3)), "later it is hidden again");
    }
    #[test]
    fn a_strip_is_asked_for_once() {
        let m = |x| crate::util::Monitor { id: 1, name: String::new(), x, y: 0, w: 100, h: 100, scale: 1.0, primary: true };
        let mut s = std::mem::ManuallyDrop::new(Strip { hwnd: 5, last: None });
        let at = |x, top, height| place(5, &m(x), top, height);
        assert_eq!(s.moved(at(0, false, 42)), Some([5, ABE_BOTTOM as i64, 0, 58, 100, 100]));
        assert_eq!(s.moved(at(0, false, 42)), None);
        assert!(s.moved(at(0, false, 40)).is_some() && s.moved(at(9, false, 40)).is_some() && s.moved(at(9, true, 40)).is_some());
    }
    #[test]
    fn nobody_waits_for_an_explorer_that_does_not_answer() {
        let (tx, rx) = channel::<()>();
        let (done, order) = channel();
        let first = done.clone();
        ask(move || {
            let _ = rx.recv();
            let _ = first.send(1);
        });
        ask(move || {
            let _ = done.send(2);
        });
        assert!(!finish(Duration::from_millis(30)), "it is still busy, and we go on");
        drop(tx);
        assert!(finish(Duration::from_secs(5)));
        assert_eq!(order.iter().collect::<Vec<_>>(), [1, 2]);
    }
    /// A window of our own, never shown.
    fn window(ex: WINDOW_EX_STYLE) -> HWND {
        unsafe { CreateWindowExW(ex, w!("Static"), w!(""), WS_POPUP, -30000, -30000, 40, 10, None, None, None, None) }.unwrap()
    }
    fn style(h: HWND) -> isize {
        unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) }
    }
    #[test]
    fn a_window_that_was_made_invisible_is_just_as_before_afterwards() {
        let h = window(WS_EX_TOOLWINDOW | WS_EX_TOPMOST);
        let was = style(h);
        assert!(veil(h) && veil(h) && is_veiled(h));
        opacity(h, 0);
        let mut a = 255;
        unsafe { GetLayeredWindowAttributes(h, None, Some(&mut a), None) }.unwrap();
        assert_eq!(a, 0);
        unveil(h);
        assert_eq!(style(h), was);
        assert!(!is_veiled(h));
        // Once more does no harm.
        unveil(h);
        assert_eq!(style(h), was);
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn it_comes_to_light_bit_by_bit_and_is_as_before() {
        let h = window(WS_EX_TOOLWINDOW);
        let was = style(h);
        assert!(veil(h));
        opacity(h, 0);
        let (at, stop) = (h.0 as isize, std::sync::Arc::new(AtomicBool::new(false)));
        let done = stop.clone();
        let watcher = std::thread::spawn(move || {
            let mut seen = vec![];
            while !done.load(SeqCst) {
                let mut a = 0;
                if unsafe { GetLayeredWindowAttributes(crate::util::hwnd(at), None, Some(&mut a), None) }.is_ok() {
                    seen.push(a);
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            seen
        });
        come_to_light(&[h], Duration::from_millis(160));
        stop.store(true, SeqCst);
        let seen = watcher.join().unwrap();
        assert!(seen.windows(2).all(|p| p[0] <= p[1]), "it only ever gets lighter: {seen:?}");
        assert!(seen.iter().any(|a| (30..220).contains(a)), "and not all at once: {seen:?}");
        unveil(h);
        assert_eq!(style(h), was);
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn a_window_somebody_else_has_made_see_through_is_left_alone() {
        let h = window(WS_EX_LAYERED | WS_EX_TOOLWINDOW);
        let was = style(h);
        assert!(!veil(h) && !is_veiled(h));
        unveil(h);
        assert_eq!(style(h), was);
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn strips_are_cleared_only_where_they_are_known() {
        assert_eq!(left_behind("5 100 200", Some(5)), [100, 200]);
        assert!(left_behind("5 100 200", Some(6)).is_empty());
        assert!(left_behind("0 100", None).is_empty() && left_behind("", Some(5)).is_empty() && left_behind("x", Some(5)).is_empty());
    }
}
