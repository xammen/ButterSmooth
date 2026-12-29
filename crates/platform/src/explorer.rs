// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! One watcher for Explorer. It hears when Explorer goes, when it has a taskbar again and when something of Explorer's comes in
//! front, and tells the tray, the strips and the guard. Before, each of them looked every second or two.
//! Nothing is asked of Explorer here: Windows tells all of it.
use std::cell::Cell;
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use std::sync::Once;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The timer behind the events. Whatever Windows does not report, or another program does, is found then.
const SLOW: Duration = Duration::from_secs(30);
/// Without Explorer somebody waits for its taskbar.
const MISSED: Duration = Duration::from_secs(5);
/// Two that both want to be in front would go on for ever.
const APART: Duration = Duration::from_secs(2);
/// Explorer has more to do before it hears anything than to make the window.
const BEGINS: Duration = Duration::from_millis(500);

/// Set as soon as there is a taskbar. For the guard, which waits for more than this.
static WAITS: AtomicIsize = AtomicIsize::new(0);
/// `event` is set whenever Explorer has a taskbar, also for the one that is there already if nobody has watched so far.
pub fn wakes(event: HANDLE) {
    WAITS.store(event.0 as isize, SeqCst);
    watch();
}

/// Begin to watch, once in the life of the process.
pub(crate) fn watch() {
    static BEGUN: Once = Once::new();
    if !crate::stage::on() {
        BEGUN.call_once(|| crate::util::thread("explorer", follow));
    }
}

/// Explorer has a taskbar, another one than before.
fn here() {
    crate::trace::late("Explorer has a taskbar");
    crate::room::again();
    crate::tray::look();
    let event = WAITS.load(SeqCst);
    if event != 0 {
        let _ = unsafe { SetEvent(HANDLE(event as _)) };
    }
}

thread_local!(static HEARD: Cell<bool> = const { Cell::new(false) });

fn follow() {
    loop {
        match bar() {
            Some((h, pid)) => {
                stay(h, pid);
                crate::trace::late("Explorer's taskbar is gone");
            }
            None => {
                let _hook = Hook::new(EVENT_OBJECT_CREATE, 0, Some(made));
                // It may have come just before anybody listened.
                if bar().is_none() {
                    wait(None, Instant::now() + MISSED);
                }
            }
        }
    }
}
/// The first taskbar and its process. While Explorer starts, that of another screen may be there before.
fn bar() -> Option<(HWND, u32)> {
    let h = crate::taskbar::explorer_bars().into_iter().find(|h| crate::wins::class(*h) == "Shell_TrayWnd")?;
    Some((h, crate::wins::pid(h)))
}
/// For as long as this taskbar is there.
fn stay(h: HWND, pid: u32) {
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok();
    let _hook = Hook::new(EVENT_OBJECT_REORDER, pid, Some(raised));
    HEARD.set(false);
    let there = || crate::wins::pid(h) == pid;
    let mut ended = false;
    let begun = Instant::now();
    while !ended && begun.elapsed() < BEGINS {
        ended = wait(process, begun + BEGINS);
    }
    if !ended && there() {
        here();
    }
    let mut last = Instant::now();
    while !ended && there() {
        let next = last + if HEARD.get() { APART } else { SLOW };
        if Instant::now() < next {
            ended = wait(process, next);
            continue;
        }
        HEARD.set(false);
        last = Instant::now();
        crate::tray::look();
    }
    if let Some(p) = process {
        let _ = unsafe { CloseHandle(p) };
    }
}
/// Until something is heard, or then. `true` when the process has ended.
fn wait(process: Option<HANDLE>, till: Instant) -> bool {
    let before = HEARD.get();
    unsafe {
        loop {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            let left = till.saturating_duration_since(Instant::now());
            if HEARD.get() != before || left.is_zero() {
                return false;
            }
            let r = MsgWaitForMultipleObjectsEx(process.as_ref().map(std::slice::from_ref), left.as_millis() as u32 + 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            if process.is_some() && r == WAIT_OBJECT_0 {
                return true;
            }
            if r == WAIT_FAILED {
                // Not to go round and round.
                std::thread::sleep(left.min(APART));
            }
        }
    }
}

struct Hook(HWINEVENTHOOK);
impl Hook {
    fn new(event: u32, pid: u32, f: WINEVENTPROC) -> Hook {
        Hook(unsafe { SetWinEventHook(event, event, None, f, pid, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) })
    }
}
impl Drop for Hook {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.0) };
        HEARD.set(false);
    }
}
unsafe extern "system" fn made(_: HWINEVENTHOOK, _: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == OBJID_WINDOW.0 && crate::wins::class(h) == "Shell_TrayWnd" {
        HEARD.set(true);
    }
}
/// The windows of a desktop have another order when one of them comes in front, and it is the desktop that says so.
unsafe extern "system" fn raised(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    if h == unsafe { GetDesktopWindow() } {
        HEARD.set(true);
    }
}
