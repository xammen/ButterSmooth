// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Where windows are and how they get somewhere else, to the pixel; what tells one screen, one sign-in and one folder from
//! another; and how a program is opened again. The rules are in `core/resume.rs`, `core/places.rs` and `core/putback.rs`.
//!
//! Nothing here waits for the program a window belongs to: a place is asked of Windows, and a request to move is only posted.
use crate::util::{self, hwnd, id, text};
use smooth_core::places::{area, place, Area, Goal, Place, Screen, Stands};
use smooth_core::putback::Why;
use smooth_core::resume::{Noted, Opens};
use smooth_core::writer::DISK;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn from(r: RECT) -> Area {
    area(r.left, r.top, r.right - r.left, r.bottom - r.top)
}
fn info(m: HMONITOR) -> Option<MONITORINFO> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(m, &mut i) }.as_bool().then_some(i)
}

/// The name a screen keeps. Its number and its handle change with every cable that is pulled.
pub fn lasting(m: &util::Monitor) -> String {
    /// Not the name of the monitor but the path of this one on this socket.
    const PATH: u32 = 1;
    if m.name.starts_with(r"\\?\") {
        // One that is only pretended says so itself.
        return m.name.clone();
    }
    let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    let ok = !m.name.is_empty() && unsafe { EnumDisplayDevicesW(&HSTRING::from(&m.name), 0, &mut d, PATH).as_bool() };
    // Two that say nothing about themselves are told apart by where they are.
    ok.then(|| text(&d.DeviceID)).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{},{}", m.x, m.y))
}
/// The screens, each with the name it keeps.
pub fn screens() -> Vec<Screen> {
    let one = |m: util::Monitor| {
        let all = area(m.x, m.y, m.w, m.h);
        let work = info(HMONITOR(m.id as _)).map_or(all, |i| from(i.rcWork));
        Screen { id: lasting(&m), all, work, scale: m.scale, main: m.primary }
    };
    util::monitors().into_iter().map(one).collect()
}

fn dpi(m: HMONITOR) -> u32 {
    let (mut x, mut y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x
}
/// The invisible edges around a window: left, top, right, bottom.
type Edges = [i32; 4];
/// Measured where that can be done. A window that is maximised or minimised has none at the moment; for it they are worked
/// out, the same when it is read as when it is put back, so that even a wrong guess would lead to the right place.
fn edges(w: HWND, to: u32) -> Edges {
    unsafe {
        if !IsIconic(w).as_bool() && !IsZoomed(w).as_bool() {
            let (mut r, mut q) = (RECT::default(), RECT::default());
            let seen = DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32);
            if GetWindowRect(w, &mut r).is_ok() && seen.is_ok() && q.right > q.left {
                let now = dpi(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST)).max(1);
                let all = [q.left - r.left, q.top - r.top, r.right - q.right, r.bottom - q.bottom];
                return all.map(|e| (e.max(0) as f32 * to as f32 / now as f32).round() as i32);
            }
        }
        if WINDOW_STYLE(GetWindowLongW(w, GWL_STYLE) as u32).contains(WS_THICKFRAME) {
            let e = GetSystemMetricsForDpi(SM_CXFRAME, to) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, to) - 1;
            return [e.max(0), 0, e.max(0), e.max(0)];
        }
    }
    [0; 4]
}
fn grown(a: Area, [l, t, r, b]: Edges) -> Area {
    area(a.x - l, a.y - t, a.w + l + r, a.h + t + b)
}
fn shrunk(a: Area, [l, t, r, b]: Edges) -> Area {
    area(a.x + l, a.y + t, a.w - l - r, a.h - t - b)
}
/// The place Windows keeps for a window that is maximised or minimised is counted from the space for windows of its screen.
fn kept_from(m: HMONITOR) -> (i32, i32) {
    info(m).map_or((0, 0), |i| (i.rcWork.left - i.rcMonitor.left, i.rcWork.top - i.rcMonitor.top))
}

/// Where a window is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub place: Place,
    pub goal: Goal,
    /// Its size cannot be changed.
    pub fixed: bool,
}
pub fn look(h: isize, all: &[Screen]) -> Option<Look> {
    unsafe {
        let w = hwnd(h);
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(w, &mut p).ok()?;
        let stands = match () {
            _ if IsIconic(w).as_bool() => Stands::Minimised,
            _ if IsZoomed(w).as_bool() => Stands::Maximised,
            _ => Stands::Normal,
        };
        let mut r = RECT::default();
        let at = if stands == Stands::Normal {
            if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() {
                GetWindowRect(w, &mut r).ok()?;
            }
            from(r)
        } else {
            let m = MonitorFromRect(&p.rcNormalPosition, MONITOR_DEFAULTTONEAREST);
            let (x, y) = kept_from(m);
            shrunk(from(p.rcNormalPosition).by(x, y), edges(w, dpi(m)))
        };
        let large = stands == Stands::Maximised || p.flags.contains(WPF_RESTORETOMAXIMIZED) && stands == Stands::Minimised;
        let mut place = place(at, stands, IsWindowArranged(w).as_bool() && stands == Stands::Normal, large, all);
        if stands == Stands::Maximised {
            // It may have been maximised on another screen than the one it is on otherwise.
            if let Some(i) = info(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST)) {
                if let Some(n) = all.iter().position(|s| s.all == from(i.rcMonitor)) {
                    place = Place { screen: n, at: at.by(-all[n].all.x, -all[n].all.y), ..place };
                }
            }
        }
        let style = WINDOW_STYLE(GetWindowLongW(w, GWL_STYLE) as u32);
        Some(Look { place, goal: Goal { at, stands, large, screen: place.screen }, fixed: !style.contains(WS_THICKFRAME) && !style.contains(WS_MAXIMIZEBOX) })
    }
}

/// Move it there, and nothing else: it does not come to the front and does not take the keyboard. `false`: Windows does not
/// allow it. On a screen with another scale a window changes its size by itself, so whoever wants it right to the pixel looks
/// again and calls this once more; then its edges are those of that screen.
pub fn put(h: isize, g: &Goal, all: &[Screen]) -> bool {
    unsafe {
        let w = hwnd(h);
        let rect = |a: Area| RECT { left: a.x, top: a.y, right: a.right(), bottom: a.bottom() };
        let mut home = g.at;
        if let Some(s) = all.get(g.screen).filter(|s| home.common(s.all) == 0) {
            // It belongs to that screen, so that is where it has to become large.
            home = area(s.work.x + (s.work.w - home.w).max(0) / 2, s.work.y + (s.work.h - home.h).max(0) / 2, home.w, home.h);
        }
        let m = MonitorFromRect(&rect(home), MONITOR_DEFAULTTONEAREST);
        let (x, y) = kept_from(m);
        let e = edges(w, dpi(m));
        let real = grown(home, e);
        let out_of_place = IsIconic(w).as_bool() || IsZoomed(w).as_bool();
        let kept = |show: SHOW_WINDOW_CMD, flags| {
            let p = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                flags: WPF_ASYNCWINDOWPLACEMENT | flags,
                showCmd: show.0 as u32,
                rcNormalPosition: rect(real.by(-x, -y)),
                ..Default::default()
            };
            SetWindowPlacement(w, &p).is_ok()
        };
        match g.stands {
            Stands::Minimised => kept(SW_SHOWMINNOACTIVE, if g.large { WPF_RESTORETOMAXIMIZED } else { Default::default() }),
            _ => {
                if out_of_place && !kept(SW_SHOWNOACTIVATE, Default::default()) {
                    return false;
                }
                for _ in 0..2 {
                    if SetWindowPos(w, None, real.x, real.y, real.w, real.h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS).is_err() {
                        return false;
                    }
                }
                if g.stands == Stands::Maximised {
                    let before = GetWindow(w, GW_HWNDPREV);
                    let _ = ShowWindowAsync(w, SW_MAXIMIZE);
                    // It comes to the front with that, over a video or what somebody is writing. So it goes back behind the
                    // one it was behind.
                    if let Ok(b) = before {
                        // Not behind one that is on top: if that moves meanwhile, this one is on top as well.
                        let b = if on_top(id(b)) { HWND_TOP } else { b };
                        let _ = SetWindowPos(w, Some(b), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                    }
                }
                true
            }
        }
    }
}
/// Is it always in front of all others?
pub fn on_top(h: isize) -> bool {
    WINDOW_EX_STYLE(unsafe { GetWindowLongW(hwnd(h), GWL_EXSTYLE) } as u32).contains(WS_EX_TOPMOST)
}
/// Lay these windows one behind the other, the first in front. None of them gets the keyboard. Those that are always on top stay
/// out of it: what is put right behind one of them would be on top from then on as well.
pub fn order(windows: &[isize]) {
    let windows: Vec<isize> = windows.iter().copied().filter(|h| !on_top(*h)).collect();
    for p in windows.windows(2) {
        unsafe {
            let _ = SetWindowPos(hwnd(p[1]), Some(hwnd(p[0])), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}
/// These are not to be on top of everything any more. They stay in front of each other as they are, and `front`, the one in
/// use, in front of them. Waits for their programs, so not for the interface: if several were told at once, one could still
/// end up right behind another that has not come down yet, and be on top again.
pub fn come_down(windows: &[isize], front: Option<isize>) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    let to = |h: HWND, to| unsafe {
        if !IsHungAppWindow(h).as_bool() {
            let _ = SetWindowPos(h, Some(to), 0, 0, 0, 0, flags);
        }
    };
    // Each lands in front of all that are not on top, so the last one begins.
    for h in crate::wins::all().into_iter().rev().filter(|h| windows.contains(&id(*h))) {
        to(h, HWND_NOTOPMOST);
    }
    if let Some(f) = front.filter(|f| !on_top(*f)) {
        to(hwnd(f), HWND_TOP);
    }
}
/// Out of sight without taking the keyboard from anybody.
pub fn tuck_away(h: isize) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(h), SW_SHOWMINNOACTIVE);
    }
}
/// It is there, but on another virtual desktop. One that was put into the tray is hidden instead.
pub fn elsewhere(h: isize) -> bool {
    let mut v = 0u32;
    unsafe {
        let w = hwnd(h);
        let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut v as *mut _ as _, 4);
        IsWindow(Some(w)).as_bool() && IsWindowVisible(w).as_bool() && v != 0
    }
}
/// Whether somebody may be dragging the window in front.
pub fn held() -> bool {
    unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 }
}

/// What the windows of Explorer show. It has to answer, so not for the thread of the interface.
pub fn folders() -> HashMap<isize, String> {
    fn one(all: &IShellWindows, n: i32) -> Result<(isize, String)> {
        unsafe {
            let p: IServiceProvider = all.Item(&n.into())?.cast()?;
            let b: IShellBrowser = p.QueryService(&SID_STopLevelBrowser)?;
            let w = GetAncestor(b.GetWindow()?, GA_ROOT);
            let v: IFolderView = b.QueryActiveShellView()?.cast()?;
            let f: IPersistFolder2 = v.GetFolder()?;
            let list = f.GetCurFolder()?;
            let item: Result<IShellItem> = SHCreateItemFromIDList(list);
            CoTaskMemFree(Some(list as _));
            Ok((id(w), util::take(item?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)?)))
        }
    }
    let mut out: HashMap<isize, Vec<String>> = HashMap::new();
    unsafe {
        let Ok(all) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) else { return HashMap::new() };
        for n in 0..all.Count().unwrap_or(0) {
            if let Ok((w, f)) = one(&all, n) {
                out.entry(w).or_default().push(f);
            }
        }
    }
    // Of several tabs it is the one the window is named after.
    let pick = |(w, v): (isize, Vec<String>)| {
        let title = crate::wins::title(w);
        let named = |f: &&String| Path::new(f).file_name().is_some_and(|n| title.starts_with(&*n.to_string_lossy()));
        let f = v.iter().find(named).or(v.first())?.clone();
        Some((w, f))
    };
    out.into_iter().filter_map(pick).collect()
}

/// This sign-in, and no other: it is the same until somebody signs out, whatever is locked or put to sleep meanwhile. Empty if
/// Windows does not say.
pub fn session() -> String {
    use windows::Win32::Security::Authentication::Identity::*;
    use windows::Win32::Security::*;
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
            return String::new();
        }
        let (mut s, mut n) = (TOKEN_STATISTICS::default(), 0);
        let ok = GetTokenInformation(t, TokenStatistics, Some(&mut s as *mut _ as _), size_of::<TOKEN_STATISTICS>() as u32, &mut n).is_ok();
        let _ = CloseHandle(t);
        let mut d = std::ptr::null_mut();
        if !ok || LsaGetLogonSessionData(&s.AuthenticationId, &mut d).is_err() || d.is_null() {
            return String::new();
        }
        let at = (*d).LogonTime;
        let _ = LsaFreeReturnBuffer(d as _);
        format!("{at:x}")
    }
}

/// Keeps an eye on programs, to know afterwards how they ended.
#[derive(Default)]
pub struct Ends(HashMap<u32, HANDLE>);
impl Ends {
    pub fn follow(&mut self, pids: impl Iterator<Item = u32>) {
        for p in pids {
            self.0.entry(p).or_insert_with(|| unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p) }.unwrap_or_default());
        }
    }
    /// `true`: it did not end by itself, nor did anybody end it.
    pub fn crashed(&self, pid: u32) -> bool {
        let mut code = 0;
        let known = self.0.get(&pid).is_some_and(|h| !h.is_invalid() && unsafe { GetExitCodeProcess(*h, &mut code) }.is_ok());
        known && smooth_core::resume::crashed(code)
    }
    /// Those whose windows are gone need not be followed any longer.
    pub fn keep(&mut self, pids: &[u32]) {
        self.0.retain(|p, h| {
            let on = pids.contains(p);
            if !on && !h.is_invalid() {
                let _ = unsafe { CloseHandle(*h) };
            }
            on
        });
    }
}
impl Drop for Ends {
    fn drop(&mut self) {
        self.keep(&[]);
    }
}

fn run(program: &str, args: &str, dir: &str) -> std::result::Result<(), Why> {
    crate::util::step_up();
    let program = crate::util::of_windows(program).map_or_else(|| HSTRING::from(program), |p| HSTRING::from(p.as_path()));
    // Those that listen to this open their window without taking the keyboard.
    let r = unsafe { ShellExecuteW(None, w!("open"), &program, &HSTRING::from(args), &HSTRING::from(dir), SW_SHOWNOACTIVATE) };
    match r.0 as usize {
        33.. => Ok(()),
        // Not found, neither the file nor the way there.
        2 | 3 => Err(Why::Gone),
        _ => Err(Why::Refused),
    }
}
/// A folder as an argument. `C:` alone would be wherever somebody was last on that disk, and one backslash before the sign at the end would
/// take it for a part of the name.
fn quoted(folder: &str) -> String {
    let f = folder.trim_end_matches('\\');
    format!("\"{f}{}\"", if f.ends_with(':') { r"\\" } else { "" })
}
/// Open this again. It may take a moment, so not for the thread of the interface.
pub fn start(n: &Noted) -> std::result::Result<(), Why> {
    let parent = |p: &str| Path::new(p).parent().filter(|d| d.is_dir()).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    // Programs from the store do not begin by their path.
    let plain = Path::new(&n.exe).is_file() && !n.exe.to_lowercase().contains("\\windowsapps\\");
    match &n.opens {
        Opens::Folder(f) if f.starts_with("::") => run("explorer.exe", &format!("/e,{f}"), ""),
        Opens::Folder(f) if Path::new(f).is_dir() => run("explorer.exe", &format!("\"{}\"", f.trim_end_matches('\\')), ""),
        Opens::Folder(_) => Err(Why::Gone),
        // What it showed is gone, but the program is not.
        Opens::File(f) if Path::new(f).is_file() && plain => run(&n.exe, &format!("\"{f}\""), &parent(f)),
        Opens::File(f) if Path::new(f).is_file() => run(f, "", &parent(f)),
        Opens::Terminal(f) if Path::new(f).is_dir() && n.exe.to_lowercase().ends_with("windowsterminal.exe") => run("wt.exe", &format!("-d {}", quoted(f)), f),
        Opens::Terminal(f) if Path::new(f).is_dir() && plain => run(&n.exe, "", f),
        _ if n.app.contains(":\\") => {
            if Path::new(&n.app).exists() {
                run(&n.app, "", &parent(&n.app))
            } else {
                Err(Why::Gone)
            }
        }
        _ if !crate::apps::there(&n.app) => Err(Why::Gone),
        _ => run(&format!("shell:AppsFolder\\{}", n.app), "", ""),
    }
}

/// Read what only this user on this computer can read. `None`: there is nothing, or it is of somebody else. The next save
/// would replace what cannot be read, so that is kept as `.bad`.
pub fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let mut bytes = std::fs::read(path);
    for wait in [50, 150, 400] {
        if !bytes.as_ref().is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
            break;
        }
        // Something else is reading it.
        std::thread::sleep(std::time::Duration::from_millis(wait));
        bytes = std::fs::read(path);
    }
    if bytes.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return None;
    }
    let value = bytes.ok().and_then(|b| serde_json::from_slice(&crate::secret::open(&b)?).ok());
    if value.is_none() {
        smooth_core::store::put_aside(path, false);
    }
    value
}
/// Write it so, when the disk has time. It is never written in the open.
pub fn save_soon<T: serde::Serialize + Send + 'static>(path: PathBuf, value: T) {
    let whole = move |path: &Path| {
        let sealed = crate::secret::seal(&serde_json::to_vec(&value)?).ok_or(std::io::ErrorKind::PermissionDenied)?;
        smooth_core::store::write_atomic(path, &sealed)
    };
    DISK.put(path.clone(), move || whole(&path));
}

#[cfg(test)]
mod tests {
    use super::*;
    const LONG: std::time::Duration = std::time::Duration::from_secs(20);

    #[test]
    fn a_folder_as_an_argument() {
        assert_eq!([r"C:\", r"C:\My things\", r"D:\a"].map(quoted), [r#""C:\\""#, r#""C:\My things""#, r#""D:\a""#]);
    }
    #[test]
    fn a_sign_in_has_a_name_that_stays() {
        let s = session();
        assert!(!s.is_empty() && s == session());
    }
    #[test]
    fn every_screen_has_a_name_of_its_own() {
        let all = screens();
        let mut ids: Vec<_> = all.iter().map(|s| s.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
        assert!(all.iter().all(|s| s.work.w > 0 && s.work.h > 0 && s.all.common(s.work) == s.work.w as i64 * s.work.h as i64));
    }
    #[test]
    fn nothing_is_written_in_the_open() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-places-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("resume.bin");
        save_soon(file.clone(), vec!["Salaires 2026".to_string()]);
        assert!(DISK.settle(&file, LONG));
        let raw = std::fs::read(&file).unwrap();
        assert!(!raw.windows(8).any(|w| w == b"Salaires"));
        assert_eq!(load::<Vec<String>>(&file).unwrap(), ["Salaires 2026"]);
        std::fs::write(&file, b"[\"plain\"]").unwrap();
        assert!(load::<Vec<String>>(&file).is_none(), "somebody else wrote that");
        assert_eq!(std::fs::read(file.with_extension("bad")).unwrap(), b"[\"plain\"]", "and it is still there");
        assert!(load::<Vec<String>>(&file).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn many_at_once_leave_the_newest_and_a_whole_file() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-places-many-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        for round in 0..6 {
            let file = dir.join(format!("{round}.bin"));
            let state = |n: usize| vec![format!("state {n}"); 2000 - 90 * n];
            (0..20).for_each(|n| save_soon(file.clone(), state(n)));
            // As when the program ends while the others are still on their way.
            save_soon(file.clone(), state(20));
            assert!(DISK.settle(&file, LONG));
            for _ in 0..5 {
                assert_eq!(load::<Vec<String>>(&file).map(|v| v[0].clone()).as_deref(), Some("state 20"));
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn what_is_not_there_is_not_started() {
        let n = |app: &str, opens| Noted { app: app.into(), opens, ..Default::default() };
        assert_eq!(start(&n(r"C:\nowhere\at all.exe", Opens::App)), Err(Why::Gone));
        assert_eq!(start(&n("No.Such.App.Anywhere", Opens::App)), Err(Why::Gone));
        assert_eq!(start(&n("Explorer", Opens::Folder(r"C:\nowhere\at all".into()))), Err(Why::Gone));
    }
    /// Windows of our own on a desktop nobody sees, the first in front, while `f` runs. As in real life they are not of the
    /// thread that moves them.
    fn with_windows(desk: PCWSTR, styles: &[WINDOW_EX_STYLE], f: impl FnOnce(&[isize], &dyn Fn()) + Send) {
        // One for each run: several at once would lie between each other's windows.
        let desk = HSTRING::from(format!("{} {}", unsafe { desk.display() }, std::process::id()));
        let desk = &desk;
        std::thread::scope(|s| {
            s.spawn(move || unsafe {
                let d = CreateDesktopW(PCWSTR(desk.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
                assert!(!d.is_invalid());
                SetThreadDesktop(d).unwrap();
                let make = |ex: &WINDOW_EX_STYLE| CreateWindowExW(*ex, w!("STATIC"), w!("places"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 600, 400, None, None, None, None).unwrap();
                let mut all: Vec<HWND> = styles.iter().rev().map(make).collect();
                all.reverse();
                let ids: Vec<isize> = all.iter().map(|h| id(*h)).collect();
                let d = d.0 as usize;
                let other = s.spawn(move || {
                    SetThreadDesktop(HANDLE(d as _)).unwrap();
                    f(&ids, &|| std::thread::sleep(std::time::Duration::from_millis(150)));
                });
                let mut m = MSG::default();
                while !other.is_finished() {
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                all.into_iter().for_each(|h| DestroyWindow(h).unwrap());
            });
        });
    }
    /// A busy computer takes longer than one would think.
    fn until(there: &dyn Fn() -> bool) {
        let t = std::time::Instant::now();
        while !there() {
            assert!(t.elapsed().as_secs() < 5, "it never came to that");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    /// Those of `all`, front to back.
    fn front_to_back(all: &[isize]) -> Vec<isize> {
        let (mut out, mut h) = (vec![], unsafe { GetTopWindow(None) });
        while let Ok(w) = h {
            out.extend(Some(id(w)).filter(|w| all.contains(w)));
            h = unsafe { GetWindow(w, GW_HWNDNEXT) };
        }
        out
    }
    #[test]
    fn nothing_is_on_top_for_ever_because_of_one_that_is() {
        let (top, none) = (WS_EX_TOPMOST | WS_EX_NOACTIVATE, WS_EX_NOACTIVATE);
        with_windows(w!("ButterSmoothPlacesOrder"), &[top, top, none, none, none], |w, settle| {
            // The first is one of those that are put back, the second is somebody else's.
            order(&[w[0], w[4], w[3], w[2]]);
            settle();
            assert_eq!(w.iter().map(|h| on_top(*h)).collect::<Vec<_>>(), [true, true, false, false, false]);
            assert_eq!(front_to_back(w), [w[0], w[1], w[4], w[3], w[2]]);
        });
    }
    #[test]
    fn who_ended_up_on_top_comes_down_behind_the_one_in_use() {
        let (top, none) = (WS_EX_TOPMOST | WS_EX_NOACTIVATE, WS_EX_NOACTIVATE);
        with_windows(w!("ButterSmoothPlacesDown"), &[top, top, none, none, none], |w, settle| {
            let to = |h: isize, to: HWND| unsafe { SetWindowPos(hwnd(h), Some(to), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).unwrap() };
            let tops = || w.iter().map(|h| on_top(*h)).collect::<Vec<_>>();
            // What went wrong with Win+D: behind the last one of them there is no harm. But that was the bar, and it came to the
            // front just before.
            to(w[1], HWND_TOPMOST);
            to(w[2], hwnd(w[1]));
            to(w[3], hwnd(w[2]));
            settle();
            assert_eq!(tops(), [true, true, true, true, false]);
            come_down(&[w[2], w[3]], Some(w[4]));
            settle();
            assert_eq!(tops(), [true, true, false, false, false]);
            assert_eq!(front_to_back(w), [w[1], w[0], w[4], w[2], w[3]]);
        });
    }
    #[test]
    fn one_that_becomes_large_stays_behind() {
        with_windows(w!("ButterSmoothPlacesLarge"), &[Default::default(); 3], |w, settle| {
            let all = screens();
            unsafe { _ = SetForegroundWindow(hwnd(w[0])) };
            until(&|| front_to_back(w) == w);
            let g = Goal { stands: Stands::Maximised, ..look(w[2], &all).unwrap().goal };
            assert!(put(w[2], &g, &all));
            until(&|| look(w[2], &all).unwrap().goal.stands == Stands::Maximised);
            settle();

            assert_eq!(look(w[2], &all).unwrap().goal.stands, Stands::Maximised);
            until(&|| front_to_back(w) == w);
        });
    }
    #[test]
    fn one_that_becomes_large_right_behind_one_on_top_is_not_on_top() {
        let (top, none) = (WS_EX_TOPMOST | WS_EX_NOACTIVATE, WS_EX_NOACTIVATE);
        with_windows(w!("ButterSmoothPlacesLargeTop"), &[top, none, none], |w, settle| {
            let all = screens();
            let g = Goal { stands: Stands::Maximised, ..look(w[1], &all).unwrap().goal };
            assert!(put(w[1], &g, &all));
            settle();
            assert_eq!(w.iter().map(|h| on_top(*h)).collect::<Vec<_>>(), [true, false, false]);
            assert_eq!(front_to_back(w), w);
        });
    }
    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);
    /// A window of our own on every real screen, but on a desktop nobody sees.
    #[test]
    #[ignore = "needs the screens of this computer"]
    fn a_window_goes_back_to_the_pixel_on_every_screen() {
        unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothPlaces"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid());
            SetThreadDesktop(desk).unwrap();
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let all = screens();
            let style = WS_OVERLAPPEDWINDOW;
            let w = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), w!("places"), style, 40, 40, 600, 400, None, None, None, None).unwrap();
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            let settle = || {
                let t = std::time::Instant::now();
                let mut m = MSG::default();
                while t.elapsed().as_millis() < 120 {
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            };
            let mut wrong = vec![];
            for round in 0..2 {
                for (n, s) in all.iter().enumerate() {
                    for (k, at) in [area(33, 57, 701, 503), area(0, 0, s.work.w / 2, s.work.h)].into_iter().enumerate() {
                        let g = Goal { at: at.by(s.work.x, s.work.y), screen: n, ..Default::default() };
                        let mut tries = 0;
                        while look(id(w), &all).unwrap().goal.at != g.at && tries < 3 {
                            assert!(put(id(w), &g, &all));
                            settle();
                            tries += 1;
                        }
                        let is = look(id(w), &all).unwrap();
                        println!("round {round} screen {n} ({}) place {k}: {tries} tries", s.scale);
                        if is.goal.at != g.at || is.place.screen != n {
                            wrong.push(format!("{:?} instead of {:?}", is.goal, g));
                        }
                    }
                }
            }
            DestroyWindow(w).unwrap();
            assert!(wrong.is_empty(), "{wrong:#?}");
        }
    }
}
