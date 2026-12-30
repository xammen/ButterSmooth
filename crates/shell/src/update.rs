//! Updating, in two steps. First the new version is fetched, checked and tried, while nothing changes. It waits next to the
//! program until the moment is right. Then the two change places: the old file stays next to the new one, and that old program
//! watches over the first seconds: if the new one does not start, everything goes back to how it was.
use crate::jobs::{Link, Msg};
use crate::{guard, win};
use smooth_core::release::{self, Memory, Release, Trouble, REPO};
use smooth_core::store;
use smooth_platform::swap::{number, swap};
use smooth_platform::util::{random, sha256, thread};
use smooth_platform::web::{self, Leash};
use smooth_platform::{before, contract};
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
/// Once nobody needs them any more. Reading them takes a moment, so not here; one that comes meanwhile is another file and stays.
pub fn clean() {
    let all: Vec<_> = left_beside(&exe()).into_iter().filter_map(|f| Some((number(&f)?, f))).collect();
    if !all.is_empty() {
        thread("clean", move || all.iter().filter(|(n, f)| number(f) == Some(*n)).for_each(|(_, f)| discard(f)));
    }
}
pub fn clean_beside(exe: &Path) {
    left_beside(exe).iter().for_each(|f| discard(f));
}
/// What may have been left there, by its name: by this version, or by 0.1.0, which knew all of them but the last kind.
fn left_beside(exe: &Path) -> Vec<PathBuf> {
    let known = [new(exe), old(exe)].into_iter().chain((1..=MANY).map(|n| aside(exe, n))).filter(|f| f.exists());
    let all = exe.parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten();
    // One that is young may still be on its way to its place.
    let rests = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.created()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t > RESTS));
    known.chain(all.filter(|e| is_setup(exe, &e.path()) && rests(e)).map(|e| e.path())).collect()
}
/// A name says little: only what is a version of this program goes. Until 0.2 an empty file lay there while a version was on its way.
fn discard(f: &Path) {
    if f.metadata().is_ok_and(|m| m.is_file() && m.len() == 0) || before::ours(f) {
        let _ = std::fs::remove_file(f);
    }
}
/// A new name beside the program, for the copy that is about to take its place.
fn setup(exe: &Path) -> std::io::Result<PathBuf> {
    let n = random::<8>().map(u64::from_ne_bytes).ok_or(std::io::ErrorKind::Other)?;
    let to = exe.with_extension(format!("{SETUP}{n:016x}.exe"));
    // Not over anything that is there, whatever it is called.
    std::fs::File::create_new(&to).map(|_| to)
}
fn is_setup(exe: &Path, f: &Path) -> bool {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let begins = name(&exe.with_extension(SETUP));
    let n = name(f).strip_prefix(&begins).and_then(|n| n.strip_suffix(".exe")).map(str::to_string);
    n.is_some_and(|n| n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit()))
}
const SETUP: &str = "setup-";
const RESTS: Duration = Duration::from_secs(3600);
/// Where the file of a version goes that is still in use: the guard outlives several of them.
fn aside(exe: &Path, n: usize) -> PathBuf {
    exe.with_extension(format!("old{n}.exe"))
}
const MANY: usize = 9;

/// GitHub shows a private repository only to those who have signed in, and `gh` has, if it is there.
/// ButterSmooth itself never sees a password or a token.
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
    // It is to be another file than the one that may have been left there, see `clean`.
    let _ = std::fs::remove_file(&to);
    let mut file = std::fs::File::create(&to).map_err(|e| Trouble::of(&e, r.size))?;
    let done = bytes(r, leash, say).and_then(|b| {
        use std::io::Write;
        file.write_all(&b).and_then(|()| file.sync_all()).map_err(|e| Trouble::of(&e, r.size))
    });
    // Nobody can start a file that is open.
    drop(file);
    let done = done.and_then(|()| if says(&to).as_deref() == Some(&format!("{} {}", smooth_core::NAME, r.version)) { Ok(()) } else { Err(Trouble::Broken) });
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
            // In steps of two, but the last one is always told, however the pieces fall.
            if p >= told + 2 || p == 100 && told < 100 {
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
        discard(&new(&exe()));
    });
}

/// Let the one that waits take the place of this program. When that has worked, this one only has to end, and the new one
/// begins by itself: `App::change_over` does that.
pub fn change(link: &Link, r: Release, trial: bool) {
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
        discard(&new);
        return Err(Trouble::Changed);
    }
    make_room(exe, Duration::from_secs(30));
    swap(exe, &new, &old).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        Trouble::of(&e, r.size)
    })?;
    let mut c = Command::new(&old);
    c.args(["--handover", &std::process::id().to_string(), &r.version.to_string(), &contract::speaks()]).args(trial.then_some("--try"));
    c.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().map(drop).map_err(|e| {
        let _ = swap(exe, &old, &new);
        let _ = std::fs::remove_file(&new);
        Trouble::Other(e.to_string())
    })
}
/// The place of the version before. Windows keeps the file of whatever is running, but lets it be renamed: the guard may still come
/// from that version, and right after an update that version watches over this one.
fn make_room(exe: &Path, time: Duration) {
    let (old, since) = (old(exe), Instant::now());
    let free = |f: &Path| {
        discard(f);
        !f.exists()
    };
    while !free(&old) && since.elapsed() < time {
        // What is none of ours only gets another name.
        let free = (1..=MANY).map(|n| aside(exe, n)).find(|a| free(a));
        if free.is_none_or(|a| std::fs::rename(&old, a).is_err()) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}
/// Copy a program to where it is installed, also over one that runs: a bar, its guard, or the carrier a browser keeps for our
/// extension. If it fails, the one that was there still is.
pub fn place(from: &Path, to: &Path) -> std::io::Result<()> {
    if !to.exists() {
        return std::fs::copy(from, to).map(drop);
    }
    let next = setup(to)?;
    let done = std::fs::copy(from, &next).and_then(|_| {
        make_room(to, Duration::from_secs(10));
        swap(to, &next, &old(to))
    });
    if done.is_ok() {
        // What still runs goes later, see `clean`.
        discard(&old(to));
    } else {
        let _ = std::fs::remove_file(next);
    }
    done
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
    successor(exe, args).spawn()
}
/// The same, not started yet.
pub fn successor(exe: &Path, args: &[String]) -> Command {
    let mut c = Command::new(exe);
    c.args([crate::heir::TAKE_OVER, &contract::speaks()]).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0);
    c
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
    // ButterSmooth.old.exe → ButterSmooth.exe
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
    if swap(&exe, me, &new(&exe)).is_ok() {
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
