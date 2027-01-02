// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A player that is made up and says something new all the time, behind the real session of `Windows.Media.MediaControl.dll`. It is only
//! there for a process of the test: the service of Windows never hears of it, and no player of whoever sits there is touched.
use super::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::LibraryLoader::*;

type P = *mut c_void;
/// The build of the file in which these places are known. In any other one the test has nothing to say.
const BUILD: u32 = 0xBF91_29F7;
/// `MakeAndInitialize` of the session.
const MAKE: usize = 0x3E564;

/// Whom the session has told the player to call.
static EAR: AtomicUsize = AtomicUsize::new(0);
/// How often it was asked where it is. That is its position too, in seconds.
static MOVES: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn no_other(_: P, _: *const GUID, out: *mut P) -> HRESULT {
    unsafe { *out = std::ptr::null_mut() };
    windows::Win32::Foundation::E_NOINTERFACE
}
unsafe extern "system" fn counted(_: P) -> u32 {
    1
}
unsafe extern "system" fn nothing(_: P) -> HRESULT {
    windows::Win32::Foundation::E_NOTIMPL
}
unsafe extern "system" fn app(_: P, out: *mut PCWSTR) -> HRESULT {
    unsafe { *out = w!("Stand.In") };
    HRESULT(0)
}
unsafe extern "system" fn source(_: P, out: *mut P) -> HRESULT {
    static SOURCE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    unsafe { *out = *SOURCE.get_or_init(|| object(&[(3, playback as *const () as usize), (6, line as *const () as usize), (7, listen_to as *const () as usize)])) as P };
    HRESULT(0)
}
unsafe extern "system" fn playback(_: P, out: *mut [u32; 12]) -> HRESULT {
    unsafe { *out = [0; 12] };
    HRESULT(0)
}
unsafe extern "system" fn line(_: P, out: *mut [i64; 6]) -> HRESULT {
    let n = MOVES.fetch_add(1, Relaxed) as i64 * TICKS as i64;
    unsafe { *out = [n; 6] };
    HRESULT(0)
}
unsafe extern "system" fn listen_to(_: P, ear: P, token: *mut u64) -> HRESULT {
    unsafe {
        let methods = *(ear as *const *const usize);
        std::mem::transmute::<usize, unsafe extern "system" fn(P) -> u32>(*methods.add(1))(ear);
        *token = 1;
    }
    EAR.store(ear as usize, SeqCst);
    HRESULT(0)
}
/// An object of COM that can do these things and nothing else. It is there for as long as the process.
fn object(does: &[(usize, usize)]) -> usize {
    let mut methods = vec![nothing as *const () as usize; 40];
    (methods[0], methods[1], methods[2]) = (no_other as *const () as usize, counted as *const () as usize, counted as *const () as usize);
    does.iter().for_each(|(i, f)| methods[*i] = *f);
    Box::leak(Box::new(methods.leak().as_ptr() as usize)) as *const usize as usize
}
/// `None`: this Windows has another build of the file.
fn session() -> Option<Session> {
    unsafe {
        let base = LoadLibraryW(w!("Windows.Media.MediaControl.dll")).ok()?.0 as usize;
        let head = base + *((base + 0x3C) as *const u32) as usize;
        if *((head + 8) as *const u32) != BUILD {
            return None;
        }
        let make: unsafe extern "system" fn(*mut P, *mut P) -> HRESULT = std::mem::transmute(base + MAKE);
        let (mut out, mut player) = (std::ptr::null_mut(), object(&[(4, app as *const () as usize), (11, source as *const () as usize)]) as P);
        make(&mut out, &mut player).ok().unwrap();
        Some(Session::from_raw(out))
    }
}
/// The player says that something is different: 0 how it is played, 2 where it is.
fn says(what: i32) {
    let ear = EAR.load(SeqCst) as P;
    unsafe {
        let methods = *(ear as *const *const usize);
        std::mem::transmute::<usize, unsafe extern "system" fn(P, P, i32) -> HRESULT>(*methods.add(3))(ear, std::ptr::null_mut(), what).unwrap();
    }
}

const CHILD: &str = "SMOOTH_TEST_RACE";
const LONG: Duration = Duration::from_secs(4);

/// Asked in the old way, whenever the thread liked, Windows ended such a process with 0xC0000374 in less than a second.
#[test]
fn a_player_that_changes_all_the_time_ends_nobody() {
    let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "media::race::child", "--nocapture"]).env(CHILD, "1").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    println!("{said}");
    assert!(out.status.success(), "ended with {:#X}\n{}", out.status.code().unwrap_or(0), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("got over it") || said.contains("another build"), "it did not run");
}
/// The other process. A heap that is broken takes all of it along, and no window is to tell of that.
#[test]
fn child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    unsafe {
        SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
    }
    let Some(s) = session() else { return println!("another build of Windows.Media.MediaControl.dll: nothing is known about it") };
    let (tx, rx) = channel();
    let t = Transport::new(7, s, &tx).unwrap();
    let w = Watch::new(&t, &tx).unwrap();
    let (end, song) = (Instant::now() + LONG, Song { title: "One".into(), ..Default::default() });
    let (mut reads, mut last, mut heard) = (0u64, 0.0, [0u64; 2]);
    std::thread::scope(|all| {
        for _ in 0..2 {
            all.spawn(|| {
                while Instant::now() < end {
                    says(0);
                    says(2);
                    std::thread::sleep(Duration::from_micros(50));
                }
            });
        }
        while Instant::now() < end {
            // Everything the thread does with a player, as fast as it can.
            assert_eq!(t.state().unwrap().app, "Stand.In");
            t.press(Button::Next).unwrap();
            assert!(!w.plays());
            let now = read(7, &w, &song, false, vec![], &mut Clock::default(), false).unwrap().position;
            assert!(now >= last, "{now} after {last}: it never goes back");
            last = now;
            reads += 1;
            for c in rx.try_iter() {
                heard[(c == Cmd::Changed) as usize] += 1;
            }
        }
    });
    assert!(reads > 10_000 && last > 100.0 && heard.iter().all(|n| *n > 100), "{reads} reads, {last} s, {heard:?} news");
    println!("got over it: {reads} reads, {last} s, {heard:?} news");
}
