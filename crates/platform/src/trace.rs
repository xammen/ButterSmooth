// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How long the start takes, step by step, counted from the moment Windows created the process.
//!
//! Off unless somebody wants it: an (even empty) file `start.log` in the data folder, or `SMOOTH_TRACE` with the name of a
//! file. Every start then adds a table to it, twelve seconds later. Nobody has to know how the program was started, so this
//! works at log-on and after an update as well. As long as the program runs, a line follows for whatever has to do with the
//! room Explorer keeps free for the bar.
use crate::util::{data_dir, margins, monitors, process_path};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::*;

/// How long it is watched.
const WATCHED: Duration = Duration::from_secs(12);
/// More than this nobody reads.
const MOST: u64 = 200_000;

struct Trace {
    to: PathBuf,
    born: u64,
    steps: Mutex<Vec<(f64, String)>>,
    /// The table of the start is written.
    done: AtomicBool,
}
static TRACE: OnceLock<Option<Trace>> = OnceLock::new();

fn time(f: FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}
/// Milliseconds since Windows created this process.
pub fn age() -> f64 {
    static BORN: OnceLock<u64> = OnceLock::new();
    let born = *BORN.get_or_init(|| {
        let [mut made, mut a, mut b, mut c] = [FILETIME::default(); 4];
        let _ = unsafe { GetProcessTimes(GetCurrentProcess(), &mut made, &mut a, &mut b, &mut c) };
        time(made)
    });
    (time(unsafe { GetSystemTimePreciseAsFileTime() }).saturating_sub(born)) as f64 / 10_000.0
}
/// Look whether anybody wants to know. Before this nothing is written down.
pub fn begin() {
    let want = std::env::var_os("SMOOTH_TRACE").map(PathBuf::from).or_else(|| Some(data_dir().join("start.log")).filter(|f| f.is_file()));
    let born = time(unsafe { GetSystemTimePreciseAsFileTime() }) - (age() * 10_000.0) as u64;
    if TRACE.set(want.map(|to| Trace { to, born, steps: Mutex::default(), done: AtomicBool::new(false) })).is_ok() && on() {
        mark("our first line");
        std::thread::spawn(watch);
    }
}
pub fn on() -> bool {
    TRACE.get().is_some_and(Option::is_some)
}
/// Something has happened.
pub fn mark(what: &str) {
    if let Some(Some(t)) = TRACE.get() {
        if !t.done.load(SeqCst) {
            t.steps.lock().unwrap().push((age(), what.into()));
        }
    }
}
/// The same, and it is still worth a line once the start is over: whatever has to do with the room for the bar.
pub fn late(what: &str) {
    if let Some(Some(t)) = TRACE.get() {
        if t.done.load(SeqCst) {
            let now = smooth_core::date::stamp(crate::util::to_local(crate::util::now()));
            append(&t.to, &format!("{now} {:>13.1} ms  {what}\n", age()));
        } else {
            mark(what);
        }
    }
}
/// The same, if it is something else than the last time this was said.
pub fn change(what: impl FnOnce() -> String) {
    static LAST: Mutex<String> = Mutex::new(String::new());
    if on() {
        let now = what();
        if *LAST.lock().unwrap() != now {
            mark(&now);
            *LAST.lock().unwrap() = now;
        }
    }
}
/// What has happened so far.
pub fn steps() -> Vec<(f64, String)> {
    TRACE.get().and_then(Option::as_ref).map_or(vec![], |t| t.steps.lock().unwrap().clone())
}

/// What everybody else sees of it: the space for windows on each screen, and the taskbars of Windows.
fn watch() {
    let look = || {
        let work: Vec<(i32, i32)> = monitors().iter().map(|m| crate::stage::work(m.id).or_else(|| margins(m.id)).unwrap_or_default()).collect();
        (work, crate::taskbar::in_sight())
    };
    let mut was = look();
    let say = |(work, (shown, there)): &(Vec<(i32, i32)>, (usize, usize))| {
        let kept: Vec<String> = work.iter().map(|(a, b)| if *a > 0 { format!("{a} above") } else { b.to_string() }).collect();
        format!("  Windows: kept free {} px, its taskbars shown: {shown}, on the screen: {there}", kept.join(" / "))
    };
    mark(&say(&was));
    // Until then every step counts. After that somebody may still want to know why the room for the bar changes. The file stays
    // for weeks, though, and a look asks for every screen and every taskbar: at twenty a second it was a quarter of all that the
    // program did.
    let long = if crate::stage::on() { WATCHED / 3 } else { WATCHED };
    loop {
        let over = age() >= long.as_secs_f64() * 1000.0;
        if over && TRACE.get().and_then(Option::as_ref).is_some_and(|t| !t.done.load(SeqCst)) {
            write();
        }
        std::thread::sleep(Duration::from_millis(if over { 2000 } else { 4 }));
        let now = look();
        if now != was {
            late(&say(&now));
            was = now;
        }
    }
}
fn append(to: &std::path::Path, text: &str) {
    // Forgotten here it must not grow for ever.
    if to.metadata().is_ok_and(|m| m.len() > MOST) {
        let _ = std::fs::remove_file(to);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(to) {
        let _ = f.write_all(text.as_bytes());
    }
}
fn write() {
    let Some(Some(t)) = TRACE.get() else { return };
    let mut all = {
        // Nobody may add to it in between.
        let steps = t.steps.lock().unwrap();
        t.done.store(true, SeqCst);
        steps.clone()
    };
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = crate::util::to_local((t.born / 10_000_000) as i64 - 11_644_473_600);
    let (d, s) = (smooth_core::date::stamp(at), at.rem_euclid(60));
    let me = process_path(std::process::id()).unwrap_or_default();
    let mut out = format!("\n{} started {d}, second {s}: {} ({})\n", env!("CARGO_PKG_VERSION"), crate::util::file_stem(&me), std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    let mut before = 0.0;
    for (ms, what) in &all {
        out += &format!("{ms:>9.1} ms {:>+8.1}  {what}\n", ms - before);
        before = *ms;
    }
    append(&t.to, &out);
}
