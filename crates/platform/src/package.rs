// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Whether this program came as a package, from the Microsoft Store. Windows then installs, updates and removes it, starts it with the
//! computer by an entry in its manifest, and keeps what it writes to AppData and to the registry apart from everybody else's. What has to be
//! different there asks here. The manifest is in `tools/store`.
//!
//! A test and a debug build may pretend, with `SMOOTH_PACKAGE=<a family name>`: nothing here can be installed just to try something out. What
//! Windows does for a real package only is then done by a file in the data folder, or not at all.
use crate::util;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::{h, HSTRING, PWSTR};
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::{GetCurrentPackageFamilyName, PACKAGE_FAMILY_NAME_MAX_LENGTH};

/// What the manifest calls the program in the package, and the entry that starts it with Windows. A test compares them.
const APP: &str = "ButterSmooth";
const ALIAS: &str = "ButterSmooth.exe";

/// The name of the package without its version, which stays the same with every update. `None`: a file like any other.
pub fn family() -> Option<&'static str> {
    static FAMILY: OnceLock<Option<String>> = OnceLock::new();
    let ask = || {
        let mut b = [0u16; PACKAGE_FAMILY_NAME_MAX_LENGTH as usize + 1];
        let mut n = b.len() as u32;
        let found = unsafe { GetCurrentPackageFamilyName(&mut n, Some(PWSTR(b.as_mut_ptr()))) } == ERROR_SUCCESS;
        // The length counts the zero at the end.
        found.then(|| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)])).or_else(pretended)
    };
    FAMILY.get_or_init(ask).as_deref()
}
pub fn inside() -> bool {
    family().is_some()
}
fn pretended() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("SMOOTH_PACKAGE").ok().filter(|f| !f.is_empty())
}
pub(crate) fn pretends() -> bool {
    cfg!(debug_assertions) && std::env::var_os("SMOOTH_PACKAGE").is_some()
}

/// Where a package keeps its data: under a real name, so that others find it as well, such as whoever opens the folder from the settings.
///
/// Not in `LocalCache\Local`, where Windows puts what a package writes to AppData. Whatever lies there hides the file of the same name in AppData
/// from the package: it would read its own settings where it looks for those of the version beside it. No name in AppData leads here, Windows
/// removes it with the package, and no backup takes it along.
pub(crate) fn home(local: &Path, family: &str) -> PathBuf {
    local.join("Packages").join(family).join("LocalCache").join(smooth_core::NAME)
}
/// The data folder of the version that is a file like any other, seen from the package. `None` outside of one, and where somebody has chosen
/// a folder: that is a program of its own. `SMOOTH_NEIGHBOUR` says it for those who pretend.
pub fn neighbour() -> Option<PathBuf> {
    family()?;
    if pretends() {
        return std::env::var_os("SMOOTH_NEIGHBOUR").map(PathBuf::from);
    }
    (!util::chosen()).then(|| util::local().join(smooth_core::NAME))
}

/// How Windows starts this program: `shell:AppsFolder\` and this.
pub fn app_id() -> Option<String> {
    family().map(|f| format!("{f}!{APP}"))
}
/// The name under which other programs can start it. The file itself lies where only Windows may start it, and moves with each update.
pub fn alias() -> Option<PathBuf> {
    inside().then(|| util::local().join(r"Microsoft\WindowsApps").join(ALIAS))
}

/// Whether it starts with Windows, and who decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Starts {
    Yes,
    No,
    /// Somebody has switched it off in the settings of Windows or in the Task Manager. Only there it can be switched on again.
    Forbidden,
    /// Their administrator says so.
    Decided(bool),
}
impl Starts {
    pub fn on(self) -> bool {
        matches!(self, Starts::Yes | Starts::Decided(true))
    }
    fn of(s: StartupTaskState) -> Starts {
        match s {
            StartupTaskState::Enabled => Starts::Yes,
            StartupTaskState::DisabledByUser => Starts::Forbidden,
            StartupTaskState::DisabledByPolicy => Starts::Decided(false),
            StartupTaskState::EnabledByPolicy => Starts::Decided(true),
            _ => Starts::No,
        }
    }
}
fn pretended_start() -> PathBuf {
    util::data_dir().join("starts.txt")
}
fn task() -> windows::core::Result<StartupTask> {
    StartupTask::GetAsync(h!("ButterSmooth"))?.join()
}
/// Waits for Windows, so not for the interface.
pub fn starts() -> Starts {
    if pretends() {
        return match std::fs::read_to_string(pretended_start()).as_deref() {
            Ok("yes") => Starts::Yes,
            Ok("forbidden") => Starts::Forbidden,
            _ => Starts::No,
        };
    }
    task().and_then(|t| t.State()).map_or(Starts::No, Starts::of)
}
/// Says what has become of it. Windows does not ask the user again: whoever comes here has said so in our settings.
pub fn set_starts(on: bool) -> windows::core::Result<Starts> {
    if pretends() {
        if starts() != Starts::Forbidden {
            std::fs::create_dir_all(util::data_dir())?;
            std::fs::write(pretended_start(), if on { "yes" } else { "no" })?;
        }
        return Ok(starts());
    }
    let t = task()?;
    if on {
        return Ok(Starts::of(t.RequestEnableAsync()?.join()?));
    }
    t.Disable()?;
    Ok(Starts::of(t.State()?))
}

/// The page of Windows where programs are removed, and the one that says which may start with it.
pub const INSTALLED: &str = "ms-settings:appsfeatures";
pub const STARTUP: &str = "ms-settings:startupapps";
/// Where the Store looks for new versions.
pub const UPDATES: &str = "ms-windows-store://downloadsandupdates";

/// Start it anew by its name in the package, with these arguments. A program from a package that is started any other way with the rights of
/// somebody else is none: it would not know its own data.
pub(crate) fn activate(args: &str) -> windows::core::Result<u32> {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{ApplicationActivationManager, IApplicationActivationManager, AO_NONE};
    let id = app_id().ok_or_else(windows::core::Error::empty)?;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
        m.ActivateApplication(&HSTRING::from(id), &HSTRING::from(args), AO_NONE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_test_is_no_package() {
        assert!(family().is_none() && !inside() && neighbour().is_none() && app_id().is_none() && alias().is_none());
    }
    #[test]
    fn its_data_hide_nothing_of_the_version_beside_it() {
        let local = Path::new(r"C:\Users\Me\AppData\Local");
        let p = home(local, "Somebody.ButterSmooth_0123456789abc");
        assert_eq!(p, Path::new(r"C:\Users\Me\AppData\Local\Packages\Somebody.ButterSmooth_0123456789abc\LocalCache\ButterSmooth"));
        // What a package finds first when it says a name in AppData. A real one has shown it: with a folder of ours there it read that one.
        let first = |name: &str| local.join(r"Packages\Somebody.ButterSmooth_0123456789abc\LocalCache\Local").join(name);
        for theirs in [smooth_core::NAME, smooth_core::BEFORE] {
            assert!(!p.starts_with(first(theirs)) && !first(theirs).starts_with(&p), "{theirs}");
        }
        assert!(!p.starts_with(local.join(r"Packages\Somebody.ButterSmooth_0123456789abc\LocalCache\Roaming")));
    }
    #[test]
    fn the_manifest_uses_the_same_names() {
        let m = include_str!("../../../tools/store/AppxManifest.xml");
        for name in [format!("Application Id=\"{APP}\""), format!("TaskId=\"{APP}\""), format!("Alias=\"{ALIAS}\"")] {
            assert!(m.contains(&name), "{name}");
        }
    }
    #[test]
    fn only_windows_can_allow_again_what_was_forbidden_there() {
        let of = |s| (Starts::of(s), Starts::of(s).on());
        assert_eq!(of(StartupTaskState::Enabled), (Starts::Yes, true));
        assert_eq!(of(StartupTaskState::Disabled), (Starts::No, false));
        assert_eq!(of(StartupTaskState::DisabledByUser), (Starts::Forbidden, false));
        assert_eq!(of(StartupTaskState::EnabledByPolicy), (Starts::Decided(true), true));
    }
}
