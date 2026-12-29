// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the title bar of somebody else's window has to offer, and doing it from outside.
use crate::wins::{self, Landing};
use smooth_core::{rect, Rect};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The state of a window, and which of the usual ways to change it the window itself has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub minimized: bool,
    pub maximized: bool,
    pub can_minimize: bool,
    pub can_maximize: bool,
    /// Its own menu has greyed this out for some: a console that must not be closed.
    pub can_close: bool,
}
fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}
pub fn look(h: isize) -> Frame {
    unsafe {
        let w = hwnd(h);
        let style = WINDOW_STYLE(GetWindowLongW(w, GWL_STYLE) as u32);
        let menu = GetSystemMenu(w, false);
        // Without such a menu there is nothing that says no.
        let close = if menu.is_invalid() { 0 } else { GetMenuState(menu, SC_CLOSE, MF_BYCOMMAND) };
        Frame {
            minimized: IsIconic(w).as_bool(),
            maximized: IsZoomed(w).as_bool(),
            can_minimize: style.contains(WS_MINIMIZEBOX),
            can_maximize: style.contains(WS_MAXIMIZEBOX),
            can_close: close == u32::MAX || close & (MF_GRAYED | MF_DISABLED).0 == 0,
        }
    }
}
fn ask(h: isize, how: SHOW_WINDOW_CMD, command: u32) {
    unsafe {
        // A program that runs as administrator only takes the command of its own menu.
        if !ShowWindowAsync(hwnd(h), how).as_bool() {
            let _ = PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0));
        }
    }
}
/// From the bar, or from the whole screen, back to what it was before.
pub fn restore(h: isize) {
    ask(h, SW_RESTORE, SC_RESTORE);
}
pub fn maximize(h: isize) {
    ask(h, SW_MAXIMIZE, SC_MAXIMIZE);
}

/// The point on the screen `to` that is where `at` is on the screen `from`.
fn across(at: (f32, f32), from: Rect, to: Rect) -> (f32, f32) {
    let part = |v: f32, a: f32, l: f32| ((v - a) / l.max(1.0)).clamp(0.0, 1.0);
    (to.x + part(at.0, from.x, from.w) * to.w, to.y + part(at.1, from.y, from.h) * to.h)
}
/// Where the window goes on another screen: to the same place there.
pub fn on_screen(h: isize, from: Rect, to: Rect) -> Option<Landing> {
    let ((x, y, w, hh), _) = wins::place(h)?;
    // A minimised one is nowhere, so it goes to the middle.
    let middle = if wins::minimized(h) { from.center_point() } else { rect(x as f32, y as f32, w as f32, hh as f32).center_point() };
    let (x, y) = across(middle, from, to);
    wins::landing(h, x as i32, y as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;

    #[test]
    fn the_same_place_on_another_screen() {
        let (a, b) = (rect(0.0, 0.0, 2560.0, 1440.0), rect(-1920.0, 200.0, 1920.0, 1080.0));
        assert_eq!(across((1280.0, 720.0), a, b), (-960.0, 740.0));
        assert_eq!(across((640.0, 1440.0), a, b), (-1440.0, 1280.0));
        // Half of it hangs out on the left.
        assert_eq!(across((-50.0, 0.0), a, b), (-1920.0, 200.0));
    }
    /// Windows of our own that nobody sees.
    #[test]
    fn a_window_only_has_what_it_shows() {
        unsafe {
            let new = |style| CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, style, -30000, -20000, 400, 300, None, None, None, None).unwrap();
            let look = |h: HWND| super::look(h.0 as isize);
            let all = new(WS_OVERLAPPEDWINDOW);
            assert_eq!(look(all), Frame { can_minimize: true, can_maximize: true, can_close: true, ..Default::default() });
            // A dialog can only be closed, and one that has it greyed out not even that.
            let dialog = new(WS_POPUP | WS_CAPTION | WS_SYSMENU);
            assert_eq!(look(dialog), Frame { can_close: true, ..Default::default() });
            let _ = EnableMenuItem(GetSystemMenu(dialog, false), SC_CLOSE, MF_BYCOMMAND | MF_GRAYED);
            assert!(!look(dialog).can_close);
            // No title bar at all: the program draws its own, and it can be closed.
            let bare = new(WS_POPUP);
            assert_eq!(look(bare), Frame { can_close: true, ..Default::default() });
            for h in [all, dialog, bare] {
                let _ = DestroyWindow(h);
            }
        }
    }
}
