// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Lock, sleep, hibernate, sign out, restart, shut down, and which of them this computer can do.
//!
//! No program is ever forced to end. If one refuses, Windows covers the screen, says which, and lets the user go on or go back.
use crate::util::{reg_keys, reg_u32};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Shutdown::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What can be offered right now. Quick enough to ask whenever a menu opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    pub sleep: bool,
    pub hibernate: bool,
    /// An update of Windows waits for the next start.
    pub update: bool,
    /// Somebody else could sit down here without this one signing out.
    pub switch: bool,
    /// All of this is seen from another computer.
    pub remote: bool,
}
pub fn can() -> Can {
    // Whoever has taken it out of the menu of Windows does not want it in ours.
    const MENU: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FlyoutMenuSettings";
    const UPDATE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update";
    let hidden = reg_u32(HKEY_LOCAL_MACHINE, MENU, "ShowHibernateOption") == Some(0);
    let update = reg_keys(HKEY_LOCAL_MACHINE, UPDATE).iter().any(|k| k == "RebootRequired");
    const POLICY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";
    const PROFILES: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
    let forbidden = reg_u32(HKEY_LOCAL_MACHINE, POLICY, "HideFastUserSwitching") == Some(1);
    let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
    let switch = !remote && !forbidden && people(&reg_keys(HKEY_LOCAL_MACHINE, PROFILES)) > 1;
    let mut c = SYSTEM_POWER_CAPABILITIES::default();
    if !unsafe { GetPwrCapabilities(&mut c) } {
        return Can { sleep: true, update, switch, remote, ..Default::default() };
    }
    Can { sleep: sleeps(&c), hibernate: hibernates(&c) && !hidden, update, switch, remote }
}
/// How many of those with a folder of their own are people: on this computer, in a company, or at Microsoft. The others are services.
fn people(sids: &[String]) -> usize {
    sids.iter().filter(|s| (s.starts_with("S-1-5-21-") || s.starts_with("S-1-12-1-")) && !s.ends_with(".bak")).count()
}
/// The picture Windows shows for this user, if they have chosen one.
pub fn portrait() -> Option<String> {
    let sid = crate::tube::me().ok()?;
    let path = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}");
    // The smallest that is sharp in a small circle on any screen, and otherwise whatever there is.
    ["Image96", "Image192", "Image64", "Image448"].iter().filter_map(|n| crate::util::reg_text(HKEY_LOCAL_MACHINE, &path, n)).find(|p| std::path::Path::new(p).is_file())
}
fn sleeps(c: &SYSTEM_POWER_CAPABILITIES) -> bool {
    c.SystemS1 || c.SystemS2 || c.SystemS3 || c.AoAc
}
fn hibernates(c: &SYSTEM_POWER_CAPABILITIES) -> bool {
    // The small file is only good for a fast start.
    const REDUCED: u8 = 1;
    c.SystemS4 && c.HiberFilePresent && c.HiberFileType != REDUCED
}
/// Whether the computer sleeps in Modern Standby. Such a one refuses to be suspended: it sleeps as soon as its screens are off.
fn modern(c: &SYSTEM_POWER_CAPABILITIES) -> bool {
    c.AoAc && !c.SystemS3
}

pub fn lock() {
    unsafe {
        let _ = LockWorkStation();
    }
}
/// Leave everything running and let go of the screen: over there the window closes, and here somebody else can sign in.
pub fn let_go() -> bool {
    unsafe { WTSDisconnectSession(None, WTS_CURRENT_SESSION, false) }.is_ok()
}
fn allow() -> Result<()> {
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t)?;
        let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid)?;
        p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let r = AdjustTokenPrivileges(t, false, Some(&p), 0, None, None);
        let _ = CloseHandle(t);
        r
    }
}
pub fn sleep() {
    std::thread::spawn(|| unsafe {
        let _ = allow();
        let mut c = SYSTEM_POWER_CAPABILITIES::default();
        if !(GetPwrCapabilities(&mut c) && modern(&c)) {
            SetSuspendState(false, false, false);
            return;
        }
        // The hand is still on the mouse, and moving it would switch the screens on again.
        std::thread::sleep(std::time::Duration::from_millis(700));
        // Any window that leaves the answer to Windows will do.
        if let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) {
            SendMessageW(h, WM_SYSCOMMAND, Some(WPARAM(SC_MONITORPOWER as usize)), Some(LPARAM(2)));
            let _ = DestroyWindow(h);
        }
    });
}
pub fn hibernate() {
    std::thread::spawn(|| unsafe {
        let _ = allow();
        SetSuspendState(true, false, false)
    });
}
/// All of these say whether Windows has begun with it. They ask other processes, so not on the thread of the interface.
fn leave(how: EXIT_WINDOWS_FLAGS) -> bool {
    let _ = allow();
    unsafe { ExitWindowsEx(how, SHTDN_REASON_FLAG_PLANNED) }.is_ok()
}
pub fn sign_out() -> bool {
    leave(EWX_LOGOFF)
}
/// With `recovery`, Windows shows its recovery options before it starts again.
pub fn restart(recovery: bool) -> bool {
    leave(starts_again(recovery, reopens()))
}
/// "Automatically save my restartable apps and restart them when I sign back in", among the sign-in options of Windows. It is off until
/// somebody switches it on.
fn reopens() -> bool {
    reg_u32(HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon", "RestartApps") == Some(1)
}
fn starts_again(recovery: bool, reopen: bool) -> EXIT_WINDOWS_FLAGS {
    let none = EXIT_WINDOWS_FLAGS(0);
    EWX_REBOOT | if reopen { EWX_RESTARTAPPS } else { none } | if recovery { EWX_BOOTOPTIONS } else { none }
}
fn installs(again: bool, reopen: bool) -> SHUTDOWN_FLAGS {
    SHUTDOWN_INSTALL_UPDATES
        | match (again, reopen) {
            (true, true) => SHUTDOWN_RESTART | SHUTDOWN_RESTARTAPPS,
            (true, false) => SHUTDOWN_RESTART,
            _ => SHUTDOWN_POWEROFF,
        }
}
pub fn shut_down() -> bool {
    leave(EWX_POWEROFF | EWX_HYBRID_SHUTDOWN)
}
/// Install what waits, then start again or switch off.
pub fn update(again: bool) -> bool {
    let _ = allow();
    let how = installs(again, reopens());
    let done = unsafe { InitiateShutdownW(PCWSTR::null(), PCWSTR::null(), 0, how, SHTDN_REASON_FLAG_PLANNED) };
    // It refuses while somebody else is signed in. The other way Windows asks about them, and updates are installed at the next start.
    done == ERROR_SUCCESS.0 || if again { restart(false) } else { shut_down() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_computer_can_do() {
        let none = SYSTEM_POWER_CAPABILITIES::default();
        let old = SYSTEM_POWER_CAPABILITIES { SystemS3: true, SystemS4: true, HiberFilePresent: true, HiberFileType: 2, ..none };
        let new = SYSTEM_POWER_CAPABILITIES { AoAc: true, ..none };
        let small = SYSTEM_POWER_CAPABILITIES { HiberFileType: 1, ..old };
        let off = SYSTEM_POWER_CAPABILITIES { HiberFilePresent: false, ..old };
        assert_eq!([none, old, new].map(|c| (sleeps(&c), modern(&c))), [(false, false), (true, false), (true, true)]);
        assert_eq!([none, old, new, small, off].map(|c| hibernates(&c)), [false, true, false, false, false]);
        println!("this one: {:?}, with a picture: {}", can(), portrait().is_some());
    }
    #[test]
    fn programs_only_come_back_if_somebody_wants_that() {
        for recovery in [false, true] {
            assert!(!starts_again(recovery, false).contains(EWX_RESTARTAPPS) && starts_again(recovery, true).contains(EWX_RESTARTAPPS));
            assert_eq!([false, true].map(|r| starts_again(recovery, r).contains(EWX_BOOTOPTIONS)), [recovery; 2]);
            assert!(starts_again(recovery, false).contains(EWX_REBOOT));
        }
        assert_eq!(installs(true, false), SHUTDOWN_INSTALL_UPDATES | SHUTDOWN_RESTART);
        assert_eq!(installs(true, true), SHUTDOWN_INSTALL_UPDATES | SHUTDOWN_RESTART | SHUTDOWN_RESTARTAPPS);
        assert_eq!([false, true].map(|r| installs(false, r)), [SHUTDOWN_INSTALL_UPDATES | SHUTDOWN_POWEROFF; 2]);
    }
    #[test]
    fn who_is_a_person() {
        let all = |v: &[&str]| people(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let services = ["S-1-5-18", "S-1-5-19", "S-1-5-20", "S-1-5-80-123", "S-1-5-82-456"];
        assert_eq!(all(&services), 0);
        assert_eq!(all(&["S-1-5-18", "S-1-5-21-1-2-3-1001", "S-1-12-1-4-5-6-7"]), 2);
        // What is left of a folder that Windows could not open once.
        assert_eq!(all(&["S-1-5-21-1-2-3-1001", "S-1-5-21-1-2-3-1001.bak"]), 1);
    }
}
