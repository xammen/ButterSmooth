// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A still picture of the screens, the windows that can be told apart on it, and one window by itself.
//!
//! It is what GDI copies from the desktop: no hook, nothing in other programs, and on a screen with HDR the colours are those that
//! ordinary programs have there. Our own bar is left out by Windows itself: for the moment of the copy its windows are marked as not
//! to be captured.
use crate::image::Pixels;
use crate::util::{hwnd, id, Monitor};
use crate::wins;
use smooth_core::capture::{Area, Pane};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

mod pretend;
/// For a test: how many milliseconds a pretended window needs to answer. Less than nothing: it does not answer, after that time.
pub static HANGS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

windows_core::link!("user32.dll" "system" fn PrintWindow(h: HWND, dc: HDC, how: u32) -> BOOL);

/// A test never looks at the real screen, and neither does a guest or the program on a stage: they get a picture made for them.
pub fn pretends() -> bool {
    crate::util::tries_out()
}

/// For a test that measures: Windows is asked for everything as on a real desktop, and what is copied are pictures that were painted
/// before, see `ready`.
pub static IN_EARNEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// For a test: how many milliseconds the picture of a screen takes then. Less than nothing: there is none, after that time.
pub static SLOW: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
pub fn ready(screens: &[Monitor]) {
    pretend::ready(screens);
    IN_EARNEST.store(true, Relaxed);
}

/// Something GDI draws on, and the pixels of it.
struct Sheet {
    dc: HDC,
    map: HBITMAP,
    bits: *mut u32,
    w: i32,
    h: i32,
}
impl Sheet {
    fn new(w: i32, h: i32) -> Result<Sheet> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).inspect_err(|_| _ = DeleteDC(dc))?;
            SelectObject(dc, map.into());
            Ok(Sheet { dc, map, bits: bits as *mut u32, w, h })
        }
    }
    /// This part of it. Nothing shines through.
    fn pixels(&self, a: Area) -> Pixels {
        let a = a.meet(Area::new(0, 0, self.w, self.h));
        let mut bgra = Vec::with_capacity((a.w * a.h * 4) as usize);
        unsafe {
            let _ = GdiFlush();
            for y in a.y..a.bottom() {
                let row = std::slice::from_raw_parts_mut(self.bits.add((y * self.w + a.x) as usize), a.w as usize);
                row.iter_mut().for_each(|p| *p |= 0xff00_0000);
                bgra.extend_from_slice(std::slice::from_raw_parts(row.as_ptr() as *const u8, row.len() * 4));
            }
        }
        Pixels { w: a.w as u32, h: a.h as u32, bgra }
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.map.into());
        }
    }
}

/// This part of a screen as it is now, in its pixels.
fn copy(m: &Monitor, a: Area) -> Result<Pixels> {
    if pretends() {
        return pretend::copy(m, a);
    }
    let a = a.offset(m.x, m.y);
    unsafe {
        let s = Sheet::new(a.w, a.h)?;
        let screen = GetDC(None);
        let done = BitBlt(s.dc, 0, 0, a.w, a.h, Some(screen), a.x, a.y, SRCCOPY);
        ReleaseDC(None, screen);
        done?;
        Ok(s.pixels(Area::new(0, 0, a.w, a.h)))
    }
}

pub fn area(m: &Monitor) -> Area {
    Area::new(m.x, m.y, m.w, m.h)
}

/// A screen as it was: without anything of ours, and beside that what our bar hid of it, as it was seen.
pub struct Still {
    pub monitor: isize,
    pub all: Pixels,
    pub ours: Vec<(Area, Pixels)>,
}
impl Still {
    /// With the bar on it, as the user had it before them.
    pub fn as_seen(&self) -> Pixels {
        let mut p = self.all.clone();
        for (a, q) in &self.ours {
            for y in 0..q.h as usize {
                let (to, from) = (((a.y as usize + y) * p.w as usize + a.x as usize) * 4, y * q.w as usize * 4);
                p.bgra[to..to + q.w as usize * 4].copy_from_slice(&q.bgra[from..from + q.w as usize * 4]);
            }
        }
        p
    }
}
/// One screen that is wanted, and where our bar lies on it, in its pixels.
pub struct Wanted {
    pub screen: Monitor,
    pub bar: Vec<Area>,
}

/// Mark windows of ours as not to be captured, or no longer. Windows does the leaving out.
fn leave_out(ours: &[isize], on: bool) -> bool {
    // Every one of them, also after one that cannot be marked.
    let how = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    ours.iter().filter(|h| unsafe { SetWindowDisplayAffinity(hwnd(**h), how) }.is_err()).count() == 0
}

/// Take all of these screens. `ours`: the windows of the bar. Each picture is handed over as soon as it is there, the first screen first
/// if it can be. Takes one picture of the screen longer than the copying itself: Windows has to draw one without the bar. Not for a
/// thread with windows.
pub fn take(all: Vec<Wanted>, ours: Vec<isize>, got: impl Fn(isize, Option<Still>)) -> [Instant; 3] {
    if pretends() && !IN_EARNEST.load(Relaxed) {
        *pretend::OVER.lock().unwrap() = std::mem::take(&mut *COMES.lock().unwrap());
        for w in &all {
            got(w.screen.id, pretend::screen(&w.screen).ok().map(|p| Still { monitor: w.screen.id, ours: vec![], all: p }));
        }
        return [Instant::now(); 3];
    }
    let seen: Vec<Vec<(Area, Pixels)>> = all
        .iter()
        .map(|w| {
            let on = area(&w.screen);
            let bars = w.bar.iter().map(|a| a.meet(Area::new(0, 0, on.w, on.h))).filter(|a| !a.is_empty());
            bars.filter_map(|a| Some((a, copy(&w.screen, a).ok()?))).collect()
        })
        .collect();
    let strips = Instant::now();
    let marked = leave_out(&ours, true);
    let mark = Instant::now();
    if marked && !ours.is_empty() {
        // The mark counts from the next picture on, and a slow screen may be in the middle of one.
        for _ in 0..2 {
            let _ = unsafe { DwmFlush() };
        }
    }
    let gone = Instant::now();
    let mut left: Vec<isize> = all.iter().map(|w| w.screen.id).collect();
    let (tx, rx) = std::sync::mpsc::channel();
    for (Wanted { screen: m, .. }, ours) in all.into_iter().zip(seen) {
        let tx = tx.clone();
        crate::util::eager_thread("copy", move || {
            let p = copy(&m, Area::new(0, 0, m.w, m.h)).ok();
            let _ = tx.send((m.id, p.map(|all| Still { monitor: m.id, all, ours })));
        });
    }
    drop(tx);
    for (id, still) in rx {
        left.retain(|l| *l != id);
        got(id, still);
    }
    // There was no thread for it.
    left.into_iter().for_each(|id| got(id, None));
    leave_out(&ours, false);
    [strips, mark, gone]
}

/// Where a window can be seen: without the invisible edges it can be grabbed by.
fn frame(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).or_else(|_| GetWindowRect(h, &mut r)).ok()?;
    }
    (r.right > r.left && r.bottom > r.top).then_some(r)
}
/// For a test: a window that comes up while the screens are taken.
pub static COMES: Mutex<Vec<Pane>> = Mutex::new(vec![]);
/// The windows somebody would call that, the uppermost first. None of ours in `but`. One that lets clicks through cannot be meant, but
/// what is drawn on it is on the photograph.
pub fn panes(but: &[isize], screens: &[Monitor]) -> Vec<Pane> {
    if pretends() {
        return pretend::OVER.lock().unwrap().iter().copied().chain(screens.iter().flat_map(pretend::panes)).collect();
    }
    let counts = |h: &HWND| unsafe { IsWindowVisible(*h).as_bool() && !IsIconic(*h).as_bool() && !wins::cloaked(*h) && !wins::is_desktop(id(*h)) && !but.contains(&id(*h)) };
    let through = |h: HWND| WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32).contains(WS_EX_TRANSPARENT);
    // What is smaller is a helper of some program and not a window to anybody.
    let small = |r: &RECT| r.right - r.left < 40 || r.bottom - r.top < 24;
    wins::all()
        .into_iter()
        .filter(counts)
        .filter_map(|h| Some((h, frame(h)?)))
        .map(|(h, r)| Pane { win: id(h), at: Area::new(r.left, r.top, r.right - r.left, r.bottom - r.top), small: small(&r) || through(h) })
        .collect()
}
/// Its program does not want it captured, and Windows leaves it black.
pub fn guarded(win: isize) -> bool {
    let mut how = 0;
    !pretends() && unsafe { GetWindowDisplayAffinity(hwnd(win), &mut how) }.is_ok() && how != WDA_NONE.0
}
/// How round the corners of this window are, in units of the interface. One that ends at the edges of the space for windows has none.
pub fn corners(win: isize) -> f32 {
    if !pretends() && (unsafe { IsZoomed(hwnd(win)) }.as_bool() || wins::fullscreen(win).is_some()) {
        return 0.0;
    }
    8.0
}

/// A window by itself, also where others cover it: its program is asked to draw it. That one may hang, or answer with nothing; then
/// there is none after `time`. Not for a thread with windows.
pub fn alone(win: isize, time: Duration) -> Option<Pixels> {
    static ONE: Turn = Turn::new();
    if pretends() {
        return pretend::alone(win);
    }
    ONE.take(time, move || print(win)).flatten()
}
/// One after the other, each in a thread that nobody waits for longer than it is worth. One that hangs keeps the turn, so there is never
/// more than one of them, with one picture.
struct Turn {
    taken: Mutex<bool>,
    free: Condvar,
}
impl Turn {
    const fn new() -> Turn {
        Turn { taken: Mutex::new(false), free: Condvar::new() }
    }
    fn take<T: Send + 'static>(&'static self, time: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        struct Back(&'static Turn);
        impl Drop for Back {
            fn drop(&mut self) {
                *self.0.taken.lock().unwrap_or_else(|e| e.into_inner()) = false;
                self.0.free.notify_one();
            }
        }
        let until = Instant::now() + time;
        let taken = self.taken.lock().unwrap_or_else(|e| e.into_inner());
        let (mut taken, _) = self.free.wait_timeout_while(taken, time, |t| *t).unwrap_or_else(|e| e.into_inner());
        if std::mem::replace(&mut *taken, true) {
            return None;
        }
        drop(taken);
        let (back, (tx, rx)) = (Back(self), std::sync::mpsc::sync_channel(1));
        crate::util::urgent_thread("print", move || {
            let _back = back;
            let _ = tx.send(f());
        });
        rx.recv_timeout(until.saturating_duration_since(Instant::now())).ok()
    }
}
/// `PW_RENDERFULLCONTENT`: what the compositor has of it.
const WHOLE: u32 = 2;
fn print(win: isize) -> Option<Pixels> {
    unsafe {
        let h = hwnd(win);
        let (mut all, seen) = (RECT::default(), frame(h)?);
        GetWindowRect(h, &mut all).ok()?;
        let s = Sheet::new(all.right - all.left, all.bottom - all.top).ok()?;
        if !PrintWindow(h, s.dc, WHOLE).as_bool() {
            return None;
        }
        let p = s.pixels(Area::new(seen.left - all.left, seen.top - all.top, seen.right - seen.left, seen.bottom - seen.top));
        // Some programs answer with nothing, and that is black.
        p.bgra.as_chunks::<4>().0.iter().any(|q| q[..3] != [0; 3]).then_some(p)
    }
}

/// Where Windows puts its own screenshots, wherever somebody has moved that to. `make`: it is made if it is not there, for whoever saves
/// something now. That folder may be on another computer, so this is not for a thread with windows.
pub fn folder(make: bool) -> Option<PathBuf> {
    if pretends() {
        return Some(crate::util::data_dir().join("Screenshots"));
    }
    let known = |what: &GUID| unsafe { SHGetKnownFolderPath(what, if make { KF_FLAG_CREATE } else { KF_FLAG_DONT_VERIFY }, None) }.ok().map(crate::util::take).filter(|p| !p.is_empty());
    known(&FOLDERID_Screenshots).or_else(|| known(&FOLDERID_Pictures)).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn screen() -> Monitor {
        Monitor { id: 7, name: String::new(), x: -3000, y: -900, w: 1200, h: 800, scale: 1.0, primary: false }
    }
    #[test]
    fn a_test_never_sees_the_real_screen() {
        assert!(pretends());
        let got = std::sync::Mutex::new(vec![]);
        take(vec![Wanted { screen: screen(), bar: vec![] }], vec![], |m, s| got.lock().unwrap().push((m, s.unwrap())));
        let (m, s) = got.into_inner().unwrap().pop().unwrap();
        assert_eq!((m, s.all.w, s.all.h), (7, 1200, 800));
        assert!(s.all.bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert_eq!(folder(true).unwrap(), crate::util::data_dir().join("Screenshots"));
    }
    /// Under another name than Cargo gives it, and it is told by its surroundings alone. Nothing is copied before that is certain.
    #[test]
    fn a_test_or_a_guest_never_reaches_what_is_somebodys() {
        use crate::clipboard::{self, Kept, KEPT};
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
        const PART: &str = "SMOOTH_NAMELESS_PART";
        if std::env::var_os(PART).is_some() {
            assert!(!crate::util::tests(), "it is known by its name");
            assert!(pretends(), "it would reach the real ones");
            assert!(folder(true).unwrap().starts_with(crate::util::data_dir()));
            let before = unsafe { GetClipboardSequenceNumber() };
            assert!(clipboard::write_text(0, "butter".into(), std::sync::Arc::new(true.into())).wait() && clipboard::write_secret(0, "butter").wait());
            assert!(clipboard::write(0, clipboard::Clip::Files(vec!["butter".into()])).wait());
            assert!(!clipboard::write_text(0, "too late".into(), std::sync::Arc::new(false.into())).wait());
            assert!(clipboard::write_picture(0, &Pixels { w: 1, h: 1, bgra: vec![1; 4] }, || true) > 0);
            assert!(!KEPT.lock().unwrap().iter().any(|k| matches!(k, Kept::Text(t) if t != "butter")));
            assert!(clipboard::read(0).is_none() && clipboard::read_text(0).is_none() && clipboard::paste_password(0).is_none());
            // Somebody may copy something this very moment, but not four times.
            assert!(unsafe { GetClipboardSequenceNumber() }.wrapping_sub(before) < 4);
            return;
        }
        let dir = crate::util::data_dir().join("nameless");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("anything.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let all: Vec<_> = [("SMOOTH_TEST", "1"), ("SMOOTH_GUEST", "1"), ("SMOOTH_STAGE", "800x600")]
            .into_iter()
            .map(|(k, v)| {
                let mut c = std::process::Command::new(&exe);
                c.args(["--exact", "screen::tests::a_test_or_a_guest_never_reaches_what_is_somebodys", "--nocapture"]);
                for k in ["SMOOTH_TEST", "SMOOTH_GUEST", "SMOOTH_STAGE"] {
                    c.env_remove(k);
                }
                (k, c.env(PART, "1").env("SMOOTH_HOME", dir.join("home")).env(k, v).output().unwrap())
            })
            .collect();
        std::fs::remove_dir_all(&dir).unwrap();
        for (k, o) in all {
            let out = String::from_utf8_lossy(&o.stdout);
            assert!(o.status.success() && out.contains("1 passed"), "{k}: {out}{}", String::from_utf8_lossy(&o.stderr));
        }
    }
    #[test]
    fn one_that_hangs_is_the_only_one() {
        use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
        static ONE: Turn = Turn::new();
        static BEGUN: AtomicU32 = AtomicU32::new(0);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let short = Duration::from_millis(30);
        let hangs = move || {
            BEGUN.fetch_add(1, SeqCst);
            let _ = wait.recv();
        };
        assert_eq!(ONE.take(short, hangs), None);
        for _ in 0..5 {
            assert_eq!(ONE.take(short, || BEGUN.fetch_add(1, SeqCst)), None);
        }
        assert_eq!(BEGUN.load(SeqCst), 1, "they pile up");
        // It has answered at last, and the next one has its turn. One that breaks gives it back as well.
        go.send(()).unwrap();
        assert_eq!(ONE.take(Duration::from_secs(5), || 7), Some(7));
        assert_eq!(ONE.take(Duration::from_secs(5), || -> u32 { std::panic::resume_unwind(Box::new(())) }), None);
        assert_eq!(ONE.take(Duration::from_secs(5), || 8), Some(8));
    }
    #[test]
    fn the_covered_window_is_there_by_itself() {
        let all = panes(&[], &[screen()]);
        assert_eq!(all.len(), 2);
        assert!(!all[0].at.meet(all[1].at).is_empty(), "the first lies over the second");
        let p = alone(all[1].win, Duration::from_millis(100)).unwrap();
        assert_eq!((p.w as i32, p.h as i32), (all[1].at.w, all[1].at.h));
    }
    #[test]
    fn the_bar_goes_back_where_it_was() {
        let plain = |w, h, v| Pixels { w, h, bgra: vec![v; (w * h * 4) as usize] };
        let s = Still { monitor: 1, all: plain(6, 4, 1), ours: vec![(Area::new(2, 3, 3, 1), plain(3, 1, 9))] };
        let p = s.as_seen();
        let nines: Vec<usize> = p.bgra.as_chunks::<4>().0.iter().enumerate().filter(|(_, q)| q[0] == 9).map(|(i, _)| i).collect();
        assert_eq!(nines, [20, 21, 22]);
    }
}
