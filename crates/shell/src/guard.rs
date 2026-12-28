//! A second, tiny process that waits for the first one to end. However that happens, the
//! Windows taskbar comes back. It also keeps the strips of the bar (`keeper.rs`), so it stays when one copy follows another and
//! then watches over that one.
use smooth_platform::keeper::{self, Keeper};
use smooth_platform::{taskbar, util};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;

pub use smooth_platform::keeper::fingerprint;

/// What a program that has panicked ends with.
pub const PANIC: u32 = 101;
/// And one that has made way for another copy.
pub const RELIEVED: u32 = 102;
/// How a copy is started that takes the place of one that has crashed: without any show.
pub const AGAIN: &str = "--again";

/// Who has lived that long, in seconds, is started again.
const STEADY: i64 = 60;
/// Another copy says so within that time if it knows the keeper. Earlier versions have a guard of their own.
const SAYS_SO: Duration = Duration::from_millis(500);

fn spawn(how: &str, pid: u32) {
    if let Ok(exe) = std::env::current_exe() {
        // Its own process group, so closing a console does not take it along.
        let _ = Command::new(exe).args([how, &pid.to_string()]).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    }
}
/// Have somebody watch over this process: the one that is there from the copy before, or a new one. Starting a process takes a
/// moment, and nobody waits for that here.
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if ONCE.is_completed() {
        return;
    }
    ONCE.call_once(keeper::expect);
    util::urgent_thread("guard", || {
        let me = std::process::id();
        if !keeper::watch(me) {
            spawn("--guard", me);
        }
    });
}
/// The guard is started by a process that ends at once. That way it belongs to nobody, and
/// "End process tree" in Task Manager does not reach it.
pub fn detach(pid: u32) {
    spawn("--watch", pid);
}

/// A copy of the program that is watched.
struct Watched {
    process: HANDLE,
    /// Its file, to start it again. An update gives the file of this process another name.
    exe: Option<PathBuf>,
    /// Not by the clock, which somebody may set.
    since: Instant,
}
impl Watched {
    /// `None` if it was gone before anybody could look: the taskbar has to come back then as well, but nobody knows whether
    /// another copy is to be started.
    fn new(pid: u32) -> Option<Watched> {
        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        Some(Watched { process, exe: util::process_path(pid).map(PathBuf::from), since: Instant::now() })
    }
    /// What it ended with and how many seconds it was watched.
    fn end(&self) -> (u32, i64) {
        let mut code = 0;
        let _ = unsafe { GetExitCodeProcess(self.process, &mut code) };
        (code, self.since.elapsed().as_secs() as i64)
    }
}
impl Drop for Watched {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.process) };
    }
}

/// The guard itself.
pub fn watch(pid: u32) {
    let Some(k) = Keeper::new() else {
        // Another one has come in between.
        keeper::watch(pid);
        return;
    };
    let mut all: Vec<Watched> = Watched::new(pid).into_iter().collect();
    // Holds almost nothing in memory while it waits.
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    let mut last = None;
    loop {
        all.extend(k.take().into_iter().filter_map(Watched::new));
        if all.is_empty() {
            if !followed(&k, last.take()) {
                return;
            }
            continue;
        }
        let ends: Vec<HANDLE> = all.iter().map(|w| w.process).collect();
        if let Some(n) = k.wait(&ends, None) {
            // While one copy takes over from another there are two, and the taskbar is left alone as long as one lives.
            last = Some(all.remove(n));
        }
    }
}
/// Nobody is left. Does another copy follow, and does it want this guard? If not, everything is given back.
fn followed(k: &Keeper, last: Option<Watched>) -> bool {
    let (code, lived) = last.as_ref().map_or((0, 0), Watched::end);
    crate::report::stopped(code);
    if let Some(patience) = after(code, lived) {
        // Another copy comes at once, and finds everything as it was: no taskbar in between, and no window moves.
        if code != RELIEVED {
            if let Some(exe) = last.and_then(|w| w.exe.clone()).or_else(|| std::env::current_exe().ok()) {
                let _ = Command::new(exe).arg(AGAIN).spawn();
            }
        }
        let since = Instant::now();
        while !k.asked() && !running() && since.elapsed() < patience {
            k.wait(&[], Some(Duration::from_millis(50)));
        }
    }
    bring_back(&Windows(k));
    if !k.asked() && running() {
        k.wait(&[], Some(SAYS_SO));
    }
    if !k.asked() {
        // An earlier version, which has strips of its own.
        taskbar::clear_kept_strips();
        taskbar::finish(Duration::from_secs(2));
    }
    k.asked()
}

/// What the guard has to do with, so that it can be tried without.
trait World {
    /// Is there another copy? It looks after the taskbar itself.
    fn running(&self) -> bool;
    fn hidden(&self) -> bool;
    fn restore(&self);
    fn clear(&self);
    fn settle(&self);
    fn wait(&self, seconds: u64);
}
struct Windows<'a>(&'a Keeper);
impl World for Windows<'_> {
    fn running(&self) -> bool {
        self.0.asked() || running()
    }
    fn hidden(&self) -> bool {
        taskbar::hidden()
    }
    fn restore(&self) {
        taskbar::restore();
    }
    fn clear(&self) {
        taskbar::clear_old_strips();
        taskbar::finish(Duration::from_secs(2));
    }
    fn settle(&self) {
        taskbar::settle();
    }
    fn wait(&self, seconds: u64) {
        let since = Instant::now();
        // Whatever Explorer has to say in the meantime is heard.
        while let Some(left) = Duration::from_secs(seconds).checked_sub(since.elapsed()).filter(|_| !self.0.asked()) {
            self.0.wait(&[], Some(left));
        }
    }
}
/// Give the taskbar back. Another copy may come at any moment, and from then on it is not ours to touch.
fn bring_back(w: &impl World) {
    if w.running() {
        return;
    }
    w.restore();
    w.clear();
    w.wait(2);
    if w.running() {
        return;
    }
    w.settle();
    // Explorer itself may be down, or just starting. Wait until there is a taskbar to give back.
    for _ in 0..600 {
        if !w.hidden() {
            return;
        }
        w.wait(1);
        if w.running() {
            return;
        }
        w.restore();
        if !w.hidden() {
            w.wait(2);
            if !w.running() {
                w.settle();
            }
        }
    }
}

/// How long to wait for another copy before the taskbar comes back; `None` if none is to be expected. After a crash there is
/// one, but not in circles, and not when somebody ended the program on purpose.
fn after(code: u32, lived: i64) -> Option<Duration> {
    match code {
        // An old version starts the new one, and that may be looked at by whoever looks for viruses.
        RELIEVED => Some(Duration::from_secs(8)),
        PANIC | 0xC000_0000.. if lived > STEADY => Some(Duration::from_secs(5)),
        _ => None,
    }
}

/// After a panic: does the guard see to the rest?
pub fn sees_to_it(lived: Duration) -> bool {
    after(PANIC, lived.as_secs() as i64 - 1).is_some()
}

fn name() -> HSTRING {
    HSTRING::from(format!("Local\\SmoothShell-{:016x}", fingerprint()))
}
fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name()).map(|m| CloseHandle(m)).is_ok() }
}
/// `true` when this is the only instance using this data folder.
pub fn alone() -> bool {
    unsafe {
        let Ok(m) = CreateMutexW(None, false, &name()) else { return false };
        // Kept open until the process ends, but not if it belongs to somebody else: it would outlive them.
        let ours = GetLastError() != ERROR_ALREADY_EXISTS;
        if !ours {
            let _ = CloseHandle(m);
        }
        ours
    }
}
/// Be one of the two copies for as long as one takes over from the other: nobody else starts in between.
pub fn beside() {
    // Kept open until the process ends.
    let _ = unsafe { CreateMutexW(None, false, &name()) };
}
/// Wait for a process to end, but not for longer than that.
pub fn ended(pid: u32, time: Duration) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let gone = WaitForSingleObject(p, time.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    /// Explorer is there after so many seconds, and another copy.
    struct Tale {
        explorer: u64,
        copy: u64,
        now: Cell<u64>,
        hidden: Cell<bool>,
        done: RefCell<Vec<(&'static str, u64)>>,
    }
    impl Tale {
        fn told(explorer: u64, copy: u64) -> Vec<(&'static str, u64)> {
            let t = Tale { explorer, copy, now: Cell::new(0), hidden: Cell::new(true), done: RefCell::default() };
            bring_back(&t);
            assert!(t.running() || !t.hidden.get() || t.now.get() >= 600);
            t.done.into_inner()
        }
        fn note(&self, what: &'static str) {
            assert!(!self.running(), "{what}: that is for the other copy");
            self.done.borrow_mut().push((what, self.now.get()));
        }
    }
    impl World for Tale {
        fn running(&self) -> bool {
            self.now.get() >= self.copy
        }
        fn hidden(&self) -> bool {
            self.hidden.get()
        }
        fn restore(&self) {
            if self.now.get() >= self.explorer {
                self.note("restore");
                self.hidden.set(false);
            }
        }
        fn clear(&self) {}
        fn settle(&self) {
            if !self.hidden.get() {
                self.note("settle");
            }
        }
        fn wait(&self, seconds: u64) {
            self.now.set(self.now.get() + seconds);
        }
    }
    #[test]
    fn the_taskbar_comes_back_unless_another_copy_does() {
        const NEVER: u64 = u64::MAX;
        assert_eq!(Tale::told(0, NEVER), [("restore", 0), ("settle", 2)]);
        assert_eq!(Tale::told(30, NEVER), [("restore", 30), ("settle", 32)], "it waits for Explorer");
        assert!(Tale::told(0, 0).is_empty());
        // The other copy comes together with Explorer, while the guard was asleep.
        assert!(Tale::told(5, 5).is_empty());
        assert_eq!(Tale::told(5, 7), [("restore", 5)]);
        assert_eq!(Tale::told(0, 1), [("restore", 0)]);
        assert!(Tale::told(NEVER, NEVER).is_empty(), "not for ever");
    }
    #[test]
    fn one_that_was_gone_before_anybody_looked() {
        assert!(Watched::new(0).is_none());
        let mut p = Command::new("cmd").args(["/c", "exit 7"]).creation_flags(CREATE_NO_WINDOW.0).stdin(std::process::Stdio::null()).spawn().unwrap();
        // Known for as long as somebody holds on to it.
        let w = Watched::new(p.id()).unwrap();
        assert_eq!(p.wait().unwrap().code(), Some(7));
        assert_eq!(w.end().0, 7);
        assert!(w.exe.as_ref().is_none_or(|e| e.ends_with("cmd.exe")));
    }
    #[test]
    fn another_copy_is_expected_only_after_a_crash_or_when_told() {
        assert!(after(RELIEVED, 1).is_some());
        assert!(after(PANIC, 61).is_some() && after(0xC000_0005, 3600).is_some());
        // In circles; closed; ended in Task Manager.
        assert!(after(PANIC, 60).is_none() && after(0xC000_0005, 3).is_none());
        assert!(after(0, 3600).is_none() && after(1, 3600).is_none());
    }
}
