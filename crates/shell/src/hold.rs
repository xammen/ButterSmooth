// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A picture of the bar that stays while one copy of the program makes way for the next. The windows of the old one go with it,
//! and those of the new one need a moment, so without this the desktop would be seen in between.
//!
//! It is a process of its own that belongs to neither: it copies what is on the screen where the bar keeps windows away, lies
//! over that, lets all clicks through, and goes when the new copy says so, or by itself after a while.
use smooth_platform::{stage, taskbar, util, wins};
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How a copy of the program is told to be that.
pub const HOLD: &str = "--hold";
/// As long as the guard waits for the next copy before it brings the taskbar back.
const PATIENCE: u32 = 8000;
/// Whoever keeps more than this free is not a bar.
const MOST: i32 = 300;

/// Each data folder has its own.
fn class() -> HSTRING {
    HSTRING::from(format!("ButterSmoothHold-{:016x}", crate::guard::fingerprint()))
}
fn windows() -> Vec<HWND> {
    let (mut all, mut after, class) = (vec![], None, class());
    while let Ok(h) = unsafe { FindWindowExW(None, after, &class, None) } {
        all.push(h);
        after = Some(h);
    }
    all
}
pub fn there() -> bool {
    !windows().is_empty()
}
/// The new bar lies over it.
pub fn let_go() {
    for h in windows() {
        let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}
/// Have the picture taken, and wait until it is there. That is over in a moment, and if not, the bar does without.
pub fn begin() {
    if there() || !taskbar::hidden() {
        return;
    }
    let Some(mut child) = std::env::current_exe().ok().and_then(|exe| Command::new(exe).arg(HOLD).spawn().ok()) else { return };
    let since = Instant::now();
    while !there() && since.elapsed() < Duration::from_millis(700) && !matches!(child.try_wait(), Ok(Some(_))) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What the bar keeps free on this screen, unless something else has all of it.
fn kept_free(m: &util::Monitor) -> Option<RECT> {
    let (above, below) = stage::work(m.id).or_else(|| util::margins(m.id))?;
    let of = |y, h| RECT { left: m.x, top: y, right: m.x + m.w, bottom: y + h };
    let r = if below > 0 { of(m.y + m.h - below, below) } else { of(m.y, above) };
    (1..MOST).contains(&(r.bottom - r.top)).then_some(r)
}
/// The process that is the picture.
pub fn run() {
    let front = wins::fullscreen(wins::foreground());
    let places: Vec<RECT> = util::monitors().iter().filter(|m| front != Some(m.id)).filter_map(kept_free).collect();
    if places.is_empty() || register().is_err() {
        return;
    }
    // All pictures first: none of them is to show another one.
    let all: Vec<(RECT, Picture)> = places.into_iter().filter_map(|r| Some((r, Picture::of(r).ok()?))).collect();
    let shown = all.iter().filter(|(r, p)| show(*r, p).is_ok()).count();
    if shown == 0 {
        return;
    }
    unsafe {
        SetTimer(None, 0, PATIENCE, None);
        let mut m = MSG::default();
        // The first that is told to go takes the others along.
        while GetMessageW(&mut m, None, 0, 0).as_bool() && m.message != WM_CLOSE && m.message != WM_TIMER {
            DispatchMessageW(&m);
        }
    }
}
fn register() -> Result<()> {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    let class = class();
    let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: unsafe { GetModuleHandleW(None)? }.into(), lpszClassName: PCWSTR(class.as_ptr()), ..Default::default() };
    if unsafe { RegisterClassW(&c) } == 0 {
        return Err(Error::from_thread());
    }
    Ok(())
}

/// A piece of the screen.
struct Picture {
    dc: HDC,
    map: HBITMAP,
}
impl Picture {
    fn of(r: RECT) -> Result<Picture> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0);
            let me = Picture { dc, map: map.as_ref().map_or(HBITMAP::default(), |m| *m) };
            let done = map.and_then(|m| {
                SelectObject(dc, m.into());
                BitBlt(dc, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY)
            });
            ReleaseDC(None, screen);
            done?;
            let _ = GdiFlush();
            // Nothing shines through.
            std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize).iter_mut().for_each(|p| *p |= 0xff00_0000);
            Ok(me)
        }
    }
}
impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.map.into());
        }
    }
}
fn show(r: RECT, p: &Picture) -> Result<HWND> {
    let size = SIZE { cx: r.right - r.left, cy: r.bottom - r.top };
    unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let h = CreateWindowExW(ex, &class(), w!(""), WS_POPUP, r.left, r.top, size.cx, size.cy, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
        let all = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        UpdateLayeredWindow(h, None, None, Some(&size), Some(p.dc), Some(&POINT::default()), COLORREF(0), Some(&all), ULW_ALPHA)?;
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        Ok(h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Far off the desktop, so nobody sees it.
    #[test]
    fn a_picture_becomes_a_window_that_takes_no_clicks() {
        let r = RECT { left: 0, top: 0, right: 40, bottom: 12 };
        // There may be no screen to copy from, as on a server.
        let Ok(p) = Picture::of(r) else { return };
        register().unwrap();
        let far = RECT { left: -30000, top: -30000, right: -29960, bottom: -29988 };
        let h = show(far, &p).unwrap();
        // There may be another one, of a real restart just now.
        assert!(windows().contains(&h));
        let ex = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32);
        assert!(ex.contains(WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE));
        let _ = unsafe { DestroyWindow(h) };
        assert!(!windows().contains(&h));
    }
}
