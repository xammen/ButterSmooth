// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! One program file in the place of another, while that one runs, and without a moment in which there is none: whoever cuts the
//! power then has a program that starts, the one before or the next one.
use std::io::{Error, Result};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;

/// `next` is called `at` from now on, and what was there until now is called `before`, a name nobody has. If it fails, all is as it was.
pub fn swap(at: &Path, next: &Path, before: &Path) -> Result<()> {
    // For a moment the one that is there has both names. Without the second one Windows would not let the first one go to another
    // file: a program that runs has to have a name.
    if std::fs::hard_link(at, before).is_ok() {
        if replace(next, at).is_ok() {
            return Ok(());
        }
        std::fs::remove_file(before)?;
    }
    // A disk that has no second names, or an earlier Windows.
    std::fs::rename(at, before)?;
    std::fs::rename(next, at).inspect_err(|_| drop(std::fs::rename(before, at)))
}
/// Rename it in one step, also over a file that runs.
fn replace(from: &Path, to: &Path) -> Result<()> {
    /// `FILE_RENAME_FLAG_REPLACE_IF_EXISTS` and `FILE_RENAME_FLAG_POSIX_SEMANTICS`.
    const FLAGS: u32 = 1 | 2;
    let file = std::fs::OpenOptions::new().access_mode(DELETE.0 | SYNCHRONIZE.0).open(from)?;
    let name: Vec<u16> = std::path::absolute(to)?.as_os_str().encode_wide().collect();
    let size = size_of::<FILE_RENAME_INFO>() + name.len() * 2;
    let mut b = vec![0u64; size.div_ceil(8)];
    unsafe {
        let i = b.as_mut_ptr() as *mut FILE_RENAME_INFO;
        (*i).Anonymous.Flags = FLAGS;
        (*i).FileNameLength = name.len() as u32 * 2;
        std::ptr::copy_nonoverlapping(name.as_ptr(), &raw mut (*i).FileName as *mut u16, name.len());
        SetFileInformationByHandle(HANDLE(file.as_raw_handle()), FileRenameInfoEx, i as _, size as u32).map_err(|_| Error::last_os_error())
    }
}

/// Which file it is, whatever it is called: its disk, and its number there. One that takes its place has another number.
pub fn number(p: &Path) -> Option<(u32, u64)> {
    let f = std::fs::OpenOptions::new().access_mode(0).open(p).ok()?;
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut i) }.ok()?;
    Some((i.dwVolumeSerialNumber, (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64))
}
/// Two names for one file?
fn same(a: &Path, b: &Path) -> bool {
    number(a).is_some_and(|n| Some(n) == number(b))
}
/// See to it that `also` is another name of the program at `exe`, and no copy of it. `false`: it cannot be, or a program from another
/// file still runs under that name.
pub fn also_called(exe: &Path, also: &Path) -> bool {
    same(exe, also) || {
        let _ = std::fs::remove_file(also);
        std::fs::hard_link(exe, also).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

    struct Runs(Child);
    impl Drop for Runs {
        fn drop(&mut self) {
            let _ = (self.0.kill(), self.0.wait());
        }
    }
    /// It runs for a while, and does nothing.
    fn run(exe: &Path) -> Runs {
        Runs(Command::new(exe).args(["-n", "60", "127.0.0.1"]).stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap())
    }
    /// Whoever ends all programs of one name does not end the other one.
    #[test]
    fn one_program_with_two_names() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, also) = (dir.join("program.exe"), dir.join("program guard.exe"));
        std::fs::copy(Path::new(&std::env::var("SystemRoot").unwrap()).join(r"System32\ping.exe"), &exe).unwrap();
        assert!(also_called(&exe, &also) && also_called(&exe, &also) && same(&exe, &also));
        let (one, two) = (run(&exe), run(&also));
        let name = |r: &Runs| crate::util::process_path(r.0.id()).unwrap().to_lowercase();
        assert!(name(&one).ends_with(r"\program.exe") && name(&two).ends_with(r"\program guard.exe"));
        // After an update there is another file, while the guard still runs from the one before.
        let next = dir.join("program.new.exe");
        std::fs::write(&next, "another").unwrap();
        swap(&exe, &next, &dir.join("program.old.exe")).unwrap();
        let _ = also_called(&exe, &also);
        assert!(name(&two).ends_with(r"\program guard.exe"));
        drop((one, two));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(also_called(&exe, &also) && std::fs::read(&also).unwrap() == b"another");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn there_is_a_program_at_every_moment() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ping = Path::new(&std::env::var("SystemRoot").unwrap()).join(r"System32\ping.exe");
        let program = |name: &str, more: &str| {
            let mut b = std::fs::read(&ping).unwrap();
            b.extend(more.bytes());
            std::fs::write(dir.join(name), b).unwrap();
            dir.join(name)
        };
        let ends = |p: &Path, with: &str| std::fs::read(p).unwrap().ends_with(with.as_bytes());
        let exe = program("program.exe", "0");
        let first = run(&exe);
        let (over, missing, looks) = (AtomicBool::new(false), AtomicU32::new(0), AtomicU32::new(0));
        std::thread::scope(|s| {
            s.spawn(|| {
                while !over.load(Relaxed) {
                    looks.fetch_add(1, Relaxed);
                    if std::fs::metadata(&exe).is_err() {
                        missing.fetch_add(1, Relaxed);
                    }
                }
            });
            // Each of them runs when the next one comes, and goes on.
            let mut running = vec![];
            for n in 1..30 {
                let (next, before) = (program("program.new.exe", &n.to_string()), dir.join(format!("before{n}.exe")));
                swap(&exe, &next, &before).unwrap();
                assert!(ends(&exe, &n.to_string()) && ends(&before, &(n - 1).to_string()) && !next.exists());
                if n < 4 {
                    running.push(run(&exe));
                }
            }
            over.store(true, Relaxed);
            // They are still known by the name they were started by.
            for r in running.iter().chain([&first]) {
                assert_eq!(crate::util::process_path(r.0.id()).map(|p| p.to_lowercase()), Some(exe.to_string_lossy().to_lowercase()));
            }
        });
        assert_eq!(missing.load(Relaxed), 0, "of {} looks", looks.load(Relaxed));
        drop(first);
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
