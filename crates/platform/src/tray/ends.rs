// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A program that crashes leaves its icons behind. Windows says when a process has ended, so nobody has to look.
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Waiting {
    process: HANDLE,
    wait: HANDLE,
}
impl Waiting {
    fn new(pid: u32, tell: HWND) -> Option<Waiting> {
        unsafe extern "system" fn ended(tell: *mut core::ffi::c_void, _: bool) {
            let _ = unsafe { PostMessageW(Some(HWND(tell)), WM_TIMER, WPARAM(super::RAISE), LPARAM(0)) };
        }
        unsafe {
            // Kept open, so the number is not given to another process.
            let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()?;
            let mut wait = HANDLE::default();
            if RegisterWaitForSingleObject(&mut wait, process, Some(ended), Some(tell.0), INFINITE, WT_EXECUTEONLYONCE).is_err() {
                let _ = CloseHandle(process);
                return None;
            }
            Some(Waiting { process, wait })
        }
    }
}
impl Drop for Waiting {
    fn drop(&mut self) {
        unsafe {
            // The handle must not go before the wait has.
            let _ = UnregisterWaitEx(self.wait, Some(INVALID_HANDLE_VALUE));
            let _ = CloseHandle(self.process);
        }
    }
}

/// The programs that are waited for. One that cannot be is not asked again; the slow timer finds its icons.
#[derive(Default)]
pub struct Ends(HashMap<u32, Option<Waiting>>);
impl Ends {
    /// From now on it is these, and `tell` is to look when one has ended.
    pub fn of(&mut self, pids: &[u32], tell: HWND) {
        self.0.retain(|pid, _| pids.contains(pid));
        for pid in pids {
            self.0.entry(*pid).or_insert_with(|| Waiting::new(*pid, tell));
        }
    }
}
