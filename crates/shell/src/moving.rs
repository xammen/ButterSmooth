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
    /// This program, as Windows is to start it: the installed one. A download may be gone tomorrow.
    exe: Option<PathBuf>,
}
impl Places {
    fn real() -> Places {
        let new = install::installed();
        Places {
            root: HKEY_CURRENT_USER,
            programs: new.parent().map(|p| p.with_file_name(BEFORE)).unwrap_or_default(),
            menu: install::shortcut().parent().map(Path::to_path_buf).unwrap_or_default(),
            exe: new.is_file().then_some(new),
        }
    }
    fn program(&self) -> PathBuf {
        self.programs.join("smooth.exe")
    }
    /// This one starts with Windows if that one did, as soon as it is installed.
    fn autostart(&self) {
        let Some(command) = util::reg_text(self.root, install::RUN, BEFORE) else { return };
        if !install::startup_target(&command).is_some_and(before::ours) {
            return;
        }
        if !install::switched_off(self.root, BEFORE) && !install::switched_off(self.root, NAME) && util::reg_text(self.root, install::RUN, NAME).is_none() {
            let Some(exe) = &self.exe else { return };
            if install::start_with_windows(self.root, Some(exe)).is_err() {
                return;
            }
        }
        for key in [install::RUN, install::APPROVED] {
            util::reg_delete(self.root, key, BEFORE);
        }
    }
    /// Windows says nothing when the program it is to start has been moved or deleted. The installed one takes its place then, and without
    /// one the entry goes. One that is still there stays, and so does whatever else somebody has written there.
    fn repair(&self) {
        let dead = |c: String| install::is_ours(&c) && install::startup_target(&c).is_some_and(gone);
        // Task Manager keeps its word. An entry that is switched off starts nothing, wherever it leads, and without it nobody would know that.
        if !install::switched_off(self.root, NAME) && util::reg_text(self.root, install::RUN, NAME).is_some_and(dead) {
            let _ = install::start_with_windows(self.root, self.exe.as_deref());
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
/// The file is not there, but where it was is. On a drive that is not plugged in now it may well be.
fn gone(p: &Path) -> bool {
    !p.is_file() && p.ancestors().last().is_some_and(Path::is_dir)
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
            let p = Places { root: HKEY::default(), programs: base.join(r"Programs\Smooth"), menu: base.join("menu"), exe: Some(base.join(r"Programs\ButterSmooth\ButterSmooth.exe")) };
            for d in [&p.programs, &p.menu, &p.exe.as_ref().unwrap().parent().unwrap().to_path_buf()] {
                fs::create_dir_all(d).unwrap();
            }
            let mut root = HKEY::default();
            unsafe { RegLoadAppKeyW(&HSTRING::from(base.join("hive").as_os_str()), &mut root, KEY_ALL_ACCESS.0, 0, None) }.ok().unwrap();
            let c = Computer(Places { root, ..p }, base);
            fs::write(c.0.program(), program).unwrap();
            fs::write(c.exe(), OURS).unwrap();
            c.set(install::RUN, BEFORE, &format!("\"{}\"", c.0.program().display()));
            let name = if program == OURS { NAME } else { BEFORE };
            c.set(&format!(r"{UNINSTALL}\{BEFORE}"), "DisplayName", name);
            apps::write_link(&c.0.menu.join("Smooth.lnk"), &c.0.program().to_string_lossy(), "", "").unwrap();
            c
        }
        fn exe(&self) -> &Path {
            self.0.exe.as_deref().unwrap()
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
            assert_eq!(c.get(install::RUN, NAME), Some(format!("\"{}\"", c.exe().display())));
            assert_eq!((c.get(install::RUN, BEFORE), c.get(&format!(r"{UNINSTALL}\{BEFORE}"), "DisplayName")), (None, None), "nothing starts twice");
            assert!(!c.0.programs.exists() && !c.0.menu.join("Smooth.lnk").exists() && c.exe().exists());
        }
    }
    #[test]
    fn an_entry_that_leads_nowhere_leads_to_the_installed_one() {
        let c = Computer::new("nowhere", OURS);
        let after = |entry: &str| {
            c.set(install::RUN, NAME, entry);
            c.0.repair();
            c.get(install::RUN, NAME).unwrap()
        };
        let (here, gone) = (format!("\"{}\"", c.exe().display()), format!("\"{}\"", c.1.join("ButterSmooth.exe").display()));
        let other = format!("\"{}\"", c.0.program().display());
        assert_eq!(after(&gone), here);
        assert_eq!(after(&other), other, "another copy that is there");
        assert_eq!(after("cmd /c something"), "cmd /c something");
        for own in [format!("\"{}\"", c.1.join("my starter.exe").display()), format!("{gone} --try"), format!("\"C:\\Windows\\nothing.exe\" {gone}")] {
            assert_eq!(after(&own), own, "somebody has written that themselves");
        }
        let unplugged = ('D'..='Z').map(|d| format!(r"{d}:\")).find(|d| !Path::new(d).exists()).map(|d| format!("\"{d}ButterSmooth.exe\""));
        if let Some(there) = unplugged {
            assert_eq!(after(&there), there, "its drive may come back");
        }
        util::reg_set_u32(c.0.root, install::APPROVED, NAME, 3).unwrap();
        assert_eq!(after(&gone), gone, "somebody has switched it off");
        assert!(install::switched_off(c.0.root, NAME));
        util::reg_delete(c.0.root, install::APPROVED, NAME);
        util::reg_delete(c.0.root, install::RUN, NAME);
        c.0.repair();
        assert_eq!(c.get(install::RUN, NAME), None, "never switched on by itself");
    }
    /// What 0.1.0 wrote for a file in Downloads that is not there any more.
    #[test]
    fn without_an_installed_one_a_dead_entry_goes() {
        let mut c = Computer::new("dead", OURS);
        c.0.exe = None;
        let there = format!("\"{}\"", c.0.program().display());
        c.set(install::RUN, NAME, &there);
        c.0.repair();
        assert_eq!(c.get(install::RUN, NAME), Some(there), "a download that is still there goes on as it did");
        let dead = format!("\"{}\"", c.1.join("Downloads").join("ButterSmooth.exe").display());
        c.set(install::RUN, NAME, &dead);
        c.0.repair();
        assert_eq!(c.get(install::RUN, NAME), None);
        c.set(install::RUN, NAME, &dead);
        util::reg_set_u32(c.0.root, install::APPROVED, NAME, 3).unwrap();
        c.0.repair();
        assert_eq!((c.get(install::RUN, NAME), install::switched_off(c.0.root, NAME)), (Some(dead), true), "off stays off");
    }
    /// When it is installed, our own entry comes along, and only that one.
    #[test]
    fn an_entry_follows_the_installed_one() {
        let c = Computer::new("follows", OURS);
        let here = format!("\"{}\"", c.exe().display());
        let after = |entry: &str| {
            c.set(install::RUN, NAME, entry);
            install::leads_to(c.0.root, c.exe()).unwrap();
            c.get(install::RUN, NAME).unwrap()
        };
        util::reg_set_u32(c.0.root, install::APPROVED, NAME, 3).unwrap();
        // The download may have any name while it is there.
        let there = c.1.join("bar.exe");
        fs::write(&there, OURS).unwrap();
        assert_eq!(after(&format!("\"{}\"", there.display())), here);
        assert_eq!(after(&format!("\"{}\"", c.1.join("ButterSmooth (1).exe").display())), here);
        fs::write(&there, THEIRS).unwrap();
        for own in [format!("\"{}\"", there.display()), format!("{here} --try"), "cmd /c something".into()] {
            assert_eq!(after(&own), own);
            install::starts_no_more(c.0.root).unwrap();
            assert_eq!(c.get(install::RUN, NAME), Some(own), "it stays when the program goes");
        }
        assert!(install::switched_off(c.0.root, NAME), "off stays off");
        // The welcome switches it on unasked only where nobody has said anything.
        assert!(!install::undecided(c.0.root));
        util::reg_delete(c.0.root, install::APPROVED, NAME);
        assert!(!install::undecided(c.0.root), "a command of their own");
        c.set(install::RUN, NAME, &here);
        assert!(install::undecided(c.0.root));
        util::reg_delete(c.0.root, install::RUN, NAME);
        assert!(install::undecided(c.0.root));
        install::leads_to(c.0.root, c.exe()).unwrap();
        assert_eq!(c.get(install::RUN, NAME), None);
    }
    #[test]
    fn only_what_is_installed_starts_with_windows() {
        let c = Computer::new("starts", OURS);
        let (root, exe) = (c.0.root, c.exe().to_path_buf());
        install::start_with_windows(root, Some(&exe)).unwrap();
        assert_eq!(c.get(install::RUN, NAME), Some(format!("\"{}\"", exe.display())));
        install::start_with_windows(root, None).unwrap();
        assert_eq!(c.get(install::RUN, NAME), None);
        install::start_with_windows(root, Some(&exe)).unwrap();
        util::reg_set_u32(root, install::APPROVED, NAME, 3).unwrap();
        install::starts_no_more(root).unwrap();
        assert!(c.get(install::RUN, NAME).is_none() && !install::switched_off(root, NAME), "its own goes with it");
        fs::remove_file(&exe).unwrap();
        assert!(install::start_with_windows(root, Some(&exe)).is_err());
        assert_eq!(c.get(install::RUN, NAME), None, "nothing is written that leads nowhere");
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
    /// Whoever only starts the downloaded file keeps the installed one, and it goes on starting with Windows until this one can.
    #[test]
    fn as_long_as_this_one_is_not_installed_the_other_one_is() {
        let mut c = Computer::new("loose", OURS);
        let exe = c.0.exe.take();
        c.move_over();
        assert!(c.get(install::RUN, BEFORE).is_some() && c.get(install::RUN, NAME).is_none());
        c.0.exe = exe;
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
