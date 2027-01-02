// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Tell a program that its notification was clicked, the way Windows itself does.
//!
//! A program that wants to know registers a class for it and names it beside its id. Windows calls that class with the words the
//! program has put into the notification (`launch`), and so do we. Nothing else is started, no command line is made of it, and who has
//! no such class is not told anything. A program made with Electron rarely writes such words. It is told the name of the notification
//! instead, which is what it goes by.
use crate::util::reg_text;
use smooth_core::toast::{self, Click};
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::{ERROR_NOT_FOUND, ERROR_SUCCESS, PROPERTYKEY};
use windows::Win32::Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::UI::Notifications::INotificationActivationCallback;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};

/// `System.AppUserModel.ToastActivatorCLSID`, which a shortcut in Start carries.
const ACTIVATOR: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 26 };
/// A program that has to start first may take a while. Then its window has to do.
const PATIENCE: Duration = Duration::from_secs(6);

/// The class this sender wants to be told by. The three places are those that are documented for it: beside the id in the registry, on
/// the shortcut in Start, and in the manifest of a package.
pub fn class(aumid: &str) -> Option<GUID> {
    // Whatever looks like a path is no id, and would lead to another key or another item.
    if aumid.is_empty() || aumid.contains(['\\', '/', ':']) {
        return None;
    }
    let key = format!(r"Software\Classes\AppUserModelId\{aumid}");
    let named = || [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| guid(&reg_text(root, &key, "CustomActivator")?));
    let carried = || unsafe {
        let i: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{aumid}")), None).ok()?;
        i.GetCLSID(&ACTIVATOR).ok().filter(|g| *g != GUID::zeroed())
    };
    let packed = || {
        let (family, app) = aumid.split_once('!')?;
        guid(&toast::activator(&std::fs::read_to_string(place(family)?.join("AppxManifest.xml")).ok()?, app)?)
    };
    named().or_else(carried).or_else(packed)
}
fn guid(s: &str) -> Option<GUID> {
    let s = s.trim();
    let whole = if s.starts_with('{') { s.to_string() } else { format!("{{{s}}}") };
    unsafe { CLSIDFromString(&HSTRING::from(whole)).ok() }
}
/// Where a package lies.
fn place(family: &str) -> Option<std::path::PathBuf> {
    unsafe {
        let (family, mut count, mut len) = (HSTRING::from(family), 0, 0);
        let _ = GetPackagesByPackageFamily(&family, &mut count, None, &mut len, None);
        if count == 0 || len == 0 {
            return None;
        }
        let (mut names, mut text) = (vec![PWSTR::null(); count as usize], vec![0u16; len as usize]);
        if GetPackagesByPackageFamily(&family, &mut count, Some(names.as_mut_ptr()), &mut len, Some(PWSTR(text.as_mut_ptr()))) != ERROR_SUCCESS {
            return None;
        }
        let mut n = 0;
        let _ = GetPackagePathByFullName(PCWSTR(names[0].0), &mut n, None);
        let mut path = vec![0u16; n as usize];
        GetPackagePathByFullName(PCWSTR(names[0].0), &mut n, Some(PWSTR(path.as_mut_ptr()))).ok().ok()?;
        Some(String::from_utf16_lossy(path.split(|c| *c == 0).next()?).into())
    }
}

/// Whether this class goes by the names of notifications. Electron writes this about each one that it registers.
fn by_name(class: &GUID) -> bool {
    reg_text(HKEY_CURRENT_USER, &format!(r"Software\Classes\CLSID\{{{class:?}}}"), "").as_deref() == Some("Electron Notification Activator")
}

/// Tell it. Takes as long as the program takes to start. Who would not know what is meant is not asked at all.
pub fn tell(aumid: &str, click: &Click) -> Result<()> {
    let named = matches!(click, Click::Named(_));
    let class = class(aumid).filter(|c| !named || by_name(c)).ok_or(Error::from(ERROR_NOT_FOUND))?;
    unsafe {
        let who: INotificationActivationCallback = CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER)?;
        // The click was ours, and without this its window would stay behind the others.
        let _ = CoAllowSetForegroundWindow(&who, None);
        who.Activate(&HSTRING::from(aumid), &HSTRING::from(click.words()), &[])
    }
}
/// The same on a thread of its own. `then` hears whether the program took it, or `false` if it has said nothing for too long.
pub fn click(aumid: String, what: Click, then: impl FnOnce(bool) + Send + 'static) {
    if crate::util::guest() {
        return then(false);
    }
    crate::util::step_up();
    crate::util::urgent_thread("notification", move || {
        let (tx, rx) = channel();
        crate::util::urgent_thread("notification clicked", move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let _ = tx.send(tell(&aumid, &what).is_ok());
        });
        then(rx.recv_timeout(PATIENCE).unwrap_or(false));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// With a class of our own that exists only while this runs, and that starts nothing.
    #[test]
    fn only_electron_goes_by_names() {
        const CLASS: GUID = GUID::from_u128(0x5b1f6c0e_7d0b_4a4e_9d2c_b0773c5a1e90);
        let key = format!(r"Software\Classes\CLSID\{{{CLASS:?}}}");
        struct Gone(String);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = unsafe { windows::Win32::System::Registry::RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&self.0)) };
            }
        }
        let _gone = Gone(key.clone());
        assert!(!by_name(&CLASS), "it is not there");
        crate::util::reg_set_text(HKEY_CURRENT_USER, &key, "", "Some Other Activator").unwrap();
        assert!(!by_name(&CLASS));
        crate::util::reg_set_text(HKEY_CURRENT_USER, &key, "", "Electron Notification Activator").unwrap();
        assert!(by_name(&CLASS));
    }
}
