// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The strips outlive the copy of the program they belong to.
//!
//! Explorer drops a strip as soon as its window is gone, and lays out every maximised window anew, twice: once without the
//! strip and once for the next. So the windows it knows are not those of the bar. They belong to the process that watches over
//! the program (`guard.rs`) and stays when one copy follows another: the next one finds its room as it was, and Explorer has
//! nothing to do at all. What Explorer says about a strip is passed on to whichever copy has it now.
//!
//! That process may be older than the copy that asks, so the messages here have to stay as they are.
use crate::before;
use crate::taskbar::Place;
use crate::util::{hwnd, id};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Each data folder has its own instance, and its own keeper.
pub fn fingerprint() -> u64 {
    fingerprint_of(&crate::util::data_dir())
}
pub(crate) fn fingerprint_of(dir: &std::path::Path) -> u64 {
    if cfg!(test) {
        // The real keeper of whoever works on this computer is none of a test's business, nor is another test's.
        return std::process::id() as u64;
    }
    dir.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
fn keepers() -> HSTRING {
    HSTRING::from(format!("ButterSmoothKeeper-{:016x}", fingerprint()))
}
fn strips() -> HSTRING {
    HSTRING::from(format!("ButterSmoothStrip-{:016x}", fingerprint()))
}
/// `old`: as the keeper of a version before 0.1.0 hears it.
fn message(old: bool) -> u32 {
    unsafe { RegisterWindowMessageW(if old { before::KEEPER } else { w!("ButterSmoothKeeper") }) }
}
/// Watch over the process with this number. Answered with 1.
const WATCH: usize = 1;
/// Make a window for a strip. Answered with it.
const MAKE: usize = 2;
/// The window that hears what Explorer has to say about the strip, on the window of the strip.
const OWNER: PCWSTR = w!("ButterSmoothOwner");

// What the program does.

/// There is a keeper, or will be in a moment.
static EXPECTED: AtomicBool = AtomicBool::new(false);
/// The windows of our bars and those that stand for them at Explorer.
static KEPT: Mutex<Vec<(isize, isize)>> = Mutex::new(vec![]);

/// The one there is, and whether it comes from a version before 0.1.0. That one stays for as long as copies follow each other, and does
/// all this one does, if it is asked in its own words.
fn find() -> Option<(HWND, bool)> {
    let look = |class: HSTRING| unsafe { FindWindowExW(Some(HWND_MESSAGE), None, &class, None) }.ok();
    look(keepers()).map(|h| (h, false)).or_else(|| look(before::keepers().into()).map(|h| (h, true)))
}
/// Whether an earlier version looks after our strips, and after the taskbar should this copy fall over.
pub(crate) fn is_old() -> bool {
    find().is_some_and(|k| k.1)
}
fn tell(what: usize, n: isize) -> isize {
    let Some((k, old)) = find() else { return 0 };
    let mut said = 0;
    unsafe { SendMessageTimeoutW(k, message(old), WPARAM(what), LPARAM(n), SMTO_ABORTIFHUNG, 1000, Some(&mut said)) };
    said as isize
}
/// Have the keeper that is there watch over this process too. `false`: there is none.
pub fn watch(pid: u32) -> bool {
    tell(WATCH, pid as isize) == 1
}
/// The process of the keeper that is there.
pub fn process() -> Option<u32> {
    find().map(|k| crate::wins::pid(k.0)).filter(|p| *p != 0)
}
/// One is there or on its way, so it is worth waiting for.
pub fn expect() {
    EXPECTED.store(true, SeqCst);
}
/// Wait for it, but not for long and only once: without it everything goes on as well, only that the strips end with this copy.
pub fn ready() -> bool {
    let since = Instant::now();
    while EXPECTED.load(SeqCst) {
        if find().is_some() {
            return true;
        }
        if since.elapsed() > Duration::from_millis(700) {
            crate::trace::late("    nobody is there to keep the strips");
            EXPECTED.store(false, SeqCst);
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    false
}

/// The window Explorer knows for the strip of this one of ours. Where nobody keeps it that is the window itself.
pub(crate) fn stands_for(ours: isize) -> isize {
    KEPT.lock().unwrap().iter().find(|k| k.0 == ours).map_or(ours, |k| k.1)
}
fn note(ours: isize, kept: Option<isize>) {
    let mut all = KEPT.lock().unwrap();
    all.retain(|k| k.0 != ours && Some(k.1) != kept);
    all.extend(kept.map(|k| (ours, k)));
}
fn own(kept: isize, ours: isize) {
    let owner = if crate::wins::class(hwnd(kept)) == before::strips() { before::OWNER } else { OWNER };
    let _ = unsafe { SetPropW(hwnd(kept), owner, Some(HANDLE(ours as _))) };
}
/// All that are kept now, whoever they belong to.
fn all() -> Vec<isize> {
    let mut out = vec![];
    for class in [strips(), before::strips().into()] {
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(None, after, &class, None) } {
            out.push(id(h));
            after = Some(h);
        }
    }
    out
}
fn lies_at(kept: isize, p: &Place) -> bool {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(kept), &mut r) }.is_ok() && [r.left, r.top, r.right, r.bottom].map(i64::from) == p[2..6]
}
/// The strip of another copy lies just there: it is ours from now on, and Explorer need not hear of it.
pub(crate) fn adopt(p: &Place) -> bool {
    let ours = p[0] as isize;
    let Some(k) = all().into_iter().find(|k| lies_at(*k, p)) else { return false };
    own(k, ours);
    note(ours, Some(k));
    true
}
/// Have a window for the strip of this one of ours. `false`: it has to be its own.
pub(crate) fn make(ours: isize) -> bool {
    let known = stands_for(ours);
    if known != ours && unsafe { IsWindow(Some(hwnd(known))) }.as_bool() {
        return true;
    }
    let k = if ready() { tell(MAKE, ours) } else { 0 };
    note(ours, Some(k).filter(|k| *k != 0));
    k != 0
}
/// Its strip is where it was asked for, or is not. That is written down on the window itself, for the next copy.
pub(crate) fn lies(p: &Place, there: bool) {
    let ours = p[0] as isize;
    let k = stands_for(ours);
    if k != ours && lies_at(k, p) != there {
        let [l, t, r, b] = if there { [p[2], p[3], p[4], p[5]] } else { [0; 4] }.map(|n| n as i32);
        let _ = unsafe { SetWindowPos(hwnd(k), None, l, t, r - l, b - t, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER) };
    }
}
/// Another copy has left it exactly there.
pub(crate) fn already(p: &Place) -> bool {
    let k = stands_for(p[0] as isize);
    k != p[0] as isize && lies_at(k, p)
}
/// It is nobody's now, and `strangers` finds it.
pub(crate) fn leave(ours: isize) {
    note(ours, None);
}
/// Explorer has forgotten that strip.
pub(crate) fn gone(ours: isize) {
    let k = stands_for(ours);
    note(ours, None);
    if k != ours {
        close(k);
    }
}
fn close(kept: isize) {
    let _ = unsafe { PostMessageW(Some(hwnd(kept)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}
/// Those no bar of this copy has: `forget` is called for each, and then it is closed.
pub(crate) fn strangers(forget: impl Fn(isize)) {
    let ours: Vec<isize> = KEPT.lock().unwrap().iter().map(|k| k.1).collect();
    for k in all().into_iter().filter(|k| !ours.contains(k)) {
        forget(k);
        close(k);
    }
}

// What the keeper does.

thread_local!(static ASKED: RefCell<Vec<u32>> = const { RefCell::new(vec![]) });

unsafe extern "system" fn keeper(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m != message(false) {
            return DefWindowProcW(h, m, w, l);
        }
        match w.0 {
            WATCH => {
                ASKED.with_borrow_mut(|a| a.push(l.0 as u32));
                // Whoever waits for a message is to look.
                let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
                LRESULT(1)
            }
            MAKE => {
                let hi = GetModuleHandleW(None).unwrap_or_default();
                let made = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, &strips(), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None);
                LRESULT(made.map_or(0, |k| {
                    own(id(k), l.0);
                    id(k)
                }))
            }
            _ => LRESULT(0),
        }
    }
}
unsafe extern "system" fn strip(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if (WM_APP..0xC000).contains(&m) {
            let to = HWND(GetPropW(h, OWNER).0);
            // Between two copies there is nobody to hear it.
            if !to.is_invalid() && IsWindow(Some(to)).as_bool() {
                let _ = PostMessageW(Some(to), m, w, l);
            }
            return LRESULT(0);
        }
        if m == WM_DESTROY {
            let _ = RemovePropW(h, OWNER);
        }
        DefWindowProcW(h, m, w, l)
    }
}

/// The keeper itself, on the thread that made it.
pub struct Keeper(HWND);
impl Keeper {
    /// `None`: there is one already.
    pub fn new() -> Option<Keeper> {
        if find().is_some() {
            return None;
        }
        unsafe {
            let hi = GetModuleHandleW(None).ok()?;
            for (name, proc) in [(keepers(), keeper as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (strips(), strip)] {
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: PCWSTR(name.as_ptr()), ..Default::default() });
            }
            CreateWindowExW(Default::default(), &keepers(), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi.into()), None).ok().map(Keeper)
        }
    }
    /// Has somebody asked to be watched?
    pub fn asked(&self) -> bool {
        ASKED.with_borrow(|a| !a.is_empty())
    }
    pub fn take(&self) -> Vec<u32> {
        ASKED.take()
    }
    /// Hand on what comes in until one of these ends, somebody asks for something, or the time is over. Says which has ended.
    pub fn wait(&self, ends: &[HANDLE], time: Option<Duration>) -> Option<usize> {
        let till = time.map(|t| Instant::now() + t);
        loop {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                if self.asked() {
                    return None;
                }
                let left = till.map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).as_millis() as u32);
                let r = MsgWaitForMultipleObjectsEx(Some(ends), left, QS_ALLINPUT, MWMO_INPUTAVAILABLE).0 as usize;
                if r < ends.len() {
                    return Some(r);
                }
                if r != ends.len() {
                    // The time is over, or it cannot wait for these at all.
                    return None;
                }
            }
        }
    }
}
impl Drop for Keeper {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A keeper on a thread of its own, and two copies one after the other.
    #[test]
    fn a_strip_goes_from_one_copy_to_the_next() {
        assert!(!watch(1), "nobody is there");
        assert!(!make(5) && stands_for(5) == 5, "then it is the window itself");
        let (tx, rx) = std::sync::mpsc::channel();
        let (end, ended) = std::sync::mpsc::channel::<()>();
        let t = std::thread::spawn(move || {
            let k = Keeper::new().unwrap();
            tx.send(()).unwrap();
            let mut asked = vec![];
            while ended.try_recv().is_err() {
                k.wait(&[], Some(Duration::from_millis(5)));
                asked.extend(k.take());
            }
            asked
        });
        rx.recv().unwrap();
        expect();
        assert!(watch(77));
        // Two of our bars, somewhere nobody looks.
        let ours = |n: i64| -> Place { [1000 + n, 3, -9000 + n * 100, -9042, -8900 + n * 100, -9000] };
        for p in [ours(0), ours(1)] {
            assert!(make(p[0] as isize) && !already(&p));
            lies(&p, true);
            assert!(already(&p));
        }
        let was = [1000, 1001].map(stands_for);
        assert!(was.iter().all(|k| crate::wins::class(hwnd(*k)).starts_with("ButterSmoothStrip-")) && was[0] != was[1]);
        // The next copy has other windows, and the same places.
        let next = |n: i64| -> Place { [2000 + n, ours(n)[1], ours(n)[2], ours(n)[3], ours(n)[4], ours(n)[5]] };
        assert!(adopt(&next(1)));
        assert_eq!((stands_for(2001), stands_for(1001)), (was[1], 1001));
        assert!(!adopt(&[2002, 3, 0, 0, 7, 7]), "nothing lies there");
        // Lost at Explorer: nobody is to take it for one that lies there.
        lies(&next(1), false);
        assert!(!already(&next(1)) && !adopt(&next(1)));
        note(1000, None);
        let forgotten = std::cell::RefCell::new(vec![]);
        strangers(|k| forgotten.borrow_mut().push(k));
        assert_eq!(forgotten.into_inner(), [was[0]]);
        gone(2001);
        end.send(()).unwrap();
        assert_eq!(t.join().unwrap(), [77]);
        assert!(all().is_empty());
    }
}
