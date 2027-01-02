// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The way between ButterSmooth and its extension in the browser: native messaging. The browser starts this program once
//! more, with our extension as the first argument. That copy has no windows and no settings. It only carries messages
//! between the browser and a pipe on which the ButterSmooth that runs is listening, and ends with either of them.
//!
//! The pipe can be opened by the same user on the same computer and by nobody else. What the messages mean is in
//! `core/tube.rs`.
use crate::{image, util, web, Post};
use smooth_core::tube::{self as says, Said, LIMIT};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Owned, Result, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Registry::HKEY;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

/// Where browsers look for programs an extension may talk to. Chrome and Brave look here; Chromium and what is made of it, like
/// Helium, look here after their own place, and Edge after both. So one entry is enough for all of them.
/// See `LaunchContext::FindManifest` in Chromium, and https://learn.microsoft.com/microsoft-edge/extensions/developer-guide/native-messaging
const HOSTS: &str = r"Software\Google\Chrome\NativeMessagingHosts";
/// Two browsers, and a page that loads again before the old line is closed.
const LINES: usize = 4;
/// More messages than that in a second are not from a page where somebody listens to music. They wait.
const BUSY: u32 = 60;

// Files and the entry in the registry.

/// Where all of it is kept.
fn folder() -> PathBuf {
    util::data_dir().join("youtube-music")
}
/// What somebody loads into the browser.
pub fn extension() -> PathBuf {
    folder().join("extension")
}
/// Put the extension on the disk, by what belongs in it, and say where this program is. `root` is HKEY_CURRENT_USER.
pub fn set_up(root: HKEY, exe: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    write(&extension(), files)?;
    // A browser goes on loading them from where they were when somebody added them.
    let before = earlier().join("extension");
    if before != extension() && before.is_dir() {
        write(&before, files)?;
    }
    let file = folder().join("host.json");
    smooth_core::store::write_atomic(&file, says::manifest(&exe.to_string_lossy()).as_bytes())?;
    util::reg_set_text(root, &format!(r"{HOSTS}\{}", says::HOST), "", &file.to_string_lossy()).map_err(|e| io::Error::other(e.message()))
}
/// Where a version before 0.1.0 had it.
fn earlier() -> PathBuf {
    crate::before::dir().join("youtube-music")
}
/// Whether browsers are still led to the program that was there before 0.1.0.
pub fn leads_back(root: HKEY) -> bool {
    let file = earlier().join("host.json");
    file != folder().join("host.json") && util::reg_text(root, &format!(r"{HOSTS}\{}", says::HOST), "").is_some_and(|f| Path::new(&f) == file)
}
/// The program lies somewhere else now. Only if it was this copy that the browser knew.
pub fn moved(from: &Path, to: &Path) -> io::Result<()> {
    let file = folder().join("host.json");
    let ours = |exe: &Path| says::manifest(&exe.to_string_lossy());
    if std::fs::read_to_string(&file).is_ok_and(|t| t == ours(from)) {
        smooth_core::store::write_atomic(&file, ours(to).as_bytes())?;
    }
    Ok(())
}
fn write(dir: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    for (name, body) in files {
        let to = dir.join(name);
        // A browser that has it open notices every write.
        if std::fs::read(&to).is_ok_and(|old| old == *body) {
            continue;
        }
        std::fs::create_dir_all(to.parent().unwrap_or(dir))?;
        std::fs::write(&to, body)?;
    }
    Ok(())
}
/// Take all of that away again.
pub fn undo(root: HKEY) {
    util::reg_delete_tree(root, &format!(r"{HOSTS}\{}", says::HOST));
    let _ = std::fs::remove_dir_all(folder());
    let _ = std::fs::remove_dir_all(earlier());
}

// The pipe.

/// The user, as Windows writes them down.
pub(crate) fn me() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = Owned::new(token);
        let mut b = [0u64; 32];
        let mut n = 0;
        GetTokenInformation(*token, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n)?;
        text(&(*(b.as_ptr() as *const TOKEN_USER)).User.Sid)
    }
}
unsafe fn text(sid: &PSID) -> Result<String> {
    let mut s = PWSTR::null();
    ConvertSidToStringSidW(*sid, &mut s)?;
    let out = s.to_string().unwrap_or_default();
    LocalFree(Some(HLOCAL(s.0 as _)));
    Ok(out)
}
/// Another data folder is another ButterSmooth. Right after an update the browser may still run the carrier of the version before, and
/// both have to meet here, so this name stays. That of a version before 0.1.0 waited elsewhere: it ends together with it, and by the
/// time the extension asks for the next one, the entry in the registry leads here.
fn name(sid: &str) -> HSTRING {
    let home = util::data_dir().to_string_lossy().to_lowercase();
    let sum = home.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!(r"\\.\pipe\ButterSmooth.YouTubeMusic.{sid}.{sum:016x}").into()
}

/// One end of the pipe. Reading and writing at the same time takes overlapped calls on Windows.
pub(crate) struct End(pub(crate) HANDLE);
// The handle of a pipe may be used from any thread.
unsafe impl Send for End {}
unsafe impl Sync for End {}
impl Drop for End {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
impl End {
    /// Do something that may take a while, and wait for it.
    pub(crate) fn wait(&self, start: impl FnOnce(*mut OVERLAPPED) -> Result<()>) -> io::Result<usize> {
        self.wait_until(None, start)
    }
    /// The same, but not longer than that.
    pub(crate) fn wait_until(&self, end: Option<Instant>, start: impl FnOnce(*mut OVERLAPPED) -> Result<()>) -> io::Result<usize> {
        let lost = |e: windows::core::Error| io::Error::other(e.message());
        unsafe {
            let event = Owned::new(CreateEventW(None, true, false, None).map_err(lost)?);
            let mut o = OVERLAPPED { hEvent: *event, ..Default::default() };
            if let Err(e) = start(&mut o) {
                if e.code() == ERROR_PIPE_CONNECTED.to_hresult() {
                    return Ok(0);
                }
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return Err(lost(e));
                }
            }
            let left = |t: Instant| t.saturating_duration_since(Instant::now()).as_millis() as u32;
            let late = end.is_some_and(|t| WaitForSingleObject(*event, left(t)) != WAIT_OBJECT_0);
            if late {
                let _ = CancelIoEx(self.0, Some(&o));
            }
            // Also after giving up: until then Windows may still write to where the caller wants it.
            let mut n = 0;
            GetOverlappedResult(self.0, &o, &mut n, true).map_err(lost)?;
            Ok(n as usize)
        }
    }
    /// Whose is it? Anybody can open a pipe of any name first.
    pub(crate) fn belongs_to(&self, sid: &str) -> Result<bool> {
        unsafe {
            let (mut owner, mut d) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
            GetSecurityInfo(self.0, SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut owner), None, None, None, Some(&mut d)).ok()?;
            let whose = text(&owner);
            LocalFree(Some(HLOCAL(d.0)));
            Ok(whose? == sid)
        }
    }
    /// Whoever waits on it stops waiting.
    pub(crate) fn let_go(&self) {
        unsafe {
            let _ = CancelIoEx(self.0, None);
            let _ = DisconnectNamedPipe(self.0);
        }
    }
}
impl Read for &End {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.wait(|o| unsafe { ReadFile(self.0, Some(b), None, Some(o)) })
    }
}
impl Write for &End {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.wait(|o| unsafe { WriteFile(self.0, Some(b), None, Some(o)) })
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A message has its length in front, the way the browser wants it. The same all along the way.
fn take(from: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut n = [0; 4];
    from.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n == 0 || n > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut b = vec![0; n];
    from.read_exact(&mut b)?;
    Ok(b)
}
fn give(to: &mut impl Write, b: &[u8]) -> io::Result<()> {
    if b.is_empty() || b.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut all = (b.len() as u32).to_le_bytes().to_vec();
    all.extend_from_slice(b);
    to.write_all(&all)?;
    to.flush()
}

pub enum Event {
    /// The number of the line, and what came over it.
    Said(u64, Said),
    Gone(u64),
}
struct Shared {
    /// With each the process at its other end, or 0: the copy of this program that the browser has started.
    lines: Mutex<Vec<(u64, Arc<End>, u32)>>,
    over: AtomicBool,
}
/// Listens for the extension. It sleeps unless something comes, and stops when it is dropped.
pub struct Listener(Arc<Shared>, Sender<(u64, Vec<u8>)>);
impl Listener {
    pub fn start(post: Post<Event>) -> Listener {
        let all = Arc::new(Shared { lines: Default::default(), over: Default::default() });
        let (tx, rx) = channel::<(u64, Vec<u8>)>();
        let from = all.clone();
        // Whoever does not read holds up this thread and not the interface.
        util::thread("tube-out", move || {
            while let Ok((line, body)) = rx.recv() {
                let end = from.lines.lock().unwrap().iter().find(|l| l.0 == line).map(|l| l.1.clone());
                if let Some(e) = end.filter(|e| give(&mut &**e, &body).is_err()) {
                    e.let_go();
                }
            }
        });
        let mine = all.clone();
        util::thread("tube-door", move || {
            static COUNT: AtomicU64 = AtomicU64::new(1);
            let Ok(sid) = me() else { return };
            // The ButterSmooth before this one may still be on its way out.
            let first = (0..40).find_map(|i| {
                if i > 0 {
                    std::thread::sleep(Duration::from_millis(500));
                }
                if mine.over.load(SeqCst) {
                    None
                } else {
                    door(&sid, true).ok()
                }
            });
            let Some(mut end) = first else { return };
            loop {
                let came = end.wait(|o| unsafe { ConnectNamedPipe(end.0, Some(o)) });
                if mine.over.load(SeqCst) {
                    return;
                }
                let next = door(&sid, false).ok();
                if came.is_ok() {
                    let id = COUNT.fetch_add(1, SeqCst);
                    let mut lines = mine.lines.lock().unwrap();
                    if lines.len() < LINES {
                        let mut process = 0;
                        let _ = unsafe { GetNamedPipeClientProcessId(end.0, &mut process) };
                        lines.push((id, end.clone(), process));
                        drop(lines);
                        let (all, post) = (mine.clone(), post.clone());
                        util::thread("tube-line", move || {
                            hear(&end, |s| post(Event::Said(id, s)));
                            all.lines.lock().unwrap().retain(|l| l.0 != id);
                            post(Event::Gone(id));
                        });
                    }
                }
                match next {
                    Some(n) => end = n,
                    None => return,
                }
            }
        });
        Listener(all, tx)
    }
    /// Which process is at the other end of this line. The browser is above it.
    pub fn process(&self, line: u64) -> Option<u32> {
        self.0.lines.lock().unwrap().iter().find(|l| l.0 == line).map(|l| l.2).filter(|p| *p != 0)
    }
    /// Say something over this line.
    pub fn send(&self, line: u64, v: &serde_json::Value) {
        let _ = self.1.send((line, v.to_string().into_bytes()));
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.0.over.store(true, SeqCst);
        // Whoever waits at the door wakes up, sees that it is over and closes it.
        drop(knock());
        for (_, l, _) in self.0.lines.lock().unwrap().drain(..) {
            l.let_go();
        }
    }
}
const BUFFER: u32 = 64 << 10;

/// An end that waits for somebody. Only this user gets in, and nobody over the network.
fn door(sid: &str, first: bool) -> Result<Arc<End>> {
    let once = if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
    let (open, mode) = (PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | once, PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS);
    owned_by(sid, |how| unsafe { CreateNamedPipeW(&name(sid), open, mode, LINES as u32 + 1, BUFFER, BUFFER, 0, Some(how)) }).map(Arc::new)
}
/// A pipe that belongs to this user and is for nobody else. It has to be said: what an administrator's program makes belongs to all
/// administrators otherwise.
pub(crate) fn owned_by(sid: &str, make: impl FnOnce(&SECURITY_ATTRIBUTES) -> HANDLE) -> Result<End> {
    unsafe {
        let mut d = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(format!("O:{sid}D:P(A;;GA;;;{sid})")), SDDL_REVISION_1, &mut d, None)?;
        let h = make(&SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: d.0, bInheritHandle: false.into() });
        let e = windows::core::Error::from_thread();
        LocalFree(Some(HLOCAL(d.0)));
        if h.is_invalid() {
            return Err(e);
        }
        Ok(End(h))
    }
}
/// Everything that comes over a line, until it ends or something comes that makes no sense.
fn hear(end: &Arc<End>, mut post: impl FnMut(Said)) {
    let (mut since, mut n) = (Instant::now(), 0);
    while let Ok(b) = take(&mut &**end) {
        n += 1;
        if n > BUSY {
            std::thread::sleep(Duration::from_secs(1).saturating_sub(since.elapsed()));
        }
        if since.elapsed() >= Duration::from_secs(1) {
            (since, n) = (Instant::now(), 0);
        }
        // What we do not understand may be from a newer extension.
        if let Some(s) = says::read(&b) {
            post(s);
        }
    }
    end.let_go();
}

// The copy that the browser starts.

/// Carry messages until one side is gone. Nothing is understood, kept or written down on the way.
pub fn carry() -> i32 {
    let Ok(end) = knock() else { return 1 };
    let end = Arc::new(end);
    let back = end.clone();
    std::thread::spawn(move || {
        let mut out = io::stdout().lock();
        while take(&mut &*back).and_then(|b| give(&mut out, &b)).is_ok() {}
        // ButterSmooth ended, or does not want this any more. The browser hears of it because this program ends.
        std::process::exit(0);
    });
    let mut from = io::stdin().lock();
    while take(&mut from).and_then(|b| give(&mut &*end, &b)).is_ok() {}
    0
}
/// The ButterSmooth that runs, if there is one, and if it is this user's.
fn knock() -> Result<End> {
    let sid = me()?;
    let name = name(&sid);
    let mut left = 20;
    let end = loop {
        // It may learn who we are, but not act in our name.
        match unsafe { CreateFileW(&name, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None) } {
            Ok(h) => break End(h),
            // Somebody else has just gone in, and the next end is not there yet.
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && left > 0 => {
                left -= 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(e),
        }
    };
    if !end.belongs_to(&sid)? {
        return Err(E_ACCESSDENIED.into());
    }
    Ok(end)
}

/// A cover, square like those of records: of a video the middle.
pub fn cover(url: &str, side: u32) -> Option<image::Pixels> {
    if !says::picture(url) {
        return None;
    }
    let b = web::send("GET", url, "", &[], 6 << 20).ok().filter(|r| r.status == 200)?.body;
    let p = image::decode(&b, side).ok()?;
    let m = smooth_core::thumb::middle(p.w, p.h);
    Some(if p.w == p.h { p } else { p.crop(m) })
}

/// The cover of the song that plays, as fine as it is shown anywhere: `side` pixels, or as many as there are. The address is that of
/// the small one the page has; better ones are tried first.
pub fn art(url: &str, side: u32) -> Option<image::Pixels> {
    let film = url.starts_with("https://i.ytimg.com/");
    says::pictures(url, side).iter().find_map(|u| {
        let b = web::send("GET", u, "", &[], 6 << 20).ok().filter(|r| r.status == 200)?.body;
        sharp(&b, side, film)
    })
}
fn sharp(b: &[u8], side: u32, film: bool) -> Option<image::Pixels> {
    if film {
        // The grey picture that stands for one that is missing is no larger than that.
        return crate::media::square(b, side * 16 / 9).filter(|p| p.w > 90);
    }
    let p = image::decode(b, side).ok()?;
    Some(if p.w == p.h { p } else { p.crop(smooth_core::thumb::middle(p.w, p.h)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    /// A record keeps its edges, of a film the middle is left, and the grey picture is none.
    #[test]
    fn covers_are_cut_to_what_is_seen() {
        let png = |w: u32, h: u32, f: &dyn Fn(u32, u32) -> u8| {
            let bgra = (0..w * h).flat_map(|i| [f(i % w, i / w); 3].into_iter().chain([255])).collect();
            image::png(&image::Pixels { w, h, bgra }).unwrap()
        };
        let busy = |x: u32, y: u32| (x * 7 + y * 13) as u8 | 64;
        let of = |b: &[u8], film| sharp(b, 544, film).map(|p| (p.w, p.h));
        assert_eq!(of(&png(800, 800, &busy), false), Some((544, 544)));
        assert_eq!(of(&png(300, 300, &busy), false), Some((300, 300)), "nothing is made larger than it is");
        let (w, h) = of(&png(1280, 720, &busy), true).unwrap();
        assert!(w == h && (540..=548).contains(&w), "{w} {h}");
        // Black above and below, as in the pictures of old videos.
        let (w, h) = of(&png(480, 360, &|x, y| if (45..315).contains(&y) { busy(x, y) } else { 0 }), true).unwrap();
        assert!(w == h && w <= 270, "{w} {h}");
        assert_eq!(of(&png(120, 90, &busy), true), None);
        assert_eq!(of(b"<html>", true), None);
    }
    use std::sync::mpsc::Receiver;

    #[test]
    fn messages_keep_their_length_and_long_ones_end_it() {
        let mut b = vec![];
        give(&mut b, b"{}").unwrap();
        assert_eq!(b, [2, 0, 0, 0, b'{', b'}']);
        assert_eq!(take(&mut &b[..]).unwrap(), b"{}");
        for bad in [&[0u8, 0, 0, 0][..], &[255, 255, 255, 255, 1], &[9, 0, 0, 0, 1], &[1]] {
            assert!(take(&mut &bad[..]).is_err());
        }
        assert!(give(&mut vec![], &vec![0; LIMIT + 1]).is_err());
    }
    /// How large they come, and how long it takes. `COVER`: an address the page has for a small one. A free film otherwise.
    #[test]
    #[ignore = "asks Google for pictures"]
    fn covers_come_as_large_as_they_are_wanted() {
        let url = std::env::var("COVER").unwrap_or("https://i.ytimg.com/vi/aqz-KE-bpKQ/sddefault.jpg".into());
        for side in [544, 720] {
            let begun = Instant::now();
            let (small, large) = (cover(&url, 300).map(|p| (p.w, p.h)), art(&url, side).map(|p| (p.w, p.h, p.bgra.len() >> 10)));
            println!("{side}: {large:?} KB instead of {small:?}, both in {} ms", begun.elapsed().as_millis());
            assert!(large.is_some_and(|l| l.0 == l.1 && l.0 + 8 >= side));
        }
        assert!(art("https://i.ytimg.com/vi/aaaaaaaaaaa/hq720.jpg", 544).is_none(), "one that does not exist is grey, and not shown");
    }
    fn listen() -> (Listener, Receiver<Event>) {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        (Listener::start(Arc::new(move |e| _ = tx.lock().unwrap().send(e))), rx)
    }
    fn come() -> End {
        (0..100)
            .find_map(|_| {
                knock().ok().or_else(|| {
                    std::thread::sleep(Duration::from_millis(20));
                    None
                })
            })
            .expect("nobody opens")
    }
    #[test]
    fn a_line_carries_both_ways_and_ends_with_either_side() {
        let soon = Duration::from_secs(5);
        let (l, rx) = listen();
        let end = come();
        give(&mut &end, br#"{"t":"hello","v":"1.0.0"}"#).unwrap();
        let Ok(Event::Said(id, Said::Hello(v, _))) = rx.recv_timeout(soon) else { panic!() };
        assert_eq!(v, "1.0.0");
        assert_eq!((l.process(id), l.process(id + 9)), (Some(std::process::id()), None));
        l.send(id, &json!({ "do": "again" }));
        assert_eq!(take(&mut &end).unwrap(), br#"{"do":"again"}"#);
        // Somebody else comes while the first is still there.
        let other = come();
        give(&mut &other, br#"{"t":"bye"}"#).unwrap();
        assert!(matches!(rx.recv_timeout(soon), Ok(Event::Said(i, Said::Bye)) if i != id));
        drop(other);
        assert!(matches!(rx.recv_timeout(soon), Ok(Event::Gone(i)) if i != id));
        // Nonsense is not heard, and what is too long ends the line.
        give(&mut &end, b"nonsense").unwrap();
        (&end).write_all(&u32::MAX.to_le_bytes()).unwrap();
        assert!(matches!(rx.recv_timeout(soon), Ok(Event::Gone(i)) if i == id));
        assert!(take(&mut &end).is_err());
        let end = come();
        drop(l);
        assert!(take(&mut &end).is_err());
        std::thread::sleep(Duration::from_millis(200));
        assert!(knock().is_err(), "nobody is there any more");
    }
    /// In a registry of its own, which is a file and gone afterwards. The user's is never touched.
    #[test]
    fn what_is_written_down_is_taken_away_again() {
        use windows::Win32::System::Registry::*;
        let dir = std::env::temp_dir().join(format!("buttersmooth-tube-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut root = HKEY::default();
        unsafe { RegLoadAppKeyW(&HSTRING::from(dir.join("hive").as_os_str()), &mut root, KEY_ALL_ACCESS.0, 0, None) }.ok().unwrap();
        let path = format!(r"{HOSTS}\{}", says::HOST);
        write(&dir.join("extension"), &[("a.js", b"1"), ("b/c.js", b"2")]).unwrap();
        assert_eq!(std::fs::read(dir.join("extension/b/c.js")).unwrap(), b"2");
        util::reg_set_text(root, &path, "", "x").unwrap();
        assert_eq!(util::reg_text(root, &path, "").as_deref(), Some("x"));
        util::reg_delete_tree(root, &path);
        assert_eq!(util::reg_text(root, &path, ""), None);
        assert!(util::reg_keys(root, HOSTS).is_empty());
        unsafe { _ = RegCloseKey(root) };
        let _ = std::fs::remove_dir_all(dir);
    }
}
