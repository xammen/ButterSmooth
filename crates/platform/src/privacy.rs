//! Which programs are using the microphone or the camera or record the screen right now.
use crate::audio::Ears;
use crate::Post;
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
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
pub fn boot() -> u64 {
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

/// The processes that get pictures from a camera.
type Watched = Arc<Mutex<Vec<u32>>>;

#[implement(IMFSensorActivitiesReportCallback)]
struct Report {
    seen: Watched,
    changed: Box<dyn Fn() + Send + Sync>,
}
impl IMFSensorActivitiesReportCallback_Impl for Report_Impl {
    fn OnActivitiesReport(&self, r: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let r = r.ok()?;
        let mut users = vec![];
        unsafe {
            for camera in (0..r.GetCount()?).filter_map(|i| r.GetActivityReport(i).ok()) {
                let all = (0..camera.GetProcessCount().unwrap_or(0)).filter_map(|p| camera.GetProcessActivity(p).ok());
                users.extend(all.filter(|p| p.GetStreamingState().is_ok_and(|s| s.as_bool())).filter_map(|p| p.GetProcessId().ok()));
            }
        }
        // Each report names every camera in use, so one that was unplugged is gone from it.
        *self.seen.lock().unwrap() = users;
        (self.changed)();
        Ok(())
    }
}

/// Tracks which programs use a camera.
struct Eyes {
    monitor: IMFSensorActivityMonitor,
    seen: Watched,
}
impl Eyes {
    /// `changed` is called on other threads and must return at once. After it, ask `watching` again.
    fn new(changed: impl Fn() + Send + Sync + 'static) -> Result<Eyes> {
        type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
        type Create = unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT;
        let seen = Watched::default();
        let report: IMFSensorActivitiesReportCallback = Report { seen: seen.clone(), changed: Box::new(changed) }.into();
        unsafe {
            // Not a part of every Windows, and we have to start without it.
            let find = |lib: PCWSTR, name: PCSTR| GetProcAddress(LoadLibraryExW(lib, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?, name).ok_or_else(Error::from_thread);
            let startup: Startup = std::mem::transmute(find(w!("mfplat.dll"), s!("MFStartup"))?);
            let create: Create = std::mem::transmute(find(w!("mfsensorgroup.dll"), s!("MFCreateSensorActivityMonitor"))?);
            startup(MF_VERSION, MFSTARTUP_LITE).ok()?;
            let mut monitor = std::ptr::null_mut();
            create(report.as_raw(), &mut monitor).ok()?;
            let monitor = IMFSensorActivityMonitor::from_raw(monitor);
            monitor.Start()?;
            Ok(Eyes { monitor, seen })
        }
    }
    fn watching(&self) -> Vec<String> {
        let mut out: Vec<String> = self.seen.lock().unwrap().iter().filter_map(|p| crate::util::process_path(*p)).collect();
        out.sort();
        out.dedup();
        out
    }
}
impl Drop for Eyes {
    fn drop(&mut self) {
        let _ = unsafe { self.monitor.Stop() };
    }
}

/// Reports at once and on every change; sleeps in between.
pub fn watch(post: Post<InUse>) {
    crate::util::urgent_thread("privacy", move || unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(STORE), None, KEY_NOTIFY | KEY_READ, &mut k).is_err() {
            return;
        }
        let [Ok(e), Ok(mic), Ok(cam)] = [(); 3].map(|_| CreateEventW(None, false, false, None)) else { return };
        // Not every version of Windows writes down who uses the microphone or a camera, so we ask those who know.
        let on = mic.0 as isize;
        let mut ears = Ears::new(|_| true, move || _ = SetEvent(HANDLE(on as _))).ok();
        let at = cam.0 as isize;
        let eyes = Eyes::new(move || _ = SetEvent(HANDLE(at as _))).ok();
        let mut last = None;
        let mut written = true;
        loop {
            if written && RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_err() {
                return;
            }
            let mut now = InUse { microphone: ears.as_mut().map(|e| e.recording()).unwrap_or_default(), camera: eyes.as_ref().map_or_else(|| using("webcam"), Eyes::watching), screen: recording() };
            // Windows' own parts are not worth an alert.
            for v in [&mut now.microphone, &mut now.camera] {
                v.retain(|p| !p.to_lowercase().contains("\\windows\\system32\\"));
            }
            if last.as_ref() != Some(&now) {
                last = Some(now.clone());
                post(now);
            }
            let woke = WaitForMultipleObjects(&[e, mic, cam], false, INFINITE);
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

    /// Not every Windows has it, so this is only run by hand.
    #[test]
    #[ignore]
    fn the_camera_system_says_who_is_watching() {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let eyes = Eyes::new(move || _ = tx.lock().unwrap().send(())).unwrap();
        println!("told at once: {}, watching: {}", rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok(), eyes.watching().len());
    }
    #[test]
    fn what_was_open_before_the_start_is_not_in_use() {
        assert!(open(Some(200), Some(0), 100));
        assert!(!open(Some(200), Some(300), 100));
        assert!(!open(Some(50), Some(0), 100));
        assert!(!open(None, Some(0), 100));
    }
}
