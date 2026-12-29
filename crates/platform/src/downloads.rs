// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Listens to the folder for downloads and says which files in it are finished ones. Which are is decided in `core/arrivals.rs`. Windows
//! only wakes this up when a name in the folder appears, goes or changes: not while a browser writes, and never on a clock at rest.
use crate::image::{self, Pixels};
use crate::util::{guest, reg_u32, take, thread};
use crate::Post;
use smooth_core::arrivals::{self, Look, Mark, Move, Sieve, MOST};
use smooth_core::coming::{Coming, Parts, Size};
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// A download is finished. `near`: it lies on a drive of this computer.
    Found { path: String, bytes: u64, site: Option<String>, near: bool },
    /// Something happened to one of those that were found. The folder, and what.
    Moved(String, Move),
    /// Those that are still coming down, all of them, whenever something about them is new.
    Coming(Vec<Coming>),
}

struct Event(HANDLE);
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Event {
    fn new(manual: bool) -> Option<Event> {
        unsafe { CreateEventW(None, manual, false, None) }.ok().map(Event)
    }
}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Listens for as long as it lives.
pub struct Watch(Arc<Event>);
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0 .0);
        }
    }
}

/// Another folder than that of this person, for trying things. A guest sees nothing without it.
fn instead() -> Option<PathBuf> {
    std::env::var_os("SMOOTH_DOWNLOADS").map(PathBuf::from)
}
/// Where downloads go, wherever that was moved to.
pub fn folder() -> Option<PathBuf> {
    let own = || unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, None).ok().map(take).filter(|p| !p.is_empty()).map(PathBuf::from) };
    instead().or_else(own)
}
/// `coming`: also those that are not finished.
pub fn watch(post: Post<News>, coming: bool) -> Option<Watch> {
    if guest() && instead().is_none() {
        return None;
    }
    let stop = Arc::new(Event::new(true)?);
    let s = stop.clone();
    thread("downloads", move || listen(folder, &s, &post, coming));
    Some(Watch(stop))
}

/// Changes to where the folders of this person are.
struct Places(HKEY, Event);
impl Places {
    fn new() -> Option<Places> {
        let mut key = HKEY::default();
        let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders");
        let event = Event::new(false)?;
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY, &mut key) }.ok().ok()?;
        let p = Places(key, event);
        p.arm().then_some(p)
    }
    fn arm(&self) -> bool {
        unsafe { RegNotifyChangeKeyValue(self.0, false, REG_NOTIFY_CHANGE_LAST_SET, Some(self.1 .0), true) }.is_ok()
    }
}
impl Drop for Places {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// The folder, with a question to Windows under way.
struct Folder {
    dir: HANDLE,
    event: Event,
    /// Windows writes to these two while nobody looks, so they stay where they are.
    under_way: Box<OVERLAPPED>,
    room: Box<[u32; 4096]>,
    /// The first half of a renaming, whose second one often comes only with the next answer.
    old: Option<String>,
}
impl Folder {
    fn open(at: &Path) -> Option<Folder> {
        unsafe {
            let event = Event::new(false)?;
            let how = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED;
            let dir = CreateFileW(&HSTRING::from(at), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, how, None).ok()?;
            let mut f = Folder { dir, under_way: Box::new(OVERLAPPED { hEvent: event.0, ..Default::default() }), event, room: Box::new([0; 4096]), old: None };
            f.ask().then_some(f)
        }
    }
    fn ask(&mut self) -> bool {
        // Only names. With sizes or times in it, every block a browser writes would wake us.
        let (room, len) = (self.room.as_mut_ptr().cast(), size_of_val(&*self.room) as u32);
        unsafe { ReadDirectoryChangesW(self.dir, room, len, false, FILE_NOTIFY_CHANGE_FILE_NAME, None, Some(&mut *self.under_way), None) }.is_ok()
    }
    /// What has happened, and the next question. `None`: the folder is gone.
    fn hear(&mut self) -> Option<Vec<Move>> {
        let mut n = 0;
        unsafe { GetOverlappedResult(self.dir, &*self.under_way, &mut n, false) }.ok()?;
        // Nothing means that more has happened than there was room for. No download comes in such company.
        let moves = read(&self.room[..], n as usize, &mut self.old);
        self.ask().then_some(moves)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        unsafe {
            let mut n = 0;
            let _ = CancelIo(self.dir);
            let _ = GetOverlappedResult(self.dir, &*self.under_way, &mut n, true);
            let _ = CloseHandle(self.dir);
        }
    }
}
/// What Windows wrote down. Every length in it is checked against the room it lies in.
fn read(room: &[u32], len: usize, old: &mut Option<String>) -> Vec<Move> {
    // A name with an odd number of letters ends in the middle of a word.
    let len = len.min(size_of_val(room)).div_ceil(4);
    let (mut out, mut at) = (vec![], 0);
    while at + 3 <= len {
        let (next, action, bytes) = (room[at] as usize, FILE_ACTION(room[at + 1]), room[at + 2] as usize);
        let units = room[at + 3..len].iter().flat_map(|w| [*w as u16, (*w >> 16) as u16]);
        let name = String::from_utf16_lossy(&units.take(bytes / 2).collect::<Vec<_>>());
        match action {
            FILE_ACTION_ADDED => out.push(Move::Came(name)),
            FILE_ACTION_REMOVED => out.push(Move::Went(name)),
            FILE_ACTION_RENAMED_OLD_NAME => *old = Some(name),
            FILE_ACTION_RENAMED_NEW_NAME => out.push(match old.take() {
                Some(o) => Move::Renamed(o, name),
                None => Move::Came(name),
            }),
            _ => {}
        }
        // One note is longer than its three numbers.
        if next < 16 {
            break;
        }
        at += next / 4;
    }
    out
}

/// Can the drive keep the mark of the web, and is it one of this computer? `None`: it is one that somebody pulls out, and an open
/// folder on it would keep them from that.
fn drive(at: &Path) -> Option<(bool, bool)> {
    const REMOVABLE: u32 = 2;
    const REMOTE: u32 = 4;
    const CD: u32 = 5;
    const STREAMS: u32 = 0x4_0000;
    unsafe {
        let mut root = [0; 300];
        GetVolumePathNameW(&HSTRING::from(at), &mut root).ok()?;
        let root = PCWSTR(root.as_ptr());
        let kind = GetDriveTypeW(root);
        if kind == REMOVABLE || kind == CD {
            return None;
        }
        let mut can = 0;
        let marks = GetVolumeInformationW(root, None, None, None, Some(&mut can), None).is_err() || can & STREAMS != 0;
        Some((marks, kind != REMOTE))
    }
}

/// How many seconds to wait until a folder that is not there is looked for once more.
const MISSING: (u64, u64) = if cfg!(test) { (1, 600) } else { (5, 600) };

fn listen(place: impl Fn() -> Option<PathBuf>, stop: &Event, post: &Post<News>, coming: bool) {
    let places = Places::new();
    let start = Instant::now();
    let now = || start.elapsed().as_millis() as u64;
    let mut pause = MISSING.0;
    let tell = |parts: &Parts, last: &mut Vec<Coming>| {
        let are = parts.told(now());
        if are != *last {
            last.clone_from(&are);
            post(News::Coming(are));
        }
    };
    // What was told of those that are not finished.
    let mut last: Vec<Coming> = vec![];
    'folder: loop {
        if !last.is_empty() {
            last.clear();
            post(News::Coming(vec![]));
        }
        let at = place();
        let on = at.as_deref().and_then(drive);
        let mut folder = at.as_deref().filter(|_| on.is_some()).and_then(Folder::open);
        let (marks, near) = on.unwrap_or_default();
        let untold = reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Policies\Attachments", "SaveZoneInformation") == Some(1);
        let mut sieve = Sieve::default();
        sieve.blind = !marks || untold;
        // Those that were told of: only what happens to them matters to anybody.
        let mut told: Vec<String> = vec![];
        let mut parts = Parts::default();
        let dir = at.clone().unwrap_or_default();
        loop {
            let due = sieve.due().into_iter().chain(parts.due()).min();
            let wait = match (&folder, due) {
                (None, _) => pause * 1000,
                (_, Some(t)) => t.saturating_sub(now()),
                _ => INFINITE as u64,
            };
            let mut on = vec![stop.0];
            on.extend(places.as_ref().map(|p| p.1 .0));
            on.extend(folder.as_ref().map(|f| f.event.0));
            let r = unsafe { WaitForMultipleObjects(&on, false, wait.min(INFINITE as u64) as u32) };
            if r == WAIT_TIMEOUT {
                if folder.is_none() {
                    pause = (pause * 2).min(MISSING.1);
                    continue 'folder;
                }
            } else {
                let i = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                if i == 0 || i >= on.len() {
                    return;
                }
                if places.is_some() && i == 1 {
                    let _ = places.as_ref().map(Places::arm);
                    if place() != at {
                        pause = MISSING.0;
                        continue 'folder;
                    }
                    continue;
                }
                let Some(moves) = folder.as_mut().and_then(Folder::hear) else {
                    folder = None;
                    pause = MISSING.0;
                    continue;
                };
                pause = MISSING.0;
                for m in moves {
                    if coming {
                        parts.moved(&m, now(), |n| dir.join(n).exists());
                    }
                    sieve.moved(&m, now());
                    if let Move::Went(n) | Move::Renamed(n, _) = &m {
                        if let Some(i) = told.iter().position(|t| t.eq_ignore_ascii_case(n)) {
                            told.remove(i);
                            if let Move::Renamed(_, to) = &m {
                                told.push(to.clone());
                            }
                            post(News::Moved(dir.to_string_lossy().into(), m));
                        }
                    }
                }
            }
            // Whoever hears that one is there has heard before that it was about to be.
            tell(&parts, &mut last);
            while let Some(name) = sieve.ask(now()) {
                let path = dir.join(&name);
                if let Some((bytes, site)) = sieve.looked(&name, look(&path), now(), crate::util::now()) {
                    parts.done(&name);
                    told.push(name);
                    if told.len() > MOST {
                        told.remove(0);
                    }
                    post(News::Found { path: path.to_string_lossy().into(), bytes, site, near });
                }
            }
            parts.look(now(), |n| size(&dir.join(n)));
            tell(&parts, &mut last);
        }
    }
}

/// How long a file is that somebody still writes to, and how much of it lies on the drive. Its writer notices nothing: it is asked for its
/// numbers and shares everything.
fn size(path: &Path) -> Size {
    unsafe {
        let how = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let h = CreateFileW(&HSTRING::from(path), FILE_READ_ATTRIBUTES.0, how, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None).ok()?;
        let (mut s, mut i) = (FILE_STANDARD_INFO::default(), FILE_BASIC_INFO::default());
        let ask = GetFileInformationByHandleEx(h, FileStandardInfo, (&raw mut s).cast(), size_of_val(&s) as u32);
        let _ = GetFileInformationByHandleEx(h, FileBasicInfo, (&raw mut i).cast(), size_of_val(&i) as u32);
        let _ = CloseHandle(h);
        ask.ok()?;
        let long = s.EndOfFile.max(0) as u64;
        // One that is packed takes less room as well, and has no holes in it for that.
        let holes = i.FileAttributes & FILE_ATTRIBUTE_SPARSE_FILE.0 != 0;
        Some((long, if holes { (s.AllocationSize.max(0) as u64).min(long) } else { long }))
    }
}
/// One look at a file. It is opened for a moment at most, and nothing in it is read.
fn look(path: &Path) -> Look {
    let Ok(m) = path.symlink_metadata() else { return Look::Nothing };
    // Opening what is only in the cloud would fetch it.
    let not = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    if !m.is_file() || m.file_attributes() & not.0 != 0 {
        return Look::Nothing;
    }
    // Not sharing the right to write fails for as long as somebody has the file open for that.
    match unsafe { CreateFileW(&HSTRING::from(path), GENERIC_READ.0, FILE_SHARE_READ | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) } {
        Ok(h) => unsafe {
            let _ = CloseHandle(h);
        },
        Err(_) => return Look::Busy,
    }
    let written = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    Look::File { bytes: m.len(), written, mark: mark(path) }
}
/// What Windows keeps about where a file is from. It is read and never changed.
fn mark(path: &Path) -> Option<Mark> {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let mut b = vec![];
    std::fs::File::open(stream).ok()?.take(4096).read_to_end(&mut b).ok()?;
    Mark::parse(&String::from_utf8_lossy(&b))
}

/// Does something happen when it is opened? Windows is asked as well, for programs add kinds of their own.
pub fn risky(name: &str) -> bool {
    let kind = arrivals::kind(name);
    arrivals::risky(name) || !kind.is_empty() && unsafe { AssocIsDangerous(&HSTRING::from(format!(".{kind}"))) }.as_bool()
}
/// The icon for files of this kind. No file is looked at for it: a shortcut could lead to a picture on somebody else's computer.
pub fn icon(kind: &str, px: i32) -> Option<Pixels> {
    let name = HSTRING::from(format!("x.{kind}"));
    let ask = |what: SHGFI_FLAGS| unsafe {
        let mut i = SHFILEINFOW::default();
        let r = SHGetFileInfoW(&name, FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, what | SHGFI_USEFILEATTRIBUTES);
        (r != 0).then_some(i)
    };
    let drawn = |h: HICON| unsafe {
        let p = image::from_hicon(h);
        let _ = DestroyIcon(h);
        p.map(image::trim)
    };
    let exact = ask(SHGFI_ICONLOCATION).filter(|i| i.szDisplayName[0] != 0).and_then(|i| unsafe {
        let mut h = HICON::default();
        SHDefExtractIconW(PCWSTR(i.szDisplayName.as_ptr()), i.iIcon, 0, Some(&mut h), None, px as u32).ok().ok()?;
        drawn(h)
    });
    exact.or_else(|| drawn(ask(SHGFI_ICON)?.hIcon))
}
/// To the Recycle Bin. Where there is none, Windows asks first. Takes as long as that takes.
pub fn throw_away(path: &str) -> bool {
    let from: Vec<u16> = path.encode_utf16().chain([0, 0]).collect();
    let how = FOF_ALLOWUNDO | FOF_WANTNUKEWARNING | FOF_NOCONFIRMATION | FOF_SILENT;
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: how.0 as u16, ..Default::default() };
    unsafe { SHFileOperationW(&mut op) == 0 && !op.fAnyOperationsAborted.as_bool() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Duration;

    const WEB: &str = "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://www.exemple.fr/a\r\nHostUrl=https://cdn.exemple.net/b\r\n";
    struct Trial(PathBuf, Receiver<News>, Arc<Event>, Option<std::thread::JoinHandle<()>>);
    impl Trial {
        fn new(name: &str) -> Trial {
            let dir = std::env::temp_dir().join(format!("buttersmooth-downloads-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            let (tx, rx) = channel();
            let stop = Arc::new(Event::new(true).unwrap());
            let (s, d) = (stop.clone(), dir.clone());
            let post: Post<News> = Arc::new(move |n| drop(tx.send(n)));
            let t = std::thread::spawn(move || listen(|| Some(d.clone()), &s, &post, true));
            std::thread::sleep(Duration::from_millis(300));
            Trial(dir, rx, stop, Some(t))
        }
        fn write(&self, name: &str, mark: &str) {
            fs::write(self.0.join(name), b"something").unwrap();
            if !mark.is_empty() {
                fs::write(self.0.join(format!("{name}:Zone.Identifier")), mark).unwrap();
            }
        }
        fn found(&self, ms: u64) -> Option<(String, Option<String>)> {
            match self.1.recv_timeout(Duration::from_millis(ms)) {
                Ok(News::Found { path, bytes: 9, site, near: true }) => Some((path.rsplit('\\').next().unwrap().into(), site)),
                Ok(o) => panic!("{o:?}"),
                Err(_) => None,
            }
        }
    }
    impl Drop for Trial {
        fn drop(&mut self) {
            unsafe { SetEvent(self.2 .0) }.unwrap();
            let _ = self.3.take().unwrap().join();
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn a_browser_finishes_a_file() {
        let t = Trial::new("browser");
        t.write("Unconfirmed 1.crdownload", WEB);
        fs::rename(t.0.join("Unconfirmed 1.crdownload"), t.0.join("a photo.jpg")).unwrap();
        assert_eq!(t.found(4000), Some(("a photo.jpg".into(), Some("exemple.fr".into()))));
        // What happens to it afterwards is told as well, and what happens to others is not.
        t.write("mine.txt", "");
        fs::remove_file(t.0.join("mine.txt")).unwrap();
        fs::rename(t.0.join("a photo.jpg"), t.0.join("b.jpg")).unwrap();
        fs::remove_file(t.0.join("b.jpg")).unwrap();
        let dir = t.0.to_string_lossy().to_string();
        let next = || t.1.recv_timeout(Duration::from_secs(4)).unwrap();
        assert_eq!(next(), News::Moved(dir.clone(), Move::Renamed("a photo.jpg".into(), "b.jpg".into())));
        assert_eq!(next(), News::Moved(dir, Move::Went("b.jpg".into())));
    }
    #[test]
    fn one_that_takes_long_is_told_while_it_comes() {
        use std::io::Write;
        let t = Trial::new("coming");
        let part = t.0.join("film.mp4.crdownload");
        let mut f = fs::File::create(&part).unwrap();
        let (begun, mut told) = (Instant::now(), vec![]);
        while begun.elapsed() < Duration::from_millis(4000) {
            f.write_all(&[7; 4096]).unwrap();
            std::thread::sleep(Duration::from_millis(20));
            told.extend(t.1.try_iter().map(|n| (begun.elapsed().as_millis(), n)));
        }
        let first = told.first().expect("nothing was told").0;
        assert!((1900..3000).contains(&first) && told.len() <= 6, "after {first} ms, {} times", told.len());
        let News::Coming(all) = &told.last().unwrap().1 else { panic!("{told:?}") };
        let sizes: Vec<_> = told.iter().filter_map(|t| if let News::Coming(c) = &t.1 { c[0].bytes } else { None }).collect();
        assert!(all[0].name.as_deref() == Some("film.mp4") && sizes.is_sorted() && sizes.len() > 2, "{told:?}");
        drop(f);
        fs::write(t.0.join("film.mp4.crdownload:Zone.Identifier"), WEB).unwrap();
        fs::rename(&part, t.0.join("film.mp4")).unwrap();
        // First that it has its name, then that it is one, and only then that nothing comes any more.
        let next = || t.1.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(matches!(next(), News::Coming(c) if c[0].ends));
        assert!(matches!(next(), News::Found { .. }));
        assert_eq!(next(), News::Coming(vec![]));
        // Taken back.
        fs::write(t.0.join("b.zip.part"), b"some").unwrap();
        assert!(matches!(t.1.recv_timeout(Duration::from_secs(4)).unwrap(), News::Coming(c) if c.len() == 1));
        fs::remove_file(t.0.join("b.zip.part")).unwrap();
        assert_eq!(t.1.recv_timeout(Duration::from_secs(1)).unwrap(), News::Coming(vec![]));
    }
    #[test]
    fn a_program_writes_straight_to_the_file() {
        use std::io::Write;
        let t = Trial::new("straight");
        let mut f = fs::File::create(t.0.join("slow.zip")).unwrap();
        f.write_all(b"some").unwrap();
        assert_eq!(t.found(2500), None, "it is still open");
        f.write_all(b"thing").unwrap();
        drop(f);
        fs::write(t.0.join("slow.zip:Zone.Identifier"), WEB).unwrap();
        assert_eq!(t.found(9000).map(|f| f.0), Some("slow.zip".into()));
    }
    #[test]
    fn what_was_not_downloaded_stays_unseen() {
        let t = Trial::new("others");
        t.write("written here.txt", "");
        t.write("from the neighbour.txt", "[ZoneTransfer]\r\nZoneId=1\r\n");
        fs::create_dir(t.0.join("a folder")).unwrap();
        t.write("a folder/inside.txt", WEB);
        assert_eq!(t.found(5000), None);
        // An archive is unpacked, and every file in it has the mark of the archive.
        (0..300).for_each(|i| t.write(&format!("{i}.png"), WEB));
        assert_eq!(t.found(4000), None);
    }
    #[test]
    fn a_folder_that_goes_is_no_end() {
        let t = Trial::new("gone");
        fs::remove_dir_all(&t.0).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        fs::create_dir_all(&t.0).unwrap();
        std::thread::sleep(Duration::from_secs(MISSING.0 + 1));
        t.write("later.pdf.part", WEB);
        fs::rename(t.0.join("later.pdf.part"), t.0.join("later.pdf")).unwrap();
        assert_eq!(t.found(4000).map(|f| f.0), Some("later.pdf".into()));
    }
    /// `cargo test -p smooth-platform what_listening_costs -- --ignored --nocapture`
    #[test]
    #[ignore = "measures"]
    fn what_listening_costs() {
        use std::io::Write;
        use std::os::windows::io::AsRawHandle;
        windows_core::link!("kernel32.dll" "system" fn QueryThreadCycleTime(thread: *mut core::ffi::c_void, cycles: *mut u64) -> i32);
        let t = Trial::new("cost");
        let used = || {
            let mut n = 0;
            unsafe { QueryThreadCycleTime(t.3.as_ref().unwrap().as_raw_handle(), &mut n) };
            n as f64 / 1e6
        };
        let say = |what: &str, was: f64| println!("{what}: {:.3} million cycles", used() - was);
        std::thread::sleep(Duration::from_millis(500));
        let was = used();
        std::thread::sleep(Duration::from_secs(15));
        say("15 s in which nothing happens", was);
        assert_eq!(used(), was, "at rest it does nothing at all");
        let was = used();
        let mut f = fs::File::create(t.0.join("film.mkv.crdownload")).unwrap();
        for _ in 0..200 {
            f.write_all(&vec![7; 1 << 20]).unwrap();
            std::thread::sleep(Duration::from_millis(40));
        }
        drop(f);
        say("200 MB that come in eight seconds", was);
        let was = used();
        fs::write(t.0.join("film.mkv.crdownload:Zone.Identifier"), WEB).unwrap();
        fs::rename(t.0.join("film.mkv.crdownload"), t.0.join("film.mkv")).unwrap();
        assert!(t.1.iter().take(40).any(|n| matches!(n, News::Found { .. })));
        say("and its end", was);
        let was = used();
        (0..1000).for_each(|i| t.write(&format!("{i}.png"), WEB));
        std::thread::sleep(Duration::from_secs(5));
        say("an archive with a thousand files is unpacked", was);
    }
    #[test]
    fn notes_of_windows_that_are_cut_off() {
        let mut room = vec![0u32, 1, 4, u32::from_le_bytes([b'a', 0, b'b', 0])];
        assert_eq!(read(&room, 16, &mut None), [Move::Came("ab".into())]);
        assert_eq!(read(&[0, 1, 2, b'a' as u32], 14, &mut None), [Move::Came("a".into())]);
        room[2] = 4000;
        assert_eq!(read(&room, 16, &mut None), [Move::Came("ab".into())]);
        room[0] = 4;
        read(&room, 16, &mut None);
        assert!(read(&room, 8, &mut None).is_empty() && read(&[], 0, &mut None).is_empty());
    }
    #[test]
    fn every_kind_has_an_icon() {
        for k in ["pdf", "zip", "exe", "lnk", "", "a kind nobody knows"] {
            assert!(icon(k, 48).is_some_and(|p| p.w > 15 && p.bgra.iter().any(|b| *b != 0)), "{k}");
        }
    }
    #[test]
    fn what_windows_calls_dangerous() {
        assert!(risky("a.exe") && risky("a.LNK") && risky("a.ps1. ") && !risky("a.pdf") && !risky("a.jpg") && !risky("a"));
    }
}
