// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The pictures that were copied, on the disk: encrypted for the user of this computer, like the list they are in (`sealed.rs`).
//!
//! In the list a picture has the name of a file it no longer is: beside that name lies the locked one, and a small one, locked as
//! well, for the list. So a version from before reads what it has, and so does this one. Another program can do nothing with a locked
//! picture. If it is to have one, by dragging, drawing or showing it in its folder, it is lent a copy with the old name, which goes
//! after a day.
use smooth_core::stash::{Stash, StashKind};
use smooth_core::store::write_atomic;
use smooth_platform::image::{self, Pixels};
use smooth_platform::{secret, util::data_dir};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The longer side of the small one. It is as large as the preview of a screenshot.
const SMALL: u32 = crate::jobs::BIG;
/// So long a copy for another program stays: a browser may read it only when a letter is sent.
const LENT: Duration = Duration::from_secs(24 * 3600);

/// Where they are.
#[derive(Clone)]
pub struct Album(PathBuf);
/// The pictures of this copy of the program.
pub fn ours() -> Album {
    Album(data_dir())
}
fn with(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(end);
    name.into()
}
fn locked(path: &Path) -> PathBuf {
    with(path, ".locked")
}
fn small(path: &Path) -> PathBuf {
    with(path, ".small")
}
fn when(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|m| m.modified()).ok()
}
fn open(path: &Path) -> io::Result<Vec<u8>> {
    secret::open(&std::fs::read(path)?).ok_or_else(|| io::ErrorKind::InvalidData.into())
}
fn close(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic(path, &secret::seal(bytes).ok_or(io::ErrorKind::PermissionDenied)?)
}

impl Album {
    pub fn folder(&self) -> PathBuf {
        self.0.join("stash")
    }
    /// Is this the name of one of them, and not of a file of somebody else?
    pub fn has(&self, path: &str) -> bool {
        Path::new(path).starts_with(self.folder())
    }
    fn lent(&self, path: &Path) -> Option<PathBuf> {
        Some(self.0.join("lent").join(path.strip_prefix(self.folder()).ok()?))
    }
    pub fn exists(&self, path: &Path) -> bool {
        locked(path).exists() || path.exists()
    }
    /// The picture as it was copied, or as it was changed since in the copy that was lent.
    pub fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        let path = Path::new(path);
        if let Some(b) = self.changed(path) {
            return Ok(b);
        }
        match open(&locked(path)) {
            // From before 0.1.0, or somebody else has locked it.
            Err(e) => std::fs::read(path).map_err(|_| e),
            b => b,
        }
    }
    /// Somebody has drawn on the copy that was lent, and saved it: that is the picture from now on.
    fn changed(&self, path: &Path) -> Option<Vec<u8>> {
        let lent = self.lent(path)?;
        if when(&lent)? <= when(&locked(path))? {
            return None;
        }
        // Half of it is no picture. The copy stays: the program that has it open may save it again.
        let b = std::fs::read(&lent).ok().filter(|b| image::decode(b, 1).is_ok())?;
        self.write(path, &b).ok()?;
        Some(b)
    }
    pub fn write(&self, path: &Path, png: &[u8]) -> io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        close(&locked(path), png)?;
        // Without the small one the large one has to do.
        let _ = std::fs::remove_file(small(path));
        if let Ok(p) = image::decode(png, SMALL) {
            let _ = image::png(&p).map(|b| close(&small(path), &b));
        }
        Ok(())
    }
    /// For the screen, no larger than `max`.
    pub fn show(&self, path: &str, max: u32) -> Option<Pixels> {
        let p = Path::new(path);
        let quick = || image::decode(&open(&small(p)).ok()?, max).ok();
        (max <= SMALL && self.changed(p).is_none()).then(quick).flatten().or_else(|| image::decode(&self.read(path).ok()?, max).ok())
    }
    /// A file another program can read. Whatever is not one of ours is one already.
    pub fn lend(&self, path: &str) -> Option<String> {
        let Some(to) = self.has(path).then(|| self.lent(Path::new(path))).flatten() else { return Some(path.into()) };
        let bytes = self.read(path).ok()?;
        std::fs::create_dir_all(to.parent()?).ok()?;
        if std::fs::read(&to).ok().as_ref() != Some(&bytes) {
            std::fs::write(&to, &bytes).ok()?;
        }
        // Whoever changes it makes it newer than the locked one.
        let at = when(&locked(Path::new(path)));
        let f = std::fs::File::options().write(true).open(&to);
        at.zip(f.ok()).map(|(at, f)| f.set_modified(at));
        Some(to.to_string_lossy().into_owned())
    }
    /// Everything there is of it.
    pub fn forget(&self, path: &Path) {
        let lent = self.lent(path);
        for f in [Some(path.to_path_buf()), Some(locked(path)), Some(small(path)), lent.clone()].into_iter().flatten() {
            let _ = std::fs::remove_file(f);
        }
        // Its folder goes with it; one that is not empty stays by itself.
        for f in [Some(path), lent.as_deref()].into_iter().flatten() {
            if let Some(dir) = f.parent().filter(|d| *d != self.folder() && *d != self.0.join("lent")) {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }
    /// One that was copied before, under whatever name it had then.
    pub fn find(&self, dir: &Path) -> Option<PathBuf> {
        // Versions before 0.4 had no folders.
        let old = dir.with_extension("png");
        let name = |p: PathBuf| match p.to_str()?.strip_suffix(".locked") {
            Some(p) => Some(PathBuf::from(p)),
            None => p.extension().is_some_and(|e| e == "png").then_some(p),
        };
        Some(old).filter(|o| self.exists(o)).or_else(|| std::fs::read_dir(dir).ok()?.flatten().find_map(|e| name(e.path())))
    }
    /// The list from before 0.1.0 names files in the folder of that time. They have come along, and that folder may go any day.
    pub fn bring_home(&self, all: &mut Stash) {
        for i in &mut all.items {
            let StashKind::Image(p) = &mut i.kind else { continue };
            let Some((_, tail)) = p.rsplit_once(r"\stash\").filter(|_| !self.has(p)) else { continue };
            let here = self.folder().join(tail);
            if self.exists(&here) {
                *p = here.to_string_lossy().into_owned();
            }
        }
    }
    /// All that still lie there in the open.
    fn plain(&self) -> Vec<PathBuf> {
        let all = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
        let here = all(&self.folder());
        let deeper: Vec<PathBuf> = here.iter().filter(|p| p.is_dir()).flat_map(|p| all(p)).collect();
        here.into_iter().chain(deeper).filter(|p| p.extension().is_some_and(|e| e == "png") && p.is_file()).collect()
    }
    /// Those from before 0.1.0 are locked, each without haste.
    pub fn lock_plain(&self, rest: Duration) {
        for p in self.plain() {
            if when(&locked(&p)).zip(when(&p)).is_none_or(|(l, p)| l < p) {
                if let Ok(b) = std::fs::read(&p) {
                    let _ = self.write(&p, &b);
                    std::thread::sleep(rest);
                }
            }
        }
    }
    /// And go themselves, as soon as the locked one can be read and is the same.
    pub fn drop_plain(&self) {
        for p in self.plain() {
            if std::fs::read(&p).ok().zip(open(&locked(&p)).ok()).is_some_and(|(a, b)| a == b) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    /// What was lent long ago.
    pub fn take_back(&self, after: Duration) {
        let dir = self.0.join("lent");
        for d in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let files: Vec<PathBuf> = if d.is_dir() { std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).collect() } else { vec![d.clone()] };
            for f in files {
                let old = |m: std::fs::Metadata| m.created().ok()?.elapsed().ok().filter(|t| *t >= after);
                if f.metadata().ok().and_then(old).is_none() {
                    continue;
                }
                if let Some(p) = f.strip_prefix(&dir).ok().map(|p| self.folder().join(p)).filter(|p| locked(p).exists()) {
                    // What somebody has drawn on it is worth keeping.
                    let _ = self.read(&p.to_string_lossy());
                }
                let _ = std::fs::remove_file(f);
            }
            let _ = std::fs::remove_dir(d);
        }
        let _ = std::fs::remove_dir(dir);
    }
}
/// At the start, on a thread of its own: what has to be done now, and what once this version has shown that it runs.
pub fn look_after() {
    smooth_platform::util::thread("pictures", || {
        let all = ours();
        all.take_back(LENT);
        if all.plain().is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_secs(10));
        all.lock_plain(Duration::from_millis(100));
        // An update that does not start is taken back, and the version before knows only the plain ones.
        std::thread::sleep(crate::sealed::SETTLED);
        all.drop_plain();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(name: &str) -> Album {
        let dir = std::env::temp_dir().join(format!("smooth-pictures-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Album(dir)
    }
    fn picture(w: u32, h: u32, v: u8) -> Vec<u8> {
        image::png(&Pixels { w, h, bgra: [v, v / 2, 9, 255].repeat((w * h) as usize) }).unwrap()
    }
    /// All files there are, with what is in them.
    fn files(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let all = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path());
        all.flat_map(|p| if p.is_dir() { files(&p) } else { vec![(p.clone(), std::fs::read(&p).unwrap())] }).collect()
    }
    fn is_plain(b: &[u8]) -> bool {
        b.windows(4).any(|w| w == b"\x89PNG" || w == b"IHDR")
    }

    #[test]
    fn nobody_else_can_read_them() {
        let a = album("locked");
        let (path, png) = (a.folder().join("0a").join("Screenshot 1.png"), picture(900, 600, 200));
        a.write(&path, &png).unwrap();
        let on_disk = files(&a.0);
        assert_eq!(on_disk.len(), 2);
        assert!(on_disk.iter().all(|(_, b)| !is_plain(b)));
        let name = path.to_str().unwrap();
        assert!(a.has(name) && a.exists(&path) && a.read(name).unwrap() == png);
        let sizes = [256, SMALL, 1280].map(|m| a.show(name, m).map(|p| p.w));
        assert_eq!(sizes, [Some(256), Some(SMALL), Some(900)]);
        assert_eq!(a.find(&a.folder().join("0a")), Some(path.clone()));
        assert_eq!(a.find(&a.folder().join("0b")), None);
        // Even without the small one, and not at all once it is damaged.
        std::fs::remove_file(small(&path)).unwrap();
        assert_eq!(a.show(name, 256).map(|p| p.w), Some(256));
        std::fs::write(locked(&path), b"nothing").unwrap();
        assert!(a.read(name).is_err() && a.show(name, 256).is_none() && a.lend(name).is_none());
        a.forget(&path);
        assert!(files(&a.0).is_empty() && !path.parent().unwrap().exists());
        std::fs::remove_dir_all(&a.0).unwrap();
    }
    #[test]
    fn plain_ones_go_once_the_locked_ones_can_be_read() {
        let a = album("plain");
        let (deep, flat, png) = (a.folder().join("0c").join("Picture.png"), a.folder().join("0d.png"), picture(40, 30, 90));
        for p in [&deep, &flat] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, &png).unwrap();
        }
        // As they are they can be seen, and nothing goes that is not locked yet.
        a.drop_plain();
        assert!(deep.exists() && flat.exists() && a.show(deep.to_str().unwrap(), 256).is_some());
        assert_eq!(a.find(&a.folder().join("0d")), Some(flat.clone()));
        a.lock_plain(Duration::ZERO);
        assert!(deep.exists() && flat.exists(), "the version before may still need them");
        // One that cannot be read back keeps its plain one.
        std::fs::write(locked(&flat), b"half").unwrap();
        a.drop_plain();
        assert!(!deep.exists() && flat.exists());
        assert!(a.read(deep.to_str().unwrap()).unwrap() == png && a.read(flat.to_str().unwrap()).unwrap() == png);
        assert_eq!(a.find(&a.folder().join("0d")), Some(flat));
        std::fs::remove_dir_all(&a.0).unwrap();
    }
    #[test]
    fn a_copy_is_lent_and_what_was_drawn_on_it_kept() {
        let a = album("lent");
        let (path, png, drawn) = (a.folder().join("0e").join("Picture.png"), picture(40, 30, 10), picture(20, 30, 250));
        a.write(&path, &png).unwrap();
        let name = path.to_str().unwrap();
        let lent = a.lend(name).unwrap();
        assert!(!a.has(&lent) && lent.ends_with("Picture.png") && std::fs::read(&lent).unwrap() == png);
        // Asked for twice it is the same one, and it is no news.
        assert_eq!(a.lend(name).as_ref(), Some(&lent));
        assert!(a.changed(&path).is_none());
        // Files that are not ours are lent as they are.
        assert_eq!(a.lend(r"D:\Holiday.png").as_deref(), Some(r"D:\Holiday.png"));
        // Half a file is not taken for the picture.
        std::fs::write(&lent, &drawn[..20]).unwrap();
        assert!(a.read(name).unwrap() == png);
        std::fs::write(&lent, &drawn).unwrap();
        assert_eq!(a.show(name, 256).map(|p| p.w), Some(20));
        assert!(a.read(name).unwrap() == drawn);
        a.take_back(LENT);
        assert!(Path::new(&lent).exists());
        a.take_back(Duration::ZERO);
        assert!(!a.0.join("lent").exists() && a.read(name).unwrap() == drawn);
        std::fs::remove_dir_all(&a.0).unwrap();
    }
    #[test]
    fn the_list_from_before_finds_them_here() {
        let a = album("home");
        let here = a.folder().join("0f").join("Picture.png");
        a.write(&here, &picture(4, 4, 1)).unwrap();
        let mut all = Stash::default();
        for p in [r"C:\old\Smooth\stash\0f\Picture.png", r"C:\old\Smooth\stash\10\Gone.png", r"D:\Holiday.png"] {
            all.push(StashKind::Image(p.into()), 1, None);
        }
        a.bring_home(&mut all);
        let names: Vec<_> = all.items.iter().filter_map(|i| if let StashKind::Image(p) = &i.kind { Some(p.as_str()) } else { None }).collect();
        assert!(names.contains(&here.to_str().unwrap()) && names.contains(&r"C:\old\Smooth\stash\10\Gone.png") && names.contains(&r"D:\Holiday.png"), "{names:?}");
        std::fs::remove_dir_all(&a.0).unwrap();
    }
}
