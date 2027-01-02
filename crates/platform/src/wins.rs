//! Open windows: which there are, whose they are, and what can be done with them.
use crate::image::{self, Pixels};
use crate::patience::Asker;
use crate::util::{file_stem, hwnd, id, process_path, reg_bytes, reg_keys, reg_text, reg_u32, text};
use crate::Post;
use smooth_core::layout::land;
use smooth_core::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    /// The app's own id if it has one.
    pub aumid: String,
    pub exe: String,
    pub pid: u32,
    pub minimized: bool,
    pub monitor: isize,
    /// What can be seen of it, in pixels; of a minimised one, what will be.
    pub size: (f32, f32),
}

/// The same windows in the same order, though perhaps with other titles and of other sizes.
pub fn alike(a: &[Win], b: &[Win]) -> bool {
    let rest = |w: &Win| (w.hwnd, w.pid, w.minimized, w.monitor);
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| rest(a) == rest(b) && a.aumid == b.aumid && a.exe == b.exe)
}

#[derive(Clone)]
struct Owner {
    aumid: String,
    exe: String,
    pid: u32,
}

/// Remembers who owns which window, so listing them is cheap.
#[derive(Default)]
pub struct Lister {
    owners: RefCell<HashMap<isize, Owner>>,
}

pub fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
/// It is there for Windows, and nobody sees it: on another desktop, or a program that sleeps.
pub(crate) fn cloaked(h: HWND) -> bool {
    cloak(h) != 0
}
/// Who hides it, if anybody does.
fn cloak(h: HWND) -> u32 {
    let mut v = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as _, 4);
    }
    v
}
/// Which one of the desktops this is, counted from 1. `ids`: all of them, one after the other, as Windows keeps them.
fn desktop(ids: &[u8], id: GUID) -> Option<u32> {
    let it = [&id.data1.to_le_bytes()[..], &id.data2.to_le_bytes(), &id.data3.to_le_bytes(), &id.data4].concat();
    ids.as_chunks::<16>().0.iter().position(|c| c[..] == it[..]).map(|n| n as u32 + 1)
}
pub fn title(h: isize) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd(h), &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// How large a window is, without the invisible edges that are there to be grabbed.
pub fn size(h: isize) -> (f32, f32) {
    let w = hwnd(h);
    let of = |r: RECT| ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    unsafe {
        let mut r = RECT::default();
        if !IsIconic(w).as_bool() {
            let _ = DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32);
            return of(r);
        }
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let _ = GetWindowPlacement(w, &mut p);
        if p.flags.contains(WPF_RESTORETOMAXIMIZED) {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut i);
            return of(i.rcWork);
        }
        of(p.rcNormalPosition)
    }
}

/// A transparent window that lets clicks through.
fn click_through(ex: WINDOW_EX_STYLE) -> bool {
    ex.contains(WS_EX_TRANSPARENT | WS_EX_LAYERED)
}
/// Overlays that never take focus or clicks do not count as full-screen apps, nor do see-through tools that keep off the
/// taskbar. Such a tool may well be in front, when the program before it was minimised.
fn overlay_style(ex: WINDOW_EX_STYLE) -> bool {
    click_through(ex) || ex.contains(WS_EX_NOACTIVATE) || ex.contains(WS_EX_TOOLWINDOW | WS_EX_LAYERED) && !ex.contains(WS_EX_APPWINDOW)
}

/// Would the taskbar show it?
fn on_taskbar(h: HWND) -> bool {
    main_window(h) && !cloaked(h)
}
/// A window of its own, on whichever virtual desktop.
fn main_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if click_through(ex) {
            return false;
        }
        let forced = ex.contains(WS_EX_APPWINDOW);
        if !forced && (ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())) {
            return false;
        }
        // Apps may ask the taskbar to leave a window out.
        if !GetPropW(h, w!("ITaskList_Deleted")).is_invalid() {
            return false;
        }
        // The last one is what Windows keeps of a file dialog: without any size, and with the icon of nothing.
        !matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Shell_SystemDialogProxy")
    }
}

fn window_aumid(h: HWND) -> Option<String> {
    unsafe {
        let s: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = s.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let t = v.to_string();
        (!t.is_empty()).then_some(t)
    }
}
pub(crate) fn process_aumid(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 256], 256u32);
        let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(p);
        r.is_ok().then(|| text(&b))
    }
}
/// Whose window it is, or 0 while nobody can tell. Store apps live inside a frame that belongs to someone else: one process has the
/// frames of all of them. While an app starts, or sleeps, its frame is empty, and is not to be taken for a window of that process.
fn owner_pid(h: HWND) -> u32 {
    if class(h) != "ApplicationFrameWindow" {
        return pid(h);
    }
    unsafe { FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None) }.map_or(0, pid)
}
fn owner_of(h: HWND) -> Owner {
    let pid = owner_pid(h);
    let known = Some(pid).filter(|p| *p != 0);
    Owner { aumid: window_aumid(h).or_else(|| known.and_then(process_aumid)).unwrap_or_default(), exe: known.and_then(process_path).unwrap_or_default(), pid }
}
/// The windows of these processes, on every virtual desktop.
pub fn of_processes(pids: &[u32]) -> Vec<isize> {
    all().into_iter().filter(|h| main_window(*h) && pids.contains(&owner_pid(*h))).map(id).collect()
}
/// Its menus and other small windows that can be seen now.
pub(crate) fn popups(pid_of: u32) -> Vec<isize> {
    let small = |h: HWND| unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_POPUP.0 != 0 && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 };
    all().into_iter().filter(|h| pid(*h) == pid_of && unsafe { IsWindowVisible(*h) }.as_bool() && small(*h)).map(id).collect()
}
#[cfg(test)]
pub(crate) fn titled(pid_of: u32, begins: &str) -> Option<isize> {
    all().into_iter().filter(|h| pid(*h) == pid_of).map(id).find(|h| title(*h).starts_with(begins))
}

impl Lister {
    /// Those on other virtual desktops, front to back, each with the number of its desktop. Only if Alt+Tab is to show them:
    /// that is a setting of Windows, and most have it off.
    pub fn far(&self) -> Vec<(Win, u32)> {
        const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
        if reg_u32(HKEY_CURRENT_USER, ADVANCED, "VirtualDesktopAltTabFilter") != Some(0) {
            return vec![];
        }
        const DESKTOPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
        let ids = reg_bytes(HKEY_CURRENT_USER, DESKTOPS, "VirtualDesktopIDs").unwrap_or_default();
        let Ok(m) = (unsafe { CoCreateInstance::<_, IVirtualDesktopManager>(&VirtualDesktopManager, None, CLSCTX_ALL) }) else { return vec![] };
        let on = |h: HWND| unsafe { m.GetWindowDesktopId(h) }.ok().and_then(|id| desktop(&ids, id));
        // The shell hides those of other desktops. What a program hides itself stays hidden.
        let hidden = |h: &HWND| cloak(*h) & DWM_CLOAKED_SHELL != 0 && main_window(*h);
        all().into_iter().filter(hidden).filter_map(|h| Some((self.look(h)?, on(h)?))).collect()
    }
    fn look(&self, h: HWND) -> Option<Win> {
        let t = title(id(h));
        if t.is_empty() {
            return None;
        }
        let known = self.owners.borrow().get(&id(h)).cloned();
        let o = known.unwrap_or_else(|| {
            let o = owner_of(h);
            // An empty frame is looked at again until the app is in it.
            if o.pid != 0 {
                self.owners.borrow_mut().insert(id(h), o.clone());
            }
            o
        });
        let monitor = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize };
        Some(Win { hwnd: id(h), title: t, aumid: o.aumid, exe: o.exe, pid: o.pid, minimized: unsafe { IsIconic(h).as_bool() }, monitor, size: size(id(h)) })
    }
    /// Front to back.
    pub fn list(&self) -> Vec<Win> {
        let out: Vec<Win> = all().into_iter().filter(|h| on_taskbar(*h)).filter_map(|h| self.look(h)).collect();
        let live: std::collections::HashSet<isize> = out.iter().map(|w| w.hwnd).collect();
        self.owners.borrow_mut().retain(|h, _| live.contains(h));
        out
    }
}

/// The icon a window shows for itself. It may have to answer first, so not for the thread of the interface.
pub fn icon(h: isize) -> Option<Pixels> {
    let w = hwnd(h);
    let asked = |kind: u32| unsafe {
        let mut out = 0usize;
        SendMessageTimeoutW(w, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG, 300, Some(&mut out));
        out
    };
    let of_class = |i| unsafe { GetClassLongPtrW(w, i) };
    // These belong to the window and are not ours to destroy.
    let read = |i: usize| (i != 0).then(|| image::from_hicon(HICON(i as _))).flatten();
    let own = [ICON_BIG, ICON_SMALL2, ICON_SMALL].into_iter().find_map(|k| read(asked(k)));
    own.or_else(|| [GCLP_HICON, GCLP_HICONSM].into_iter().find_map(|i| read(of_class(i)))).map(image::trim)
}

pub fn foreground() -> isize {
    unsafe { id(GetForegroundWindow()) }
}
/// Does the program in front show a menu? `known` are the windows on the taskbar, which are none.
pub fn menu_of(process: u32, known: impl Fn(isize) -> bool) -> bool {
    let h = foreground();
    if process == 0 || pid(hwnd(h)) != process {
        return false;
    }
    unsafe {
        // An ordinary menu belongs to a window that stays hidden, others are a window themselves.
        let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let open = GetGUIThreadInfo(GetWindowThreadProcessId(hwnd(h), None), &mut i).is_ok() && (i.flags & (GUI_INMENUMODE | GUI_POPUPMENUMODE)).0 != 0;
        open || !known(h) && IsWindowVisible(hwnd(h)).as_bool() && !IsIconic(hwnd(h)).as_bool()
    }
}
/// The lowest open menu among the windows that stay on top, or `None`. What is put right behind it covers no menu, and
/// is still on top of everything else. Menus that are ordinary windows do not count: behind those the bar would lose its place.
pub fn menu() -> Option<isize> {
    struct Look {
        front: HWND,
        whose: u32,
        lowest: Option<isize>,
    }
    unsafe extern "system" fn look(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let l = &mut *(l.0 as *mut Look);
            if !IsWindowVisible(h).as_bool() || cloaked(h) {
                return true.into();
            }
            // Those that stay on top come first.
            if !WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32).contains(WS_EX_TOPMOST) {
                return false.into();
            }
            if is_menu(h, l.front, l.whose) {
                l.lowest = Some(id(h));
            }
        }
        true.into()
    }
    unsafe {
        let front = GetForegroundWindow();
        let mut l = Look { front, whose: pid(front), lowest: None };
        let _ = EnumWindows(Some(look), LPARAM(&mut l as *mut _ as isize));
        l.lowest
    }
}
/// `front`: the window that has the keyboard, and `whose` it is.
fn is_menu(h: HWND, front: HWND, whose: u32) -> bool {
    let class = class(h);
    if class == "#32768" {
        return true;
    }
    // Others may leave theirs open for as long as they like, so only the program in front counts.
    if h == front || whose == 0 || pid(h) != whose || whose == unsafe { GetCurrentProcessId() } {
        return false;
    }
    let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    let owned = unsafe {
        if GetWindowRect(h, &mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            return false;
        }
        GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())
    };
    let (style, ex) = unsafe { (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32) };
    menu_like(&class, style, ex, owned, r, m.rcMonitor)
}
/// Menus that programs draw themselves are known by what they lack: a frame, buttons, a place on the taskbar.
fn menu_like(class: &str, style: u32, ex: u32, owned: bool, r: RECT, screen: RECT) -> bool {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    // Helpers of a single pixel, and what fills a screen.
    if w <= 1 || h <= 1 || w * 2 > screen.right - screen.left {
        return false;
    }
    if matches!(class, "Xaml_WindowedPopupClass" | "Microsoft.UI.Content.PopupWindowSiteBridge") {
        return true;
    }
    let frame = WS_CHILD | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
    let ex = WINDOW_EX_STYLE(ex);
    owned && style & frame.0 == 0 && !ex.contains(WS_EX_APPWINDOW) && !click_through(ex)
}
/// The window itself, or the main one if it is a dialog of it.
pub fn root_owner(h: isize) -> isize {
    unsafe { id(GetAncestor(hwnd(h), GA_ROOTOWNER)) }
}
/// Every top-level window, seen or not.
pub fn all() -> Vec<HWND> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::with_capacity(256);
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    all
}
pub fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}
/// Who has made a window. Windows gives the number of one that is gone to another one some day, so the number alone says little.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whose {
    pub pid: u32,
    pub thread: u32,
    pub class: String,
}
/// `None`: there is no such window. It opens no process, so all windows can be asked for it.
pub fn whose(h: isize) -> Option<Whose> {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(hwnd(h), Some(&mut pid)) };
    (thread != 0).then(|| Whose { pid, thread, class: class(hwnd(h)) })
}
/// When a process began, as Windows counts. The number of a process is given again, too. 0 if Windows does not say.
pub fn began(pid: u32) -> u64 {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
        let (mut made, mut b, mut c, mut d) = Default::default();
        let ok = GetProcessTimes(p, &mut made, &mut b, &mut c, &mut d).is_ok();
        let _ = CloseHandle(p);
        if ok {
            (made.dwHighDateTime as u64) << 32 | made.dwLowDateTime as u64
        } else {
            0
        }
    }
}
pub fn exists(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() }
}
pub fn minimized(h: isize) -> bool {
    unsafe { IsIconic(hwnd(h)).as_bool() }
}
/// The question whether a program may have all rights, waiting minimised because nobody at the keyboard seems to have asked for it.
pub fn asks_for_rights(h: isize) -> bool {
    minimized(h) && class(hwnd(h)) == "Credential Dialog Xaml Host"
}
pub fn activate(h: isize) {
    unsafe {
        let w = hwnd(h);
        // Windows refuses this for programs that run as administrator, but lets us switch to them,
        // which brings them back as well.
        if IsIconic(w).as_bool() && !ShowWindowAsync(w, SW_RESTORE).as_bool() {
            // The question whether a program may have all rights belongs to Windows itself, and that only hears what the taskbar
            // sends as well.
            let _ = PostMessageW(Some(w), WM_SYSCOMMAND, WPARAM(SC_RESTORE as usize), LPARAM(0));
            crate::util::foreground(w);
            SwitchToThisWindow(w, true);
        }
    }
    front(h);
}
/// Give it the keyboard, whatever state it is in.
pub fn front(h: isize) {
    // Bring its open dialog, if there is one.
    crate::util::foreground(unsafe { GetLastActivePopup(hwnd(h)) });
}

/// Let whoever wants to come to the front, as far as this is ours to give.
pub fn let_forward() {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Where a window ends up when it is dropped somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub monitor: isize,
    /// What will be seen of it, on the desktop.
    pub seen: Rect,
    /// Its real place, which includes the invisible edges that are there to be grabbed.
    place: Rect,
    maximized: bool,
}
fn from(r: RECT) -> Rect {
    rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)
}
/// Where window `h` goes when it is dropped at that point of the desktop. A maximised one stays
/// maximised and a full-screen one full-screen, so on the screen they are on they go nowhere.
/// Others keep their size.
pub fn landing(h: isize, x: i32, y: i32) -> Option<Landing> {
    unsafe {
        let w = hwnd(h);
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(w, &mut p).ok()?;
        let info = |m: HMONITOR| {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(m, &mut i).as_bool().then_some(i)
        };
        let dpi = |m: HMONITOR| {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            x as f32
        };
        let (was, to) = (MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST));
        let (old, new) = (info(was)?, info(to)?);
        let hidden = IsIconic(w).as_bool();
        let maximized = IsZoomed(w).as_bool() || hidden && p.flags.contains(WPF_RESTORETOMAXIMIZED);
        if maximized && !hidden && was == to {
            return None;
        }
        let mut place = from(p.rcNormalPosition);
        let mut edges = [0.0; 4];
        if !hidden && !maximized {
            let mut r = RECT::default();
            GetWindowRect(w, &mut r).ok()?;
            place = from(r);
            if r == old.rcMonitor {
                let all = from(new.rcMonitor);
                return (was != to).then_some(Landing { monitor: id_of(to), seen: all, place: all, maximized });
            }
            let mut q = RECT::default();
            if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_ok() {
                edges = [q.left - r.left, q.top - r.top, r.right - q.right, r.bottom - q.bottom].map(|e| e.max(0) as f32);
            }
        }
        let k = dpi(to) / dpi(was);
        let [l, t, r, b] = edges;
        let seen = land(((place.w - l - r) * k, (place.h - t - b) * k), (x as f32, y as f32), from(new.rcWork));
        let place = rect(seen.x - l * k, seen.y - t * k, seen.w + (l + r) * k, seen.h + (t + b) * k);
        Some(Landing { monitor: id_of(to), seen: if maximized { from(new.rcWork) } else { seen }, place, maximized })
    }
}
/// Move it there. `false` when Windows does not allow it, because the program
/// runs as administrator. A program that hangs moves when it is back.
pub fn move_to(h: isize, l: &Landing) -> bool {
    unsafe {
        let (w, r) = (hwnd(h), l.place);
        if IsIconic(w).as_bool() || IsZoomed(w).as_bool() {
            let p = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                flags: WPF_ASYNCWINDOWPLACEMENT,
                showCmd: SW_SHOWNOACTIVATE.0 as u32,
                rcNormalPosition: RECT { left: r.x as i32, top: r.y as i32, right: r.right() as i32, bottom: r.bottom() as i32 },
                ..Default::default()
            };
            if SetWindowPlacement(w, &p).is_err() {
                return false;
            }
        }
        // On a screen with another scale it changes its size by itself, so it is told twice.
        for _ in 0..2 {
            if SetWindowPos(w, None, r.x as i32, r.y as i32, r.w as i32, r.h as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS).is_err() {
                return false;
            }
        }
        if l.maximized {
            let _ = ShowWindowAsync(w, SW_MAXIMIZE);
        }
        true
    }
}
fn id_of(m: HMONITOR) -> isize {
    m.0 as isize
}
pub fn minimize(h: isize) {
    unsafe {
        // A program that runs as administrator does not take this from us, but it does take the command of its own menu.
        if !ShowWindowAsync(hwnd(h), SW_MINIMIZE).as_bool() {
            let _ = PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
        }
    }
}
/// Win+Up and Win+Down, for a window that has the buttons for it.
pub fn resize(h: isize, up: bool) {
    unsafe {
        let w = hwnd(h);
        let style = GetWindowLongW(w, GWL_STYLE) as u32;
        let (needs, to) = match (up, IsZoomed(w).as_bool()) {
            (true, _) => (WS_MAXIMIZEBOX, SW_MAXIMIZE),
            (false, true) => (WS_MAXIMIZEBOX, SW_RESTORE),
            (false, false) => (WS_MINIMIZEBOX, SW_MINIMIZE),
        };
        if style & needs.0 != 0 {
            let _ = ShowWindowAsync(w, to);
        }
    }
}
/// Ask a window to close, as the cross in its title bar does. `false`: Windows does not let us, or there is no such window.
pub fn close(h: isize) -> bool {
    unsafe { PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)).is_ok() }
}
/// Whether there is such a window that can be seen, or could be if it were not minimised or on another desktop.
pub fn there(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() && IsWindowVisible(hwnd(h)).as_bool() }
}
/// It has a dialog that is to be answered first.
pub fn asks(h: isize) -> bool {
    unsafe { !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(hwnd(h)).as_bool() }
}
pub fn hung(h: isize) -> bool {
    unsafe { IsHungAppWindow(hwnd(h)).as_bool() }
}
/// The process that draws the desktop.
pub fn is_shell(pid: u32) -> bool {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut p)) };
    pid == 0 || pid == p
}
/// End a program, but never the desktop.
pub fn end_task(pid: u32) -> bool {
    !is_shell(pid) && end(pid)
}
pub fn end(pid: u32) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) else { return false };
        let r = TerminateProcess(p, 1).is_ok();
        let _ = CloseHandle(p);
        r
    }
}
/// Start this program again with the rights of the desktop, with the same arguments and environment. Run as administrator,
/// Explorer may not reach into it, so no room is kept for the bar, and all it opens would be administrator too.
/// `false` when there is nothing to give up or it cannot be done.
pub fn step_down() -> bool {
    if crate::package::inside() {
        return step_down_packaged();
    }
    use windows::Win32::Security::{DuplicateTokenEx, SecurityImpersonation, TokenPrimary, TOKEN_ALL_ACCESS, TOKEN_DUPLICATE};
    use windows::Win32::System::Environment::{FreeEnvironmentStringsW, GetCommandLineW, GetEnvironmentStringsW};
    use windows::Win32::System::Threading::{CreateProcessWithTokenW, CREATE_PROCESS_LOGON_FLAGS, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, STARTUPINFOW};
    let mut shell = 0;
    unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut shell)) };
    // Where the desktop itself is administrator there is nothing lower to go to.
    if shell == 0 || !elevated(std::process::id()) || elevated(shell) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, shell) else { return false };
        let (mut token, mut own) = (HANDLE::default(), HANDLE::default());
        let got = OpenProcessToken(p, TOKEN_DUPLICATE, &mut token).and_then(|_| DuplicateTokenEx(token, TOKEN_ALL_ACCESS, None, SecurityImpersonation, TokenPrimary, &mut own));
        let started = got.is_ok() && {
            let mut line: Vec<u16> = GetCommandLineW().as_wide().iter().copied().chain([0]).collect();
            let env = GetEnvironmentStringsW();
            let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
            let mut pi = PROCESS_INFORMATION::default();
            let r = CreateProcessWithTokenW(
                own,
                CREATE_PROCESS_LOGON_FLAGS(0),
                &HSTRING::from(exe.as_os_str()),
                Some(PWSTR(line.as_mut_ptr())),
                CREATE_UNICODE_ENVIRONMENT,
                Some(env.0 as _),
                None,
                &si,
                &mut pi,
            );
            let _ = FreeEnvironmentStringsW(PCWSTR(env.0));
            for h in [pi.hProcess, pi.hThread].into_iter().filter(|h| !h.is_invalid()) {
                let _ = CloseHandle(h);
            }
            r.is_ok()
        };
        for h in [p, token, own].into_iter().filter(|h| !h.is_invalid()) {
            let _ = CloseHandle(h);
        }
        started
    }
}
/// The mark of a copy that was started by `step_down` already. Should Windows start that one as administrator too, it stays.
pub const STEPPED: &str = "--stepped-down";
/// In a package only Windows can start it so that it still is one. It does that with the rights of the desktop.
fn step_down_packaged() -> bool {
    let mut shell = 0;
    unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut shell)) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    if shell == 0 || args.iter().any(|a| a == STEPPED) || !elevated(std::process::id()) || elevated(shell) {
        return false;
    }
    crate::package::activate(&[args, vec![STEPPED.into()]].concat().join(" ")).is_ok()
}
pub fn elevated(pid: u32) -> bool {
    use windows::Win32::Security::*;
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        let mut t = HANDLE::default();
        let mut e = TOKEN_ELEVATION::default();
        let mut n = 0;
        let ok = OpenProcessToken(p, TOKEN_QUERY, &mut t).is_ok() && GetTokenInformation(t, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n).is_ok();
        let _ = CloseHandle(t);
        let _ = CloseHandle(p);
        !ok || e.TokenIsElevated != 0
    }
}

/// `exclusive`: Windows says that this window has the screen to itself. Asked only when the frame says otherwise.
fn is_fullscreen_window(class: &str, style: WINDOW_STYLE, zoomed: bool, r: RECT, q: RECT, exclusive: impl FnOnce() -> bool) -> bool {
    if matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "XamlExplorerHostIslandWindow"
            | "IslandWindow"
            | "Windows.UI.Core.CoreWindow"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
    ) {
        return false;
    }
    if r.left > q.left || r.top > q.top || r.right < q.right || r.bottom < q.bottom {
        return false;
    }
    // Programs that draw their own title bar clear `WS_CAPTION`, or resize to `rcWork` without
    // `WS_MAXIMIZE`, and while the taskbar is hidden `rcWork` is the whole screen.
    // Being maximised alone says nothing: a browser that was maximised still is while it plays a video in full
    // screen, but it has taken its frame off.
    let resizable = style.contains(WS_THICKFRAME);
    let maximised = zoomed || style.contains(WS_MAXIMIZE);
    let framed = maximised && (resizable || style.contains(WS_CAPTION)) || resizable && !style.contains(WS_POPUP);
    // Some games keep the frame of their window when they take the screen for themselves.
    !framed || exclusive()
}

/// The desktop itself.
pub fn is_desktop(h: isize) -> bool {
    matches!(class(hwnd(h)).as_str(), "Progman" | "WorkerW")
}

/// Windows behind the desktop. There are none, until Win+D raises it over a game that does not let itself be minimised.
pub fn behind_desktop() -> Vec<isize> {
    let below = |h: &HWND| unsafe { GetWindow(*h, GW_HWNDNEXT).ok() };
    let desktop = Some(unsafe { GetShellWindow() }).filter(|h| !h.is_invalid());
    std::iter::successors(desktop, below).skip(1).take(1000).map(id).collect()
}

/// The monitor a window covers completely, taskbar area included.
pub fn fullscreen(h: isize) -> Option<isize> {
    unsafe {
        let w = hwnd(h);
        // The property is how a window says itself that it is not one in full screen.
        if h == 0 || !IsWindowVisible(w).as_bool() || cloaked(w) || !GetPropW(w, w!("NonRudeHWND")).is_invalid() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(w, GWL_EXSTYLE) as u32);
        if overlay_style(ex) {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        let m = MonitorFromWindow(w, MONITOR_DEFAULTTONULL);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(m, &mut i).as_bool() {
            return None;
        }
        let style = WINDOW_STYLE(GetWindowLongW(w, GWL_STYLE) as u32);
        is_fullscreen_window(&class(w), style, IsZoomed(w).as_bool(), r, i.rcMonitor, || GetForegroundWindow() == w && game_running()).then_some(m.0 as isize)
    }
}
/// Does what is visible of a window reach into this part of a monitor (`left, top, right, bottom`)?
pub fn reaches(h: isize, monitor: isize, (l, t, r, b): (i32, i32, i32, i32)) -> bool {
    unsafe {
        let w = hwnd(h);
        // A maximised window hangs a little over the edges, into the next monitor.
        if IsZoomed(w).as_bool() && MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST).0 as isize != monitor {
            return false;
        }
        let mut q = RECT::default();
        // Without the invisible edges that are there to be grabbed.
        if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_err() && GetWindowRect(w, &mut q).is_err() {
            return false;
        }
        q.left < r && q.right > l && q.top < b && q.bottom > t
    }
}
/// Is it maximised, or does it end where the space for windows ends, at the bottom or the top of its screen?
pub fn fills(h: isize, bottom: bool) -> bool {
    unsafe {
        let w = hwnd(h);
        if IsZoomed(w).as_bool() {
            return true;
        }
        let mut q = RECT::default();
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
        {
            return false;
        }
        let off = if bottom { q.bottom - m.rcWork.bottom } else { q.top - m.rcWork.top };
        off.abs() <= 2 && (q.right - q.left) * 4 >= m.rcWork.right - m.rcWork.left
    }
}
fn is_shell_overlay(class: &str, exe: &str) -> bool {
    if matches!(class, "MultitaskingViewFrame" | "XamlExplorerHostIslandWindow" | "ForegroundStaging") {
        return true;
    }
    is_start_host(exe) || file_stem(exe).eq_ignore_ascii_case("ShellExperienceHost")
}
fn is_start_host(exe: &str) -> bool {
    ["StartMenuExperienceHost", "SearchHost", "SearchApp", "SearchUI"].iter().any(|n| file_stem(exe).eq_ignore_ascii_case(n))
}
/// Does this window belong to the Start menu of Windows, or to its search? While Start is open, the search has the keyboard.
pub fn start_host(h: isize) -> bool {
    h != 0 && process_path(pid(hwnd(h))).is_some_and(|p| is_start_host(&p))
}
/// Is the Start menu of Windows open?
pub fn start_open() -> bool {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    unsafe { CoCreateInstance::<_, IAppVisibility>(&AppVisibility, None, CLSCTX_ALL).and_then(|v| v.IsLauncherVisible()) }.is_ok_and(|v| v.as_bool())
}

/// Whether `h` belongs to a native Windows shell overlay (Start menu, Search, Task View, etc.).
pub fn shell_overlay(h: isize) -> bool {
    if h == 0 {
        return false;
    }
    unsafe {
        let w = hwnd(h);
        let mut p = 0;
        GetWindowThreadProcessId(w, Some(&mut p));
        if p == 0 || p == GetCurrentProcessId() {
            return false;
        }
        let c = class(w);
        if c == "ApplicationFrameWindow" {
            if let Ok(inner) = FindWindowExW(Some(w), None, w!("Windows.UI.Core.CoreWindow"), None) {
                GetWindowThreadProcessId(inner, Some(&mut p));
            }
        }
        let exe = process_path(p).unwrap_or_default();
        is_shell_overlay(&c, &exe)
    }
}

/// What Windows says about the screen being taken. It asks others for that, and is asked again and again, so it is not waited for
/// longer than anybody could see: then it is what it was the last time, and the next look around knows better.
fn screen_state() -> i32 {
    static ASKER: Asker = Asker::new("full screen");
    static LAST: AtomicI32 = AtomicI32::new(0);
    let ask = || {
        let s = unsafe { SHQueryUserNotificationState() }.map_or(0, |s| s.0);
        LAST.store(s, Relaxed);
        s
    };
    ASKER.ask(Duration::from_millis(8), ask).unwrap_or_else(|| LAST.load(Relaxed))
}
/// Windows itself says a full-screen game is running.
pub fn game_running() -> bool {
    screen_state() == QUNS_RUNNING_D3D_FULL_SCREEN.0
}
/// Somebody shows something to others, or an app fills the screen.
pub fn presenting() -> bool {
    let now = screen_state();
    [QUNS_PRESENTATION_MODE, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN].iter().any(|s| s.0 == now)
}
/// Windows keeps a list of the games it has seen, for its Game Bar and Game Mode. It knows those that come from no shop
/// and those that fill the screen with an ordinary window. `exe` is a full path in small letters.
pub fn listed_game(exe: &str) -> bool {
    const LIST: &str = r"System\GameConfigStore\Children";
    /// A game started for the first time may join the list a moment later, so a no is asked about again.
    const AGAIN: Duration = Duration::from_secs(5);
    thread_local!(static LAST: RefCell<(String, bool, Option<Instant>)> = const { RefCell::new((String::new(), false, None)) });
    if exe.is_empty() {
        return false;
    }
    LAST.with_borrow_mut(|last| {
        if last.0 != exe || !last.1 && last.2.is_none_or(|t| t.elapsed() > AGAIN) {
            let yes = reg_keys(HKEY_CURRENT_USER, LIST).iter().any(|k| reg_text(HKEY_CURRENT_USER, &format!("{LIST}\\{k}"), "MatchedExeFullPath").is_some_and(|p| p.to_lowercase() == exe));
            *last = (exe.into(), yes, Some(Instant::now()));
        }
        last.1
    })
}

/// What Explorer puts its own surfaces in: the bubbles for volume and brightness, but also Alt+Tab and Task View.
const ISLAND: &str = "XamlExplorerHostIslandWindow";
/// Small enough for a bubble. The others cover the screen, or most of it.
fn bubble_size(r: RECT, screen: RECT) -> bool {
    let size = |r: RECT| (r.right - r.left, r.bottom - r.top);
    let ((w, h), (sw, sh)) = (size(r), size(screen));
    w > 0 && h > 0 && w * 3 < sw && h * 6 < sh
}
fn is_bubble(h: HWND) -> bool {
    unsafe {
        let mut r = RECT::default();
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetWindowRect(h, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() && bubble_size(r, m.rcMonitor)
    }
}
/// Hide it, if it is still what it was. Explorer shows it again by itself the next time, whether we are there or not.
pub fn hide_bubble(h: isize) {
    let h = hwnd(h);
    unsafe {
        if IsWindowVisible(h).as_bool() && class(h) == ISLAND && is_bubble(h) {
            // Not waiting: if Explorer hangs, the bar must not hang with it.
            let _ = ShowWindowAsync(h, SW_HIDE);
        }
    }
}

/// The small list Windows 11 shows as long as Win+Space is held.
const LANGUAGES: &str = "Shell_InputSwitchTopLevelWindow";
/// Where a window is, as left, top, width and height, and on which screen.
pub fn place(h: isize) -> Option<((i32, i32, i32, i32), isize)> {
    let h = hwnd(h);
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(h, &mut r).ok()?;
        Some(((r.left, r.top, r.right - r.left, r.bottom - r.top), MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize))
    }
}
/// Move a window of somebody else, not waiting for it, and leaving it as large and as far up as it is.
pub fn put(h: isize, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd(h), None, x, y, 0, 0, SWP_ASYNCWINDOWPOS | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Something appeared, disappeared, moved between desktops, was dropped somewhere or minimised.
    List,
    /// Another process took the foreground.
    Foreground,
    /// The window in front moved or changed size; only with `FOLLOW`.
    Moved,
    /// A taskbar window of Explorer was shown.
    Taskbar,
    /// A window like the one Windows shows the volume in; which one.
    Bubble(isize),
    /// Windows shows the languages of the keyboard, in this window.
    Language(isize),
}

/// Report `Change::Moved` as well.
pub static FOLLOW: AtomicBool = AtomicBool::new(false);
/// The window that was moved or sized last by its title or its edge, until somebody has asked for it.
pub static DRAGGED: AtomicIsize = AtomicIsize::new(0);
/// While a window is dragged it moves with every step of the mouse; this often is enough.
const MOVES: Duration = Duration::from_millis(50);
/// Carets, pointers and scroll bars have places too, and programs report them hundreds of times a second. When it was only
/// one of those, nobody listens for this long.
const STILL: Duration = Duration::from_millis(100);
/// Whoever reports something again this soon after somebody listens does so all the time: a terminal that writes, a page with a
/// caret. Beginning and ending to listen costs a hundred times what a look at the window does, so for the next looks, `STILL`
/// apart, that is all there is. What moves is seen as soon as before.
const AT_ONCE: Duration = Duration::from_millis(1000);
const LOOKS: u32 = 20;

thread_local! {
    static POST: RefCell<Option<Post<Change>>> = const { RefCell::new(None) };
    static FOLLOWED: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
    /// The window in front, where it was last, and the timer that runs while nobody listens to it.
    static FRONT: Cell<(isize, RECT)> = const { Cell::new((0, RECT { left: 0, top: 0, right: 0, bottom: 0 })) };
    static DEAF: Cell<usize> = const { Cell::new(0) };
    /// Since when somebody listens, and how many looks there are until somebody does again.
    static SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
    static LEFT: Cell<u32> = const { Cell::new(0) };
    static SHOWN: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Watch for what the shell hook does not report. Runs on its own thread; costs nothing while nothing happens.
pub fn watch(post: Post<Change>) {
    unsafe extern "system" fn hook(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
        if ev == EVENT_OBJECT_LOCATIONCHANGE {
            return rest(moved());
        }
        if obj != OBJID_WINDOW.0 || child != 0 || h.is_invalid() {
            return;
        }
        let what = match ev {
            EVENT_SYSTEM_FOREGROUND => {
                follow(if cfg!(test) { front() } else { h });
                Change::Foreground
            }
            // It may be on another screen now, which changes the list.
            EVENT_SYSTEM_MOVESIZEEND => {
                DRAGGED.store(id(h), Relaxed);
                Change::List
            }
            EVENT_OBJECT_SHOW => {
                match class(h).as_str() {
                    "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => {}
                    ISLAND if is_bubble(h) => return tell(Change::Bubble(id(h))),
                    LANGUAGES => return tell(Change::Language(id(h))),
                    _ => return,
                }
                crate::taskbar::shown(h);
                // Explorer may show it as often as we hide it. Whoever hears of it looks again a little later.
                let now = Instant::now();
                if SHOWN.get().is_some_and(|t| now - t < MOVES) {
                    return;
                }
                SHOWN.set(Some(now));
                Change::Taskbar
            }
            _ => Change::List,
        };
        tell(what);
    }
    fn tell(what: Change) {
        POST.with_borrow(|p| {
            if let Some(p) = p {
                p(what)
            }
        });
    }
    /// Something in the thread of the window in front has another place. Whatever it was, listening stops for a while,
    /// so that a program that reports its caret with every picture does not wake us each time.
    fn rest(moved: bool) {
        if moved {
            tell(Change::Moved);
        }
        let always = !moved && SINCE.get().is_some_and(|t| t.elapsed() < AT_ONCE);
        LEFT.set(if always { LOOKS } else { 0 });
        unsafe {
            if let Some(old) = FOLLOWED.take() {
                let _ = UnhookWinEvent(old);
            }
            if DEAF.get() == 0 {
                DEAF.set(SetTimer(None, 0, if moved { MOVES } else { STILL }.as_millis() as u32, Some(again)));
            }
        }
    }
    unsafe extern "system" fn again(_: HWND, _: u32, _: usize, _: u32) {
        let left = LEFT.get();
        if left > 0 && !moved() {
            LEFT.set(left - 1);
            return;
        }
        if left > 0 {
            // It has moved, and may go on.
            LEFT.set(0);
            tell(Change::Moved);
        }
        hear();
        if DEAF.get() != 0 {
            let _ = unsafe { KillTimer(None, DEAF.take()) };
        }
        // What happened meanwhile was not heard.
        if moved() {
            rest(true);
        }
    }
    #[cfg(not(test))]
    fn front() -> HWND {
        unsafe { GetForegroundWindow() }
    }
    #[cfg(test)]
    fn front() -> HWND {
        hwnd(tests::FRONT.load(Relaxed))
    }
    /// Whether the window in front is somewhere else than when this was asked last.
    fn moved() -> bool {
        let (h, was) = FRONT.get();
        let mut now = RECT::default();
        let there = unsafe { GetWindowRect(hwnd(h), &mut now) }.is_ok();
        FRONT.set((h, now));
        there && now != was
    }
    /// Places are reported for everything that moves, the pointer included, so listen to one thread only.
    fn follow(h: HWND) {
        FRONT.set((id(h), RECT::default()));
        LEFT.set(0);
        moved();
        hear();
    }
    fn hear() {
        let h = hwnd(FRONT.get().0);
        unsafe {
            if let Some(old) = FOLLOWED.take() {
                let _ = UnhookWinEvent(old);
            }
            if FOLLOW.load(Relaxed) {
                let thread = GetWindowThreadProcessId(h, None);
                if thread != 0 {
                    let e = EVENT_OBJECT_LOCATIONCHANGE;
                    FOLLOWED.set(Some(SetWinEventHook(e, e, None, Some(hook), 0, thread, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)));
                    SINCE.set(Some(Instant::now()));
                }
            }
        }
    }
    crate::util::thread("windows", move || unsafe {
        POST.set(Some(post));
        for (a, b) in [
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW),
        ] {
            SetWinEventHook(a, b, None, Some(hook), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        follow(front());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
}

/// A readable name for a program without one: its file description, else the file name.
pub fn describe(exe: &str) -> String {
    use windows::Win32::Storage::FileSystem::*;
    let read = || unsafe {
        let p = HSTRING::from(exe);
        let n = GetFileVersionInfoSizeW(&p, None);
        if n == 0 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(&p, None, n, b.as_mut_ptr() as _).ok()?;
        let (mut q, mut len) = (std::ptr::null_mut(), 0u32);
        if !VerQueryValueW(b.as_ptr() as _, w!(r"\VarFileInfo\Translation"), &mut q, &mut len).as_bool() || len < 4 {
            return None;
        }
        let t = std::slice::from_raw_parts(q as *const u16, 2);
        let key = HSTRING::from(format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", t[0], t[1]));
        if !VerQueryValueW(b.as_ptr() as _, &key, &mut q, &mut len).as_bool() || len < 2 {
            return None;
        }
        let s = text(std::slice::from_raw_parts(q as *const u16, len as usize));
        (!s.trim().is_empty()).then(|| s.trim().to_string())
    };
    read().unwrap_or_else(|| file_stem(exe))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Taken for the window in front when `watch` begins: a test has nothing to do with the real one.
    pub static FRONT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    /// On a desktop of its own, where nobody sees it.
    #[test]
    fn what_a_file_dialog_leaves_behind_is_no_app() {
        windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
        windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);
        let counts = std::thread::spawn(|| unsafe {
            let name = HSTRING::from(format!("ButterSmoothDialog{}", std::process::id()));
            let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(SetThreadDesktop(desk).as_bool());
            [w!("Shell_SystemDialogProxy"), w!("ButterSmoothTestApp")].map(|class| {
                unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                    unsafe { DefWindowProcW(h, m, w, l) }
                }
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: class, ..Default::default() });
                let h = CreateWindowExW(WS_EX_APPWINDOW, class, w!("Open"), WS_POPUP | WS_VISIBLE, 0, 0, 0, 0, None, None, None, None).unwrap();
                let is = main_window(h);
                let _ = DestroyWindow(h);
                is
            })
        });
        assert_eq!(counts.join().unwrap(), [false, true]);
    }

    /// A window of another program that nobody sees. For each line it is told: it moves, or its caret begins or stops to blink madly.
    fn restless() {
        use std::io::Write;
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 50, 50, None, None, None, None).unwrap();
            println!("\n>{}", id(h));
            let _ = std::io::stdout().flush();
            let to = id(h);
            std::thread::spawn(move || {
                std::io::stdin().lines().map_while(|l| l.ok()).for_each(|l| {
                    let _ = PostMessageW(Some(hwnd(to)), WM_APP, WPARAM(l.starts_with('m') as usize), LPARAM(l.starts_with('n') as isize));
                });
                std::process::exit(0);
            });
            let (mut m, mut x, mut noise) = (MSG::default(), 0, 0);
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                match m.message {
                    WM_APP if m.wParam.0 == 1 => {
                        x += 10;
                        let _ = SetWindowPos(h, None, x, 0, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                    WM_APP if m.lParam.0 == 1 => noise = SetTimer(None, 0, 10, None),
                    WM_APP => _ = KillTimer(None, noise),
                    WM_TIMER => NotifyWinEvent(EVENT_OBJECT_LOCATIONCHANGE, h, OBJID_CARET.0, 0),
                    _ => _ = DispatchMessageW(&m),
                }
            }
        }
    }
    /// It listens to all windows for a few seconds, which has no place beside a game.
    #[test]
    fn a_desktop_is_found_by_its_place() {
        let (a, b) = (GUID::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef), GUID::from_u128(7));
        let bytes = |g: GUID| [&g.data1.to_le_bytes()[..], &g.data2.to_le_bytes(), &g.data3.to_le_bytes(), &g.data4].concat();
        let ids = [bytes(b), bytes(a)].concat();
        assert_eq!((desktop(&ids, a), desktop(&ids, b), desktop(&ids, GUID::zeroed())), (Some(2), Some(1), None));
        assert_eq!(desktop(&[], a), None);
    }
    #[test]
    #[ignore = "needs a desktop; listens to all windows"]
    fn a_window_is_followed_however_much_its_caret_moves() {
        use std::io::{BufRead, Write};
        const PART: &str = "SMOOTH_RESTLESS";
        if std::env::var_os(PART).is_some() {
            return restless();
        }
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        let c = c.args(["a_window_is_followed_however_much", "--ignored", "--nocapture"]).env(PART, "1").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
        let mut c = c.spawn().unwrap();
        let its = std::io::BufReader::new(c.stdout.take().unwrap()).lines().map_while(|l| l.ok()).find_map(|l| l.strip_prefix('>')?.parse().ok()).unwrap();
        FRONT.store(its, Relaxed);
        FOLLOW.store(true, Relaxed);
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        watch(std::sync::Arc::new(move |c| _ = tx.lock().unwrap().send(c)));
        let mut to = c.stdin.take().unwrap();
        let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
        let quiet = || !rx.try_iter().any(|c| c == Change::Moved);
        let mut tell = |what: &str| writeln!(to, "{what}").unwrap();
        // It moves, and that is known before so many milliseconds are over.
        let within = |tell: &mut dyn FnMut(&str), what: &str, most: u64| {
            rx.try_iter().for_each(drop);
            tell("m");
            let since = Instant::now();
            while rx.recv_timeout(Duration::from_secs(4)).unwrap_or_else(|_| panic!("{what}: never heard of")) != Change::Moved {}
            println!("{what}: after {:?}", since.elapsed());
            assert!(since.elapsed() < Duration::from_millis(most), "{what}: after {:?}", since.elapsed());
        };
        pause(300);
        for _ in 0..2 {
            within(&mut tell, "a step", 60);
            pause(200);
        }
        tell("n");
        pause(500);
        assert!(quiet(), "a caret is no window");
        // Nobody listens now, there is only a look now and then.
        for _ in 0..3 {
            within(&mut tell, "a step while its caret moves", 180);
            pause(500);
            assert!(quiet(), "one step was told of twice");
        }
        tell("quiet");
        pause(LOOKS as u64 * STILL.as_millis() as u64 + 300);
        assert!(quiet());
        within(&mut tell, "a step afterwards", 60);
        let _ = c.kill();
        let _ = c.wait();
    }

    #[test]
    fn a_title_that_changes_is_not_another_window() {
        let w = |hwnd| Win { hwnd, title: "1 %".into(), aumid: String::new(), exe: "a.exe".into(), pid: 1, minimized: false, monitor: 1, size: (800.0, 600.0) };
        let was = [w(1), w(2)];
        assert!(alike(&was, &[Win { title: "2 %".into(), size: (900.0, 600.0), ..w(1) }, w(2)]));
        for other in [vec![w(2), w(1)], vec![w(1)], vec![w(1), Win { minimized: true, ..w(2) }], vec![w(1), Win { monitor: 2, ..w(2) }]] {
            assert!(!alike(&was, &other));
        }
    }

    /// One process has the frames of all store apps. Whoever took it for the app would end all of them with "End task".
    #[test]
    fn an_empty_frame_is_nobodys_until_the_app_is_in_it() {
        windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
        windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let seen = std::thread::spawn(|| unsafe {
            let name = HSTRING::from(format!("ButterSmoothFrames{}", std::process::id()));
            let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            for class in [w!("ApplicationFrameWindow"), w!("Windows.UI.Core.CoreWindow")] {
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class, ..Default::default() });
            }
            let frame = CreateWindowExW(Default::default(), w!("ApplicationFrameWindow"), w!("Calculator"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 300, 200, None, None, None, None).unwrap();
            let lister = Lister::default();
            let look = || lister.list().into_iter().find(|w| w.hwnd == id(frame)).map(|w| (w.pid, w.exe)).unwrap();
            let empty = look();
            let app = CreateWindowExW(Default::default(), w!("Windows.UI.Core.CoreWindow"), None, WS_CHILD, 0, 0, 9, 9, Some(frame), None, None, None).unwrap();
            let there = look();
            // It is put away, and the app sleeps.
            let _ = DestroyWindow(app);
            let asleep = look();
            let _ = DestroyWindow(frame);
            (empty, there, asleep)
        });
        let (empty, there, asleep) = seen.join().unwrap();
        assert_eq!(empty, (0, String::new()));
        assert_eq!(there.0, std::process::id());
        assert!(!there.1.is_empty());
        assert_eq!(asleep, there, "whose it is stays known");
    }

    /// On the real screens, though on a desktop nobody sees. Everything about one screen in Alt+Tab rests on it.
    #[test]
    #[ignore = "needs a desktop"]
    fn a_window_belongs_to_the_screen_with_most_of_it() {
        windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
        windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);
        let all = crate::util::monitors();
        println!("{} screens", all.len());
        unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothWhose"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            let open = |x, y, how| {
                let h = CreateWindowExW(Default::default(), w!("STATIC"), w!("Whose"), WS_OVERLAPPEDWINDOW, x, y, 600, 400, None, None, None, None).unwrap();
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                for h_ in how {
                    let _ = ShowWindow(h, h_);
                }
                h
            };
            let whose = |h: HWND| {
                let w = Lister::default().list().into_iter().find(|w| w.hwnd == id(h)).unwrap();
                let _ = DestroyWindow(h);
                (w.monitor, w.minimized)
            };
            for m in &all {
                let (x, y) = (m.x + m.w / 2 - 300, m.y + m.h / 2 - 200);
                assert_eq!(whose(open(x, y, vec![])), (m.id, false));
                assert_eq!(whose(open(x, y, vec![SW_SHOWMINNOACTIVE])), (m.id, true), "where it would come back");
                assert_eq!(whose(open(x, y, vec![SW_MAXIMIZE, SW_SHOWMINNOACTIVE])), (m.id, true), "a maximised one as well");
                // A third of it over the edge to a neighbour, or to nowhere.
                for x in [m.x - 200, m.x + m.w - 400] {
                    assert_eq!(whose(open(x, y, vec![])), (m.id, false), "spread over two");
                }
            }
        }
    }
    #[test]
    fn menus_that_programs_draw_themselves() {
        let screen = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let of = |w: i32, h: i32| RECT { left: 100, top: 100, right: 100 + w, bottom: 100 + h };
        let is = |class: &str, style: WINDOW_STYLE, ex: WINDOW_EX_STYLE, owned: bool, r: RECT| menu_like(class, style.0, ex.0, owned, r, screen);
        let (popup, tool) = (WS_POPUP | WS_VISIBLE, WS_EX_TOPMOST | WS_EX_TOOLWINDOW);
        assert!(is("Chrome_WidgetWin_2", popup, tool, true, of(260, 400)));
        assert!(is("Xaml_WindowedPopupClass", popup, WS_EX_TOPMOST, false, of(260, 400)));
        // A small player that stays on top, a real window, a game, an overlay, a helper.
        assert!(!is("Player", popup, tool, false, of(400, 220)));
        assert!(!is("App", popup | WS_THICKFRAME, tool, true, of(400, 220)));
        assert!(!is("Game", popup, WS_EX_TOPMOST, true, screen));
        assert!(!is("Overlay", popup, tool | WS_EX_LAYERED | WS_EX_TRANSPARENT, true, of(260, 400)));
        assert!(!is("Xaml_WindowedPopupClass", popup, WS_EX_TOPMOST, false, of(1, 1)));
    }
    #[test]
    fn a_window_shows_the_icon_it_was_given() {
        unsafe {
            let w = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("icon"), WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            assert!(icon(id(w)).is_none());
            let i = LoadIconW(None, IDI_WARNING).unwrap();
            SendMessageW(w, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(i.0 as isize)));
            assert!(icon(id(w)).is_some_and(|p| p.w > 0 && p.bgra.iter().any(|b| *b != 0)));
            DestroyWindow(w).unwrap();
            assert!(icon(id(w)).is_none(), "gone");
        }
    }
    #[test]
    fn a_program_windows_never_saw_as_a_game_is_not_listed() {
        assert!(!listed_game(""));
        assert!(!listed_game(r"c:\windows\explorer.exe"));
    }
    #[test]
    #[ignore = "needs a computer that has played something"]
    fn games_windows_has_seen_are_listed() {
        let list = r"System\GameConfigStore\Children";
        let all: Vec<_> = reg_keys(HKEY_CURRENT_USER, list).iter().filter_map(|k| reg_text(HKEY_CURRENT_USER, &format!("{list}\\{k}"), "MatchedExeFullPath")).collect();
        assert!(!all.is_empty());
        for p in all {
            assert!(listed_game(&p.to_lowercase()), "{p}");
        }
    }
    #[test]
    fn borderless_maximised_windows_are_not_full_screen() {
        let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1600 };
        let over = RECT { left: -7, top: -7, right: 2567, bottom: 1607 };
        assert!(is_fullscreen_window("Chrome_WidgetWin_1", WS_POPUP, false, screen, screen, || false));
        assert!(is_fullscreen_window("UnityWndClass", WINDOW_STYLE(0), false, screen, screen, || false));
        assert!(is_fullscreen_window("Chrome_WidgetWin_1", WS_MAXIMIZE | WS_SYSMENU, true, screen, screen, || false), "a video in a browser that was maximised");
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE, true, over, screen, || false));
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_POPUP | WS_THICKFRAME | WS_MAXIMIZE, true, screen, screen, || false));
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_THICKFRAME, false, screen, screen, || false));
        assert!(!is_fullscreen_window("IslandWindow", WS_POPUP, false, screen, screen, || false));
        assert!(!is_fullscreen_window("Windows.UI.Core.CoreWindow", WS_POPUP, false, screen, screen, || false));
    }
    #[test]
    fn a_game_that_keeps_its_frame_is_full_screen_when_windows_says_so() {
        let screen = RECT { left: 0, top: 0, right: 2304, bottom: 1440 };
        let part = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        for (style, zoomed) in [(WS_CAPTION | WS_THICKFRAME, false), (WS_CAPTION | WS_MAXIMIZE, true), (WS_POPUP | WS_THICKFRAME | WS_MAXIMIZE, true)] {
            assert!(is_fullscreen_window("UnityWndClass", style, zoomed, screen, screen, || true));
            assert!(!is_fullscreen_window("UnityWndClass", style, zoomed, screen, screen, || false));
            assert!(!is_fullscreen_window("UnityWndClass", style, zoomed, part, screen, || true), "a window next to the game");
        }
        assert!(!is_fullscreen_window("WorkerW", WS_POPUP, false, screen, screen, || true), "the desktop");
    }
    /// Only looks: `cargo test -p smooth-platform --release what_watching_costs -- --ignored --nocapture` while something
    /// is typed or scrolled in the window in front.
    #[test]
    #[ignore = "needs a desktop; measures"]
    fn what_watching_costs() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
        }
        let used = || {
            let mut n = 0;
            unsafe { QueryProcessCycleTime(windows::Win32::System::Threading::GetCurrentProcess(), &mut n) };
            n as f64
        };
        // How many there are in a millisecond.
        let (n, t) = (used(), Instant::now());
        while t.elapsed() < Duration::from_millis(50) {}
        let ms = (used() - n) / 50.0;
        let told = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let count = told.clone();
        FOLLOW.store(true, Relaxed);
        watch(std::sync::Arc::new(move |_| _ = count.fetch_add(1, Relaxed)));
        let n = used();
        std::thread::sleep(Duration::from_secs(20));
        println!("{:.2} ms a second, told {} times", (used() - n) / ms / 20.0, told.load(Relaxed));
    }
    #[test]
    fn a_bubble_is_small() {
        let screen = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        assert!(bubble_size(RECT { left: 2734, top: 960, right: 3026, bottom: 1037 }, screen));
        assert!(!bubble_size(screen, screen), "Task View");
        assert!(!bubble_size(RECT { left: 2200, top: 300, right: 3500, bottom: 700 }, screen), "Alt+Tab");
        assert!(!bubble_size(RECT::default(), screen));
    }
    #[test]
    fn click_through_and_overlay_styles() {
        assert!(click_through(WS_EX_TRANSPARENT | WS_EX_LAYERED));
        assert!(click_through(WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST));
        assert!(!click_through(WS_EX_TRANSPARENT));
        assert!(!click_through(WS_EX_LAYERED));
        assert!(!click_through(WINDOW_EX_STYLE(0)));
        assert!(overlay_style(WS_EX_TRANSPARENT | WS_EX_LAYERED));
        assert!(overlay_style(WS_EX_NOACTIVATE));
        assert!(overlay_style(WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TOPMOST));
        assert!(!overlay_style(WS_EX_TOOLWINDOW | WS_EX_TOPMOST), "some players show a film in one");
        assert!(!overlay_style(WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_APPWINDOW));
        assert!(!overlay_style(WS_EX_TOPMOST));
    }
    #[test]
    fn shell_overlay_identifies_windows_start_and_excludes_desktop_and_apps() {
        // Notifications are no Start, nor is a folder.
        assert!(is_start_host(r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\searchhost.exe"));
        assert!(!is_start_host(r"C:\Windows\SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe") && !is_start_host(r"C:\Windows\explorer.exe"));
        assert!(is_shell_overlay("Windows.UI.Core.CoreWindow", r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"));
        assert!(is_shell_overlay("Windows.UI.Core.CoreWindow", r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe"));
        assert!(is_shell_overlay("Windows.UI.Core.CoreWindow", r"C:\Windows\SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe"));
        assert!(is_shell_overlay("MultitaskingViewFrame", r"C:\Windows\explorer.exe"));
        assert!(is_shell_overlay("XamlExplorerHostIslandWindow", r"C:\Windows\explorer.exe"));
        assert!(!is_shell_overlay("Progman", r"C:\Windows\explorer.exe"));
        assert!(!is_shell_overlay("WorkerW", r"C:\Windows\explorer.exe"));
        assert!(!is_shell_overlay("CabinetWClass", r"C:\Windows\explorer.exe"));
        assert!(!is_shell_overlay("Chrome_WidgetWin_1", r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
        assert!(!is_shell_overlay("GLFW30", r"C:\Program Files\Java\bin\javaw.exe"));
    }
}
