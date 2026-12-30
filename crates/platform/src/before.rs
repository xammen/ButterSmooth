// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Before 0.1.0 this program went by the names of the one it was made from: its folder, its windows, its keys. Those names are here
//! and nowhere else. They are needed for two things: to take over from a copy that still has them, and to bring along what it kept.
//!
//! What it kept is copied and never moved. All of it is made ready beside the new folder, compared with what it was copied from, and
//! only then given its name, in one step. Whatever interrupts that, the next start begins again, and the old folder is as it was.
use crate::{package, secret, util};
use smooth_core::release::{self, Memory, Version};
use smooth_core::store;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::{w, PCWSTR};

/// The window that hears about the system, and what it was told: open the settings, end, and all of the hand-over.
pub const HOST: PCWSTR = w!("SmoothShellHost");
pub const CALL: PCWSTR = w!("SmoothShellCall");
pub const FOLLOW: PCWSTR = w!("SmoothShellFollow");
/// Its tray: the mark on the window, and the message that asks for all icons.
pub(crate) const TRAY: PCWSTR = w!("SmoothTray");
pub(crate) const TRAY_FOLLOWS: PCWSTR = w!("SmoothTrayHandover");
/// Its guard, which keeps the strips and stays when the program goes.
pub(crate) const KEEPER: PCWSTR = w!("SmoothKeeper");
pub(crate) const OWNER: PCWSTR = w!("SmoothOwner");
/// The mark on a taskbar of Windows that it has made see-through.
pub(crate) const VEILED: PCWSTR = w!("SmoothVeiled");
pub(crate) fn keepers() -> String {
    format!("SmoothKeeper-{:016x}", fingerprint())
}
pub(crate) fn strips() -> String {
    format!("SmoothStrip-{:016x}", fingerprint())
}
/// Held for as long as a copy runs.
pub fn lock() -> String {
    format!("Local\\SmoothShell-{:016x}", fingerprint())
}
fn fingerprint() -> u64 {
    crate::keeper::fingerprint_of(&dir())
}
/// Its keys in the Credential Manager, as far as we have the same.
const KEYS: [&str; 4] = ["Chat/", "Discord/", "IMAP/", "Spotify/"];

/// Where it kept its data. A folder somebody has chosen is the same one now, and a package has never had another name.
pub fn dir() -> PathBuf {
    if let Some(n) = package::neighbour() {
        return n.with_file_name(smooth_core::BEFORE);
    }
    let now = util::data_dir();
    if util::chosen() {
        return now;
    }
    now.with_file_name(smooth_core::BEFORE)
}

/// Whether this file is an earlier or a later version of this program, and not the one it was made from: the address of our own updates
/// is in it.
pub fn ours(exe: &Path) -> bool {
    let small = |f: &fs::File| f.metadata().is_ok_and(|m| m.is_file() && m.len() <= release::LARGEST);
    let mut b = vec![];
    fs::File::open(exe).is_ok_and(|mut f| small(&f) && f.read_to_end(&mut b).is_ok()) && release::ours(&b)
}

/// What is there says that a copy has been in use.
const USED: [&str; 3] = ["config.toml", "update.json", "bar.bin"];
/// Written last, so where it is, all of it is.
const LAST: &str = "update.json";

/// What an earlier copy kept, on its way to where it belongs now.
#[derive(Debug, PartialEq)]
pub struct Move {
    from: PathBuf,
    to: PathBuf,
    /// Somebody has asked for it: it takes the place of what is here.
    asked: bool,
}
/// `None`: it is here already, or there never was anything. A package asks first, see `from_neighbour`.
pub fn pending() -> Option<Move> {
    if package::inside() {
        return None;
    }
    between(dir(), util::data_dir())
}
/// What the package can bring over from the version that is a file like any other, or from one before that.
pub fn from_neighbour() -> Option<Move> {
    let near = package::neighbour()?;
    [dir(), near].into_iter().rev().find(|d| used(d)).map(|from| Move { from, to: util::data_dir(), asked: true })
}
fn used(dir: &Path) -> bool {
    USED.iter().any(|f| dir.join(f).is_file())
}
/// What belongs to the copy over there and not to whoever used it: its notes about the taskbar and the strips, its guard, the extension
/// it has given to a browser, and the program of OpenAI.
const STAYS: [&str; 5] = ["taskbar.txt", "strips.txt", "ButterSmooth guard.exe", "youtube-music", "helper"];
fn between(from: PathBuf, to: PathBuf) -> Option<Move> {
    let last = to.join(LAST);
    let open = if from == to { last.is_file() && !store::load::<Memory>(&last).anew } else { !last.is_file() && used(&from) };
    open.then_some(Move { from, to, asked: false })
}
impl Move {
    /// It had another name then, and its keys are under that.
    pub fn is_old(&self) -> bool {
        self.from.file_name().is_some_and(|n| n == smooth_core::BEFORE)
    }
    fn halfway(&self) -> PathBuf {
        let mut name = self.to.file_name().unwrap_or_default().to_os_string();
        name.push(".moving");
        self.to.with_file_name(name)
    }
    /// Copy most of it while the copy before still runs and has all the time in the world. What changes after that `finish` sees.
    pub fn prepare(&self) -> io::Result<()> {
        if self.from == self.to {
            return Ok(());
        }
        // Left by one that was interrupted, and nobody knows where.
        let half = self.halfway();
        if half.exists() {
            fs::remove_dir_all(&half)?;
        }
        mirror(&self.from, &half, self.stays())
    }
    fn stays(&self) -> &'static [&'static str] {
        if self.asked {
            &STAYS
        } else {
            &[]
        }
    }
    /// Now nobody writes there any more. `keys`: those in the Credential Manager come along too.
    pub fn finish(self, keys: bool) -> io::Result<()> {
        if keys && !KEYS.iter().all(|k| secret::copy_all(&format!("{}/{k}", smooth_core::BEFORE), &format!("{}/{k}", smooth_core::NAME))) {
            return Err(io::Error::other("Windows Credential Manager"));
        }
        // Numbers begin anew under this name, so nothing that was noted about the old ones may count.
        let memory = store::load::<Memory>(&self.from.join(LAST));
        let mut memory = if self.asked && memory.anew { memory } else { memory.renumbered() };
        if memory.first() {
            // The settings say that somebody was here.
            memory.ran = Version::default().to_string();
        }
        if self.from == self.to {
            return store::save(&self.to.join(LAST), &memory);
        }
        let half = self.halfway();
        mirror(&self.from, &half, self.stays())?;
        store::save(&half.join(LAST), &memory)?;
        if !self.to.exists() && patiently(|| fs::rename(&half, &self.to)).is_ok() {
            return Ok(());
        }
        // Something of ours is there already, such as what an assistant said about its limits. That is newer.
        fs::create_dir_all(&self.to)?;
        let mut all: Vec<PathBuf> = fs::read_dir(&half)?.map(|e| e.map(|e| e.path())).collect::<io::Result<_>>()?;
        all.sort_by_key(|p| p.ends_with(LAST));
        for p in all {
            let to = self.to.join(p.file_name().unwrap_or_default());
            if self.asked && to.exists() {
                patiently(|| if to.is_dir() { fs::remove_dir_all(&to) } else { fs::remove_file(&to) })?;
            }
            if !to.exists() {
                patiently(|| fs::rename(&p, &to))?;
            }
        }
        let _ = fs::remove_dir_all(half);
        Ok(())
    }
}
/// Whoever looks for viruses may have a file open for a moment.
fn patiently<T>(mut what: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for ms in [20, 80, 200, 500] {
        if let Ok(t) = what() {
            return Ok(t);
        }
        std::thread::sleep(Duration::from_millis(ms));
    }
    what()
}
/// Make `to` the same as `from`, by copying what is not the same yet. `but`: without these.
fn mirror(from: &Path, to: &Path, but: &[&str]) -> io::Result<()> {
    fs::create_dir_all(to)?;
    let mut names = vec![];
    for e in fs::read_dir(from)? {
        let e = e?;
        let (kind, name) = (e.file_type()?, e.file_name());
        let target = to.join(&name);
        if but.iter().any(|b| name.eq_ignore_ascii_case(b)) {
            continue;
        }
        if kind.is_dir() {
            mirror(&e.path(), &target, &[])?;
        } else if kind.is_file() && !name.to_string_lossy().ends_with(".tmp") {
            patiently(|| copy(&e.path(), &target))?;
        } else {
            continue;
        }
        names.push(name);
    }
    for e in fs::read_dir(to)? {
        let e = e?;
        if !names.contains(&e.file_name()) {
            if e.file_type()?.is_dir() {
                fs::remove_dir_all(e.path())?
            } else {
                fs::remove_file(e.path())?
            }
        }
    }
    Ok(())
}
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let of = |p: &Path| fs::metadata(p).and_then(|m| Ok((m.len(), m.modified()?)));
    let was = match of(from) {
        // Gone since the folder was listed: a file that is swapped in, or one nobody needs any more.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        r => r?,
    };
    // Windows takes the time of a file along when it copies it.
    if of(to).is_ok_and(|t| t == was) {
        return Ok(());
    }
    let writable = |p: &Path| -> io::Result<()> {
        let mut may = fs::metadata(p)?.permissions();
        if may.readonly() {
            // Only Windows is asked here, where this is the one mark a file has and not who may write it.
            #[allow(clippy::permissions_set_readonly_false)]
            may.set_readonly(false);
            fs::set_permissions(p, may)?;
        }
        Ok(())
    };
    // One of an attempt before may have that mark, and Windows copies it along: such a file could neither be written nor replaced.
    if to.exists() {
        writable(to)?;
    }
    fs::copy(from, to)?;
    writable(to)?;
    let f = fs::OpenOptions::new().write(true).open(to)?;
    f.sync_all()?;
    drop(f);
    let (a, b) = (fs::read(from)?, fs::read(to)?);
    // A log goes on while it is being copied.
    if a == b || from.extension().is_some_and(|e| e == "log") && a.starts_with(&b) {
        return Ok(());
    }
    let _ = fs::remove_file(to);
    Err(io::Error::other(format!("{} was not copied as it is", from.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::release::News;

    fn stage(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("buttersmooth-before-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("Smooth")).unwrap();
        (base.join("Smooth"), base.join("ButterSmooth"), base)
    }
    fn put(dir: &Path, all: &[(&str, &str)]) {
        for (name, text) in all {
            let to = dir.join(name);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(to, text).unwrap();
        }
    }
    fn all(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut v = vec![];
        let mut left = vec![dir.to_path_buf()];
        while let Some(d) = left.pop() {
            for e in fs::read_dir(d).unwrap().flatten() {
                match e.file_type().unwrap().is_dir() {
                    true => left.push(e.path()),
                    false => v.push((e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"), fs::read(e.path()).unwrap())),
                }
            }
        }
        v.sort();
        v
    }
    fn without_memory(dir: &Path) -> Vec<(String, Vec<u8>)> {
        all(dir).into_iter().filter(|f| f.0 != LAST).collect()
    }
    const OURS_0_7: &[(&str, &str)] = &[
        ("config.toml", "[bar]\nstyle = \"dock\"\n"),
        ("update.json", r#"{"ran":"0.7.0","told":"0.7.1","failed":"","bad":"0.7.1","from":"0.6.0","unread":true,"when":5,"spoken":2,"pointed":true,"hushed":true}"#),
        ("bar.bin", "smooth bar 1\n"),
        ("taskbar.txt", "2"),
        ("stash.json", "[1]"),
        ("stash/a.png", "picture"),
        ("covers/x/y.jpg", "cover"),
    ];

    #[test]
    fn a_file_nobody_may_write_comes_along() {
        let (from, to, base) = stage("read-only");
        put(&from, OURS_0_7);
        // A picture from a camera or a disc keeps that mark when it is copied.
        let lock = |p: &Path, on: bool| {
            let mut may = fs::metadata(p).unwrap().permissions();
            may.set_readonly(on);
            fs::set_permissions(p, may).unwrap();
        };
        lock(&from.join("covers/x/y.jpg"), true);
        let m = between(from.clone(), to.clone()).unwrap();
        m.prepare().unwrap();
        // It is another one by the time everything is looked at again, and one is gone.
        lock(&from.join("covers/x/y.jpg"), false);
        put(&from, &[("covers/x/y.jpg", "another cover")]);
        lock(&from.join("covers/x/y.jpg"), true);
        m.finish(false).unwrap();
        assert_eq!(without_memory(&to), without_memory(&from));
        lock(&from.join("covers/x/y.jpg"), false);
        let _ = fs::remove_dir_all(base);
    }
    #[test]
    fn from_our_own_earlier_version() {
        let (from, to, base) = stage("own");
        put(&from, OURS_0_7);
        let before = all(&from);
        let m = between(from.clone(), to.clone()).unwrap();
        m.prepare().unwrap();
        assert!(!to.exists(), "nothing has its name before all of it is there");
        // The copy that still runs writes down the last it knows.
        put(&from, &[("stash.json", "[1, 2]"), ("timer.json", "{}")]);
        fs::remove_file(from.join("stash/a.png")).unwrap();
        m.finish(false).unwrap();
        assert_eq!(without_memory(&to), without_memory(&from));
        assert_eq!(all(&from).len(), before.len(), "it is left as it is");
        assert_eq!(fs::read_to_string(from.join(LAST)).unwrap(), OURS_0_7[1].1);
        assert!(!base.join("ButterSmooth.moving").exists());
        // Once.
        assert_eq!(between(from.clone(), to.clone()), None);

        // The numbers of before count for nothing: what is new is told once, and what comes next is offered.
        let mut m: Memory = store::load(&to.join(LAST));
        assert!(!m.first(), "nobody new, so no butter and no questions");
        assert_eq!(m.begin(Version(0, 1, 0), true, 9), Some(News::Updated));
        assert_eq!(m.papers(Version(0, 1, 0)).len(), 1);
        assert!(m.unread && m.seen());
        assert_eq!(m.begin(Version(0, 1, 0), true, 9), None);
        assert!(m.tell(Version(0, 1, 1)) && m.fine(Version(0, 1, 1)) && !m.hushed && m.spoken == 0);
        let _ = fs::remove_dir_all(base);
    }
    /// It had less of this, and maybe no note about versions at all.
    #[test]
    fn from_the_program_this_was_made_from() {
        let (from, to, base) = stage("original");
        put(&from, &[("config.toml", "[bar]"), ("todos.json", "[]")]);
        let before = all(&from);
        between(from.clone(), to.clone()).unwrap().finish(false).unwrap();
        assert_eq!((without_memory(&to), all(&from)), (before.clone(), before));
        let mut m: Memory = store::load(&to.join(LAST));
        assert!(!m.first() && m.begin(Version(0, 1, 0), true, 9) == Some(News::Updated));
        // It may go on being used, and that is no business of ours.
        put(&from, &[("todos.json", "[3]")]);
        assert_eq!(between(from, to.clone()), None);
        assert_eq!(fs::read_to_string(to.join("todos.json")).unwrap(), "[]");
        let _ = fs::remove_dir_all(base);
    }
    #[test]
    fn interrupted_anywhere() {
        // While it was being copied: whatever lies there half done is not believed.
        let (from, to, base) = stage("half");
        put(&from, OURS_0_7);
        put(&base.join("ButterSmooth.moving"), &[("config.toml", "[ba"), ("nonsense", "x")]);
        let m = between(from.clone(), to.clone()).unwrap();
        m.prepare().unwrap();
        // Again, after the first pass.
        let m = between(from.clone(), to.clone()).unwrap();
        m.finish(false).unwrap();
        assert_eq!(without_memory(&to), without_memory(&from));

        // While the parts were given their names one by one: the note comes last, so it goes on.
        fs::remove_file(to.join(LAST)).unwrap();
        fs::remove_file(to.join("stash.json")).unwrap();
        put(&to, &[("claude.json", "newer")]);
        between(from.clone(), to.clone()).unwrap().finish(false).unwrap();
        let left: Vec<_> = without_memory(&to).into_iter().filter(|f| f.0 != "claude.json").collect();
        assert_eq!(left, without_memory(&from));
        assert_eq!(fs::read_to_string(to.join("claude.json")).unwrap(), "newer");
        assert_eq!(between(from, to), None);
        let _ = fs::remove_dir_all(base);
    }
    /// The package has been tried already, and now somebody wants what the other version kept.
    #[test]
    fn what_was_asked_for_takes_the_place_of_what_is_there() {
        let (from, to, base) = stage("asked");
        put(&from, OURS_0_7);
        put(&from, &[("update.json", r#"{"ran":"0.1.0","anew":true,"bad":"0.1.2"}"#), ("strips.txt", "1 2"), ("youtube-music/a.js", "x")]);
        put(&to, &[("config.toml", "[look]"), ("covers/z.jpg", "another"), ("store.json", "{}")]);
        let m = || Move { from: from.clone(), to: to.clone(), asked: true };
        m().prepare().unwrap();
        m().finish(false).unwrap();
        // It was cut short, and is done again.
        m().finish(false).unwrap();
        let names: Vec<String> = all(&to).into_iter().map(|f| f.0).collect();
        assert_eq!(names, ["bar.bin", "config.toml", "covers/x/y.jpg", "stash.json", "stash/a.png", "store.json", "update.json"]);
        assert_eq!(fs::read_to_string(to.join("config.toml")).unwrap(), OURS_0_7[0].1);
        let m: Memory = store::load(&to.join(LAST));
        assert!(m.anew && m.bad == "0.1.2" && !m.first(), "its numbers are ours already");
        assert!(from.join("taskbar.txt").exists() && !base.join("ButterSmooth.moving").exists());
        let _ = fs::remove_dir_all(base);
    }
    /// A file that cannot be read stops all of it, and nothing has changed.
    #[test]
    fn all_of_it_or_nothing() {
        use std::os::windows::fs::OpenOptionsExt;
        let (from, to, base) = stage("locked");
        put(&from, OURS_0_7);
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(from.join("stash.json")).unwrap();
        assert!(between(from.clone(), to.clone()).unwrap().finish(false).is_err() && !to.exists());
        drop(held);
        between(from.clone(), to.clone()).unwrap().finish(false).unwrap();
        assert_eq!(without_memory(&to), without_memory(&from));
        let _ = fs::remove_dir_all(base);
    }
    #[test]
    fn a_folder_somebody_has_chosen_stays_where_it_is() {
        let (from, _, base) = stage("chosen");
        assert_eq!(between(from.clone(), from.clone()), None, "a new one");
        put(&from, OURS_0_7);
        between(from.clone(), from.clone()).unwrap().finish(false).unwrap();
        let m: Memory = store::load(&from.join(LAST));
        assert!(m.anew && m.bad.is_empty() && m.told.is_empty());
        assert_eq!(between(from.clone(), from), None);
        let _ = fs::remove_dir_all(base);
    }
    /// Keys of our own, under names nobody else has.
    #[test]
    fn keys_come_along() {
        let (old, new) = (format!("ButterSmooth/Test/{}/before/", std::process::id()), format!("ButterSmooth/Test/{}/now/", std::process::id()));
        for (k, v) in [("a@b.c", "one"), ("d", "two")] {
            assert!(secret::keep(&format!("{old}{k}"), v.into()));
        }
        let read = |n: &str, k: &str| secret::read(&format!("{n}{k}"), str::to_owned);
        assert!(secret::copy_all(&old, &new) && secret::copy_all(&old, &new), "twice is the same as once");
        for n in [&old, &new] {
            assert_eq!((read(n, "a@b.c").as_deref(), read(n, "d").as_deref()), (Some("one"), Some("two")));
            assert!(secret::forget(&format!("{n}a@b.c")) && secret::forget(&format!("{n}d")));
        }
        assert!(secret::copy_all(&old, &new), "none is fine too");
    }
    #[test]
    fn which_program_is_ours() {
        let (dir, _, base) = stage("ours");
        put(&dir, &[("a.exe", "MZ..repos/xammen/ButterSmooth/releases"), ("b.exe", "MZ..repos/fursonek/smooth/releases")]);
        assert!(ours(&dir.join("a.exe")) && !ours(&dir.join("b.exe")) && !ours(&dir.join("none.exe")) && !ours(&dir));
        let _ = fs::remove_dir_all(base);
    }
}
