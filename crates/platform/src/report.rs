// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What a report says about the computer: numbers, and the names of two parts. Nothing is asked here that would have to be left out
//! again, see `core/report.rs`.
use crate::util;
use smooth_core::report::{Facts, Screen};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::Threading::GetCurrentProcess;

/// How often a second a screen shows a picture. `device`: its number in Windows, which stays here.
fn hz(device: &str) -> Option<u32> {
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // 0 and 1 mean whatever the screen does by itself.
    unsafe { EnumDisplaySettingsW(&HSTRING::from(device), ENUM_CURRENT_SETTINGS, &mut m).as_bool() }.then_some(m.dmDisplayFrequency).filter(|n| *n > 1)
}
/// Those a screen is plugged into. The list of Windows is enough: no card has to wake up for it.
fn graphics() -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for n in 0..16 {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), n, &mut d, 0) }.as_bool() {
            break;
        }
        let name = util::text(&d.DeviceString);
        if d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) && !all.contains(&name) {
            all.push(name);
        }
    }
    all
}
/// What this program has for itself, in bytes.
pub fn memory() -> u64 {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as _, n) }.map_or(0, |_| c.PrivateUsage as u64)
}

/// All of it but what only the shell knows: its version, the look and the bar.
pub fn facts() -> Facts {
    const WINDOWS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = util::reg_text(HKEY_LOCAL_MACHINE, WINDOWS, "CurrentBuildNumber").and_then(|b| b.parse().ok()).unwrap_or(0);
    let (slips, minutes) = smooth_core::report::slips();
    Facts {
        windows: (build, util::reg_u32(HKEY_LOCAL_MACHINE, WINDOWS, "UBR").unwrap_or(0)),
        screens: util::monitors().iter().map(|m| Screen { size: (m.w, m.h), scale: m.scale, hz: hz(&m.name) }).collect(),
        processor: util::reg_text(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").unwrap_or_default(),
        graphics: graphics(),
        memory: memory(),
        minutes,
        slips,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// On whatever computer this runs: nothing by which somebody could be found is in it.
    #[test]
    fn it_says_nothing_about_whose_it_is() {
        let f = facts();
        let t = f.text(None).to_lowercase();
        for k in ["USERNAME", "COMPUTERNAME", "USERDOMAIN", "USERPROFILE"] {
            // A short name can be part of any word.
            if let Ok(v) = std::env::var(k).map(|v| v.to_lowercase()).map_err(drop).and_then(|v| if v.len() > 3 { Ok(v) } else { Err(()) }) {
                assert!(!t.contains(&v), "{k} is in it");
            }
        }
        assert!(!t.contains('\\') && !t.contains("display"), "{t}");
        assert!(f.windows.0 > 10_000 && f.memory > 0);
    }
}
