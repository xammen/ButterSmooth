//! A second, tiny process that waits for the first one to end. However that happens, the
//! Windows taskbar comes back. It also keeps the strips of the bar (`keeper.rs`), so it stays when one copy follows another and
//! then watches over that one.
use crate::win;
use smooth_platform::keeper::{self, Keeper};
use smooth_platform::swap::also_called;
use smooth_platform::{before, contract, explorer, leaving, package, taskbar, util};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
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

/// So many crashes in a row, and the taskbar stays with Windows until somebody starts the program again.
const MANY: u32 = 3;
/// A copy that has lived for that many seconds begins a new row.
const LONG: i64 = 60 * 60;
/// Who has lived that long, in seconds, is started again.
const STEADY: i64 = 60;
/// Another copy says so within that time if it knows the keeper. Earlier versions have a guard of their own.
const SAYS_SO: Duration = Duration::from_millis(500);

fn spawn(how: &str, pid: u32) {
    if let Ok(exe) = std::env::current_exe() {
        // Its own process group, so closing a console does not take it along.
        let go = |exe: &Path| Command::new(exe).args([how, &pid.to_string(), &contract::speaks()]).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().is_ok();
        // Whoever ends all programs called like ours (`taskkill /IM`) would end the guard with them, and there would be no taskbar.
        let own = own_name();
        let _ = exe != own && also_called(&exe, &own) && go(&own) || go(&exe);
    }
}
/// What the guard is called. It is the same file, on disks where one can have two names.
pub fn own_name() -> PathBuf {
    util::data_dir().join("ButterSmooth guard.exe")
}
/// Have somebody watch over this process: the one that is there from the copy before, or a new one. Starting a process takes a
/// moment, and nobody waits for that here.
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if ONCE.is_completed() {
        return;
    }
    ONCE.call_once(keeper::expect);
    util::urgent_thread("guard", || stay_guarded(&mut Processes));
}

/// The guard, from the side of the program.
trait Guarded {
    /// Have the one that is there watch over this process, or start one.
    fn ask(&mut self);
    /// Wait until it ends, and say how long it was there. `None`: there is none, or nobody can tell.
    fn ends(&mut self) -> Option<Duration>;
}
struct Processes;
impl Guarded for Processes {
    fn ask(&mut self) {
        let me = std::process::id();
        if !keeper::watch(me) {
            keeper::expect();
            spawn("--guard", me);
        }
    }
    fn ends(&mut self) -> Option<Duration> {
        let since = Instant::now();
        let pid = loop {
            if let Some(pid) = keeper::process() {
                break pid;
            }
            if since.elapsed() > Duration::from_secs(20) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        unsafe {
            let p = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()?;
            // Costs nothing for as long as it takes.
            let gone = WaitForSingleObject(p, INFINITE) == WAIT_OBJECT_0;
            let _ = CloseHandle(p);
            gone.then(|| since.elapsed())
        }
    }
}
/// How often in a row a guard may be ended soon after it began. Somebody means it then, or something that looks for viruses.
const IN_A_ROW: u32 = 3;
/// It goes after the program and never before, unless somebody ends it: it looks like a second copy that is not needed. Without it
/// the next crash would leave them without any taskbar, so there is another at once.
fn stay_guarded(g: &mut impl Guarded) {
    let mut soon = 0;
    while soon < IN_A_ROW && !leaving::is() {
        g.ask();
        let Some(lived) = g.ends() else { return };
        soon = if lived.as_secs() as i64 > STEADY { 0 } else { soon + 1 };
        // If everything of ours is being ended, or the session, this is not reached.
        std::thread::sleep(if cfg!(test) { Duration::ZERO } else { Duration::from_secs(1) });
    }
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
    let time_to_go = leaving::listen();
    leaving::ear_of_the_guard();
    let mut all: Vec<Watched> = Watched::new(pid).into_iter().collect();
    // Holds almost nothing in memory while it waits.
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    let (mut last, mut row) = (None, 0);
    loop {
        all.extend(k.take().into_iter().filter_map(Watched::new));
        if all.is_empty() {
            if !followed(&k, last.take(), &mut row) {
                return;
            }
            continue;
        }
        let ends: Vec<HANDLE> = all.iter().map(|w| w.process).chain(time_to_go).collect();
        if let Some(n) = k.wait(&ends, None) {
            if n == all.len() {
                return go(&k, all);
            }
            // While one copy takes over from another there are two, and the taskbar is left alone as long as one lives.
            last = Some(all.remove(n));
        }
    }
}
/// So long a bar has to end by itself. Windows waits for all of them before the package is gone.
const TO_END: Duration = Duration::from_secs(5);
/// The package is being removed, or is to end for an update. The taskbar comes back now, and once more should a bar have hidden it in this very
/// moment. Then nobody of ours stays.
fn go(k: &Keeper, mut all: Vec<Watched>) {
    leaving::give_back(Duration::from_secs(3));
    let since = Instant::now();
    while !all.is_empty() && since.elapsed() < TO_END {
        all.extend(k.take().into_iter().filter_map(Watched::new));
        let ends: Vec<HANDLE> = all.iter().map(|w| w.process).collect();
        if let Some(n) = k.wait(&ends, Some(Duration::from_millis(100))) {
            all.remove(n);
        }
    }
    leaving::give_back(Duration::from_secs(3));
}
/// Nobody is left. Does another copy follow, and does it want this guard? If not, everything is given back.
/// `row`: how many have crashed one after the other.
fn followed(k: &Keeper, last: Option<Watched>, row: &mut u32) -> bool {
    let (code, lived) = last.as_ref().map_or((0, 0), Watched::end);
    *row = crashes(*row, code, lived);
    crate::report::stopped(code);
    if let Some(patience) = after(code, lived).filter(|_| *row < MANY && !leaving::is()) {
        // Another copy comes at once, and finds everything as it was: no taskbar in between, and no window moves.
        if code != RELIEVED {
            if let Some(exe) = last.and_then(|w| w.exe.clone()).or_else(|| std::env::current_exe().ok()) {
                let _ = Command::new(exe).args([AGAIN, &contract::speaks()]).spawn();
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

/// Set whenever Explorer has a taskbar again. One for as long as the guard lives, and nobody watches before it is needed.
fn explorer_comes() -> Option<HANDLE> {
    static EVENT: std::sync::OnceLock<Option<isize>> = std::sync::OnceLock::new();
    let event = EVENT.get_or_init(|| unsafe { CreateEventW(None, false, false, None) }.ok().map(|e| e.0 as isize));
    let event = event.map(|e| HANDLE(e as _));
    event.inspect(|e| explorer::wakes(*e))
}

/// What the guard has to do with, so that it can be tried without.
trait World {
    /// Is there another copy? It looks after the taskbar itself.
    fn running(&self) -> bool;
    fn hidden(&self) -> bool;
    fn restore(&self);
    fn clear(&self);
    fn settle(&self);
    /// Until it is worth another try: there is a taskbar, or it is time to look for one. Says how many seconds that took.
    fn meanwhile(&self) -> u64;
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
    fn meanwhile(&self) -> u64 {
        if taskbar::explorer_bars().is_empty() {
            let since = Instant::now();
            if let Some(event) = explorer_comes() {
                self.0.wait(&[event], Some(Duration::from_secs(10)));
                return since.elapsed().as_secs();
            }
        }
        self.wait(1);
        1
    }
    fn wait(&self, seconds: u64) {
        let since = Instant::now();
        // Whatever Explorer has to say in the meantime is heard.
        let time_to_go: Vec<HANDLE> = leaving::listen().into_iter().collect();
        while let Some(left) = Duration::from_secs(seconds).checked_sub(since.elapsed()).filter(|_| !self.0.asked() && !leaving::is()) {
            self.0.wait(&time_to_go, Some(left));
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
    let mut left = 600;
    while left > 0 {
        if !w.hidden() {
            return;
        }
        left -= w.meanwhile().clamp(1, left);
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

/// How many crashes in a row there are now, after so many before.
fn crashes(before: u32, code: u32, lived: i64) -> u32 {
    match code {
        PANIC | 0xC000_0000.. if lived < LONG => before + 1,
        PANIC | 0xC000_0000.. => 1,
        _ => 0,
    }
}

/// After a panic: does the guard see to the rest?
pub fn sees_to_it(lived: Duration) -> bool {
    after(PANIC, lived.as_secs() as i64 - 1).is_some()
}

fn name() -> HSTRING {
    HSTRING::from(format!("Local\\ButterSmooth-{:016x}", fingerprint()))
}
/// Ours, and the one from before 0.1.0: a copy of that time and one of today are never there at once. A package has that of the version
/// beside it as well: none of them starts while it runs.
fn names() -> Vec<HSTRING> {
    [name(), before::lock().into()].into_iter().chain(neighbour()).collect()
}
fn neighbour() -> Option<HSTRING> {
    package::neighbour().map(|d| format!("Local\\ButterSmooth-{:016x}", keeper::fingerprint_of(&d)).into())
}
/// The version beside this package runs. Asked only while no copy of the package does, which would hold its lock.
pub fn neighbour_runs() -> bool {
    neighbour().is_some_and(|n| is_held(&n)) || win::earlier()
}
fn is_held(n: &HSTRING) -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, n).map(|m| CloseHandle(m)).is_ok() }
}
/// Another copy with our data.
pub fn taken() -> bool {
    is_held(&name())
}
fn running() -> bool {
    names().iter().any(is_held)
}
/// `true` when this is the only instance using this data folder. `aside`: the version beside this package goes on.
pub fn alone(aside: bool) -> bool {
    let mut held = vec![];
    for n in if aside { vec![name()] } else { names() } {
        unsafe {
            let m = CreateMutexW(None, false, &n);
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            held.extend(m.as_ref().ok().copied());
            // Kept open until the process ends, but not if one belongs to somebody else: it would outlive them.
            if m.is_err() || taken {
                held.into_iter().for_each(|m| drop(CloseHandle(m)));
                return false;
            }
        }
    }
    true
}
/// Be one of the two copies for as long as one takes over from the other: nobody else starts in between.
pub fn beside() {
    // Kept open until the process ends.
    names().iter().for_each(|n| drop(unsafe { CreateMutexW(None, false, n) }));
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
        /// It hears of Explorer at once, and looks by itself every ten seconds.
        fn meanwhile(&self) -> u64 {
            let now = self.now.get();
            let next = if now < self.explorer { self.explorer.min(now + 10) } else { now + 1 };
            self.now.set(next);
            next - now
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
    /// How long each of the guards lives, in seconds; then there is one that stays.
    struct Lives(Vec<u64>, u32);
    impl Guarded for Lives {
        fn ask(&mut self) {
            self.1 += 1;
        }
        fn ends(&mut self) -> Option<Duration> {
            (!self.0.is_empty()).then(|| Duration::from_secs(self.0.remove(0)))
        }
    }
    #[test]
    fn a_guard_that_somebody_ends_is_replaced() {
        let asked = |lives: &[u64]| {
            let mut l = Lives(lives.to_vec(), 0);
            stay_guarded(&mut l);
            l.1
        };
        assert_eq!(asked(&[]), 1);
        assert_eq!(asked(&[3600]), 2);
        assert_eq!(asked(&[3600, 5, 5, 3600, 5, 5]), 7, "whoever ends one now and then has another each time");
        assert_eq!(asked(&[1; 50]), 3, "but nobody is fought for ever");
    }
    #[test]
    fn whoever_keeps_crashing_leaves_the_taskbar_to_windows() {
        let row = |all: &[(u32, i64)]| all.iter().fold(0, |n, (code, lived)| crashes(n, *code, *lived));
        assert_eq!(row(&[(PANIC, 300), (0xC000_0005, 300)]), 2);
        assert_eq!(row(&[(PANIC, 300); 3]), MANY);
        assert_eq!(row(&[(PANIC, 300), (PANIC, 300), (PANIC, 86_400)]), 1, "it went well for long");
        assert_eq!(row(&[(PANIC, 300), (PANIC, 300), (RELIEVED, 300), (PANIC, 300)]), 1, "an update may have helped");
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
