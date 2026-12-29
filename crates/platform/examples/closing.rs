//! Closes programs for real, but only its own: copies of itself with a small window off the screen.
//! `cargo run -p smooth-platform --example closing`
use smooth_core::closing::{Id, Phase, Program, Rows, Why};
use smooth_platform::{programs, stats::Sampler};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

fn role() -> String {
    std::env::args().nth(1).unwrap_or_default()
}
extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match (m, role().as_str()) {
            (WM_CLOSE, "refuses") => {}
            (WM_CLOSE, "saves" | "cancels") => {
                let _ = EnableWindow(h, false);
                window(Some(h));
                SetTimer(Some(h), 1, 1500, None);
            }
            (WM_TIMER, "saves") => PostQuitMessage(0),
            (WM_TIMER, _) => {
                let _ = KillTimer(Some(h), 1);
                let _ = EnableWindow(h, true);
            }
            (WM_CLOSE, _) => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
unsafe fn window(owner: Option<HWND>) {
    let _ = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_APPWINDOW, w!("Helper"), w!("Helper"), WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE, -30000, -30000, 200, 100, owner, None, None, None);
}
fn help() {
    // Nothing is left over, whatever happens to the one that started it.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(40));
        std::process::exit(9);
    });
    if role() == "family" {
        let _ = Command::new(std::env::current_exe().unwrap()).arg("hidden").spawn();
    }
    if matches!(role().as_str(), "hidden" | "family") {
        std::thread::sleep(Duration::from_secs(60));
    }
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: w!("Helper"), ..Default::default() });
        window(None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

struct Helper(Child);
impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Helper {
    fn start(exe: &Path, role: &str) -> Helper {
        let c = Command::new(exe).arg(role).stdout(Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        Helper(c)
    }
    fn alive(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
}
fn listed(exe: &str) -> Program {
    let all = Sampler::default().top(0, true, &[exe.to_string()]);
    all.into_iter().find(|p| p.exe == exe).expect("listed")
}

struct Drill {
    rows: Rows,
    exe: String,
    start: Instant,
}
impl Drill {
    fn new(p: Program) -> Drill {
        let mut d = Drill { exe: p.exe.clone(), rows: Rows::default(), start: Instant::now() };
        assert_eq!(p.no, None, "may be closed");
        d.rows.update(vec![p], false, 0);
        d
    }
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
    fn phase(&self) -> Phase {
        self.rows.row(&self.exe).unwrap().phase
    }
    fn ask(&mut self) {
        let p = self.rows.close(&self.exe, self.now()).unwrap();
        self.rows.asked(&self.exe, programs::ask(&p), self.now());
    }
    /// Look as the shell does until that comes.
    fn until(&mut self, what: &str, there: impl Fn(Phase) -> bool) {
        let from = Instant::now();
        while !there(self.phase()) {
            assert!(from.elapsed() < Duration::from_secs(9), "{what} never came: {:?}", self.phase());
            std::thread::sleep(Duration::from_millis(100));
            let p = self.rows.row(&self.exe).unwrap().program.clone();
            let (seen, now) = (programs::look(&p), self.now());
            self.rows.saw(&self.exe.clone(), seen, now);
        }
        println!("  {what} after {:.1} s", from.elapsed().as_secs_f32());
    }
    fn force(&mut self) -> bool {
        std::thread::sleep(Duration::from_millis(650));
        let p = self.rows.force(&self.exe, self.now()).expect("offered");
        programs::end(&p)
    }
}
const GONE: fn(Phase) -> bool = |p| matches!(p, Phase::Gone(_, Some(b)) if b > 0);

fn main() {
    if !role().is_empty() {
        return help();
    }
    let dir = std::env::temp_dir().join(format!("buttersmooth-closing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let copy = |name: &str| -> (PathBuf, String) {
        let p = dir.join(name);
        std::fs::copy(std::env::current_exe().unwrap(), &p).unwrap();
        // The path Windows gives has no short names in it.
        let probe = Helper::start(&p, "hidden");
        let exe = smooth_platform::util::process_path(probe.0.id()).unwrap();
        (p, exe)
    };
    std::thread::scope(|s| {
        s.spawn(|| {
            let (path, exe) = copy("polite.exe");
            let (_a, _b) = (Helper::start(&path, "polite"), Helper::start(&path, "polite"));
            let mut d = Drill::new(listed(&exe));
            assert_eq!(d.rows.row(&exe).unwrap().program.ids.len(), 2);
            d.ask();
            d.until("two windows closed", GONE);
        });
        s.spawn(|| {
            let (path, exe) = copy("saves.exe");
            let _a = Helper::start(&path, "saves");
            let mut d = Drill::new(listed(&exe));
            d.ask();
            d.until("a question", |p| p == Phase::Question);
            assert!(d.rows.force(&exe, 1 << 40).is_none());
            d.until("answered and closed", GONE);
        });
        s.spawn(|| {
            let (path, exe) = copy("cancels.exe");
            let mut a = Helper::start(&path, "cancels");
            let mut d = Drill::new(listed(&exe));
            d.ask();
            d.until("a question", |p| p == Phase::Question);
            d.until("cancelled, as before", |p| p == Phase::Rest);
            assert!(a.alive());
        });
        s.spawn(|| {
            let (path, exe) = copy("refuses.exe");
            let (other, _) = copy("bystander.exe");
            let mut a = Helper::start(&path, "refuses");
            let mut d = Drill::new(listed(&exe));
            d.ask();
            // Another one of the same program, opened after that, and one that has nothing to do with it.
            let (mut later, mut by) = (Helper::start(&path, "refuses"), Helper::start(&other, "refuses"));
            d.until("force on offer", |p| matches!(p, Phase::Offered(_)));
            assert!(a.alive(), "never without the click");
            assert!(d.force() && !a.alive());
            d.until("ended by force", GONE);
            assert!(later.alive() && by.alive(), "nothing else was touched");
        });
        s.spawn(|| {
            let (path, exe) = copy("family.exe");
            let mut a = Helper::start(&path, "family");
            let p = listed(&exe);
            assert_eq!(p.ids.len(), 2);
            // A number that was given out again is somebody else.
            let stale = Program { ids: vec![Id { pid: a.0.id(), created: 1 }], ..p.clone() };
            assert!(programs::look(&stale).alive == 0 && programs::end(&stale) && a.alive());
            let mut d = Drill::new(p);
            d.ask();
            assert!(matches!(d.phase(), Phase::Offered(_)), "no window, nobody to ask");
            assert!(d.force() && !a.alive());
            d.until("both ended by force", GONE);
        });
    });
    // Ourselves, and Windows: only looked at.
    let own = smooth_platform::util::process_path(std::process::id()).unwrap();
    let me = listed(&own);
    assert_eq!((me.no, programs::ask(&me), programs::end(&me)), (Some(Why::Ours), Err(Why::Ours), false));
    let _ = std::fs::remove_dir_all(&dir);
    println!("all as expected");
}
