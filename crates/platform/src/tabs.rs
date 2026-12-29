// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The tabs of a browser, for one click and no longer: which of them it is, and bringing it to the front. Browsers tell
//! screen readers what their own buttons are called, and that is all that is asked here. What is on the page is never
//! touched, since a browser that is asked for that keeps a second copy of every page from then on.
use crate::wins;
use windows::core::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;

/// No browser has so much around its pages. With hundreds of tabs the last ones are not looked at.
const MOST: usize = 1500;

/// Those of a window, with their names.
fn tabs(u: &IUIAutomation, window: isize) -> Result<Vec<(String, IUIAutomationElement)>> {
    unsafe {
        let ask = u.CreateCacheRequest()?;
        for p in [UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_ClassNamePropertyId] {
            ask.AddProperty(p)?;
        }
        let all = u.ControlViewCondition()?;
        let mut out = vec![];
        let mut next = std::collections::VecDeque::from([u.ElementFromHandle(HWND(window as _))?]);
        let mut seen = 0;
        while let Some(e) = next.pop_front() {
            // Something may close while it is looked at.
            let Ok(inside) = e.FindAllBuildCache(TreeScope_Children, &all, &ask) else { continue };
            for i in 0..inside.Length()? {
                let e = inside.GetElement(i)?;
                seen += 1;
                let kind = e.CachedControlType()?;
                if kind == UIA_TabItemControlTypeId {
                    out.push((e.CachedName()?.to_string(), e));
                } else if kind != UIA_DocumentControlTypeId && !e.CachedClassName()?.to_string().starts_with("Chrome_RenderWidgetHost") {
                    next.push_back(e);
                }
            }
            if seen > MOST {
                break;
            }
        }
        Ok(out)
    }
}
/// The tab that fits best, in one of these windows, comes to the front of it. Which window that was.
fn choose(windows: &[isize], fits: &impl Fn(&str) -> u8) -> Result<Option<isize>> {
    unsafe {
        let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let mut best: Option<(u8, isize, IUIAutomationElement)> = None;
        for w in windows {
            for (name, e) in tabs(&u, *w).unwrap_or_default() {
                let n = fits(&name);
                if n > best.as_ref().map_or(0, |b| b.0) {
                    best = Some((n, *w, e));
                }
            }
        }
        let Some((_, w, e)) = best else { return Ok(None) };
        let tab: IUIAutomationSelectionItemPattern = e.GetCurrentPattern(UIA_SelectionItemPatternId)?.cast()?;
        tab.Select()?;
        Ok(Some(w))
    }
}
/// Bring the tab to the front that fits best, 0 for not at all, or else the first of the windows. Slow.
pub fn bring(windows: &[isize], fits: impl Fn(&str) -> u8) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    if let Some(w) = choose(windows, &fits).ok().flatten().or(windows.first().copied()) {
        wins::activate(w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// On a desktop nobody sees, with a browser and a profile made for this alone: `SMOOTH_BROWSER` is its program, and
    /// `SMOOTH_PAGES` a folder with `music.html`, called "One | YouTube Music", and `mail.html`, called "Mail".
    #[test]
    #[ignore = "starts a browser of its own"]
    fn a_tab_behind_others_comes_to_the_front() {
        use windows::Win32::Foundation::{HANDLE, LPARAM};
        use windows::Win32::System::Threading::*;
        use windows::Win32::UI::WindowsAndMessaging::*;
        let (Ok(program), Ok(pages)) = (std::env::var("SMOOTH_BROWSER"), std::env::var("SMOOTH_PAGES")) else { return };
        type Each = unsafe extern "system" fn(HWND, LPARAM) -> BOOL;
        windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
        windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);
        windows_core::link!("user32.dll" "system" fn EnumDesktopWindows(desk: HANDLE, each: Each, all: LPARAM) -> BOOL);
        unsafe extern "system" fn add(w: HWND, all: LPARAM) -> BOOL {
            let mut class = [0u16; 32];
            let n = unsafe { GetClassNameW(w, &mut class) } as usize;
            if String::from_utf16_lossy(&class[..n]).starts_with("Chrome_WidgetWin_1") && unsafe { GetWindowTextLengthW(w) } > 0 {
                unsafe { (*(all.0 as *mut Vec<isize>)).push(w.0 as isize) };
            }
            true.into()
        }
        std::thread::spawn(move || unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothTabs"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid());
            SetThreadDesktop(desk).unwrap();
            let profile = std::env::temp_dir().join(format!("buttersmooth-tabs-{}", std::process::id()));
            let line =
                format!("\"{program}\" --user-data-dir=\"{}\" --no-first-run --no-default-browser-check --disable-sync --mute-audio \"{pages}/mail.html\" \"{pages}/music.html\"", profile.display());
            let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
            let mut name: Vec<u16> = "ButterSmoothTabs\0".encode_utf16().collect();
            let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(name.as_mut_ptr()), ..Default::default() };
            let mut p = PROCESS_INFORMATION::default();
            CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, None, &start, &mut p).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(8));
            let mut windows: Vec<isize> = vec![];
            let _ = EnumDesktopWindows(desk, add, LPARAM(&raw mut windows as isize));
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            let title = |w: isize| {
                let mut t = [0u16; 256];
                let n = GetWindowTextW(HWND(w as _), &mut t) as usize;
                String::from_utf16_lossy(&t[..n])
            };
            println!("windows: {:?}", windows.iter().map(|w| title(*w)).collect::<Vec<_>>());
            let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let t = std::time::Instant::now();
            assert!(windows.iter().all(|w| title(*w).starts_with("Mail")), "it is behind another one");
            let names: Vec<String> = windows.iter().flat_map(|w| tabs(&u, *w).unwrap()).map(|t| t.0).collect();
            println!("tabs after {} ms: {names:?}", t.elapsed().as_millis());
            let found = choose(&windows, &|n| smooth_core::sites::tab("One", n)).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(1));
            let after = found.map(title);
            println!("then: {after:?}");
            // Only the program that was started here, with all that it started.
            windows.iter().for_each(|w| _ = PostMessageW(Some(HWND(*w as _)), WM_CLOSE, Default::default(), Default::default()));
            if WaitForSingleObject(p.hProcess, 8000).0 != 0 {
                let _ = TerminateProcess(p.hProcess, 0);
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
            let _ = std::fs::remove_dir_all(profile);
            assert!(after.is_some_and(|t| t.contains("One | YouTube Music")));
        })
        .join()
        .unwrap();
    }
}
