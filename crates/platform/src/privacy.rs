//! Which programs are using the microphone or the camera or record the screen right now.
use crate::audio::Ears;
use crate::Post;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64};
use windows::Win32::System::Threading::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct InUse {
    /// Program paths or app ids.
    pub microphone: Vec<String>,
    pub camera: Vec<String>,
    /// Those that take pictures of the screen or of a window. Only what goes through Windows' own way of doing it.
    pub screen: Vec<String>,
}
const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

fn children(path: &str) -> Vec<String> {
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut k).is_err() {
            return vec![];
        }
        let mut out = vec![];
        for i in 0.. {
            let (mut b, mut n) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(k, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(k);
        out
    }
}
/// Returns Windows startup time as a file time.
fn boot() -> u64 {
    let now = unsafe { GetSystemTimeAsFileTime() };
    ((now.dwHighDateTime as u64) << 32 | now.dwLowDateTime as u64).saturating_sub(unsafe { GetTickCount64() } * 10_000)
}
/// If a computer goes down while a program is watching, the end is never written.
fn open(start: Option<u64>, stop: Option<u64>, boot: u64) -> bool {
    start.is_some_and(|v| v > boot) && stop == Some(0)
}
fn using(what: &str) -> Vec<String> {
    let boot = boot();
    let base = format!("{STORE}\\{what}");
    let active = |p: &str| {
        let q = |n: &str| crate::util::reg_bytes(HKEY_CURRENT_USER, p, n).filter(|b| b.len() == 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
        open(q("LastUsedTimeStart"), q("LastUsedTimeStop"), boot)
    };
    let mut out: Vec<String> = children(&base).into_iter().filter(|c| c != "NonPackaged" && active(&format!("{base}\\{c}"))).collect();
    let desktop = format!("{base}\\NonPackaged");
    out.extend(children(&desktop).into_iter().filter(|c| active(&format!("{desktop}\\{c}"))).map(|c| c.replace('#', "\\")));
    out
}

/// For how long this program has had the microphone, if Windows writes it down.
pub fn held(exe: &str) -> Option<std::time::Duration> {
    let base = format!("{STORE}\\microphone\\NonPackaged");
    let key = children(&base).into_iter().find(|c| c.replace('#', "\\").eq_ignore_ascii_case(exe))?;
    let q = |n: &str| crate::util::reg_bytes(HKEY_CURRENT_USER, &format!("{base}\\{key}"), n).and_then(|b| Some(u64::from_le_bytes(b.try_into().ok()?)));
    let start = q("LastUsedTimeStart");
    open(start, q("LastUsedTimeStop"), boot()).then_some(())?;
    let now = unsafe { GetSystemTimeAsFileTime() };
    let ago = ((now.dwHighDateTime as u64) << 32 | now.dwLowDateTime as u64).checked_sub(start?)?;
    Some(std::time::Duration::from_micros(ago / 10))
}

/// Whoever records the screen, except this program: it has the pictures of its own checks from there.
fn recording() -> Vec<String> {
    let mut out: Vec<String> = ["graphicsCaptureProgrammatic", "graphicsCaptureWithoutBorder"].into_iter().flat_map(using).collect();
    let own = std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
    out.retain(|p| p.to_lowercase() != own);
    out.sort();
    out.dedup();
    out
}

/// Reports at once and on every change; sleeps in between.
pub fn watch(post: Post<InUse>) {
    crate::util::urgent_thread("privacy", move || unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(STORE), None, KEY_NOTIFY | KEY_READ, &mut k).is_err() {
            return;
        }
        let (Ok(e), Ok(mic)) = (CreateEventW(None, false, false, None), CreateEventW(None, false, false, None)) else { return };
        // Not every version of Windows writes down who uses the microphone, so we check the sound system.
        let on = mic.0 as isize;
        let mut ears = Ears::new(|_| true, move || _ = SetEvent(HANDLE(on as _))).ok();
        let mut last = None;
        let mut written = true;
        loop {
            if written && RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_err() {
                return;
            }
            let mut now = InUse { microphone: ears.as_mut().map(|e| e.recording()).unwrap_or_default(), camera: using("webcam"), screen: recording() };
            // Windows' own parts are not worth an alert.
            for v in [&mut now.microphone, &mut now.camera] {
                v.retain(|p| !p.to_lowercase().contains("\\windows\\system32\\"));
            }
            if last.as_ref() != Some(&now) {
                last = Some(now.clone());
                post(now);
            }
            let woke = WaitForMultipleObjects(&[e, mic], false, INFINITE);
            if woke == WAIT_FAILED {
                return;
            }
            written = woke == WAIT_OBJECT_0;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_open_before_the_start_is_not_in_use() {
        assert!(open(Some(200), Some(0), 100));
        assert!(!open(Some(200), Some(300), 100));
        assert!(!open(Some(50), Some(0), 100));
        assert!(!open(None, Some(0), 100));
    }
}
