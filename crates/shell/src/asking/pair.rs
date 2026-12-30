// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The package and the version beside it as real programs, on a stage: screens that do not exist and an Explorer that is only pretended
//! (`platform/stage.rs`). Nothing is installed and nothing of this desktop is touched. What Windows says to a package is said here.
//!
//! `SMOOTH_HOME=<new folder> SMOOTH_EXE=<a debug ButterSmooth.exe> cargo test -p smooth-shell asking::pair -- --ignored --nocapture`.
use super::*;
use smooth_platform::keeper::fingerprint_of;
use std::path::Path;
use std::process::{Child, Command};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

/// A folder of its own for each test, and in it one for each version.
struct Two {
    exe: PathBuf,
    package: PathBuf,
    other: PathBuf,
    began: Vec<Child>,
}
impl Drop for Two {
    fn drop(&mut self) {
        for d in [&self.package, &self.other] {
            for p in [bar(d), guard(d)].into_iter().flatten() {
                smooth_platform::wins::end(p.1);
            }
        }
        for c in &mut self.began {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
fn two(name: &str) -> Option<Two> {
    let (home, exe) = (std::env::var_os("SMOOTH_HOME")?, std::env::var_os("SMOOTH_EXE")?);
    let home = PathBuf::from(home).join(name);
    let _ = std::fs::remove_dir_all(&home);
    let t = Two { exe: exe.into(), package: home.join("package"), other: home.join("ButterSmooth"), began: vec![] };
    for (d, lang) in [(&t.package, "en"), (&t.other, "fr")] {
        std::fs::create_dir_all(d).unwrap();
        let mut c = Config::default();
        (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard, c.ai.t3, c.ai.codex) = (lang.into(), true, false, false, false, false);
        c.save(&d.join("config.toml")).unwrap();
    }
    Some(t)
}
impl Two {
    fn begin(&mut self, package: bool, args: &[&str]) -> u32 {
        let mut c = Command::new(&self.exe);
        c.args(args).env("SMOOTH_STAGE", "1920x1080 1920x1080").env("SMOOTH_GUEST", "1").env("SMOOTH_TEST", "1").env_remove("SMOOTH_PACKAGE");
        if package {
            c.env("SMOOTH_HOME", &self.package).env("SMOOTH_PACKAGE", "Somebody.ButterSmooth_0123456789abc").env("SMOOTH_NEIGHBOUR", &self.other);
        } else {
            c.env("SMOOTH_HOME", &self.other);
        }
        let c = c.spawn().unwrap();
        let pid = c.id();
        self.began.push(c);
        pid
    }
    fn said(&self, s: &Said) {
        store::save(&self.package.join("store.json"), s).unwrap();
    }
}
type Found = Option<(HWND, u32)>;
fn found(h: windows::core::Result<HWND>) -> Found {
    h.ok().map(|h| (h, smooth_platform::wins::pid(h)))
}
/// Its window that hears about the system.
fn bar(dir: &Path) -> Found {
    found(unsafe { FindWindowW(win::HOST, &HSTRING::from(dir.as_os_str())) })
}
fn guard(dir: &Path) -> Found {
    found(unsafe { FindWindowExW(Some(HWND_MESSAGE), None, &HSTRING::from(format!("ButterSmoothKeeper-{:016x}", fingerprint_of(dir))), None) })
}
/// The window of a guard that Windows talks to.
fn ear(pid: u32) -> Option<HWND> {
    let mut after = None;
    while let Ok(h) = unsafe { FindWindowExW(None, after, w!("ButterSmoothEar"), None) } {
        if smooth_platform::wins::pid(h) == pid {
            return Some(h);
        }
        after = Some(h);
    }
    None
}
fn hides(dir: &Path) -> bool {
    dir.join("taskbar.txt").exists() && std::fs::read_to_string(dir.join("stage.txt")).is_ok_and(|t| t.starts_with("hides"))
}
fn wait(ms: u64, what: &str, is: impl Fn() -> bool) -> Duration {
    let since = Instant::now();
    while !is() {
        assert!(since.elapsed() < Duration::from_millis(ms), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
    since.elapsed()
}
/// What Windows says to a window when an app has to close: first a question, then that it is so.
fn has_to_go(h: HWND) {
    unsafe {
        assert_eq!(SendMessageW(h, WM_QUERYENDSESSION, Some(WPARAM(0)), Some(LPARAM(1))).0, 1);
        SendMessageTimeoutW(h, WM_ENDSESSION, WPARAM(1), LPARAM(1), SMTO_ABORTIFHUNG, 8000, None);
    }
}
fn up(t: &Two, dir: &Path) -> (HWND, u32, u32) {
    wait(30_000, "the bar does not come", || bar(dir).is_some() && guard(dir).is_some() && hides(dir));
    // Not in the middle of its start.
    std::thread::sleep(Duration::from_millis(1500));
    assert!(t.exe.is_file());
    let b = bar(dir).unwrap();
    (b.0, b.1, guard(dir).unwrap().1)
}
fn agreed() -> Said {
    let mut s = Said::default();
    s.allow(Place::Instead, Default::default(), false);
    s
}

#[test]
#[ignore = "starts programs"]
fn the_taskbar_is_back_whoever_is_told_first() {
    let Some(mut t) = two("told") else { return };
    t.said(&agreed());
    let dir = t.package.clone();
    // The bar, the guard, and the guard while the bar is ended without a word.
    for round in 0..3 {
        t.begin(true, &[]);
        let (h, b, g) = up(&t, &dir);
        let since = Instant::now();
        match round {
            0 => has_to_go(h),
            1 => has_to_go(ear(g).expect("Windows cannot talk to the guard")),
            _ => {
                smooth_platform::wins::end(b);
                has_to_go(ear(g).unwrap());
            }
        }
        assert!(!hides(&dir) && !dir.join("taskbar.txt").exists(), "{round}: the taskbar has to be there before Windows goes on");
        println!("{round}: the taskbar is back after {} ms", since.elapsed().as_millis());
        assert!(guard::ended(b, Duration::from_secs(8)) && guard::ended(g, Duration::from_secs(8)), "{round}: somebody stays, and the package cannot be removed");
        println!("{round}: nobody is left after {} ms", since.elapsed().as_millis());
        std::thread::sleep(Duration::from_millis(1500));
        assert!(!hides(&dir) && bar(&dir).is_none() && guard(&dir).is_none(), "{round}: nothing of it comes back");
    }
}

/// Ends it as `Stop-Process` does. To a guard that looks like a crash; the Task Manager says 1, and that somebody means.
fn crash(pid: u32) {
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    unsafe {
        let p = OpenProcess(PROCESS_TERMINATE, false, pid).unwrap();
        TerminateProcess(p, u32::MAX).unwrap();
        let _ = windows::Win32::Foundation::CloseHandle(p);
    }
}

/// One that has only just come is not started again, in a package or not: that would go in circles.
#[test]
#[ignore = "starts programs"]
fn a_bar_that_has_only_just_come_stays_away() {
    let Some(mut t) = two("soon") else { return };
    t.said(&agreed());
    for (package, dir) in [(false, t.other.clone()), (true, t.package.clone())] {
        t.begin(package, &[]);
        let (_, b, g) = up(&t, &dir);
        crash(b);
        wait(5000, "the taskbar is still gone", || !hides(&dir));
        assert!(guard::ended(g, Duration::from_secs(15)) && bar(&dir).is_none(), "too soon to try again");
    }
}
/// One that has lived for a minute is.
#[test]
#[ignore = "starts programs"]
fn a_bar_that_has_lived_for_a_minute_comes_back() {
    let Some(mut t) = two("again") else { return };
    t.said(&agreed());
    let dir = &t.package.clone();
    t.begin(true, &[]);
    let (_, b, g) = up(&t, dir);
    std::thread::sleep(Duration::from_secs(62));
    let since = Instant::now();
    crash(b);
    wait(10_000, "nobody starts it again", || bar(dir).is_some_and(|n| n.1 != b) && hides(dir));
    println!("there is another after {} ms", since.elapsed().as_millis());
    assert_eq!(guard(dir).unwrap().1, g, "and it is the same guard");
}

#[test]
#[ignore = "starts programs"]
fn there_are_never_two_bars() {
    let Some(mut t) = two("two") else { return };
    let (package, other) = (t.package.clone(), t.other.clone());
    t.begin(false, &[]);
    let (_, old, old_guard) = up(&t, &other);
    // Nothing has been said yet: the other one keeps the taskbar, and this one only asks.
    let asks = t.begin(true, &[]);
    wait(30_000, "the package does not ask", || bar(&package).is_some());
    std::thread::sleep(Duration::from_secs(2));
    assert!(hides(&other) && !package.join("taskbar.txt").exists() && guard(&package).is_none());
    assert!(win::tell(bar(&package).unwrap().0 .0 as isize, win::Call::Quit));
    assert!(guard::ended(asks, Duration::from_secs(10)));
    assert!(hides(&other) && bar(&other).is_some_and(|b| b.1 == old), "it has left the other one alone");

    // This one, please.
    let mut s = Said::default();
    s.prefer(true);
    t.said(&s);
    let new = t.begin(true, &[]);
    assert!(guard::ended(old, Duration::from_secs(20)), "the other one goes on");
    let (_, b, _) = up(&t, &package);
    assert_eq!(b, new);
    assert!(!hides(&other) && !other.join("taskbar.txt").exists());
    assert_eq!(Config::load(&package.join("config.toml")).general.language, "fr", "its settings are here");
    assert!(store::load::<Said>(&package.join("store.json")) == Said { brings: false, ..s });
    assert!(guard::ended(old_guard, Duration::from_secs(15)));

    // Somebody starts the other one again, or Windows does.
    let again = t.begin(false, &[]);
    assert!(guard::ended(again, Duration::from_secs(12)), "two at once");
    assert!(bar(&package).is_some_and(|b| b.1 == new) && hides(&package) && !hides(&other));
    // `--quit` of whichever version ends the one that runs.
    let quit = t.begin(false, &["--quit"]);
    assert!(guard::ended(quit, Duration::from_secs(12)) && guard::ended(new, Duration::from_secs(12)));
    wait(5000, "the taskbar is still gone", || !hides(&package));
}

/// The settings of a version that does not run any more.
#[test]
#[ignore = "starts programs"]
fn settings_come_along_and_the_answer_counts() {
    let Some(mut t) = two("settings") else { return };
    let mut s = Said::default();
    s.allow(Place::Beside, Default::default(), true);
    t.said(&s);
    t.begin(true, &[]);
    let dir = t.package.clone();
    wait(30_000, "the bar does not come", || bar(&dir).is_some());
    let c = Config::load(&dir.join("config.toml"));
    assert!(c.general.language == "fr" && !c.general.replace_taskbar && c.general.welcomed);
    std::thread::sleep(Duration::from_secs(2));
    assert!(!hides(&dir), "beside it means that it stays");
}
