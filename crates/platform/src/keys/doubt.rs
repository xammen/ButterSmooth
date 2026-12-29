// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Is the hook still there? Windows takes it away from a program that has once been too slow to answer, as every program is while
//! the PC wakes up, and tells nobody. From then on the Windows key opens the Start menu of Windows again.
//!
//! So now and then the keyboard is listened to in another way (raw input) until the next key: if the hook gets it, all is well,
//! and nobody listens any more. If it does not, the hook is gone. No key is sent for that, and none is held up. Every program can
//! only listen to raw input with a window, which is there for as long.
use super::*;
use windows::Win32::UI::Input::*;

/// What is known since somebody has begun to doubt it.
#[derive(Debug, Default)]
pub(super) struct Doubt {
    on: bool,
    /// The PC has woken up, or somebody has come back to it: then one key is enough.
    likely: bool,
    /// The keys that are down now, and those that were pressed, without the hook having heard of any.
    down: Vec<u16>,
    missed: Vec<u16>,
}
impl Doubt {
    /// Says whether to begin to listen.
    fn begin(&mut self, likely: bool) -> bool {
        let news = !self.on;
        if news {
            *self = Doubt { on: true, ..Default::default() };
        }
        self.likely |= likely;
        news
    }
    /// The keyboard says that a key goes down or up. Is that enough?
    fn key(&mut self, vk: u16, down: bool) -> bool {
        if !down {
            self.down.retain(|k| *k != vk);
        } else if self.on && !self.down.contains(&vk) {
            self.down.push(vk);
            self.missed.push(vk);
        }
        // Another program may keep a key to itself before ours gets to see it, and that one is pressed again and again.
        self.on && (self.likely && !self.missed.is_empty() || self.missed.len() >= 3 && self.missed.iter().any(|k| *k != self.missed[0]))
    }
    /// The window in front keeps all keys from us, and from the hook.
    fn nothing_heard(&mut self) {
        self.missed.clear();
    }
}

/// Whether the next key the hook hears is what somebody waits for.
static WAITS: AtomicBool = AtomicBool::new(false);
/// Told to the thread of the hook: listen (with whether it is likely), and that the hook has heard a key.
const LISTEN: u32 = WM_APP + 1;
const HEARD: u32 = WM_APP + 2;
/// The hook may hear of a key a moment after the rest of us.
const SURE: u32 = 400;

/// Find out whether the hook is still there, and put it back if it is not. Costs nothing until the next key. `likely`: there is a
/// reason why it may be gone.
pub fn doubt(likely: bool) {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        let _ = unsafe { PostThreadMessageW(t, LISTEN, WPARAM(likely as usize), LPARAM(0)) };
    }
}
/// From inside the hook, so it has to be quick.
pub(super) fn heard() {
    if WAITS.load(Relaxed) && WAITS.swap(false, Relaxed) {
        let _ = unsafe { PostThreadMessageW(THREAD.load(Relaxed), HEARD, WPARAM(0), LPARAM(0)) };
    }
}

/// The hook, and what the thread it is on has to do besides.
pub(super) struct Hook {
    hook: Option<HHOOK>,
    doubt: Doubt,
    /// Where raw input goes.
    ear: Option<HWND>,
    timer: usize,
}
impl Hook {
    pub fn new() -> Hook {
        Hook { hook: unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(super::hook), None, 0) }.ok(), doubt: Doubt::default(), ear: None, timer: 0 }
    }
    /// Everything that comes to this thread but the keys themselves, which go to the hook while it waits here.
    pub fn message(&mut self, m: &MSG) {
        match m.message {
            LISTEN => {
                if self.doubt.begin(m.wParam.0 != 0) {
                    WAITS.store(true, Relaxed);
                    if !self.listen() {
                        self.rest();
                    }
                }
            }
            HEARD => self.rest(),
            WM_INPUT => {
                if let Some((vk, down)) = raw(m.lParam) {
                    if self.doubt.key(vk, down) && self.timer == 0 {
                        self.timer = unsafe { SetTimer(None, 0, SURE, None) };
                    }
                }
                unsafe { DispatchMessageW(m) };
            }
            WM_TIMER if m.wParam.0 == self.timer => {
                if !WAITS.load(Relaxed) {
                    self.rest();
                } else if keys_are_kept() {
                    self.end_timer();
                    self.doubt.nothing_heard();
                } else if !held() {
                    // Never in the middle of a key: whoever hears only the end of it would take it for something else.
                    self.renew();
                    self.rest();
                }
            }
            _ => _ = unsafe { DispatchMessageW(m) },
        }
    }
    /// Another one in its place. No key can come in between: those that come now wait for this thread.
    fn renew(&mut self) {
        let Ok(new) = (unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(super::hook), None, 0) }) else { return };
        let was = self.hook.replace(new).is_some_and(|h| unsafe { UnhookWindowsHookEx(h) }.is_ok());
        STATE.with_borrow_mut(|(m, _)| *m = Machine::default());
        SWITCHING.store(false, Relaxed);
        crate::trace::late(if was { "the hook for the keys heard nothing, and is a new one" } else { "Windows had taken the hook for the keys away, and it is back" });
    }
    fn listen(&mut self) -> bool {
        unsafe {
            let Ok(h) = CreateWindowExW(Default::default(), windows::core::w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) else { return false };
            self.ear = Some(h);
            RegisterRawInputDevices(&[keyboard(RIDEV_INPUTSINK, h)], size_of::<RAWINPUTDEVICE>() as u32).is_ok()
        }
    }
    fn end_timer(&mut self) {
        if self.timer != 0 {
            let _ = unsafe { KillTimer(None, std::mem::take(&mut self.timer)) };
        }
    }
    /// It is known now.
    fn rest(&mut self) {
        WAITS.store(false, Relaxed);
        self.doubt = Doubt::default();
        self.end_timer();
        if let Some(h) = self.ear.take() {
            unsafe {
                let _ = RegisterRawInputDevices(&[keyboard(RIDEV_REMOVE, HWND::default())], size_of::<RAWINPUTDEVICE>() as u32);
                let _ = DestroyWindow(h);
            }
        }
    }
}
impl Drop for Hook {
    fn drop(&mut self) {
        self.rest();
        if let Some(h) = self.hook.take() {
            let _ = unsafe { UnhookWindowsHookEx(h) };
        }
    }
}

fn keyboard(how: RAWINPUTDEVICE_FLAGS, to: HWND) -> RAWINPUTDEVICE {
    RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: how, hwndTarget: to }
}
/// Which key it is, and whether it goes down.
fn raw(l: LPARAM) -> Option<(u16, bool)> {
    let (mut r, mut n) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
    unsafe {
        let got = GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, Some(&mut r as *mut _ as _), &mut n, size_of::<RAWINPUTHEADER>() as u32);
        let k = (got != u32::MAX && r.header.dwType == RIM_TYPEKEYBOARD.0).then_some(r.data.keyboard)?;
        // Some keyboards send a second code beside the real one, which is no key.
        (k.VKey != 0xff).then_some((k.VKey, k.Flags as u32 & RI_KEY_BREAK == 0))
    }
}
/// The keys for a program that may do more than this one are not for us, and no hook of ours gets them.
fn keys_are_kept() -> bool {
    let front = crate::wins::pid(crate::util::hwnd(crate::wins::foreground()));
    front != 0 && crate::wins::elevated(front) && !crate::wins::elevated(std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIN: u16 = VK_LWIN.0;
    fn after(likely: bool, keys: &[(u16, bool)]) -> bool {
        let mut d = Doubt::default();
        assert!(!d.key(WIN, true), "nobody has asked yet");
        assert!(!d.key(WIN, false) && d.begin(likely) && !d.begin(false));
        keys.iter().any(|k| d.key(k.0, k.1))
    }
    #[test]
    fn three_keys_the_hook_has_not_heard_are_enough() {
        const A: u16 = 65;
        let press = |k| [(k, true), (k, false)];
        assert!(after(false, &[press(A), press(66), press(A)].concat()));
        assert!(!after(false, &[press(A), press(66)].concat()));
        // Held down, it says so again and again.
        assert!(!after(false, &[(A, true), (A, true), (A, true), (A, true), (A, false)]));
        // One that another program keeps for itself: to talk while it is held, for example.
        assert!(!after(false, &press(A).repeat(20)));
        // Whoever comes back to the PC presses Win first, and only once.
        assert!(after(true, &press(WIN)) && !after(true, &[(WIN, false)]));
    }
    #[test]
    fn a_window_that_keeps_its_keys_says_nothing_about_the_hook() {
        let mut d = Doubt::default();
        d.begin(false);
        [65, 66].iter().for_each(|k| assert!(!d.key(*k, true) && !d.key(*k, false)));
        d.nothing_heard();
        assert!(!d.key(67, true) && !d.key(68, true) && d.key(69, true));
    }
    /// Taken away as Windows does it, without a word, on a desktop nobody sees.
    #[test]
    fn one_that_was_taken_away_is_put_back() {
        windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: windows::core::PCWSTR, device: windows::core::PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
        windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows::core::BOOL);
        std::thread::spawn(|| unsafe {
            let desk = CreateDesktopW(windows::core::w!("ButterSmoothKeys"), windows::core::PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            let mut h = Hook::new();
            let first = h.hook.unwrap();
            h.message(&MSG { message: LISTEN, ..Default::default() });
            assert!(h.ear.is_some() && WAITS.load(Relaxed), "nobody listens");
            // Another doubt changes nothing.
            let ear = h.ear;
            h.message(&MSG { message: LISTEN, ..Default::default() });
            assert_eq!(h.ear, ear);
            UnhookWindowsHookEx(first).unwrap();
            [65, 66, 67].iter().for_each(|k| _ = h.doubt.key(*k, true));
            h.timer = 7;
            for _ in 0..200 {
                // Somebody may be typing on the other desktop.
                h.message(&MSG { message: WM_TIMER, wParam: WPARAM(7), ..Default::default() });
                if h.ear.is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(h.ear.is_none() && !WAITS.load(Relaxed), "somebody still listens");
            assert_ne!(h.hook, Some(first));
            UnhookWindowsHookEx(h.hook.take().unwrap()).unwrap();
        })
        .join()
        .unwrap();
    }
}
