// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The real program on screens that do not exist, so that its start can be run and measured beside the copy somebody works with.
//!
//! `SMOOTH_STAGE="2560x1440 1440x2560@1.5 1920x1080+"` names the screens, and a `+` those with a maximised window. They lie far
//! off the desktop. Nothing is registered with
//! Windows then: no hook for the keys, no tray, no strip, and the taskbar is not touched. What Explorer would be asked for is
//! only written down, one request after the other, and each takes as long as `SMOOTH_STAGE_EXPLORER` says, in milliseconds.
//! `SMOOTH_STAGE_COUNTS` has it count its taskbar for that many milliseconds longer on all screens but the first, although that hides
//! itself already: a strip is then cut off where the taskbar would begin, and as a rule nothing is left of it.
//! With every new place for a strip all windows hear dozens of times that the room for windows is another one, as in real life.
use crate::util::Monitor;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{w, BOOL};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn screens() -> &'static Vec<Monitor> {
    static ALL: OnceLock<Vec<Monitor>> = OnceLock::new();
    ALL.get_or_init(|| read(&std::env::var("SMOOTH_STAGE").unwrap_or_default()))
}
/// Whether a window is meant to reach the edge there.
pub fn filled(monitor: isize) -> bool {
    on() && std::env::var("SMOOTH_STAGE").is_ok_and(|t| t.split_whitespace().nth(monitor as usize - 1).is_some_and(|s| s.ends_with('+')))
}
fn read(text: &str) -> Vec<Monitor> {
    let one = |(n, s): (usize, &str)| {
        let s = s.trim_end_matches('+');
        let (size, scale) = s.split_once('@').unwrap_or((s, "1"));
        let (w, h) = size.split_once('x')?;
        let x = -32000 + n as i32 * 4000;
        Some(Monitor { id: n as isize + 1, name: String::new(), x, y: -20000, w: w.parse().ok()?, h: h.parse().ok()?, scale: scale.parse().ok()?, primary: n == 0 })
    };
    text.split_whitespace().enumerate().filter_map(one).collect()
}
/// `None` in ordinary life.
pub fn monitors() -> Option<Vec<Monitor>> {
    Some(screens().clone()).filter(|s| !s.is_empty())
}
pub fn on() -> bool {
    !screens().is_empty()
}

/// Whether our tray would be in front of that of Explorer.
pub static TRAY: AtomicBool = AtomicBool::new(false);

/// What Explorer keeps in mind: its own taskbar, whether that hides, and the strips by window.
#[derive(Default)]
struct Explorer {
    hides: bool,
    strips: Vec<(isize, u32, RECT)>,
    /// Until then the taskbars of the other screens count.
    counts: Option<Instant>,
    /// Strips it has on its list, and that keep nothing free.
    idle: Vec<isize>,
    /// Strips of windows that really exist. A test may name others.
    real: Vec<isize>,
}
impl Explorer {
    /// Where its taskbar begins on this screen, if that counts.
    fn own(&self, m: &Monitor) -> Option<i32> {
        let late = !m.primary && self.counts.is_some_and(|t| Instant::now() < t);
        (!self.hides || late).then_some(m.y + m.h - (48.0 * m.scale) as i32)
    }
    /// Where a strip can be.
    fn fit(&self, d: &mut APPBARDATA) {
        let Some(m) = screens().iter().find(|m| m.x == d.rc.left).filter(|_| d.uEdge == ABE_BOTTOM) else { return };
        let over = self.own(m).map_or(0, |y| (d.rc.bottom - y).max(0));
        d.rc.bottom -= over;
        // As long as it does not hide, there is room above it. Later that is forgotten.
        d.rc.top -= if self.hides { 0 } else { over };
    }
}
static COUNTS: AtomicU64 = AtomicU64::new(u64::MAX);
/// Instead of `SMOOTH_STAGE_COUNTS`.
pub fn counts(ms: u64) {
    COUNTS.store(ms, SeqCst);
}
/// Explorer loses all strips, and says nothing. `idle`: it goes on believing that it has them.
pub fn lose(idle: bool) {
    let mut e = explorer();
    let all = std::mem::take(&mut e.strips);
    e.idle = if idle { all.iter().map(|s| s.0).collect() } else { vec![] };
}
/// How often a strip was put somewhere: all windows move for it.
pub static MOVES: AtomicU64 = AtomicU64::new(0);
static EXPLORER: Mutex<Explorer> = Mutex::new(Explorer { hides: false, strips: vec![], counts: None, idle: vec![], real: vec![] });
/// What it keeps in mind, also for the next copy: that one finds an Explorer that knows of the strips, as in life. And as in life it
/// drops a strip once its window is gone.
fn explorer() -> MutexGuard<'static, Explorer> {
    static READ: Once = Once::new();
    let mut e = EXPLORER.lock().unwrap();
    READ.call_once(|| {
        let text = std::fs::read_to_string(note()).unwrap_or_default();
        let mut lines = text.lines();
        e.hides = lines.next() == Some("hides");
        e.strips = lines
            .filter_map(|l| <[i64; 6]>::try_from(l.split(' ').filter_map(|n| n.parse().ok()).collect::<Vec<_>>()).ok())
            .map(|[h, edge, l, t, r, b]| (h as isize, edge as u32, RECT { left: l as i32, top: t as i32, right: r as i32, bottom: b as i32 }))
            .collect();
        e.real = e.strips.iter().map(|s| s.0).collect();
    });
    let (strips, real) = {
        let e = &mut *e;
        (&mut e.strips, &e.real)
    };
    strips.retain(|s| !real.contains(&s.0) || crate::wins::exists(s.0));
    e
}
fn note() -> std::path::PathBuf {
    crate::util::data_dir().join("stage.txt")
}
fn write(e: &Explorer) {
    let strips = e.strips.iter().map(|(h, edge, r)| format!("\n{h} {edge} {} {} {} {}", r.left, r.top, r.right, r.bottom)).collect::<String>();
    let _ = std::fs::write(note(), format!("{}{strips}", if e.hides { "hides" } else { "shows" }));
}

fn delay() -> Duration {
    Duration::from_millis(std::env::var("SMOOTH_STAGE_EXPLORER").ok().and_then(|n| n.parse().ok()).unwrap_or(20))
}
/// Instead of `SHAppBarMessage`.
pub fn ask(what: u32, d: &mut APPBARDATA) -> usize {
    static BUSY: Mutex<()> = Mutex::new(());
    let _one = BUSY.lock();
    std::thread::sleep(delay());
    let me = d.hWnd.0 as isize;
    if what == ABM_SETPOS {
        to_us(WM_SETTINGCHANGE, SPI_SETWORKAREA.0 as usize, 3);
    }
    let mut e = explorer();
    match what {
        ABM_GETSTATE => return e.hides as usize * ABS_AUTOHIDE as usize,
        ABM_SETSTATE => {
            let hides = d.lParam.0 as u32 & ABS_AUTOHIDE != 0;
            if hides && !e.hides {
                let set = Some(COUNTS.load(SeqCst)).filter(|n| *n != u64::MAX);
                let ms = set.or_else(|| std::env::var("SMOOTH_STAGE_COUNTS").ok()?.parse().ok()).unwrap_or(0);
                e.counts = Some(Instant::now() + Duration::from_millis(ms));
            }
            e.hides = hides;
        }
        ABM_REMOVE => {
            e.strips.retain(|s| s.0 != me);
            e.idle.retain(|h| *h != me);
        }
        ABM_QUERYPOS => e.fit(d),
        ABM_SETPOS => {
            MOVES.fetch_add(1, SeqCst);
            // Its own taskbar comes first, as long as that is there.
            e.fit(d);
            e.strips.retain(|s| s.0 != me);
            e.strips.push((me, d.uEdge, d.rc));
            if crate::wins::exists(me) {
                e.real.push(me);
            }
        }
        _ => {}
    }
    if what != ABM_QUERYPOS {
        write(&e);
    }
    1
}
/// What is kept free on one of the screens, above and below, as Explorer works it out.
pub fn work(monitor: isize) -> Option<(i32, i32)> {
    let m = screens().iter().find(|m| m.id == monitor)?;
    let e = explorer();
    let mut free = (0, if e.hides { 0 } else { (48.0 * m.scale) as i32 });
    for (_, edge, r) in e.strips.iter().filter(|s| s.2.left == m.x && s.2.top < s.2.bottom && !e.idle.contains(&s.0)) {
        if *edge == ABE_TOP {
            free.0 = free.0.max(r.bottom - m.y);
        } else {
            free.1 = free.1.max(m.y + m.h - r.top);
        }
    }
    Some(free)
}

/// Instead of our tray: all our windows are told that there is another taskbar, as when all programs are asked for their icons.
pub fn tray() {
    if !TRAY.swap(true, SeqCst) {
        to_us(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, 0, 1);
    }
}
/// Tell all of our windows something, several times, and wait until they have heard it: about its settings Windows lets nobody
/// speak in any other way.
fn to_us(what: u32, w: usize, times: usize) {
    unsafe extern "system" fn note(h: HWND, all: LPARAM) -> BOOL {
        if crate::wins::pid(h) == std::process::id() {
            unsafe { &mut *(all.0 as *mut Vec<HWND>) }.push(h);
        }
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(note), LPARAM(&mut all as *mut _ as isize));
        for h in all.repeat(times) {
            SendMessageTimeoutW(h, what, WPARAM(w), LPARAM(0), SMTO_ABORTIFHUNG, 200, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screens_are_read_and_lie_apart() {
        let s = read("2560x1440 1440x2560@1.5 rubbish 1920x1080+");
        assert_eq!(s.iter().map(|m| (m.w, m.h, m.scale, m.primary)).collect::<Vec<_>>(), [(2560, 1440, 1.0, true), (1440, 2560, 1.5, false), (1920, 1080, 1.0, false)]);
        assert!(s.windows(2).all(|p| p[0].x + p[0].w < p[1].x) && s.iter().all(|m| m.x + m.w < -10000));
        assert!(read("").is_empty());
    }
}
