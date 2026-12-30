// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Somebody downloads the program, starts it and clicks "Install": both copies as real programs, on a desktop nobody sees and on screens
//! that do not exist (`platform/stage.rs`). The programs of the user are a folder of the test, and a guest writes nothing to the registry.
//!
//! `SMOOTH_HOME=<new folder> SMOOTH_EXE=<a debug ButterSmooth.exe> cargo test -p smooth-shell install::live -- --ignored --nocapture`.
use super::*;
use smooth_core::config::{Config, Glass};
use std::time::Instant;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
use windows::Win32::UI::Accessibility::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);
const DESK: PCWSTR = w!("ButterSmoothInstalls");

/// Whoever is still there at the end has to go.
struct Ends(PathBuf);
impl Drop for Ends {
    fn drop(&mut self) {
        for _ in 0..3 {
            for p in ours(&self.0) {
                smooth_platform::wins::end(p.0);
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}
/// The processes that run out of this folder.
fn ours(dir: &Path) -> Vec<(u32, PathBuf)> {
    use windows::Win32::System::ProcessStatus::EnumProcesses;
    let mut all = vec![0u32; 8192];
    let mut size = 0;
    unsafe { EnumProcesses(all.as_mut_ptr(), (all.len() * 4) as u32, &mut size).unwrap() };
    all[..size as usize / 4].iter().filter_map(|p| Some((*p, PathBuf::from(util::process_path(*p)?)))).filter(|p| p.1.starts_with(dir)).collect()
}
fn wait<T>(ms: u64, what: &str, is: impl Fn() -> Option<T>) -> T {
    let since = Instant::now();
    loop {
        if let Some(t) = is() {
            return t;
        }
        assert!(since.elapsed() < Duration::from_millis(ms), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}
/// The window of the copy with this data folder that hears about the system, and whose it is.
fn bar(dir: &Path) -> Option<(isize, u32)> {
    unsafe { FindWindowW(win::HOST, &HSTRING::from(dir.as_os_str())) }.ok().map(|h| (h.0 as isize, smooth_platform::wins::pid(h)))
}
/// What a screen reader finds under this name in the windows of that process.
fn found(u: &IUIAutomation, pid: u32, name: &str) -> Option<IUIAutomationElement> {
    let mut after: Option<HWND> = None;
    while let Ok(h) = unsafe { FindWindowExW(None, after, win::CLASS, None) } {
        after = Some(h);
        if smooth_platform::wins::pid(h) != pid {
            continue;
        }
        let one = || unsafe { u.ElementFromHandle(h)?.FindFirst(TreeScope_Descendants, &u.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(name))?) };
        if let Ok(e) = one() {
            return Some(e);
        }
    }
    None
}
use windows::Win32::System::Variant::VARIANT;

#[test]
#[ignore = "starts programs"]
fn a_click_on_install_and_the_installed_copy_goes_on() {
    let Some(from) = std::env::var_os("SMOOTH_EXE") else { return };
    if !crate::bench::alone(module_path!(), "a_click_on_install_and_the_installed_copy_goes_on") {
        return;
    }
    let root = PathBuf::from(std::env::var_os("SMOOTH_HOME").unwrap());
    let (data, programs, downloads) = (root.join("ButterSmooth"), root.join("programs"), root.join("downloads"));
    let _ends = Ends(root.clone());
    [&data, &downloads].into_iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
    let download = downloads.join("ButterSmooth.exe");
    std::fs::copy(from, &download).unwrap();
    let mut c = Config::default();
    (c.general.language, c.general.updates, c.feeds.clipboard, c.look.glass, c.ai.t3, c.ai.codex) = ("en".into(), false, false, Glass::Solid, false, false);
    c.save(&data.join("config.toml")).unwrap();
    let written = |root| (util::reg_text(root, RUN, NAME), util::reg_text(root, REMOVE, "InstallLocation"), util::reg_text(root, REMOVE, "DisplayVersion"));
    let before = written(HKEY_CURRENT_USER);

    for (k, v) in [("SMOOTH_HOME", data.as_os_str()), ("SMOOTH_PROGRAMS", programs.as_os_str()), ("SMOOTH_STAGE", "1920x1080".as_ref()), ("SMOOTH_FIRST", "1".as_ref()), ("SMOOTH_TEST", "1".as_ref())]
    {
        // Nobody else reads them in here, see `alone`.
        unsafe { std::env::set_var(k, v) };
    }
    unsafe {
        let desk = CreateDesktopW(DESK, PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let mut line: Vec<u16> = format!("\"{}\"\0", download.display()).encode_utf16().collect();
        let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(DESK.0 as _), ..Default::default() };
        let mut p = PROCESS_INFORMATION::default();
        CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, Default::default(), None, None, &start, &mut p).unwrap();
    }
    let (_, old) = wait(30_000, "the download does not come", || bar(&data));
    println!("the download runs, its first opening goes on");
    let u: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap() };
    let button = wait(40_000, "it does not ask whether to install it", || found(&u, old, "Install"));
    assert!(!installed().exists() && !shortcut().exists());
    let since = Instant::now();
    unsafe { button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).unwrap().Invoke().unwrap() };
    let (_, new) = wait(30_000, "the installed copy does not take over", || bar(&data).filter(|b| b.1 != old));
    println!("the installed copy is there {} ms after the click", since.elapsed().as_millis());
    assert!(crate::guard::ended(old, Duration::from_secs(20)), "the download goes on");
    assert_eq!(PathBuf::from(util::process_path(new).unwrap()), installed());
    assert!(shortcut().is_file() && std::fs::read(&download).unwrap() == std::fs::read(installed()).unwrap());
    // It goes on with the questions, and does not ask the first one again.
    wait(20_000, "the questions do not go on", || found(&u, new, "Continue"));
    assert!(found(&u, new, "Just try it").is_none() && data.join("tour.json").exists(), "a restart would forget the step");
    let runs = ours(&root);
    assert!(runs.iter().any(|p| p.0 == new) && runs.iter().all(|p| p.1 != download), "{runs:?}");
    assert_eq!(written(HKEY_CURRENT_USER), before, "a guest writes nothing down in Windows");
}
