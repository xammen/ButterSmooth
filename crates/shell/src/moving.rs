// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Until 0.1.0 this program was `smooth.exe` in `Programs\Smooth`, and Windows knew it by that name. What it left outside its data folder
//! is followed here: this copy takes its place, and the old entries and files go, so that nothing starts twice.
//!
//! All of that can be the program it was made from as well, which has the very same names. So nothing is touched before the file it leads
//! to has said that it is ours (`before::ours`). Each step can be done again at any time: what is still in use goes with a later start.
use crate::{heir, install, win};
use smooth_core::{store, BEFORE, NAME};
use smooth_platform::{apps, before, tube, util};
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// Where all of it is.
struct Places {
    root: HKEY,
    /// `Programs\Smooth`.
    programs: PathBuf,
    /// The start menu.
    menu: PathBuf,
    /// This program, as Windows is to start it.
    exe: PathBuf,
}
impl Places {
    fn real() -> Places {
        let new = install::installed();
        Places {
            root: HKEY_CURRENT_USER,
            programs: new.parent().map(|p| p.with_file_name(BEFORE)).unwrap_or_default(),
            menu: install::shortcut().parent().map(Path::to_path_buf).unwrap_or_default(),
            // The one that stays, if there is one, and not a download that will be deleted.
            exe: if new.is_file() { new } else { std::env::current_exe().unwrap_or_default() },
        }
    }
    fn program(&self) -> PathBuf {
        self.programs.join("smooth.exe")
    }
    /// This copy starts with Windows if that one did.
    fn autostart(&self) {
        let Some(command) = util::reg_text(self.root, install::RUN, BEFORE) else { return };
        if !install::startup_target(&command).is_some_and(before::ours) {
            return;
        }
        let off = install::switched_off(self.root, BEFORE);
        if !off && util::reg_text(self.root, install::RUN, NAME).is_none() && util::reg_set_text(self.root, install::RUN, NAME, &format!("\"{}\"", self.exe.display())).is_err() {
            return;
        }
        for key in [install::RUN, install::APPROVED] {
            util::reg_delete(self.root, key, BEFORE);
        }
    }
    /// Windows says nothing when the program it is to start has been moved or deleted. This copy takes its place then. One that is still
    /// there stays, and so does whatever else somebody has written there.
    fn repair(&self) {
        let gone = util::reg_text(self.root, install::RUN, NAME).is_some_and(|c| install::startup_target(&c).is_some_and(|p| !p.is_file()));
        if gone && !install::switched_off(self.root, NAME) && self.exe.is_file() {
            let _ = util::reg_set_text(self.root, install::RUN, NAME, &format!("\"{}\"", self.exe.display()));
        }
    }
    /// Its shortcuts, its place in *Installed apps*, and last the program, by which all others are known.
    fn installed(&self) {
        // The name in between was only ever ours.
        let _ = std::fs::remove_file(self.menu.join("BetterSmooth.lnk"));
        if util::reg_text(self.root, &format!(r"{UNINSTALL}\{NAME}"), "DisplayName").is_none() {
            // It is the one that is installed, and this one is not.
            return;
        }
        let link = self.menu.join("Smooth.lnk");
        if link.is_file() && apps::link_target(&link.to_string_lossy()).is_some_and(|t| before::ours(t.as_ref())) {
            let _ = std::fs::remove_file(link);
        }
        let old = format!(r"{UNINSTALL}\{BEFORE}");
        if util::reg_text(self.root, &old, "DisplayName").is_some_and(|n| n == NAME) {
            util::reg_delete_tree(self.root, &old);
        }
        let files = std::fs::read_dir(&self.programs).into_iter().flatten().flatten().map(|e| e.path());
        for f in files.filter(|f| is_program(f) && before::ours(f)) {
            // Its guard may still be there, for as long as copies follow each other.
            let _ = std::fs::remove_file(f);
        }
        // Only if nothing else is in it.
        let _ = std::fs::remove_dir(&self.programs);
    }
}
/// `smooth.exe`, and what updates have made of it.
fn is_program(f: &Path) -> bool {
    let name = f.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let part = name.strip_prefix("smooth").and_then(|n| n.strip_suffix(".exe"));
    part.is_some_and(|p| matches!(p, "" | ".new") || p.strip_prefix(".old").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())))
}

/// A version from before 0.1.0 is installed, and this copy lies wherever it was downloaded to: it goes where it belongs, and that one
/// is started. `true`: this one is done.
pub fn house(first: &str) -> bool {
    let (from, to) = (std::env::current_exe().unwrap_or_default(), install::installed());
    if to.exists() || !before::ours(&Places::real().program()) || win::original() {
        return false;
    }
    let how: &[&str] = if first == heir::TAKE_OVER || win::earlier() { &[heir::TAKE_OVER] } else { &[] };
    // If not, it does its work from here.
    install::settle(&from, &to).is_ok() && Command::new(&to).args(how).spawn().is_ok()
}
/// What has to be right before the settings show it, and the rest a moment later.
pub fn entries() {
    Places::real().autostart();
    if !install::borrowed() {
        Places::real().repair();
    }
    util::thread("moving", rest);
}
pub fn rest() {
    if util::guest() {
        return;
    }
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if tube::leads_back(HKEY_CURRENT_USER) {
        let _ = crate::tube::put_files();
    }
    install::claude_follows();
    Places::real().installed();
}
/// The user wants everything gone. The folder from before 0.1.0 is one of them, but only if it was ours and not that of the program this
/// was made from, which never wrote this word.
pub fn forget_earlier_data() {
    let dir = before::dir();
    let note: serde_json::Value = store::load(&dir.join("update.json"));
    if dir != util::data_dir() && note.get("hushed").is_some() {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegCloseKey, RegLoadAppKeyW, KEY_ALL_ACCESS};

    const OURS: &str = "MZ api.github.com/repos/xammen/ButterSmooth/releases";
    const THEIRS: &str = "MZ api.github.com/repos/fursonek/smooth/releases";

    /// A computer of our own: a registry in a file, and folders.
    struct Computer(Places, PathBuf);
    impl Computer {
        fn new(name: &str, program: &str) -> Computer {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let base = std::env::temp_dir().join(format!("buttersmooth-moving-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            let p = Places { root: HKEY::default(), programs: base.join(r"Programs\Smooth"), menu: base.join("menu"), exe: base.join(r"Programs\ButterSmooth\ButterSmooth.exe") };
            for d in [&p.programs, &p.menu, &p.exe.parent().unwrap().to_path_buf()] {
                fs::create_dir_all(d).unwrap();
            }
            let mut root = HKEY::default();
            unsafe { RegLoadAppKeyW(&HSTRING::from(base.join("hive").as_os_str()), &mut root, KEY_ALL_ACCESS.0, 0, None) }.ok().unwrap();
            let c = Computer(Places { root, ..p }, base);
            fs::write(c.0.program(), program).unwrap();
            fs::write(&c.0.exe, OURS).unwrap();
            c.set(install::RUN, BEFORE, &format!("\"{}\"", c.0.program().display()));
            let name = if program == OURS { NAME } else { BEFORE };
            c.set(&format!(r"{UNINSTALL}\{BEFORE}"), "DisplayName", name);
            apps::write_link(&c.0.menu.join("Smooth.lnk"), &c.0.program().to_string_lossy(), "", "").unwrap();
            c
        }
        fn set(&self, key: &str, name: &str, value: &str) {
            util::reg_set_text(self.0.root, key, name, value).unwrap();
        }
        fn get(&self, key: &str, name: &str) -> Option<String> {
            util::reg_text(self.0.root, key, name)
        }
        fn is_installed(&self) {
            self.set(&format!(r"{UNINSTALL}\{NAME}"), "DisplayName", NAME);
        }
        fn move_over(&self) {
            self.0.autostart();
            self.0.installed();
        }
    }
    impl Drop for Computer {
        fn drop(&mut self) {
            unsafe { _ = RegCloseKey(self.0.root) };
            let _ = fs::remove_dir_all(&self.1);
        }
    }

    #[test]
    fn our_own_earlier_version_goes() {
        let c = Computer::new("own", OURS);
        fs::write(c.0.programs.join("smooth.old2.exe"), OURS).unwrap();
        c.is_installed();
        for _ in 0..2 {
            c.move_over();
            assert_eq!(c.get(install::RUN, NAME), Some(format!("\"{}\"", c.0.exe.display())));
            assert_eq!((c.get(install::RUN, BEFORE), c.get(&format!(r"{UNINSTALL}\{BEFORE}"), "DisplayName")), (None, None), "nothing starts twice");
            assert!(!c.0.programs.exists() && !c.0.menu.join("Smooth.lnk").exists() && c.0.exe.exists());
        }
    }
    #[test]
    fn an_entry_that_leads_nowhere_leads_here_again() {
        let c = Computer::new("nowhere", OURS);
        let after = |entry: &str| {
            c.set(install::RUN, NAME, entry);
            c.0.repair();
            c.get(install::RUN, NAME).unwrap()
        };
        let (here, gone) = (format!("\"{}\"", c.0.exe.display()), format!("\"{}\"", c.1.join("gone.exe").display()));
        let other = format!("\"{}\"", c.0.program().display());
        assert_eq!(after(&gone), here);
        assert_eq!(after(&other), other, "another copy that is there");
        assert_eq!(after("cmd /c something"), "cmd /c something");
        util::reg_delete(c.0.root, install::RUN, NAME);
        c.0.repair();
        assert_eq!(c.get(install::RUN, NAME), None, "never switched on by itself");
    }
    #[test]
    fn the_program_it_was_made_from_stays_whole() {
        let c = Computer::new("original", THEIRS);
        c.is_installed();
        c.move_over();
        assert_eq!(c.get(install::RUN, NAME), None);
        assert!(c.get(install::RUN, BEFORE).is_some() && c.get(&format!(r"{UNINSTALL}\{BEFORE}"), "DisplayName").is_some());
        assert!(c.0.program().exists() && c.0.menu.join("Smooth.lnk").exists());
    }
    /// Whoever only starts the downloaded file keeps the installed one, but not two that start with Windows.
    #[test]
    fn as_long_as_this_one_is_not_installed_the_other_one_is() {
        let c = Computer::new("loose", OURS);
        c.move_over();
        assert!(c.get(install::RUN, BEFORE).is_none() && c.get(install::RUN, NAME).is_some());
        assert!(c.0.program().exists() && c.get(&format!(r"{UNINSTALL}\{BEFORE}"), "DisplayName").is_some());
    }
    #[test]
    fn what_is_in_use_or_not_ours_waits() {
        use std::os::windows::fs::OpenOptionsExt;
        let c = Computer::new("busy", OURS);
        c.is_installed();
        fs::write(c.0.programs.join("notes.txt"), "mine").unwrap();
        fs::write(c.0.programs.join("smooth.old.exe"), THEIRS).unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(c.0.program()).unwrap();
        c.move_over();
        assert!(c.0.program().exists());
        drop(held);
        c.move_over();
        assert!(!c.0.program().exists() && c.0.programs.join("notes.txt").exists() && c.0.programs.join("smooth.old.exe").exists());
    }
    #[test]
    fn what_it_is_called() {
        for yes in ["smooth.exe", "Smooth.old.exe", "smooth.new.exe", "smooth.old3.exe"] {
            assert!(is_program(Path::new(yes)), "{yes}");
        }
        for no in ["smooth.txt", "smoothie.exe", "ButterSmooth.exe", "smooth.oldest.exe", "smooth (1).exe"] {
            assert!(!is_program(Path::new(no)), "{no}");
        }
    }
}
