//! Updating, in two steps. First the new version is fetched, checked and tried, while nothing changes. It waits next to the
//! program until the moment is right. Then the two change places: the old file stays next to the new one, and that old program
//! watches over the first seconds: if the new one does not start, everything goes back to how it was.
use crate::jobs::{Link, Msg};
use crate::{guard, win};
use smooth_core::release::{self, Memory, Release, Trouble, REPO};
use smooth_core::store;
use smooth_platform::util::{sha256, thread};
use smooth_platform::web::{self, Leash};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS};

/// What came of looking for a new version.
pub enum Answer {
    Newest(Release),
    /// There is no release, or none this program could use.
    Nothing,
    Silence,
}

/// What is heard of one that is being fetched.
pub enum Step {
    /// So much of it is here, 0–1.
    Part(f32),
    /// It is whole, it is ours, and it starts.
    Here,
    Failed(Trouble),
}

/// A server of one's own on this computer instead of GitHub, to try all of this. Never in a program that is published.
fn practice() -> Option<String> {
    cfg!(debug_assertions).then(|| std::env::var("SMOOTH_UPDATES").ok()).flatten().filter(|u| web::practice(u))
}
/// Where to go for this address.
fn way(url: &str) -> String {
    match practice() {
        Some(p) => ["https://api.github.com", "https://github.com"].iter().find_map(|h| url.strip_prefix(h)).map_or(url.into(), |path| p + path),
        None => url.into(),
    }
}

/// What is remembered between two runs.
pub fn memory_file() -> PathBuf {
    crate::app::file("update.json")
}
fn exe() -> PathBuf {
    #[cfg(test)]
    if let Some(p) = tests::EXE.lock().unwrap().clone() {
        return p;
    }
    std::env::current_exe().unwrap_or_default()
}
/// The files next to the program that updating needs: the one to come and the one before.
fn new(exe: &Path) -> PathBuf {
    exe.with_extension("new.exe")
}
fn old(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}
/// Once nobody needs them any more.
pub fn clean() {
    clean_beside(&exe());
}
pub fn clean_beside(exe: &Path) {
    for f in [new(exe), old(exe)].into_iter().chain((1..=MANY).map(|n| aside(exe, n))) {
        let _ = std::fs::remove_file(f);
    }
}
/// Where the file of a version goes that is still in use: the guard outlives several of them.
fn aside(exe: &Path, n: usize) -> PathBuf {
    exe.with_extension(format!("old{n}.exe"))
}
const MANY: usize = 9;

/// GitHub shows a private repository only to those who have signed in, and `gh` has, if it is there.
/// Smooth itself never sees a password or a token.
fn gh(args: &[&str]) -> Option<Vec<u8>> {
    if practice().is_some() {
        return None;
    }
    let out = Command::new(smooth_platform::util::on_path("gh.exe")?).arg("api").args(args).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output().ok()?;
    out.status.success().then_some(out.stdout)
}

pub fn look(link: &Link) {
    let link = link.clone();
    thread("update", move || {
        let path = format!("repos/{REPO}/releases/latest");
        let text = match web::get(&way(&format!("https://api.github.com/{path}"))) {
            Err(e) if web::missing(&e) => Ok(gh(&[&path]).map(|b| String::from_utf8_lossy(&b).into_owned())),
            r => r.map(Some),
        };
        link.send(Msg::Release(match text {
            Ok(t) => t.and_then(|t| release::read(&t)).map_or(Answer::Nothing, Answer::Newest),
            Err(_) => Answer::Silence,
        }));
    });
}

/// One at a time: whoever has given up may still be tidying when the next one begins.
static ONE: Mutex<()> = Mutex::new(());

/// Fetch it and see that it is right. It then lies next to this program, which has not changed. `leash` gives it up at any
/// time, and then nothing more is heard of it. `run`: the number by which it is known.
pub fn fetch(link: &Link, r: Release, run: u64, leash: Arc<Leash>) {
    let link = link.clone();
    thread("update", move || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let exe = exe();
        let done = get_ready(&exe, &r, &leash, &|p| link.send(Msg::Fetched(run, Step::Part(p))));
        if leash.is_cut() {
            let _ = std::fs::remove_file(new(&exe));
        } else {
            link.send(Msg::Fetched(run, done.map_or_else(Step::Failed, |()| Step::Here)));
        }
    });
}
fn get_ready(exe: &Path, r: &Release, leash: &Arc<Leash>, say: &dyn Fn(f32)) -> Result<(), Trouble> {
    let to = new(exe);
    // What cannot work is said at once, and not after the whole way.
    release::fits(r.size, exe.parent().and_then(smooth_platform::util::free))?;
    let mut file = std::fs::File::create(&to).map_err(|e| Trouble::of(&e, r.size))?;
    let done = bytes(r, leash, say).and_then(|b| {
        use std::io::Write;
        file.write_all(&b).and_then(|()| file.sync_all()).map_err(|e| Trouble::of(&e, r.size))
    });
    // Nobody can start a file that is open.
    drop(file);
    let done = done.and_then(|()| if says(&to).as_deref() == Some(&format!("{} {}", smooth_core::APP, r.version)) { Ok(()) } else { Err(Trouble::Broken) });
    done.inspect_err(|_| drop(std::fs::remove_file(&to)))
}
fn bytes(r: &Release, leash: &Arc<Leash>, say: &dyn Fn(f32)) -> Result<Vec<u8>, Trouble> {
    let mut b: Vec<u8> = Vec::with_capacity(r.size as usize);
    let mut told = 0;
    // A connection may break. As long as something more comes each time, nobody has to hear of it.
    loop {
        let (was, mut anew) = (b.len(), true);
        let come = web::rest(&way(&r.url), was as u64, leash, |goes_on, part| {
            // The server would not go on in the middle.
            if std::mem::take(&mut anew) && !goes_on {
                b.clear();
            }
            b.extend_from_slice(part);
            let p = (b.len() as u64 * 100 / r.size.max(1)).min(100);
            if p >= told + 2 {
                told = p;
                say(p as f32 / 100.0);
            }
            b.len() as u64 <= r.size
        });
        match come {
            _ if leash.is_cut() => return Err(Trouble::Silence),
            Err(e) if web::missing(&e) => {
                let path = r.api.strip_prefix("https://api.github.com/").unwrap_or(&r.api);
                b = gh(&["-H", "Accept: application/octet-stream", path]).ok_or(Trouble::Silence)?;
            }
            Err(_) if b.len() > was => continue,
            Err(_) => return Err(Trouble::Silence),
            // It ended early and nobody said why.
            Ok(()) if b.len() > was && (b.len() as u64) < r.size => continue,
            Ok(()) => {}
        }
        break;
    }
    if (b.len() as u64) < r.size {
        return Err(Trouble::Silence);
    }
    if !right(&b, r) {
        return Err(Trouble::Changed);
    }
    if !release::ours(&b) {
        return Err(Trouble::Foreign);
    }
    Ok(b)
}
fn right(b: &[u8], r: &Release) -> bool {
    b.len() as u64 == r.size && sha256(b) == r.sum
}
/// Nobody wants the one that waits any more.
pub fn forget() {
    thread("update", || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::remove_file(new(&exe()));
    });
}

/// Let the one that waits take the place of this program. When that has worked, this one only has to end, and the new one
/// begins by itself: `App::change_over` does that.
pub fn swap(link: &Link, r: Release, trial: bool) {
    let link = link.clone();
    thread("update", move || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        link.send(Msg::Updated(replace(&exe(), &r, trial)));
    });
}
fn replace(exe: &Path, r: &Release, trial: bool) -> Result<(), Trouble> {
    let (new, old) = (new(exe), old(exe));
    // It may have waited for hours, and anybody could have been at it.
    if !std::fs::read(&new).is_ok_and(|b| right(&b, r)) {
        let _ = std::fs::remove_file(&new);
        return Err(Trouble::Changed);
    }
    make_room(exe, Duration::from_secs(30));
    // Windows lets a program that is running be renamed, but not overwritten.
    let swapped = std::fs::rename(exe, &old).and_then(|_| std::fs::rename(&new, exe).inspect_err(|_| drop(std::fs::rename(&old, exe))));
    swapped.map_err(|e| {
        let _ = std::fs::remove_file(&new);
        Trouble::of(&e, r.size)
    })?;
    let mut c = Command::new(&old);
    c.args(["--handover", &std::process::id().to_string(), &r.version.to_string()]).args(trial.then_some("--try"));
    c.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().map(drop).map_err(|e| {
        let _ = std::fs::remove_file(exe);
        let _ = std::fs::rename(&old, exe);
        Trouble::Other(e.to_string())
    })
}
/// The place of the version before. Windows keeps the file of whatever is running, but lets it be renamed: the guard may still come
/// from that version, and right after an update that version watches over this one.
fn make_room(exe: &Path, time: Duration) {
    let (old, since) = (old(exe), Instant::now());
    while std::fs::remove_file(&old).is_err() && old.exists() && since.elapsed() < time {
        let free = (1..=MANY).map(|n| aside(exe, n)).find(|a| std::fs::remove_file(a).is_ok() || !a.exists());
        if free.is_none_or(|a| std::fs::rename(&old, a).is_err()) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}
/// What a program answers to `--version`, if it does so within a moment.
fn says(exe: &Path) -> Option<String> {
    let mut p = Command::new(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
    // Whoever looks for viruses wants to see a new program first, and may take a while.
    let end = wait(&mut p, Duration::from_secs(20));
    if end.is_none() {
        let _ = p.kill();
    }
    let out = p.wait_with_output().ok()?;
    end.filter(|ok| *ok).map(|_| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
/// `Some(true)`: it has ended well. `None`: it is still running after that time.
fn wait(p: &mut Child, time: Duration) -> Option<bool> {
    let since = Instant::now();
    loop {
        if let Ok(Some(s)) = p.try_wait() {
            return Some(s.success());
        }
        if since.elapsed() > time {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Start this program, and have it take the place of the copy that runs: no moment without a bar, no window that moves, and if it
/// does not get there the copy that runs just goes on. The one way to restart, whatever for; `args` are its other options.
/// It returns at once, and works in the copy that is to be replaced as well as in any other process.
pub fn take_over(exe: &Path, args: &[String]) -> std::io::Result<Child> {
    Command::new(exe).arg(crate::heir::TAKE_OVER).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn()
}
/// The old program, started under its new name: have the new one take over from the running copy, and put the files back if it ends
/// badly or never gets anywhere. The running copy is still there then.
pub fn hand_over(pid: u32, version: &str, args: &[String]) {
    let patience = [Duration::from_secs(60), Duration::from_secs(20)];
    watch_over(&exe(), pid, version, args, patience, &win::there, &memory_file());
}
/// `me`: the old one, `pid`: the copy of it that runs. `patience`: how long the new one may take until that one has gone, and then
/// until it can be spoken to, which is what `there` says.
fn watch_over(me: &Path, pid: u32, version: &str, args: &[String], patience: [Duration; 2], there: &dyn Fn() -> bool, memory: &Path) {
    // smooth.old.exe → smooth.exe
    let exe = me.with_extension("").with_extension("exe");
    if exe == me {
        return;
    }
    let ok = take_over(&exe, args).is_ok_and(|mut p| {
        let give_up = |p: &mut Child| {
            let _ = p.kill();
            let _ = p.wait();
            false
        };
        // Until then it waits for a good moment, and that may take a while.
        let since = Instant::now();
        while !guard::ended(pid, Duration::from_millis(50)) {
            if let Ok(Some(s)) = p.try_wait() {
                // Nobody else takes the place of the one that runs. Without rights it no longer needs, it goes on as another process.
                return s.success() && guard::ended(pid, patience[0]);
            }
            if since.elapsed() > patience[0] {
                return give_up(&mut p);
            }
        }
        match wait(&mut p, patience[1]) {
            // Somebody may have closed it already.
            Some(ok) => ok,
            None => there() || give_up(&mut p),
        }
    });
    if ok {
        return;
    }
    // Its guard may still be busy with the taskbar, so the file can be renamed but not deleted.
    let _ = std::fs::remove_file(new(&exe));
    if std::fs::rename(&exe, new(&exe)).and_then(|_| std::fs::rename(me, &exe)).is_ok() {
        let mut m: Memory = store::load(memory);
        m.failed = version.into();
        let _ = store::save(memory, &m);
    }
    if guard::ended(pid, Duration::ZERO) {
        let _ = Command::new(&exe).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    }
}

#[cfg(test)]
pub mod tests;
