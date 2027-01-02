// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Gives a picture to a field of another program that somebody points at, as if they had clicked there and pasted it.
//!
//! It is never dropped there as a file: a page that does not wait for one would open it, and whatever was written there would be gone.
//! Only what says of itself that it is a field to write in gets it, and in a browser only one that is on the page.
use crate::image::Pixels;
use crate::landing::{field, frame, is_page, is_terminal, page};
use crate::util::hwnd;
use crate::{clipboard, discord, keys, wins};
use smooth_core::capture::Area;
use smooth_core::dictation::Told;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetCursorPos, GetSystemMetrics, WindowFromPoint, GA_ROOT, SM_SWAPBUTTON};

/// A field, and the point in it that somebody pointed at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub at: Area,
    pub window: isize,
    pub point: (i32, i32),
}

/// What is under the pointer may be a word in the field.
const UP: usize = 6;
fn element((x, y): (i32, i32)) -> Option<(IUIAutomationElement, Field)> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let spot = POINT { x, y };
    let window = unsafe { GetAncestor(WindowFromPoint(spot), GA_ROOT) }.0 as isize;
    let whose = wins::whose(window)?;
    if whose.pid == std::process::id() || wins::elevated(whose.pid) && !wins::elevated(std::process::id()) {
        return None;
    }
    let u = discord::automation()?;
    let up = unsafe { u.ControlViewWalker() }.ok()?;
    let mut e = unsafe { u.ElementFromPoint(spot) }.ok()?;
    for _ in 0..UP {
        if let Some(f) = field(&e).filter(|f| f.text) {
            let on_page = || !frame(&e).is_some_and(|f| is_page(&f)) || matches!(page(&e), Told::Is(_));
            if f.password || f.fixed || is_terminal(&e) || !on_page() {
                return None;
            }
            let r = unsafe { e.CurrentBoundingRectangle() }.ok()?;
            let at = Area::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
            return at.contains(x, y).then_some((e, Field { at, window, point: (x, y) }));
        }
        e = unsafe { up.GetParentElement(&e) }.ok()?;
    }
    None
}

/// Says which field is under the pointer. Other programs are asked for that, and one that hangs must not hold up the hand. So it is a
/// thread that always goes for the newest place, and that ends with this.
pub struct Seeker(Arc<Wanted>);
#[derive(Default)]
struct Wanted {
    at: Mutex<(Option<(i32, i32)>, bool)>,
    news: Condvar,
}
impl Seeker {
    pub fn new(found: impl Fn((i32, i32), Option<Field>) + Send + 'static) -> Seeker {
        let wanted = Arc::new(Wanted::default());
        let w = wanted.clone();
        crate::util::thread("giving", move || loop {
            let mut at = w.at.lock().unwrap();
            while at.0.is_none() && !at.1 {
                at = w.news.wait(at).unwrap();
            }
            if at.1 {
                return;
            }
            let p = at.0.take().unwrap();
            drop(at);
            found(p, element(p).map(|e| e.1));
        });
        Seeker(wanted)
    }
    pub fn look(&self, at: (i32, i32)) {
        self.0.at.lock().unwrap().0 = Some(at);
        self.0.news.notify_one();
    }
}
impl Drop for Seeker {
    fn drop(&mut self) {
        self.0.at.lock().unwrap().1 = true;
        self.0.news.notify_one();
    }
}

/// What somebody does with a pointer that nothing holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Goes,
    /// The left button went down here, and is up again.
    Clicks,
    /// Another button.
    Ends,
}
/// Nobody looks for a field for longer than this.
pub const STROLLS: Duration = Duration::from_secs(20);
/// Says where the pointer goes and where it clicks, until it has clicked or this is let go. Windows is only asked, some two hundred times a
/// second, and every click goes where it would have gone anyway.
pub struct Stroll(Arc<AtomicBool>);
impl Stroll {
    /// `step`: `false` if it was too much, and that place is told once more.
    pub fn new(step: impl Fn((i32, i32), Step) -> bool + Send + 'static) -> Stroll {
        let over = Arc::new(AtomicBool::new(false));
        let end = over.clone();
        crate::util::thread("stroll", move || {
            let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
            let (left, right) = if swapped { (VK_RBUTTON, VK_LBUTTON) } else { (VK_LBUTTON, VK_RBUTTON) };
            let state = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } as u16;
            // What was pressed before this does not count.
            let _ = (state(left), state(right));
            let (mut told, mut down, since) = (None, None, Instant::now());
            while !end.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(4));
                let mut p = POINT::default();
                if unsafe { GetCursorPos(&mut p) }.is_err() || since.elapsed() > STROLLS {
                    // Another desktop has it, or it is forgotten.
                    step((p.x, p.y), Step::Ends);
                    return;
                }
                let (at, l) = ((p.x, p.y), state(left));
                if state(right) != 0 {
                    step(at, Step::Ends);
                    return;
                }
                if l & 0x8000 != 0 {
                    down = down.or(Some(at));
                } else if let Some(at) = down.or((l & 1 != 0).then_some(at)) {
                    step(at, Step::Clicks);
                    return;
                } else if told != Some(at) && step(at, Step::Goes) {
                    told = Some(at);
                }
            }
        });
        Stroll(over)
    }
}
impl Drop for Stroll {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

/// So long a program has to come forward and to give the keyboard to its field.
const PATIENCE: Duration = Duration::from_millis(1200);
/// The keys are pressed only if all of this is certain at that moment. Whoever does not answer has said no.
struct Sure<'a> {
    /// Its field has the keyboard in its program. That program is asked, and may take its time.
    keyed: &'a dyn Fn() -> Option<bool>,
    /// Its window is the one in front.
    front: &'a dyn Fn() -> bool,
    /// A key is held down that makes another shortcut of it.
    busy: &'a dyn Fn() -> bool,
    /// What we have put into the clipboard is there, and nothing else.
    ours: &'a dyn Fn() -> bool,
}
impl Sure<'_> {
    /// What takes long comes first, as anything may happen meanwhile. The rest takes no time, and the clipboard is the last of it.
    fn press(&self, press: impl FnOnce() -> bool) -> bool {
        (self.keyed)() == Some(true) && (self.front)() && !(self.busy)() && (self.ours)() && press()
    }
}
/// Paste it there. It asks other programs, so not on the thread of the interface. `false`: that field is not there any more or did not
/// take the keyboard, or the clipboard is not ours, and then nothing is pressed. `wanted`: it is still the picture that was meant.
pub fn give(host: isize, to: Field, p: &Pixels, png: &[u8], wanted: impl Fn() -> bool) -> bool {
    clipboard::left_alone();
    let Some((e, f)) = element(to.point).filter(|(_, f)| (f.window, f.at) == (to.window, to.at)) else { return false };
    let end = Instant::now() + PATIENCE;
    let mine = |h: HWND| unsafe { GetAncestor(h, GA_ROOT) } == hwnd(f.window);
    let keyed = || unsafe { e.CurrentHasKeyboardFocus() }.ok().map(|h| h.as_bool());
    let front = || mine(hwnd(wins::foreground()));
    wins::activate(f.window);
    loop {
        let _ = unsafe { e.SetFocus() };
        std::thread::sleep(Duration::from_millis(40));
        // With Ctrl or Alt held down it would be another shortcut.
        if keyed() == Some(true) && front() && !keys::busy() {
            break;
        }
        if Instant::now() > end {
            return false;
        }
    }
    // The keys of a dictation may still wait in a program that is busy, and would paste this.
    if !wanted() || clipboard::lend::open_for(&[]).is_some() {
        return false;
    }
    let number = clipboard::write_whole(host, p, png, &wanted);
    let ours = || number != 0 && clipboard::number() == number && wanted();
    Sure { keyed: &keyed, front: &front, busy: &keys::busy, ours: &ours }.press(|| keys::paste_as(keys::Paste::Usual))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_keys_are_pressed_only_if_all_is_certain() {
        for keyed in [None, Some(false), Some(true)] {
            for busy in [false, true] {
                for ours in [false, true] {
                    for front in [false, true] {
                        let mut pressed = false;
                        let done = Sure { keyed: &|| keyed, front: &|| front, busy: &|| busy, ours: &|| ours }.press(|| {
                            pressed = true;
                            true
                        });
                        assert_eq!((done, pressed), (keyed == Some(true) && front && !busy && ours, done), "{keyed:?} {front} {busy} {ours}");
                    }
                }
            }
        }
        // Windows did not take them.
        assert!(!Sure { keyed: &|| Some(true), front: &|| true, busy: &|| false, ours: &|| true }.press(|| false));
        // While the program thinks about its answer somebody goes to another one, holds a key down or copies something.
        for n in 0..3 {
            let late = std::cell::Cell::new(3);
            let keyed = || {
                late.set(n);
                Some(true)
            };
            let sure = Sure { keyed: &keyed, front: &|| late.get() != 0, busy: &|| late.get() == 1, ours: &|| late.get() != 2 };
            assert!(!sure.press(|| true), "{n}");
        }
    }
}
