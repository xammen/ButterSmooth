// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The file of a screenshot. It is whole or not there, and one that takes the place of another only does so with a file that is ours:
//! the one that was written here, by the number the disk has given it, with every byte as it was. A name says nothing. Somebody may
//! have put another file there, or a link.
//!
//! In this order, so that whatever happens in between, one of the two is whole: the new one is written beside the old one, the old one
//! steps aside, the new one gets its name, and only then zeros are written over the old one and it is deleted.
use smooth_core::capture::file_name;
use smooth_core::date::Date;
use smooth_core::i18n::tr;
use smooth_platform::util;
use std::fs::{File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION, HANDLE};
use windows::Win32::Storage::FileSystem::*;

/// A file that was written here.
#[derive(Clone, Debug)]
pub struct Mine {
    pub path: PathBuf,
    /// Which disk, and which file on it. Not every kind of disk knows, and then nothing is ever done to it.
    is: Option<(u64, [u8; 16])>,
    long: u64,
    sum: u64,
}
/// Why a file is still there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// It is not: somebody has moved or deleted it.
    Gone,
    /// There is something else by now, or nobody can tell.
    Changed,
    /// Another program has it.
    Held,
    /// The new one could not be written, and nothing has changed.
    Failed,
    /// The same, and the old one did not get its name back. Its `Mine` says where it is.
    Aside,
}

/// Programs that look at every new file, and those that send it somewhere, are done with it in a moment.
const PATIENCE: Duration = Duration::from_millis(1000);

fn held(e: &io::Error) -> bool {
    [ERROR_SHARING_VIOLATION.0, ERROR_LOCK_VIOLATION.0].iter().any(|c| e.raw_os_error() == Some(*c as i32))
}
fn patient<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let since = Instant::now();
    loop {
        match f() {
            Err(e) if held(&e) && since.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(40)),
            done => return done,
        }
    }
}
fn handle(f: &File) -> HANDLE {
    HANDLE(f.as_raw_handle())
}
/// Nothing if the disk cannot tell, and nothing if it has a second name: whoever gave it that would lose what is in it.
pub fn which(f: &File) -> Option<(u64, [u8; 16])> {
    let (mut i, mut old) = (FILE_ID_INFO::default(), BY_HANDLE_FILE_INFORMATION::default());
    unsafe {
        GetFileInformationByHandle(handle(f), &mut old).ok()?;
        if GetFileInformationByHandleEx(handle(f), FileIdInfo, &mut i as *mut _ as _, size_of_val(&i) as u32).is_err() {
            // Sticks and some disks far away only know a shorter number.
            i.VolumeSerialNumber = old.dwVolumeSerialNumber as u64;
            i.FileId.Identifier[..4].copy_from_slice(&old.nFileIndexLow.to_le_bytes());
            i.FileId.Identifier[4..8].copy_from_slice(&old.nFileIndexHigh.to_le_bytes());
        }
    }
    (old.nNumberOfLinks == 1 && i.VolumeSerialNumber != 0 && i.FileId.Identifier != [0; 16]).then_some((i.VolumeSerialNumber, i.FileId.Identifier))
}
fn sum(b: &[u8]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}
/// It gets this name if nothing else has it.
fn rename(f: &File, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if NAMES.replace(NAMES.get().saturating_sub(1)) == 0 {
        return Err(ErrorKind::PermissionDenied.into());
    }
    let name: Vec<u16> = to.as_os_str().encode_wide().collect();
    let at = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    // As many words of eight bytes as it takes, so that it lies where Windows wants it.
    let mut b = vec![0u64; (at + name.len() * 2 + 2).max(size_of::<FILE_RENAME_INFO>()).div_ceil(8)];
    unsafe {
        let i = b.as_mut_ptr() as *mut FILE_RENAME_INFO;
        (*i).FileNameLength = name.len() as u32 * 2;
        std::ptr::copy_nonoverlapping(name.as_ptr(), (i as *mut u8).add(at) as *mut u16, name.len());
        SetFileInformationByHandle(handle(f), FileRenameInfo, i as _, b.len() as u32 * 8).map_err(plain)
    }
}
/// With the number Windows has for it, which says what kind of error it is.
fn plain(e: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0 & 0xffff)
}
/// It goes when it is closed, whoever closes it, or no longer.
fn goes(f: &File, yes: bool) -> io::Result<()> {
    #[cfg(test)]
    if yes && STAYS.get() {
        return Err(ErrorKind::PermissionDenied.into());
    }
    let i = FILE_DISPOSITION_INFO { DeleteFile: yes };
    unsafe { SetFileInformationByHandle(handle(f), FileDispositionInfo, &i as *const _ as _, size_of_val(&i) as u32) }.map_err(plain)
}
const DELETES: u32 = DELETE.0 | FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0;

#[cfg(test)]
thread_local! {
    /// For a test: the disk is full after so many bytes.
    static ROOM: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
    /// It gives a file another name so many times and not once more, and nothing can be deleted.
    pub static NAMES: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
    pub static STAYS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// All of it, under a name nobody looks for, and on the disk. Until it has a name of its own it goes with this program.
fn beside(folder: &Path, png: &[u8]) -> io::Result<File> {
    static N: AtomicU32 = AtomicU32::new(0);
    let path = folder.join(format!("~ButterSmooth-{}-{}.part", std::process::id(), N.fetch_add(1, Relaxed)));
    let mut f = OpenOptions::new().access_mode(DELETES).share_mode(0).create_new(true).write(true).open(&path)?;
    let sure = goes(&f, true).is_ok();
    let done = (|| {
        #[cfg(test)]
        if png.len() > ROOM.get() {
            f.write_all(&png[..ROOM.get()])?;
            return Err(ErrorKind::StorageFull.into());
        }
        f.write_all(png)?;
        f.sync_all()
    })();
    if done.is_err() && !sure {
        unwanted(&f);
    }
    done.map(|_| f)
}
/// Nobody gets this one. If it cannot be deleted there is at least nothing in it.
fn unwanted(f: &File) {
    if goes(f, true).is_err() {
        let _ = f.set_len(0);
    }
}
/// The first of these names that nothing else has.
fn named(f: &File, names: impl Iterator<Item = PathBuf>) -> io::Result<PathBuf> {
    goes(f, false)?;
    // Before it has a name that anybody looks for.
    which(f).into_iter().for_each(super::theirs::is_ours);
    let mut last = ErrorKind::AlreadyExists.into();
    for n in names {
        match patient(|| rename(f, &n)) {
            Ok(()) => return Ok(n),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last = e,
            Err(e) => {
                last = e;
                break;
            }
        }
    }
    unwanted(f);
    Err(last)
}
/// The same name with a number behind it, as Windows does it.
fn numbered(path: &Path) -> impl Iterator<Item = PathBuf> {
    let (folder, stem) = (path.parent().map(PathBuf::from).unwrap_or_default(), path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    (1..100).map(move |n| folder.join(if n == 1 { format!("{stem}.png") } else { format!("{stem} ({n}).png") }))
}
fn mine(f: &File, path: PathBuf, png: &[u8]) -> Mine {
    Mine { path, is: which(f), long: png.len() as u64, sum: sum(png) }
}

/// A new one, named after this moment.
pub fn save(folder: &Path, png: &[u8]) -> io::Result<Mine> {
    std::fs::create_dir_all(folder)?;
    let now = util::local_now();
    let (d, s) = (Date::of(now), now.rem_euclid(86400) as u32);
    let name = file_name(tr("Screenshot"), (d.y, d.m as u32, d.d as u32), (s / 3600, s / 60 % 60, s % 60));
    let f = beside(folder, png)?;
    let path = named(&f, numbered(&folder.join(name)))?;
    Ok(mine(&f, path, png))
}
/// Open it, if it is the one that was written here. As long as it is open nobody else can change it, or put another one in its place.
fn ours(m: &Mine) -> Result<File, Kept> {
    let why = |e: io::Error| if e.kind() == ErrorKind::NotFound { Kept::Gone } else { Kept::Held };
    // A folder cannot even be opened like this.
    if !std::fs::symlink_metadata(&m.path).map_err(why)?.is_file() {
        return Err(Kept::Changed);
    }
    // A link is opened itself, and not what it leads to.
    let mut how = OpenOptions::new();
    how.access_mode(DELETES).share_mode(FILE_SHARE_READ.0).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    let mut f = patient(|| how.open(&m.path)).map_err(why)?;
    let there = f.metadata().map_err(why)?;
    if !there.is_file() || there.len() != m.long || m.is.is_none() || which(&f) != m.is {
        return Err(Kept::Changed);
    }
    let mut b = vec![];
    f.read_to_end(&mut b).map_err(|_| Kept::Held)?;
    if b.len() as u64 != m.long || sum(&b) != m.sum {
        return Err(Kept::Changed);
    }
    Ok(f)
}
/// What was in it is gone from its place on the disk before the file goes. If it does not go, `m` is what is there now, for the next try.
fn wipe(mut f: File, m: &mut Mine) -> Result<(), Kept> {
    // First this: should the program end now, Windows deletes it.
    let gone = goes(&f, true);
    let zeros = |f: &mut File| {
        let nothing = [0u8; 1 << 16];
        let mut left = m.long;
        f.seek(SeekFrom::Start(0))?;
        while left > 0 {
            let n = left.min(nothing.len() as u64);
            f.write_all(&nothing[..n as usize])?;
            left -= n;
        }
        f.sync_all()
    };
    // Should the disk refuse this, nobody finds the file any more all the same, if only it goes.
    let _ = zeros(&mut f);
    if gone.or_else(|_| goes(&f, true)).is_ok() {
        return Ok(());
    }
    let mut b = vec![];
    if f.seek(SeekFrom::Start(0)).and_then(|_| f.read_to_end(&mut b)).is_ok() {
        (m.long, m.sum) = (b.len() as u64, sum(&b));
    }
    Err(Kept::Held)
}
pub fn erase(old: &mut Mine) -> Result<(), Kept> {
    wipe(ours(old)?, old)
}
/// The new one in the place of the old one, under its name. The old one is in `left` if it is still there after that.
pub fn replace(old: &mut Mine, png: &[u8], left: &mut Vec<Mine>) -> Result<Mine, Kept> {
    let was = ours(old)?;
    let folder = old.path.parent().unwrap_or(Path::new("")).to_path_buf();
    let new = beside(&folder, png).map_err(|_| Kept::Failed)?;
    let stem = old.path.file_stem().unwrap_or_default().to_string_lossy();
    // Should the computer stop right now, somebody finds it there.
    let away = (1..100).map(|n| folder.join(format!("{stem} ~{n}.png"))).find_map(|p| match rename(&was, &p) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => None,
        done => Some(done.map(|_| p)),
    });
    let Some(Ok(away)) = away else { return Err(Kept::Held) };
    let name = std::mem::replace(&mut old.path, away);
    match named(&new, std::iter::once(name.clone()).chain(numbered(&name).skip(1))) {
        Ok(path) => {
            if wipe(was, old).is_err() {
                left.push(old.clone());
            }
            Ok(mine(&new, path, png))
        }
        Err(_) if rename(&was, &name).is_ok() => {
            old.path = name;
            Err(Kept::Failed)
        }
        Err(_) => Err(Kept::Aside),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(name: &str) -> PathBuf {
        let d = util::data_dir().join("file").join(name);
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(d).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
    #[test]
    fn the_touched_up_one_takes_the_place_of_the_first() {
        let d = dir("place");
        let (mut one, two) = (save(&d, b"secret secret secret").unwrap(), save(&d, b"another one").unwrap());
        assert_ne!(one.path, two.path, "in the same second");
        let (name, left) = (one.path.clone(), &mut vec![]);
        let mut now = replace(&mut one, b"covered", left).unwrap();
        assert_eq!(now.path, name);
        let mut last = replace(&mut now, b"covered once more, and longer than before", left).unwrap();
        assert!(left.is_empty());
        assert_eq!(std::fs::read(&last.path).unwrap(), b"covered once more, and longer than before");
        assert_eq!(std::fs::read(&two.path).unwrap(), b"another one");
        assert_eq!(names(&d).len(), 2, "{:?}", names(&d));
        erase(&mut last).unwrap();
        assert_eq!(names(&d).len(), 1);
        assert_eq!(erase(&mut last), Err(Kept::Gone));
    }
    /// Neither of them does anything, and why.
    fn refused(m: &mut Mine) -> Kept {
        let why = replace(m, b"covered", &mut vec![]).unwrap_err();
        assert_eq!(erase(m), Err(why));
        why
    }
    /// The same name, and as long as ours, but not ours. Or ours, and somebody has worked on it.
    #[test]
    fn a_file_of_somebody_else_is_never_touched() {
        let d = dir("theirs");
        let mut one = save(&d, b"secret").unwrap();
        std::fs::remove_file(&one.path).unwrap();
        for theirs in [b"theirs".as_slice(), b"theirs, and longer", b"secret"] {
            std::fs::write(&one.path, theirs).unwrap();
            assert_eq!(refused(&mut one), Kept::Changed);
            assert_eq!(std::fs::read(&one.path).unwrap(), theirs);
            std::fs::remove_file(&one.path).unwrap();
        }
        let mut two = save(&d, b"secret").unwrap();
        let mut f = OpenOptions::new().write(true).open(&two.path).unwrap();
        f.write_all(b"theirs").unwrap();
        drop(f);
        assert_eq!(refused(&mut two), Kept::Changed);
        assert_eq!(std::fs::read(&two.path).unwrap(), b"theirs");
        assert_eq!(names(&d).len(), 1);
    }
    /// A link needs rights that a test may not have; a junction in the place of the file does not.
    #[test]
    fn a_link_is_not_followed() {
        let d = dir("links");
        let mut one = save(&d, b"secret").unwrap();
        let elsewhere = d.join("elsewhere.png");
        std::fs::rename(&one.path, &elsewhere).unwrap();
        // It would even be ours, but not where we put it.
        if std::os::windows::fs::symlink_file(&elsewhere, &one.path).is_err() {
            std::fs::create_dir(d.join("folder")).unwrap();
            let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&one.path).arg(d.join("folder")).output().unwrap();
            assert!(made.status.success());
        }
        assert_eq!(refused(&mut one), Kept::Changed);
        assert_eq!(std::fs::read(&elsewhere).unwrap(), b"secret");
        let _ = std::fs::remove_file(&one.path).or_else(|_| std::fs::remove_dir(&one.path));
    }
    /// The same file under a second name, which somebody else has given it. And a disk that cannot say which file it is.
    #[test]
    fn what_is_not_ours_alone_is_left() {
        let d = dir("alone");
        let mut one = save(&d, b"secret").unwrap();
        let theirs = d.join("theirs.png");
        std::fs::hard_link(&one.path, &theirs).unwrap();
        assert_eq!(refused(&mut one), Kept::Changed);
        assert_eq!((std::fs::read(&theirs).unwrap(), std::fs::read(&one.path).unwrap()), (b"secret".to_vec(), b"secret".to_vec()));
        std::fs::remove_file(&theirs).unwrap();
        one.is = None;
        assert_eq!(refused(&mut one), Kept::Changed);
        assert_eq!(names(&d).len(), 1);
    }
    #[test]
    fn a_full_disk_costs_nobody_the_picture() {
        let d = dir("full");
        let mut one = save(&d, b"the first").unwrap();
        for room in 0..7 {
            ROOM.set(room);
            assert_eq!(replace(&mut one, b"covered", &mut vec![]).unwrap_err(), Kept::Failed);
            assert!(save(&d, b"another").is_err());
            assert_eq!(names(&d).len(), 1, "half a file is left: {:?}", names(&d));
            assert_eq!(std::fs::read(&one.path).unwrap(), b"the first");
        }
        ROOM.set(usize::MAX);
        assert_eq!(std::fs::read(replace(&mut one, b"covered", &mut vec![]).unwrap().path).unwrap(), b"covered");
        assert_eq!(names(&d).len(), 1);
    }
    /// The program ends while it writes: Windows closes what it had open.
    #[test]
    fn what_was_not_finished_goes_with_the_program() {
        const PART: &str = "SMOOTH_FILE_PART";
        if let Some(d) = std::env::var_os(PART) {
            let _f = beside(Path::new(&d), b"half of it").unwrap();
            // Without a word to anybody, as if somebody had ended it.
            let _ = unsafe { windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 7) };
        }
        let d = dir("ends");
        std::fs::create_dir_all(&d).unwrap();
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        let me = "shoot::file::tests::what_was_not_finished_goes_with_the_program";
        let o = c.args(["--exact", me, "--nocapture"]).env(PART, &d).output().unwrap();
        assert_eq!(o.status.code(), Some(7), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(names(&d), Vec::<String>::new());
    }
    #[test]
    fn a_program_that_only_looks_at_it_is_waited_for() {
        let d = dir("looks");
        let mut one = save(&d, b"secret").unwrap();
        let f = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(&one.path).unwrap();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(f);
        });
        assert_eq!(std::fs::read(replace(&mut one, b"covered", &mut vec![]).unwrap().path).unwrap(), b"covered");
        t.join().unwrap();
    }
}
