// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Windows removes the package, or wants it to end for an update: the taskbar comes back first, and then nothing of ours stays.
//!
//! No code of ours runs once a package is gone, and Windows may end the bar and its guard in the same moment. So both of them listen, and each
//! gives the taskbar back as soon as it hears of it, whichever is told first. One tells the other by an event with a name. A lock sees to it
//! that it is given back once, and from then on neither hides it again nor starts another copy.
//!
//! Windows says it in two ways. `PackageUninstalling` comes to every process of the package. `WM_ENDSESSION` comes to windows, and only to those
//! of the desktop: a window for messages alone hears nothing, so the guard has one more. Outside of a package none of this exists.
use crate::keeper::fingerprint;
use crate::{package, taskbar};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::ApplicationModel::{PackageCatalog, PackageUninstallingEventArgs};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Recovery::{RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A copy that comes back after an update may meet the guard of the one before, which is about to go.
const LAST_ONES: Duration = Duration::from_secs(10);

/// Set once for all processes of this data folder. It lives as long as one of them does.
static ENDS: OnceLock<Option<isize>> = OnceLock::new();
/// What else has to be put back when the package is removed, and only then.
static LAST: OnceLock<fn()> = OnceLock::new();

fn name(what: &str) -> HSTRING {
    HSTRING::from(format!("Local\\ButterSmooth{what}-{:016x}", fingerprint()))
}
fn event() -> Option<HANDLE> {
    ENDS.get().copied().flatten().map(|e| HANDLE(e as _))
}
fn is_set(e: HANDLE) -> bool {
    unsafe { WaitForSingleObject(e, 0) == WAIT_OBJECT_0 }
}
/// Everything of ours is to go. Costs nothing outside of a package.
pub fn is() -> bool {
    event().is_some_and(is_set)
}
/// Tell the others, and never forget it.
fn tell() {
    if let Some(e) = event() {
        let _ = unsafe { SetEvent(e) };
    }
}

/// Something outside of the package leads to it, and would lead nowhere without it. Has to be quick, and to do no harm the second time.
pub fn at_removal(what: fn()) {
    let _ = LAST.set(what);
}
/// Listen from now on. What it returns is signalled when it is time to go. `None` where there is no package.
pub fn listen() -> Option<HANDLE> {
    if !package::inside() {
        return None;
    }
    ENDS.get_or_init(|| {
        let since = Instant::now();
        loop {
            let e = unsafe { CreateEventW(None, true, false, &name("Ends")) }.ok()?;
            if !is_set(e) || since.elapsed() > LAST_ONES {
                return Some(e.0 as isize);
            }
            // That was meant for those before.
            let _ = unsafe { CloseHandle(e) };
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    static HEARS: std::sync::Once = std::sync::Once::new();
    HEARS.call_once(|| {
        if hear_of_removal().is_err() {
            crate::trace::late("    nobody will say when the package is removed");
        }
    });
    event()
}
fn hear_of_removal() -> windows::core::Result<()> {
    if package::pretends() {
        return Ok(());
    }
    let all = PackageCatalog::OpenForCurrentPackage()?;
    all.PackageUninstalling(&TypedEventHandler::<PackageCatalog, PackageUninstallingEventArgs>::new(|_, _| {
        // At once, on whatever thread this is: there may be no other moment.
        give_back(Duration::from_secs(3));
        if let Some(f) = LAST.get() {
            // The other process has been told as well, and does the same.
            alone("Undoes", Duration::from_secs(2), f);
        }
        Ok(())
    }))?;
    // It ends with whoever holds it, and that has to be as late as possible.
    std::mem::forget(all);
    Ok(())
}
/// For the bar: called on a thread of its own when it is time to go.
pub fn then(what: impl FnOnce() + Send + 'static) {
    let Some(e) = listen().map(|e| e.0 as isize) else { return };
    crate::util::urgent_thread("leaving", move || {
        if unsafe { WaitForSingleObject(HANDLE(e as _), INFINITE) } == WAIT_OBJECT_0 {
            what();
        }
    });
}

/// The taskbar is that of Windows again, whoever asks for it first and from whatever process. Waits no longer than that.
pub fn give_back(time: Duration) {
    tell();
    taskbar::then(move || once(time, taskbar::hidden, taskbar::restore));
    taskbar::finish(time);
}
/// `what`, but only while there is something to do, and never by two at a time.
fn once(time: Duration, needed: impl Fn() -> bool, what: impl Fn()) {
    alone("GivesBack", time, || {
        if needed() {
            what();
        }
    });
}
fn alone(of: &str, time: Duration, what: impl Fn()) {
    unsafe {
        let m = CreateMutexW(None, false, &name(of)).ok();
        // Whoever had it may have been ended in the middle of it. Then all of it is done once more.
        let mine = m.is_some_and(|m| matches!(WaitForSingleObject(m, time.as_millis() as u32), WAIT_OBJECT_0 | WAIT_ABANDONED));
        what();
        if let Some(m) = m {
            if mine {
                let _ = ReleaseMutex(m);
            }
            let _ = CloseHandle(m);
        }
    }
}

/// If Windows has to end it for an update, it starts it again afterwards. Not after a crash, which the guard sees to, and not after a restart
/// of the computer: whether it starts with Windows is asked elsewhere.
pub fn come_back(args: &str) {
    if package::inside() && !package::pretends() {
        let _ = unsafe { RegisterApplicationRestart(&HSTRING::from(args), RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT) };
    }
}

const EAR: PCWSTR = w!("ButterSmoothEar");
unsafe extern "system" fn ear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if w.0 != 0 {
                give_back(Duration::from_secs(3));
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}
/// For the guard: a window of the desktop that nobody sees, on the thread that hands on its messages.
pub fn ear_of_the_guard() {
    if !package::inside() {
        return;
    }
    unsafe {
        let hi = GetModuleHandleW(None).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ear), hInstance: hi.into(), lpszClassName: EAR, ..Default::default() });
        let _ = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, EAR, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

    #[test]
    fn outside_of_a_package_there_is_nothing_to_listen_to() {
        assert!(listen().is_none() && !is());
        tell();
        assert!(!is());
        then(|| panic!("nobody has said so"));
    }
    #[test]
    fn it_is_given_back_once_whoever_is_told_first() {
        let (hidden, times) = (AtomicBool::new(true), AtomicU32::new(0));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    once(
                        Duration::from_secs(5),
                        || hidden.load(SeqCst),
                        || {
                            std::thread::sleep(Duration::from_millis(30));
                            times.fetch_add(1, SeqCst);
                            hidden.store(false, SeqCst);
                        },
                    )
                });
            }
        });
        assert_eq!(times.load(SeqCst), 1);
        // One was ended before it was done: the next one does it.
        let lost = std::thread::spawn(|| unsafe {
            let m = CreateMutexW(None, false, &name("GivesBack")).unwrap();
            WaitForSingleObject(m, INFINITE);
            // Its handle stays open, as that of a process that is still being cleared away.
            m.0 as isize
        });
        let m = lost.join().unwrap();
        hidden.store(true, SeqCst);
        once(Duration::from_secs(5), || hidden.load(SeqCst), || hidden.store(false, SeqCst));
        assert!(!hidden.load(SeqCst));
        let _ = unsafe { CloseHandle(HANDLE(m as _)) };
    }
}
