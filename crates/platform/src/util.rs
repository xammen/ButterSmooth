//! Small helpers shared by the other modules.
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
pub fn id(h: HWND) -> isize {
    h.0 as isize
}
/// Text of a fixed-size, zero-terminated buffer.
pub fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())])
}
/// Take over a string allocated by COM.
pub fn take(p: PWSTR) -> String {
    unsafe {
        if p.is_null() {
            return String::new();
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// Somebody only wants to see what this program is like, beside the one they use: `SMOOTH_GUEST=1`, with a data folder of its own in
/// `SMOOTH_HOME`. A guest writes nothing into the registry, keeps secrets only as long as it runs, neither sees nor deletes those that are
/// there, and stays away from what other programs know about their accounts. Asked at the few places all of that goes through.
pub fn guest() -> bool {
    static GUEST: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *GUEST.get_or_init(|| std::env::var_os("SMOOTH_GUEST").is_some_and(|v| v == "1"))
}
/// The tests of all crates, the way Cargo names them, have a folder that is nobody's. By the real one they would find the settings
/// of the copy somebody works with, and as its strips, its guard and its lock are named after that, those as well.
/// `cfg!(test)` does not do: it says no here while another crate is tested.
fn of_a_test() -> Option<PathBuf> {
    static OWN: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let find = || {
        let exe = std::env::current_exe().ok()?;
        is_a_test(&exe).then(|| std::env::temp_dir().join(format!("buttersmooth-test-{}", std::process::id())))
    };
    OWN.get_or_init(find).clone()
}
/// Cargo puts sixteen digits behind the name of every test. The folder says nothing: it was `deps` once, and is `out` now.
fn is_a_test(exe: &std::path::Path) -> bool {
    let name = exe.file_stem().unwrap_or_default().to_string_lossy();
    name.rsplit_once('-').is_some_and(|(_, n)| n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit()))
}
/// Whether this is a test, of whichever crate.
pub fn tests() -> bool {
    of_a_test().is_some() || TRIED.load(std::sync::atomic::Ordering::Relaxed)
}
static TRIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Said by a test itself: its program may have got another name than Cargo gives it.
pub fn this_is_a_test() {
    TRIED.store(true, std::sync::atomic::Ordering::Relaxed);
}
/// Whether this only tries something out, beside somebody who is at work: a test, a check (`SMOOTH_TEST`), a guest, or a program on a
/// stage. What it copies and saves is nobody's then.
pub fn tries_out() -> bool {
    static CHECK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    tests() || guest() || crate::stage::on() || *CHECK.get_or_init(|| std::env::var_os("SMOOTH_TEST").is_some())
}
/// Whether somebody has said where the data are, or this is a test: then the folder has no name of ours.
pub fn chosen() -> bool {
    std::env::var_os("SMOOTH_HOME").is_some() || of_a_test().is_some()
}
/// Whether this only is a test, of whatever crate, or a copy that was started for one with `SMOOTH_TEST`.
pub fn testing() -> bool {
    of_a_test().is_some() || std::env::var_os("SMOOTH_TEST").is_some()
}
/// `%LOCALAPPDATA%\ButterSmooth`, or `SMOOTH_HOME` for tests and portable use. A package has a folder of its own.
pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("SMOOTH_HOME") {
        return p.into();
    }
    if let Some(p) = of_a_test() {
        return p;
    }
    match crate::package::family() {
        Some(f) => crate::package::home(&local(), f),
        None => local().join(smooth_core::NAME),
    }
}
pub(crate) fn local() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
const EPOCH: i64 = 11_644_473_600;
/// Seconds of local time for a moment in UTC, daylight saving included.
pub fn to_local(utc: i64) -> i64 {
    unsafe {
        // A server may say any number for when something ends.
        let Some(t) = utc.checked_add(EPOCH).and_then(|t| t.checked_mul(10_000_000)) else { return utc };
        let t = t as u64;
        let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let (mut s, mut l, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
        if FileTimeToSystemTime(&ft, &mut s).is_err() || SystemTimeToTzSpecificLocalTime(None, &s, &mut l).is_err() || SystemTimeToFileTime(&l, &mut out).is_err() {
            return utc;
        }
        ((out.dwHighDateTime as u64) << 32 | out.dwLowDateTime as u64) as i64 / 10_000_000 - EPOCH
    }
}
/// The other way around. An hour that is there twice in autumn is one of the two.
pub fn from_local(local: i64) -> i64 {
    let ahead = |utc: i64| to_local(utc) - utc;
    local - ahead(local - ahead(local))
}
/// The time zone by the name it has in the registry, whatever language Windows speaks.
pub fn time_zone() -> String {
    reg_text(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\TimeZoneInformation", "TimeZoneKeyName").unwrap_or_default()
}
/// The clock on the wall, with the thousandths of the second that is running.
pub fn local_exact() -> (i64, u32) {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (to_local(d.as_secs() as i64), d.subsec_millis())
}
pub fn local_now() -> i64 {
    to_local(now())
}

pub fn reg_u32(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.is_ok().then_some(v)
}
pub fn reg_bytes(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    unsafe {
        let mut n = 0u32;
        RegGetValueW(root, &path, &name, RRF_RT_ANY, None, None, Some(&mut n)).ok().ok()?;
        let mut v = vec![0u8; n as usize];
        RegGetValueW(root, &path, &name, RRF_RT_ANY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        v.truncate(n as usize);
        Some(v)
    }
}
/// The names of the keys under a key.
pub fn reg_keys(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_ok() {
            // No key has a longer name.
            let (mut b, mut n) = ([0u16; 256], 256);
            while RegEnumKeyExW(k, out.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_ok() {
                out.push(String::from_utf16_lossy(&b[..n as usize]));
                n = 256;
            }
            let _ = RegCloseKey(k);
        }
    }
    out
}
pub fn reg_text(root: HKEY, path: &str, name: &str) -> Option<String> {
    let b = reg_bytes(root, path, name)?;
    Some(text(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()))
}
/// Which Windows this is: `Core` is Home, `Professional` is Pro.
pub fn edition() -> String {
    reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "EditionID").unwrap_or_default()
}
/// Live host backdrop blur requires Windows 11 (build 22000+).
pub fn win11() -> bool {
    reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|s| s.parse::<u32>().ok()).is_some_and(|b| b >= 22000)
}
pub fn reg_set_text(root: HKEY, path: &str, name: &str, value: &str) -> Result<()> {
    if guest() {
        return Ok(());
    }
    let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2).ok() }
}
pub fn reg_set_u32(root: HKEY, path: &str, name: &str, value: u32) -> Result<()> {
    if guest() {
        return Ok(());
    }
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_DWORD.0, Some(&value as *const _ as _), 4).ok() }
}
pub fn reg_delete(root: HKEY, path: &str, name: &str) {
    if guest() {
        return;
    }
    unsafe {
        let _ = RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name));
    }
}

/// Removes a key and everything in it.
pub fn reg_delete_tree(root: HKEY, path: &str) {
    if guest() {
        return;
    }
    unsafe {
        let _ = RegDeleteTreeW(root, &HSTRING::from(path));
    }
}
/// The old eight-letter form of a path, which has no spaces; the path itself where there is none.
pub fn short_path(p: &std::path::Path) -> String {
    let mut b = [0u16; 1024];
    let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(&HSTRING::from(p.as_os_str()), Some(&mut b)) } as usize;
    let long = p.to_string_lossy();
    if n == 0 || n >= b.len() || !long.contains(' ') {
        long.into_owned()
    } else {
        text(&b[..n])
    }
}

/// Whether decimals are written with a comma, as the region settings of Windows have it.
pub fn decimal_comma() -> bool {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sDecimal").is_some_and(|d| d == ",")
}

/// Whether the day comes before the month where dates begin with neither the year.
pub fn day_first() -> bool {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "iDate").is_none_or(|d| d != "0")
}

/// And whether thousands are parted by a point.
pub fn thousands_dot() -> bool {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sThousand").is_some_and(|d| d == ".")
}

/// Choices the user made in Windows that the shell follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemLook {
    pub dark: bool,
    pub transparency: bool,
    pub animations: bool,
    pub h24: bool,
    /// The language Windows is in, one of `i18n::locales`.
    pub language: &'static str,
    /// The accent colour of Windows as `0xrrggbb`. Programs with moving wallpapers can keep it in step with the picture.
    pub accent: Option<u32>,
    /// How large Windows is to write, from 1 to 2.25: "Text size" in its settings.
    pub text: f32,
}
/// Say when "Text size" is another one. Windows tells nobody by a message, so this sends `h` the one that all other settings come with.
pub fn watch_text_size(h: isize) {
    use windows::UI::ViewManagement::UISettings;
    let Ok(all) = UISettings::new() else { return };
    let told = all.TextScaleFactorChanged(&windows::Foundation::TypedEventHandler::new(move |_, _| {
        unsafe {
            let _ = PostMessageW(Some(hwnd(h)), WM_SETTINGCHANGE, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }));
    // Keep it: the event dies with the object.
    if told.is_ok() {
        std::mem::forget(all);
    }
}
/// The language Windows shows itself in, such as `pl-PL`. The region is set on its own there and says nothing about it.
fn ui_language() -> String {
    language_name(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
}
fn language_name(id: u16) -> String {
    let mut name = [0u16; 85];
    unsafe { windows::Win32::Globalization::LCIDToLocaleName(id as u32, Some(&mut name), 0) };
    text(&name)
}
/// The languages of the keyboards the user can switch between.
pub fn typed_languages() -> Vec<String> {
    let mut all = [windows::Win32::UI::Input::KeyboardAndMouse::HKL::default(); 32];
    let n = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList(Some(&mut all)) };
    all.iter().take(n.max(0) as usize).map(|k| language_name(k.0 as usize as u16)).collect()
}
pub fn system_look() -> SystemLook {
    const P: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    unsafe {
        let mut anim = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut anim as *mut _ as _), Default::default());
        let h24 = reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sShortTime").is_none_or(|f| f.contains('H'));
        SystemLook {
            dark: reg_u32(HKEY_CURRENT_USER, P, "SystemUsesLightTheme") != Some(1),
            // Over a remote connection every picture that changes behind the glass would have to be sent.
            transparency: reg_u32(HKEY_CURRENT_USER, P, "EnableTransparency") != Some(0) && GetSystemMetrics(SM_REMOTESESSION) == 0,
            animations: anim.as_bool(),
            h24,
            language: smooth_core::i18n::detect(&ui_language()),
            // Kept as 0xaabbggrr.
            accent: reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\DWM", "AccentColor").map(|c| c.swap_bytes() >> 8),
            text: reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Accessibility", "TextScaleFactor").map_or(1.0, |p| (p as f32 / 100.0).clamp(1.0, 2.25)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: isize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub primary: bool,
}
pub fn monitors() -> Vec<Monitor> {
    if let Some(all) = crate::stage::monitors() {
        return all;
    }
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(l.0 as *mut Vec<Monitor>);
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool() {
                let (mut dx, mut dy) = (96, 96);
                let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                let r = i.monitorInfo.rcMonitor;
                out.push(Monitor {
                    id: m.0 as isize,
                    name: text(&i.szDevice),
                    x: r.left,
                    y: r.top,
                    w: r.right - r.left,
                    h: r.bottom - r.top,
                    scale: dx as f32 / 96.0,
                    primary: i.monitorInfo.dwFlags & 1 != 0,
                });
            }
            true.into()
        }
    }
    if let Some(all) = crate::stage::monitors() {
        return all;
    }
    let mut v: Vec<Monitor> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (!m.primary, m.x, m.y));
    v
}
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
/// Whether a key was pressed since this was last asked, whoever has the keyboard.
pub fn pressed(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) != 0 }
}
pub fn monitor_at(x: i32, y: i32) -> isize {
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Open anything the shell can open: a path, a link, `ms-settings:` pages.
pub fn open(target: &str) -> bool {
    run(target, "", false)
}
/// Where a program of Windows itself lies. Asked for by its name alone, one that somebody has put next to ours could be started instead.
pub fn of_windows(name: &str) -> Option<PathBuf> {
    if name.contains(['\\', '/', ':']) || !name.to_lowercase().ends_with(".exe") {
        return None;
    }
    let mut b = [0u16; 260];
    let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut b)) } as usize;
    let windows = PathBuf::from(String::from_utf16_lossy(b.get(..n).filter(|b| !b.is_empty())?));
    ["System32", "", r"System32\WindowsPowerShell\v1.0"].iter().map(|d| windows.join(d).join(name)).find(|p| p.is_file())
}
pub fn run(target: &str, args: &str, admin: bool) -> bool {
    step_up();
    let dir = std::path::Path::new(target).parent().filter(|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    unsafe {
        let file = of_windows(target).map_or_else(|| HSTRING::from(target), |p| HSTRING::from(p.as_path()));
        // Asked for by a window that has the keyboard, the question whether a program may have all rights comes to the front.
        // Asked for by nobody it may wait, minimised, on the taskbar that cannot be seen.
        let front = GetForegroundWindow();
        let owner = Some(front).filter(|w| admin && crate::wins::pid(*w) == std::process::id());
        let r = ShellExecuteW(owner, if admin { w!("runas") } else { w!("open") }, &file, &HSTRING::from(args), &HSTRING::from(dir), SW_SHOWNORMAL);
        r.0 as isize > 32
    }
}
/// Open a file with the program that changes such files.
pub fn edit(path: &str) -> bool {
    step_up();
    unsafe { ShellExecuteW(None, w!("edit"), &HSTRING::from(path), None, None, SW_SHOWNORMAL).0 as isize > 32 }
}
/// Show a file selected in its folder.
pub fn reveal(path: &str) {
    run("explorer.exe", &format!("/select,\"{path}\""), false);
}

/// Bring a window to the front and give it the keyboard.
pub fn foreground(w: HWND) {
    unsafe {
        // Windows grants the right to do so to whoever sent the last input. While some games run it takes no input from
        // programs; then only the way Alt+Tab goes is open.
        let nothing = [INPUT { r#type: INPUT_MOUSE, ..Default::default() }];
        if SendInput(&nothing, size_of::<INPUT>() as i32) == 1 {
            let _ = SetForegroundWindow(w);
        } else if !SetForegroundWindow(w).as_bool() {
            SwitchToThisWindow(w, true);
        }
    }
}

#[derive(Default)]
struct Held {
    /// The bar is not there yet.
    on: bool,
    /// How many threads wait, and since when they may begin.
    waiting: u32,
    open: Option<std::time::Instant>,
}
static HELD: Mutex<Held> = Mutex::new(Held { on: false, waiting: 0, open: None });
static LET_GO: Condvar = Condvar::new();
/// One after the other, not twenty at once: together they needed some ten processors for a tenth of a second, and all of them
/// ask Windows for something at the same moment.
const APART: std::time::Duration = std::time::Duration::from_millis(25);
/// While the bar is not there yet, nobody else is to need the disk or the processor: what `thread` is given meanwhile begins
/// once this is `false` again, one after the other, in the order in which it was given.
pub fn hold_threads(on: bool) {
    let mut h = HELD.lock().unwrap();
    *h = Held { on, waiting: if on { 0 } else { h.waiting }, open: (!on).then(std::time::Instant::now) };
    LET_GO.notify_all();
}
pub fn thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let place = {
        let mut h = HELD.lock().unwrap();
        h.waiting += h.on as u32;
        h.on.then(|| h.waiting - 1)
    };
    urgent_thread(name, move || {
        if let Some(n) = place {
            let since = LET_GO.wait_while(HELD.lock().unwrap(), |h| h.on).unwrap().open;
            if let Some(t) = since {
                std::thread::sleep((t + APART * n).saturating_duration_since(std::time::Instant::now()));
            }
        }
        f();
    });
}

/// The thread of the interface while all others stand back, or 0.
static CALM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// All that comes after the first picture gives way to what other programs do, and the pointer to nobody. For the whole process:
/// Windows works for us on threads of its own, and those were most of it. The calling thread, which is that of the interface,
/// is then as any other program and goes before the rest of ours.
pub fn stand_back() {
    unsafe {
        CALM.store(GetCurrentThreadId(), std::sync::atomic::Ordering::SeqCst);
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}
/// That is over. From any thread, and before any program is started: it would inherit it, and keep it for good.
pub fn step_up() {
    let main = CALM.swap(0, std::sync::atomic::Ordering::SeqCst);
    if main == 0 {
        return;
    }
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
        if let Ok(t) = OpenThread(THREAD_SET_LIMITED_INFORMATION, false, main) {
            let _ = SetThreadPriority(t, THREAD_PRIORITY_ABOVE_NORMAL);
            let _ = CloseHandle(t);
        }
    }
}
/// All there is left to do is to go, so everybody else goes first, for good. Called by the thread of the interface.
pub fn last_in_line() {
    unsafe {
        CALM.store(0, std::sync::atomic::Ordering::SeqCst);
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
    }
}
/// One that somebody waits for with their hand on the mouse. It goes before what other programs do, and that from its first step: on a
/// busy PC it may wait longer for its turn than it then works. Only for a moment of work, as it holds them up.
pub fn eager_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Some(t) = spawn(name, f) {
        let _ = unsafe { SetThreadPriority(HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&t)), THREAD_PRIORITY_HIGHEST) };
    }
}
/// One the bar itself waits for.
pub fn urgent_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    spawn(name, f);
}
fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> Option<std::thread::JoinHandle<()>> {
    let r = std::thread::Builder::new().name(name.into()).stack_size(512 * 1024).spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        f();
    });
    r.inspect_err(|e| eprintln!("cannot start a thread: {e}")).ok()
}

/// How much of a screen is kept free above and below.
pub fn margins(monitor: isize) -> Option<(i32, i32)> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let ok = unsafe { GetMonitorInfoW(HMONITOR(monitor as _), &mut i) }.as_bool();
    ok.then_some((i.rcWork.top - i.rcMonitor.top, i.rcMonitor.bottom - i.rcWork.bottom))
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let name = |how| {
            let (mut b, mut n) = ([0u16; 1024], 1024u32);
            QueryFullProcessImageNameW(p, how, PWSTR(b.as_mut_ptr()), &mut n).ok()?;
            Some(String::from_utf16_lossy(&b[..n as usize]))
        };
        let now = name(PROCESS_NAME_WIN32);
        // Another file has its name by now, see `swap.rs`. This is the one it was started by.
        let gone = now.as_ref().is_some_and(|n| n.contains(r"\$Extend\$Deleted\"));
        let path = if gone { now.zip(name(PROCESS_NAME_NATIVE)).map(|(now, first)| on_disk(&now, &first)) } else { now };
        let _ = CloseHandle(p);
        path
    }
}
/// `\Device\HarddiskVolume3\Folder\Program.exe` as everybody else calls it. `now` is on the same disk.
fn on_disk(now: &str, first: &str) -> String {
    match (now.get(..2), first.splitn(4, '\\').nth(3)) {
        (Some(disk), Some(rest)) => format!("{disk}\\{rest}"),
        _ => now.into(),
    }
}
/// How many bytes this user may still write there.
pub fn free(dir: &std::path::Path) -> Option<u64> {
    let mut n = 0;
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut n), None, None) }.ok()?;
    Some(n)
}
/// Whether the desktop somebody works on is out of reach: the screen is locked, or Windows asks for a password.
pub fn locked() -> bool {
    windows_core::link!("user32.dll" "system" fn OpenInputDesktop(flags: u32, inherit: i32, access: u32) -> isize);
    windows_core::link!("user32.dll" "system" fn CloseDesktop(desk: isize) -> i32);
    const READ_OBJECTS: u32 = 1;
    let desk = unsafe { OpenInputDesktop(0, 0, READ_OBJECTS) };
    if desk != 0 {
        unsafe { CloseDesktop(desk) };
    }
    desk == 0
}
/// SHA-256 in small hexadecimal letters; empty if Windows cannot say.
pub fn sha256(b: &[u8]) -> String {
    digest(b).iter().flatten().map(|b| format!("{b:02x}")).collect()
}
/// SHA-256 as it is.
pub fn digest(b: &[u8]) -> Option<[u8; 32]> {
    use windows::Win32::Security::Cryptography::*;
    let mut sum = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut sum) }.is_ok().then_some(sum)
}
/// The same for what is too large to have in memory at once.
pub struct Digest(windows::Win32::Security::Cryptography::BCRYPT_HASH_HANDLE);
impl Digest {
    pub fn new() -> Option<Digest> {
        use windows::Win32::Security::Cryptography::*;
        let mut h = BCRYPT_HASH_HANDLE::default();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) }.is_ok().then_some(Digest(h))
    }
    pub fn add(&mut self, b: &[u8]) -> bool {
        unsafe { windows::Win32::Security::Cryptography::BCryptHashData(self.0, b, 0) }.is_ok()
    }
    /// In small hexadecimal letters.
    pub fn done(self) -> String {
        let mut sum = [0u8; 32];
        let ok = unsafe { windows::Win32::Security::Cryptography::BCryptFinishHash(self.0, &mut sum, 0) }.is_ok();
        sum.iter().filter(|_| ok).map(|b| format!("{b:02x}")).collect()
    }
}
impl Drop for Digest {
    fn drop(&mut self) {
        unsafe { _ = windows::Win32::Security::Cryptography::BCryptDestroyHash(self.0) }
    }
}
/// SHA-256 of a file, piece by piece. `None`: it cannot be read.
pub fn sha256_of(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    let (mut f, mut sum) = (std::fs::File::open(path).ok()?, Digest::new()?);
    let mut b = vec![0; 1 << 18];
    loop {
        match f.read(&mut b).ok()? {
            0 => return Some(sum.done()),
            n if !sum.add(&b[..n]) => return None,
            _ => {}
        }
    }
}
/// Bytes nobody can guess, from Windows.
pub fn random<const N: usize>() -> Option<[u8; N]> {
    use windows::Win32::Security::Cryptography::*;
    let mut b = [0u8; N];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok().then_some(b)
}
pub fn file_stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Seconds since the last key press or mouse move.
pub fn idle_seconds() -> u32 {
    unsafe {
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let _ = GetLastInputInfo(&mut i);
        windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(i.dwTime) / 1000
    }
}

pub fn user_name() -> String {
    use windows::Win32::Security::Authentication::Identity::*;
    unsafe {
        let (mut b, mut n) = ([0u16; 256], 256u32);
        if GetUserNameExW(NameDisplay, Some(PWSTR(b.as_mut_ptr())), &mut n) && n > 0 {
            return text(&b);
        }
    }
    std::env::var("USERNAME").unwrap_or_default()
}

pub use crate::session;

/// Hand memory that was freed, but kept at hand by the heaps, back to the system.
pub fn give_back() {
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::SystemServices::*;
    let how = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
    unsafe {
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&how as *const _ as _), size_of_val(&how));
    }
}

/// For some ways of writing, one Chinese and one Japanese, Windows has a library each. It would load that while it holds the lock of all
/// languages, and a driver of a graphics card asks for the languages while it is loaded itself: then both wait for each other for ever,
/// and everybody else for them. So the library is there before.
fn library_for(page: u32) {
    use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    static THERE: [std::sync::Once; 2] = [const { std::sync::Once::new() }; 2];
    let (i, name) = match page {
        54936 => (0, w!("c_g18030.dll")),
        50220..=50229 => (1, w!("c_is2022.dll")),
        _ => return,
    };
    THERE[i].call_once(|| _ = unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) });
}
/// Bytes as text, by the number Windows has for that way of writing. `None`: it does not know it.
pub fn code_page(page: u32, bytes: &[u8]) -> Option<String> {
    use windows::Win32::Globalization::{MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    if bytes.is_empty() {
        return Some(String::new());
    }
    library_for(page);
    let turn = |out: Option<&mut [u16]>| unsafe { MultiByteToWideChar(page, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, out) };
    let mut wide = vec![0u16; usize::try_from(turn(None)).ok().filter(|n| *n > 0)?];
    let n = turn(Some(&mut wide));
    (n > 0).then(|| String::from_utf16_lossy(&wide[..n as usize]))
}

#[cfg(test)]
mod tests {
    /// Somebody else is loading a library, and does not get on with it. All ways of writing that a mail may have are read meanwhile.
    #[test]
    fn letters_are_read_while_a_library_is_loaded() {
        const PAGES: [u32; 26] = [54936, 50220, 950, 932, 20932, 949, 874, 20866, 21866, 1251, 1252, 1253, 1254, 1255, 1256, 1257, 1258, 28593, 28594, 28595, 28596, 28597, 28598, 28599, 28603, 1250];
        use std::sync::mpsc::channel;
        windows_core::link!("ntdll.dll" "system" fn LdrLockLoaderLock(flags: u32, how: *mut u32, cookie: *mut usize) -> i32);
        windows_core::link!("ntdll.dll" "system" fn LdrUnlockLoaderLock(flags: u32, cookie: usize) -> i32);
        let ((begins, begun), (held, go), (tell, says)) = (channel(), channel(), channel());
        // It has to be there before: no thread begins or ends meanwhile.
        let reads = std::thread::spawn(move || {
            PAGES.into_iter().for_each(super::library_for);
            begins.send(()).unwrap();
            go.recv().unwrap();
            for page in PAGES {
                tell.send((page, super::code_page(page, b"letters"))).unwrap();
            }
            tell.send((0, super::code_page(54936, &[0xC4, 0xE3, 0xBA, 0xC3]))).unwrap();
        });
        begun.recv().unwrap();
        let mut cookie = 0;
        assert_eq!(unsafe { LdrLockLoaderLock(0, std::ptr::null_mut(), &mut cookie) }, 0);
        held.send(()).unwrap();
        let read: Vec<_> = (0..=PAGES.len()).map_while(|_| says.recv_timeout(std::time::Duration::from_secs(5)).ok()).collect();
        unsafe { LdrUnlockLoaderLock(0, cookie) };
        reads.join().unwrap();
        assert_eq!(read.iter().map(|r| r.0).collect::<Vec<_>>(), [&PAGES[..], &[0]].concat(), "the one after the last of them waits for the library");
        assert!(read[..PAGES.len()].iter().all(|r| r.1.as_deref() == Some("letters")), "{read:?}");
        assert_eq!(read[PAGES.len()].1.as_deref(), Some("你好"));
    }
    #[test]
    fn programs_of_windows_are_started_by_their_whole_path() {
        for name in ["explorer.exe", "cmd.exe", "taskmgr.exe", "DisplaySwitch.exe", "powershell.exe"] {
            assert!(super::of_windows(name).is_some_and(|p| p.is_absolute() && p.is_file()), "{name}");
        }
        for other in ["ms-settings:display", "https://a.b/c.exe", r"C:\Windows\explorer.exe", r"..\cmd.exe", "nothing of this name.exe", "cmd", ""] {
            assert_eq!(super::of_windows(other), None, "{other}");
        }
    }
    #[test]
    fn a_test_has_a_folder_of_its_own() {
        use std::path::Path;
        let exe = std::env::current_exe().unwrap();
        assert!(super::is_a_test(&exe), "{exe:?} would work with the folder of the bar somebody uses");
        assert!(super::is_a_test(Path::new(r"C:\x\target\debug\deps\ButterSmooth-99c3becd5ef55843.exe")));
        for real in ["ButterSmooth.exe", "ButterSmooth.old.exe", "ButterSmooth-0.1.0.exe", "ButterSmooth-x86_64-pc-windows.exe", "probe.exe"] {
            assert!(!super::is_a_test(&Path::new(r"C:\Programs\ButterSmooth").join(real)), "{real}");
        }
    }
    #[test]
    fn knows_the_language_of_windows() {
        let name = super::ui_language();
        assert!(name.len() >= 2 && name.is_ascii(), "{name}");
    }
    #[test]
    fn sums() {
        assert_eq!(super::sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

#[cfg(test)]
mod time_tests {
    /// A server may say any number for when something ends.
    #[test]
    fn a_time_beyond_all_measure() {
        for t in [i64::MAX, i64::MAX / 10_000_000, i64::MIN, -super::EPOCH - 1, 1 << 40] {
            let back = super::to_local(t);
            assert!(back == t || (back - t).abs() <= 86_400, "{t}: {back}");
        }
        assert!((super::to_local(1_790_000_000) - 1_790_000_000).abs() <= 86_400);
    }
}
