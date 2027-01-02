// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! All of the way of an update, against a server on this computer and with a program that stands in for the real one
//! (`examples/stand_in.rs`). Nothing here talks to anybody else.
use super::*;
use smooth_core::release::{Release, Version};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::OnceLock;

/// The program that is updated, if it is not the one that runs these tests.
pub static EXE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The stand-in, telling this version and doing this when it is started.
pub fn program(version: &str, how: &str) -> Vec<u8> {
    let here = std::env::current_exe().unwrap();
    let from = here.ancestors().map(|d| d.join("examples").join("stand_in.exe")).find(|f| f.exists());
    let mut b = std::fs::read(from.expect("`cargo build -p smooth-shell --example stand_in` makes it")).unwrap();
    b.extend(format!("STAND-IN {version} {how}").bytes());
    b
}
/// A folder with an installed program in it.
pub fn installed(name: &str, version: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("buttersmooth-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("ButterSmooth.exe");
    std::fs::write(&exe, program(version, "well")).unwrap();
    exe
}
pub fn version(exe: &Path) -> String {
    says(exe).unwrap_or_default().replace("ButterSmooth ", "")
}
fn tidy(exe: &Path) {
    let dir = exe.parent().unwrap();
    // Something may still be running from there for a moment.
    for _ in 0..50 {
        if std::fs::remove_dir_all(dir).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn beside(exe: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(exe.parent().unwrap()).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}
/// What was started there, one after the other.
fn started(exe: &Path, at_least: usize) -> Vec<String> {
    let mut all = vec![];
    for _ in 0..100 {
        all = std::fs::read_to_string(exe.with_file_name("started.txt")).unwrap_or_default().lines().map(|l| l.trim().to_string()).collect();
        if all.len() >= at_least {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    all
}

// The server. What it does with a file is in its address: `…/download/<how>/ButterSmooth.exe`.

/// What it publishes: the file of `whole`, and what it says when it is asked for the newest version.
pub struct Shop {
    pub port: u16,
    pub latest: Mutex<Option<String>>,
    pub file: Mutex<Vec<u8>>,
    /// How often a file was asked for, and from which byte on last.
    asked: AtomicU32,
    from: AtomicU32,
}
pub fn shop() -> &'static Shop {
    static SHOP: OnceLock<Shop> = OnceLock::new();
    SHOP.get_or_init(|| {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::env::set_var("SMOOTH_UPDATES", format!("http://127.0.0.1:{port}"));
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                std::thread::spawn(move || serve(c));
            }
        });
        Shop { port, latest: Mutex::new(None), file: Mutex::new(program("0.99.0", "well")), asked: AtomicU32::new(0), from: AtomicU32::new(0) }
    })
}
fn serve(mut c: TcpStream) {
    let s = shop();
    let mut head = vec![];
    let mut one = [0];
    while !head.ends_with(b"\r\n\r\n") && c.read(&mut one).is_ok_and(|n| n > 0) {
        head.push(one[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
    let mut say = |code: &str, more: &str, body: &[u8]| {
        let _ = c.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n{more}\r\n", body.len()).as_bytes());
        let _ = c.write_all(body);
    };
    if path.ends_with("/releases/latest") {
        return match s.latest.lock().unwrap().clone() {
            Some(t) => say("200 OK", "", t.as_bytes()),
            None => say("404 Not Found", "", b"{}"),
        };
    }
    let how = path.rsplit('/').nth(1).unwrap_or("").to_string();
    let mut b = s.file.lock().unwrap().clone();
    let from = head.lines().find_map(|l| l.to_lowercase().strip_prefix("range: bytes=")?.strip_suffix('-')?.parse::<usize>().ok());
    s.from.store(from.unwrap_or(0) as u32, Relaxed);
    let n = s.asked.fetch_add(1, Relaxed);
    match how.as_str() {
        "gone" => return say("500 Internal Server Error", "", b"no"),
        "changed" => b[1000] ^= 1,
        "short" => b.truncate(5000),
        "long" => b.extend([0; 100_000]),
        // As GitHub does: the file lies somewhere else.
        "elsewhere" => return say("302 Found", &format!("Location: http://127.0.0.1:{}/x/download/whole/ButterSmooth.exe\r\n", s.port), b""),
        _ => {}
    }
    let (code, more) = match from {
        // This one will not begin in the middle.
        Some(_) if how == "stubborn" => ("200 OK".to_string(), String::new()),
        Some(f) => {
            let all = b.len();
            b.drain(..f.min(all));
            ("206 Partial Content".into(), format!("Content-Range: bytes {f}-{}/{all}\r\n", all - 1))
        }
        None => ("200 OK".into(), String::new()),
    };
    let _ = c.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n{more}\r\n", b.len()).as_bytes());
    match how.as_str() {
        // The connection breaks twice.
        "breaks" | "stubborn" if n < 2 => drop(c.write_all(&b[..b.len() / 3])),
        "slow" => {
            for part in b.chunks(b.len() / 48 + 1) {
                if c.write_all(part).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        _ => drop(c.write_all(&b)),
    }
}
/// The answer of GitHub about this version, whose file is served this way.
pub fn answer(version: &str, how: &str, b: &[u8]) -> String {
    serde_json::json!({
        "tag_name": format!("v{version}"), "published_at": "2027-01-10T09:12:44Z", "html_url": format!("https://github.com/{REPO}/releases/tag/v{version}"),
        "body": "### New\n- **A packet.** It stands at the end of the bar.\n",
        "assets": [{
            "name": "ButterSmooth.exe", "size": b.len(), "digest": format!("sha256:{}", sha256(b)),
            "url": format!("https://api.github.com/repos/{REPO}/releases/assets/1"),
            "browser_download_url": format!("https://github.com/{REPO}/releases/download/{how}/ButterSmooth.exe"),
        }],
    })
    .to_string()
}
fn release(how: &str) -> Release {
    let b = shop().file.lock().unwrap().clone();
    release::read(&answer("0.99.0", how, &b)).unwrap()
}
/// One after the other: they count what the server is asked.
static TURN: Mutex<()> = Mutex::new(());
fn try_it(name: &str, how: &str, change: impl Fn(&mut Release)) -> (Result<(), Trouble>, PathBuf, Vec<f32>) {
    let exe = installed(name, "0.7.0");
    let mut r = release(how);
    change(&mut r);
    shop().asked.store(0, Relaxed);
    let parts = std::cell::RefCell::new(vec![]);
    let done = get_ready(&exe, &r, &Default::default(), &|p| parts.borrow_mut().push(p));
    (done, exe, parts.into_inner())
}

#[test]
#[cfg_attr(not(debug_assertions), ignore = "only a debug build asks the server that is played; any other would ask GitHub")]
fn it_comes_and_nothing_else_has_changed() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for how in ["whole", "elsewhere"] {
        let (done, exe, parts) = try_it("comes", how, |_| {});
        assert_eq!(done, Ok(()), "{how}");
        assert_eq!(beside(&exe), ["ButterSmooth.exe", "ButterSmooth.new.exe"]);
        assert_eq!((says(&exe).unwrap(), says(&new(&exe)).unwrap()), ("ButterSmooth 0.7.0".into(), "ButterSmooth 0.99.0".into()));
        assert!(parts.windows(2).all(|w| w[0] < w[1]) && parts.last() == Some(&1.0) && parts.len() <= 51, "{parts:?}");
        tidy(&exe);
    }
}
/// It goes on where it was, or from the beginning if the server wants that, and nobody has to hear of it.
#[test]
#[cfg_attr(not(debug_assertions), ignore = "only a debug build asks the server that is played; any other would ask GitHub")]
fn a_connection_that_breaks() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (done, exe, parts) = try_it("breaks", "breaks", |_| {});
    assert_eq!(done, Ok(()));
    assert_eq!(shop().asked.load(Relaxed), 3);
    let size = shop().file.lock().unwrap().len() as u32;
    assert!(shop().from.load(Relaxed) > size / 3, "it asks only for what is missing");
    assert!(parts.windows(2).all(|w| w[0] < w[1]), "{parts:?}");
    tidy(&exe);
    let (done, exe, _) = try_it("stubborn", "stubborn", |_| {});
    // The server begins anew each time: what is there then is no more than before, so in the end it is said.
    assert_eq!(done, Err(Trouble::Silence));
    tidy(&exe);
}
#[test]
#[cfg_attr(not(debug_assertions), ignore = "only a debug build asks the server that is played; any other would ask GitHub")]
fn what_can_go_wrong_leaves_everything_as_it_was() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    type Change = fn(&mut Release);
    let same: Change = |_| {};
    let cases: [(&str, Change, Trouble); 8] = [
        ("gone", same, Trouble::Silence),
        ("changed", same, Trouble::Changed),
        ("short", same, Trouble::Silence),
        ("long", same, Trouble::Changed),
        ("whole", |r| r.sum = "0".repeat(64), Trouble::Changed),
        // More than there is on any disk.
        ("whole", |r| r.size = 1 << 60, Trouble::Room(((1u64 << 60) / 1_000_000) as u32 + 1)),
        // It says it is another version than the one that was published.
        ("whole", |r| r.version = Version(0, 98, 0), Trouble::Broken),
        // Nobody is there.
        ("nobody", |r| r.url = "http://127.0.0.1:9/ButterSmooth.exe".into(), Trouble::Silence),
    ];
    for (i, (how, change, trouble)) in cases.into_iter().enumerate() {
        let (done, exe, _) = try_it(&format!("wrong{i}"), how, change);
        match (&done, &trouble) {
            (Err(Trouble::Room(_)), Trouble::Room(_)) => {}
            _ => assert_eq!(done, Err(trouble.clone()), "{i} {how}"),
        }
        assert_eq!(beside(&exe), ["ButterSmooth.exe"], "{i} {how}: something was left there");
        assert_eq!(says(&exe).unwrap(), "ButterSmooth 0.7.0");
        assert!(!trouble.says().is_empty());
        tidy(&exe);
    }
}
/// The sum is right, but it is another program, or it does not even answer.
#[test]
#[cfg_attr(not(debug_assertions), ignore = "only a debug build asks the server that is played; any other would ask GitHub")]
fn a_program_that_is_not_ours() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let was = shop().file.lock().unwrap().clone();
    for (b, trouble) in [(b"MZ and nothing of ours".repeat(500), Trouble::Foreign), (REPO.as_bytes().repeat(200), Trouble::Broken), (program("0.99.0", "mute"), Trouble::Broken)] {
        *shop().file.lock().unwrap() = b;
        let (done, exe, _) = try_it("foreign", "whole", |_| {});
        assert_eq!(done, Err(trouble));
        assert_eq!(beside(&exe), ["ButterSmooth.exe"]);
        tidy(&exe);
    }
    *shop().file.lock().unwrap() = was;
}
#[test]
fn a_folder_one_may_not_write_to() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let exe = installed("denied", "0.7.0");
    let dir = exe.parent().unwrap().to_path_buf();
    let rights = |args: &[&str]| assert!(Command::new("icacls").arg(&dir).args(args).creation_flags(CREATE_NO_WINDOW.0).stdout(Stdio::null()).status().unwrap().success());
    // Everybody, by the number that is the same in every language.
    rights(&["/deny", "*S-1-1-0:(WD,AD)"]);
    shop().asked.store(0, Relaxed);
    let done = get_ready(&exe, &release("whole"), &Default::default(), &|_| {});
    rights(&["/remove:d", "*S-1-1-0"]);
    assert_eq!(done, Err(Trouble::Denied));
    assert_eq!(shop().asked.load(Relaxed), 0, "that is known before anything was fetched");
    assert_eq!(beside(&exe), ["ButterSmooth.exe"]);
    tidy(&exe);
}
#[test]
#[cfg_attr(not(debug_assertions), ignore = "only a debug build asks the server that is played; any other would ask GitHub")]
fn given_up_halfway() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let exe = installed("cancel", "0.7.0");
    let leash: Arc<Leash> = Default::default();
    let (cut, since) = (leash.clone(), Instant::now());
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        cut.cut();
        Instant::now()
    });
    let done = get_ready(&exe, &release("slow"), &leash, &|_| {});
    let cut = t.join().unwrap();
    assert!(done.is_err() && cut.elapsed() < Duration::from_millis(500), "it goes on for {:?}", cut.elapsed());
    assert!(since.elapsed() < Duration::from_secs(5));
    assert_eq!(beside(&exe), ["ButterSmooth.exe"]);
    tidy(&exe);
}

fn waiting(name: &str, how: &str) -> (PathBuf, Release, PathBuf) {
    let exe = installed(name, "0.7.0");
    let b = program("0.99.0", how);
    let r = release::read(&answer("0.99.0", "whole", &b)).unwrap();
    std::fs::write(new(&exe), b).unwrap();
    let memory = exe.with_file_name("update.json");
    store::save(&memory, &Memory { ran: "0.7.0".into(), ..Default::default() }).unwrap();
    (exe, r, memory)
}
/// Somebody who runs for so long: the copy that is to be replaced.
fn running(name: &str, time: Duration) -> (PathBuf, Child) {
    let exe = installed(name, "0.7.0");
    std::fs::write(&exe, program("0.7.0", &format!("for {}", time.as_millis()))).unwrap();
    let p = Command::new(&exe).spawn().unwrap();
    (exe, p)
}
const SOON: [Duration; 2] = [Duration::from_millis(1200), Duration::from_millis(600)];
/// Where all goes well, what is waited for comes, and on a busy computer it may take longer than `SOON`.
const PATIENT: [Duration; 2] = [Duration::from_secs(30), SOON[1]];
/// The two change places, and the old one is told to watch.
#[test]
fn changing_places() {
    let (exe, r, memory) = waiting("places", "well");
    assert_eq!(replace(&exe, &r, false), Ok(()));
    assert_eq!((says(&exe).unwrap(), says(&old(&exe)).unwrap()), ("ButterSmooth 0.99.0".into(), "ButterSmooth 0.7.0".into()));
    assert_eq!(started(&exe, 1), [format!("ButterSmooth.old.exe 0.7.0 --handover {} 0.99.0 --speaks=1", std::process::id())]);
    // And that old one sees that the new one takes over from the copy that runs, and is well.
    let (before, mut p) = running("before", Duration::from_millis(400));
    watch_over(&old(&exe), p.id(), "0.99.0", &["--try".into()], PATIENT, &|| true, &memory);
    p.wait().unwrap();
    assert_eq!(started(&exe, 2)[1], "ButterSmooth.exe 0.99.0 --take-over --speaks=1 --try");
    assert_eq!(says(&exe).unwrap(), "ButterSmooth 0.99.0");
    assert!(store::load::<Memory>(&memory).failed.is_empty());
    tidy(&exe);
    tidy(&before);
}
/// It ends with an error at once, or it runs and never gets to take over. The copy that runs has never been away.
#[test]
fn a_new_one_that_does_not_start() {
    for how in ["badly", "never"] {
        let (exe, r, memory) = waiting(how, how);
        assert_eq!(replace(&exe, &r, false), Ok(()));
        started(&exe, 1);
        let (before, mut p) = running(&format!("before-{how}"), Duration::from_secs(30));
        watch_over(&old(&exe), p.id(), "0.99.0", &[], SOON, &|| false, &memory);
        assert!(p.try_wait().unwrap().is_none(), "{how}: nobody has touched the one that runs");
        assert_eq!(says(&exe).unwrap(), "ButterSmooth 0.7.0", "{how}: the old file is back in its place");
        assert_eq!(started(&exe, 2)[1..], ["ButterSmooth.exe 0.99.0 --take-over --speaks=1"], "{how}: and there is no second one of it");
        // What is said at the next start, if nobody could say it before, and that it is not offered again by itself.
        let mut m: Memory = store::load(&memory);
        assert_eq!(m.failed, "0.99.0");
        assert_eq!(m.begin(Version(0, 7, 0), true, 1), Some(release::News::Failed("0.99.0".into())));
        assert!(!m.unread && !m.fine(Version(0, 99, 0)));
        p.kill().unwrap();
        p.wait().unwrap();
        clean_beside(&exe);
        tidy(&exe);
        tidy(&before);
    }
}
/// It has taken over, and then it is never seen: the old one begins again.
#[test]
fn a_new_one_that_ends_after_that() {
    let (exe, r, memory) = waiting("after", "never");
    assert_eq!(replace(&exe, &r, false), Ok(()));
    started(&exe, 1);
    let (before, mut p) = running("before-after", Duration::from_millis(300));
    watch_over(&old(&exe), p.id(), "0.99.0", &[], SOON, &|| false, &memory);
    p.wait().unwrap();
    assert_eq!(started(&exe, 3)[1..], ["ButterSmooth.exe 0.99.0 --take-over --speaks=1", "ButterSmooth.exe 0.7.0"]);
    assert_eq!((says(&exe).unwrap(), store::load::<Memory>(&memory).failed), ("ButterSmooth 0.7.0".into(), "0.99.0".into()));
    clean_beside(&exe);
    tidy(&exe);
    tidy(&before);
}
/// It waited for hours, and somebody was at it.
#[test]
fn what_waited_is_checked_again() {
    let (exe, r, _) = waiting("later", "well");
    std::fs::write(new(&exe), program("6.6.6", "well")).unwrap();
    assert_eq!(replace(&exe, &r, false), Err(Trouble::Changed));
    assert_eq!(says(&exe).unwrap(), "ButterSmooth 0.7.0");
    assert!(!new(&exe).exists() && started(&exe, 0).is_empty());
    tidy(&exe);
}
#[test]
fn names_of_the_files() {
    let exe = Path::new(r"C:\Some.folder\ButterSmooth.exe");
    assert_eq!(new(exe), Path::new(r"C:\Some.folder\ButterSmooth.new.exe"));
    assert_eq!(old(exe).with_extension("").with_extension("exe"), exe);
}
/// Two updates in a row: the second one waits for whoever reads the file, and moves it out of the way if it is running.
#[test]
fn the_place_of_the_one_before_is_made_free() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("buttersmooth-room-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("ButterSmooth.exe");
    let old = old(&exe);
    std::fs::write(&old, format!("the one before {REPO}")).unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&old).unwrap();
    make_room(&exe, Duration::from_millis(100));
    assert!(old.exists());
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    make_room(&exe, Duration::from_secs(20));
    assert!(!old.exists());
    t.join().unwrap();
    // Two guards, each from a version of its own.
    let ping = Path::new(&std::env::var("SystemRoot").unwrap()).join(r"System32\ping.exe");
    let mut running = [0, 1].map(|_| {
        std::fs::write(&old, [std::fs::read(&ping).unwrap(), REPO.into()].concat()).unwrap();
        let p = Command::new(&old).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().unwrap();
        let since = Instant::now();
        make_room(&exe, Duration::from_secs(20));
        assert!(!old.exists() && since.elapsed() < Duration::from_secs(2));
        p
    });
    assert!(aside(&exe, 1).exists() && aside(&exe, 2).exists());
    for p in &mut running {
        p.kill().unwrap();
        p.wait().unwrap();
    }
    clean_beside(&exe);
    std::fs::remove_dir(dir).unwrap();
}
/// What `winget upgrade` does while the bar is there: the file changes, and whoever runs goes on.
#[test]
fn an_installer_puts_it_over_one_that_runs() {
    let exe = installed("placed", "1.0.0");
    let from = exe.with_file_name("download.exe");
    std::fs::write(&from, program("1.1.0", "well")).unwrap();
    // One that runs until it is told otherwise.
    std::fs::write(&exe, program("1.0.0", "never")).unwrap();
    let mut runs = Command::new(&exe).arg("--take-over").stdin(Stdio::null()).stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().unwrap();
    started(&exe, 1);
    assert!(std::fs::OpenOptions::new().write(true).open(&exe).is_err(), "Windows keeps the file of what runs");
    for _ in 0..2 {
        place(&from, &exe).unwrap();
        assert_eq!(version(&exe), "1.1.0");
        assert!(runs.try_wait().unwrap().is_none(), "nobody has ended it");
    }
    let _ = (runs.kill(), runs.wait());
    clean_beside(&exe);
    assert!(place(&exe.with_file_name("nothing.exe"), &exe).is_err());
    assert_eq!(version(&exe), "1.1.0", "the one that was there still is");
    assert!(!beside(&exe).iter().any(|f| f.contains(".old") || f.contains(".setup")), "{:?}", beside(&exe));
    // And where there is none yet.
    std::fs::remove_file(&exe).unwrap();
    place(&from, &exe).unwrap();
    assert_eq!(version(&exe), "1.1.0");
    tidy(&exe);
}
/// Beside the program lies what somebody has put there, under the very names we use. None of it is ours.
#[test]
fn files_of_others_beside_the_program_stay() {
    let exe = installed("others", "0.1.0");
    let from = exe.with_file_name("download.exe");
    std::fs::write(&from, program("0.2.0", "well")).unwrap();
    let theirs = ["setup.exe", "setup-0123456789abcdef.exe", "new.exe", "old.exe", "old3.exe"].map(|e| exe.with_extension(e));
    theirs.iter().for_each(|f| std::fs::write(f, f.to_string_lossy().as_bytes()).unwrap());
    let whole = |f: &PathBuf| std::fs::read(f).is_ok_and(|b| b == f.to_string_lossy().as_bytes());
    clean_beside(&exe);
    assert!(place(&exe.with_file_name("nothing.exe"), &exe).is_err());
    assert!(theirs.iter().all(whole), "{:?}", beside(&exe));
    // Whoever needs a name gives what has it another one.
    place(&from, &exe).unwrap();
    clean_beside(&exe);
    assert_eq!(version(&exe), "0.2.0");
    assert!(theirs.iter().filter(|f| !f.ends_with("ButterSmooth.old.exe")).all(whole));
    assert_eq!(std::fs::read(aside(&exe, 1)).unwrap(), theirs[3].to_string_lossy().as_bytes());
    assert_eq!(beside(&exe).len(), 2 + theirs.len(), "{:?}", beside(&exe));
    tidy(&exe);
}
/// All that 0.1.0 can leave there is known, and what this version leaves when it is interrupted.
#[test]
fn what_earlier_versions_left_goes() {
    let exe = installed("leftovers", "0.2.0");
    for left in ["old.exe", "old1.exe", "old9.exe", "setup-0123456789abcdef.exe"] {
        std::fs::write(exe.with_extension(left), program("0.1.0", "well")).unwrap();
    }
    // It made the file first and fetched then.
    std::fs::write(new(&exe), "").unwrap();
    clean_beside(&exe);
    assert_eq!(beside(&exe), ["ButterSmooth.exe", "ButterSmooth.setup-0123456789abcdef.exe"], "another one may be installing just now");
    let old = std::fs::FileTimes::new();
    let f = std::fs::OpenOptions::new().write(true).open(exe.with_extension("setup-0123456789abcdef.exe")).unwrap();
    use std::os::windows::fs::FileTimesExt;
    f.set_times(old.set_created(std::time::SystemTime::now() - 2 * RESTS)).unwrap();
    drop(f);
    clean_beside(&exe);
    assert_eq!(beside(&exe), ["ButterSmooth.exe"]);
    let one = setup(&exe).unwrap();
    assert!(is_setup(&exe, &one) && one != setup(&exe).unwrap() && !is_setup(&exe, &exe.with_extension("setup.exe")));
    tidy(&exe);
}

/// Nothing that lies about in `PATH` takes part in an update: only our own program is started, by its full path.
#[test]
fn an_update_starts_nobody_else() {
    let all: Vec<&str> = include_str!("../update.rs").split("Command::new(").skip(1).map(|t| t.split(')').next().unwrap()).collect();
    assert!(all.len() >= 4 && all.iter().all(|a| ["exe", "&exe", "&old"].contains(a)), "{all:?}");
}
