// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The helper of OpenAI: the part of Codex that is made for other programs, for ChatGPT plans that cannot be asked directly. It is
//! fetched only after a click, as OpenAI publishes it, and nothing of it runs before its sums and its signature are right. It
//! lives in a folder of ours with a home of its own, and is started for one question at a time. What is said to it is in
//! `core/codex.rs`.
//!
//! Which version that is stands here, with its sums, so a new one only comes with a new ButterSmooth, after somebody has tried it.
use crate::accounts::Step;
use crate::chat::Ending;
use crate::util::{self, Digest};
use crate::web;
use smooth_core::accounts::Snag;
use smooth_core::chat::Trouble;
use smooth_core::codex::{self, Out, Talker, Wish};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::time::Duration;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
use windows::Win32::System::IO::DeviceIoControl;

/// One version of it.
struct Release {
    version: &'static str,
    url: &'static str,
    /// How large it is as it comes and after unpacking, and the sums of both.
    packed: (u64, &'static str),
    whole: (u64, &'static str),
}
/// Those we know, the newest first. That one is fetched; an older one that somebody has goes on working.
#[cfg(target_arch = "x86_64")]
const RELEASES: &[Release] = &[Release {
    version: "0.180.0",
    url: "https://github.com/openai/codex/releases/download/rust-v0.180.0/codex-app-server-x86_64-pc-windows-msvc.exe.zst",
    packed: (78_069_192, "4c08015e6b4deec685ccf2731019f82ae2ae37b06461d3e09ec2886ad8a10a70"),
    whole: (314_024_240, "18a9ac0a102050885511ed79ddf52617c18343a04a10887230f542ab410a4ccc"),
}];
#[cfg(target_arch = "aarch64")]
const RELEASES: &[Release] = &[Release {
    version: "0.180.0",
    url: "https://github.com/openai/codex/releases/download/rust-v0.180.0/codex-app-server-aarch64-pc-windows-msvc.exe.zst",
    packed: (71_886_977, "36f7ab405d8a2ed7c8bb450d037f2c2a446110a3e937cec131cb9dc69ba46253"),
    whole: (264_177_968, "c8ebca18b32f83a8afb0ab0de73c2eee78387127c84059291bc8e134557f2a22"),
}];
/// How many megabytes are fetched, to be said before anybody clicks.
pub fn megabytes() -> u32 {
    (RELEASES[0].packed.0 / 1_000_000) as u32
}
/// Who has to have signed it.
const SIGNER: &str = "OpenAI OpCo, LLC";
const EXE: &str = "codex-app-server.exe";
/// Before a question it only reads its own files, or asks for the names of the models. Afterwards it may think for a long time.
const PATIENCE: [Duration; 2] = [Duration::from_secs(60), Duration::from_secs(300)];
/// How long somebody has to sign in.
const SIGN_IN: Duration = Duration::from_secs(15 * 60);
/// A download that nobody has gone on with for so long is thrown away.
const STALE: Duration = Duration::from_secs(7 * 24 * 3600);

/// How it stands with the helper.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The version that is here, how much room it takes, and whether somebody is signed in to it.
    pub version: Option<&'static str>,
    pub bytes: u64,
    pub signed_in: bool,
    /// A part of it is here, and the download can go on.
    pub part: bool,
    /// There is a newer one that is known to work.
    pub old: bool,
}

pub fn state() -> State {
    Shelf::real().state()
}
/// Whether a program is this one: it is a part of ButterSmooth and nothing of its own.
pub fn is_ours(exe: &str) -> bool {
    let dir = util::data_dir().join("helper");
    exe.to_lowercase().starts_with(&format!("{}\\", dir.to_string_lossy().to_lowercase().replace('/', "\\")))
}
pub(crate) fn fetch(end: &Ending, say: &dyn Fn(Step)) -> Result<(), Snag> {
    // The Store does not let a package fetch programs. Nobody is led here from there.
    if crate::package::inside() {
        return Err(Snag::Plan);
    }
    Shelf::real().fetch(end, say)
}
pub(crate) fn sign_in(end: &Ending, say: &dyn Fn(Step)) -> Result<(), Snag> {
    Shelf::real().program().ok_or(Snag::Dead)?.sign_in(end, say)
}
/// Ask it something. Returns what is wrong if it went away by itself.
pub(crate) fn talk(wish: Wish, look: impl FnMut(&smooth_core::chat::Picture) -> Option<Vec<u8>> + 'static, end: &Ending, out: &mut dyn FnMut(Out)) -> Option<Trouble> {
    let Some(p) = Shelf::real().program() else { return Some(Trouble::NoProgram) };
    let t = Talker::new(wish, &p.folder.to_string_lossy(), look);
    p.talk(t, end, out)
}
/// Sign out and take all of it away again. `true`: nothing is left.
pub fn remove() -> bool {
    Shelf::real().remove()
}
/// Throw away what is left of a download, as nobody needs it any more.
pub fn drop_part() {
    let _ = std::fs::remove_file(Shelf::real().part());
}

/// Where it lies.
struct Shelf {
    dir: PathBuf,
    releases: &'static [Release],
    /// Whether it is signed by whom it should be.
    signed: fn(&Path) -> bool,
}
impl Shelf {
    fn real() -> Shelf {
        Shelf { dir: util::data_dir().join("helper"), releases: RELEASES, signed: |p| signer(p).as_deref() == Some(SIGNER) }
    }
    fn exe(&self, r: &Release) -> PathBuf {
        self.dir.join(r.version).join(EXE)
    }
    fn part(&self) -> PathBuf {
        self.dir.join("download")
    }
    fn home(&self) -> PathBuf {
        self.dir.join("home")
    }
    /// What was checked last: which version, and when the file was written. Whoever changes the file changes that too.
    fn mark(&self, r: &Release) -> Option<String> {
        let m = std::fs::metadata(self.exe(r)).ok().filter(|m| m.is_file() && m.len() == r.whole.0)?;
        let at = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        Some(format!("{} {at}", r.whole.1))
    }
    fn state(&self) -> State {
        let part = std::fs::metadata(self.part()).ok();
        if part.as_ref().is_some_and(|m| m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|e| e > STALE))) {
            let _ = std::fs::remove_file(self.part());
        }
        let here = self.releases.iter().find(|r| self.mark(r).is_some());
        State {
            version: here.map(|r| r.version),
            bytes: here.map_or(0, |r| room(&self.exe(r))),
            signed_in: here.is_some() && self.home().join("secrets").join("codex_auth.age").is_file(),
            part: here.is_none() && self.part().exists() && part.is_some_and(|m| m.len() > 0),
            old: here.is_some_and(|h| h.version != self.releases[0].version),
        }
    }
    /// The program, if it is here and still the one that was checked.
    fn program(&self) -> Option<Program> {
        let r = self.releases.iter().find(|r| self.mark(r).is_some())?;
        let kept = std::fs::read(self.dir.join("checked")).ok().and_then(|b| crate::secret::open(&b));
        if kept.as_deref() != self.mark(r).as_deref().map(str::as_bytes) {
            // Somebody has touched it. It is only started if it is what it was.
            if sum(&self.exe(r)).as_deref() != Some(r.whole.1) || !(self.signed)(&self.exe(r)) {
                let _ = std::fs::remove_file(self.exe(r));
                return None;
            }
            self.checked(r);
        }
        let folder = self.dir.join("empty");
        std::fs::create_dir_all(&folder).and_then(|_| std::fs::create_dir_all(self.home())).ok()?;
        Some(Program {
            exe: self.exe(r),
            first: vec![],
            set: vec![("CODEX_HOME".into(), self.home().to_string_lossy().into_owned())],
            folder,
            patience: PATIENCE,
            sign_in: SIGN_IN,
            last: Duration::from_secs(3),
        })
    }
    fn checked(&self, r: &Release) {
        if let Some(b) = self.mark(r).and_then(|m| crate::secret::seal(m.as_bytes())) {
            let _ = smooth_core::store::write_atomic(&self.dir.join("checked"), &b);
        }
    }

    fn fetch(&self, end: &Ending, say: &dyn Fn(Step)) -> Result<(), Snag> {
        let r = &self.releases[0];
        if self.program().is_some_and(|p| p.exe == self.exe(r)) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| self.full(&e, r))?;
        let part = self.part();
        let here = || std::fs::metadata(&part).map_or(0, |m| m.len());
        if here() > r.packed.0 {
            let _ = std::fs::remove_file(&part);
        }
        let need = r.packed.0 - here() + r.whole.0 + (32 << 20);
        if crate::util::free(&self.dir).is_some_and(|f| f < need) {
            return Err(Snag::Room((need / 1_000_000) as u32 + 1));
        }
        say(Step::Fetching(here(), r.packed.0));
        // A connection may break. As long as something more comes each time, nobody has to hear of it.
        let mut lost = 0;
        while here() < r.packed.0 {
            let was = here();
            match self.load(r, end, say) {
                Ok(()) => {}
                Err(s @ (Snag::Room(_) | Snag::Lost)) => return Err(s),
                Err(s) => {
                    lost = if here() > was { 1 } else { lost + 1 };
                    if end.is_over() || lost > 2 {
                        return Err(if end.is_over() || here() > 0 { Snag::Cut } else { s });
                    }
                    std::thread::sleep(Duration::from_millis(600 * lost));
                }
            }
            if end.is_over() {
                return Err(Snag::Cut);
            }
        }
        say(Step::Checking);
        if here() != r.packed.0 || sum(&part).as_deref() != Some(r.packed.1) {
            let _ = std::fs::remove_file(&part);
            return Err(Snag::False);
        }
        let new = self.dir.join("new.exe");
        let done = self.unpack(&part, &new, r).and_then(|_| {
            // Its own signature too, although nothing else can have this sum.
            if !(self.signed)(&new) {
                return Err(Snag::False);
            }
            // Three times smaller on the disk, and as fast. Where Windows cannot do that it stays as it is.
            squeeze(&new);
            std::fs::create_dir_all(self.exe(r).parent().unwrap()).and_then(|_| std::fs::rename(&new, self.exe(r))).map_err(|_| Snag::Lost)
        });
        if done.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        if !matches!(done, Err(Snag::Room(_))) {
            let _ = std::fs::remove_file(&part);
        }
        done?;
        self.checked(r);
        for old in &self.releases[1..] {
            let _ = std::fs::remove_dir_all(self.dir.join(old.version));
        }
        Ok(())
    }
    fn full(&self, e: &std::io::Error, r: &Release) -> Snag {
        match e.raw_os_error().map(|c| WIN32_ERROR(c as u32)) {
            Some(ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL | ERROR_DISK_QUOTA_EXCEEDED) => Snag::Room(((r.packed.0 + r.whole.0) / 1_000_000) as u32 + 34),
            _ => Snag::Lost,
        }
    }
    /// What is still missing, for as long as it comes.
    fn load(&self, r: &Release, end: &Ending, say: &dyn Fn(Step)) -> Result<(), Snag> {
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(self.part()).map_err(|e| self.full(&e, r))?;
        let mut n = f.metadata().map_or(0, |m| m.len());
        let (mut bad, mut told, mut first) = (None, std::time::Instant::now(), true);
        let got = web::rest(r.url, n, end.leash(), |goes_on, b| {
            if std::mem::take(&mut first) && !goes_on && n > 0 {
                (n, bad) = (0, f.set_len(0).err());
            }
            bad = bad.take().or_else(|| f.write_all(b).err());
            n += b.len() as u64;
            // The line glides from one to the next.
            if told.elapsed() > Duration::from_millis(200) {
                told = std::time::Instant::now();
                say(Step::Fetching(n.min(r.packed.0), r.packed.0));
            }
            bad.is_none() && n <= r.packed.0 && !end.is_over()
        });
        match (bad, got) {
            (Some(e), _) => Err(self.full(&e, r)),
            (_, Err(e)) if e.code().0 as u32 >> 16 == 0x8019 => {
                // That there is nothing after what we have means that what we have is wrong.
                let _ = f.set_len(0);
                Err(Snag::Busy)
            }
            (_, Err(_)) => Err(Snag::Offline),
            _ if n < r.packed.0 => Err(Snag::Cut),
            _ => Ok(()),
        }
    }
    fn unpack(&self, from: &Path, to: &Path, r: &Release) -> Result<(), Snag> {
        let bad = |e: std::io::Error| self.full(&e, r);
        let from = BufReader::with_capacity(1 << 20, std::fs::File::open(from).map_err(bad)?);
        let mut from = ruzstd::decoding::StreamingDecoder::new(from).map_err(|_| Snag::False)?;
        let mut to = std::fs::File::create(to).map_err(bad)?;
        let (mut b, mut n, mut d) = (vec![0u8; 1 << 20], 0u64, Digest::new().ok_or(Snag::Odd)?);
        loop {
            let k = from.read(&mut b).map_err(|_| Snag::False)?;
            n += k as u64;
            if k == 0 {
                break;
            }
            if n > r.whole.0 || !d.add(&b[..k]) {
                return Err(Snag::False);
            }
            to.write_all(&b[..k]).map_err(bad)?;
        }
        to.sync_all().map_err(bad)?;
        (n == r.whole.0 && d.done() == r.whole.1).then_some(()).ok_or(Snag::False)
    }

    fn remove(&self) -> bool {
        if !self.dir.exists() {
            return true;
        }
        // It lets go of the account at OpenAI first, if it can.
        let home = std::fs::canonicalize(self.home()).ok();
        if let Some(p) = self.program().filter(|_| self.state().signed_in) {
            let t = Talker::new(Wish::SignOut, "", |_| None);
            p.patient(Duration::from_secs(15)).talk(t, &Ending::default(), &mut |_| {});
        }
        // It leaves the key to its own file behind in Credential Manager, under a name made of where its home is.
        let key = home.is_none_or(|h| crate::secret::forget(&credential(&h)));
        // Whoever has just run may hold its file for a moment longer.
        let gone = (0..20).any(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(100));
            }
            std::fs::remove_dir_all(&self.dir).is_ok() || !self.dir.exists()
        });
        key && gone
    }
}
/// What the helper calls its entry in Credential Manager.
fn credential(home: &Path) -> String {
    format!("secrets|{}.codex", &util::sha256(home.to_string_lossy().as_bytes())[..16])
}
fn sum(p: &Path) -> Option<String> {
    let (mut f, mut d, mut b) = (std::fs::File::open(p).ok()?, Digest::new()?, vec![0u8; 1 << 20]);
    loop {
        match f.read(&mut b).ok()? {
            0 => return Some(d.done()),
            n => d.add(&b[..n]).then_some(())?,
        }
    }
}
fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}
/// How much room a file really takes.
fn room(p: &Path) -> u64 {
    use windows::Win32::Storage::FileSystem::GetCompressedFileSizeW;
    let mut high = 0;
    let low = unsafe { GetCompressedFileSizeW(PCWSTR(wide(p).as_ptr()), Some(&mut high)) };
    (high as u64) << 32 | low as u64
}
/// Let Windows keep a program compressed, as it does with its own. Whoever reads it sees the same bytes.
fn squeeze(p: &Path) -> bool {
    const FSCTL_SET_EXTERNAL_BACKING: u32 = 0x9030c;
    // Version 1 of the filter for single files, version 1 of what it is told, LZX, and nothing special.
    let how: [u32; 5] = [1, 2, 1, 1, 0];
    let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(p) else { return false };
    unsafe { DeviceIoControl(HANDLE(f.as_raw_handle()), FSCTL_SET_EXTERNAL_BACKING, Some(how.as_ptr() as _), size_of_val(&how) as u32, None, 0, None, None) }.is_ok()
}
/// Who has signed a program, if Windows trusts that. Asks nobody on the internet.
fn signer(p: &Path) -> Option<String> {
    use windows::Win32::Security::Cryptography::*;
    use windows::Win32::Security::WinTrust::*;
    let path = HSTRING::from(p);
    let mut file = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(path.as_ptr()), ..Default::default() };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    data.Anonymous.pFile = &mut file;
    let mut act = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    unsafe {
        let ok = WinVerifyTrust(HWND(INVALID_HANDLE_VALUE.0), &mut act, &mut data as *mut _ as _) == 0;
        let name = ok.then(|| {
            let s = WTHelperGetProvSignerFromChain(WTHelperProvDataFromStateData(data.hWVTStateData), 0, false, 0).as_ref()?;
            let c = s.pasCertChain.as_ref()?.pCert;
            let mut b = [0u16; 256];
            let n = CertGetNameStringW(c, CERT_NAME_ATTR_TYPE, 0, Some(szOID_COMMON_NAME.0 as _), Some(&mut b)) as usize;
            (n > 1).then(|| String::from_utf16_lossy(&b[..n - 1]))
        });
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(HWND(INVALID_HANDLE_VALUE.0), &mut act, &mut data as *mut _ as _);
        name.flatten()
    }
}

/// The helper, ready to be started.
struct Program {
    exe: PathBuf,
    /// Comes before everything else it is started with. Only for tests.
    first: Vec<String>,
    set: Vec<(String, String)>,
    /// An empty one, where it finds nothing.
    folder: PathBuf,
    /// How long it may say nothing before it has heard the question, and how long after that.
    patience: [Duration; 2],
    sign_in: Duration,
    /// How long it stays after somebody has signed in.
    last: Duration,
}
impl Program {
    fn patient(self, d: Duration) -> Program {
        Program { patience: [d; 2], ..self }
    }
    fn command(&self) -> Command {
        let mut c = Command::new(&self.exe);
        // Nobody sees it, and whatever somebody is doing comes first.
        c.args(&self.first).envs(self.set.iter().cloned()).current_dir(&self.folder).creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).stderr(Stdio::null());
        // Keys and other servers that somebody has set for their own work are not for this.
        for k in ["OPENAI_API_KEY", "CODEX_API_KEY", "OPENAI_BASE_URL", "CODEX_ACCESS_TOKEN"] {
            c.env_remove(k);
        }
        c
    }
    fn sign_in(self, end: &Ending, say: &dyn Fn(Step)) -> Result<(), Snag> {
        let mut done = None;
        let me = Program { patience: [self.patience[0], self.sign_in], ..self };
        let gone = me.talk(Talker::new(Wish::SignIn, "", |_| None), end, &mut |o| match o {
            Out::Page(p) => say(Step::Page(p)),
            Out::Done(ok) => {
                done = Some(ok);
                if ok {
                    say(Step::Done(None));
                }
            }
            _ => {}
        });
        match (done, gone) {
            (Some(true), _) => Ok(()),
            // It does not say why. Nearly always somebody has said no.
            (Some(false), _) => Err(Snag::Denied),
            (_, Some(Trouble::Lost)) => Err(Snag::Late),
            _ => Err(Snag::Dead),
        }
    }
    /// Start it, and say and hear what there is, until it is over or `end` is told. Returns what is wrong if it went away by itself.
    fn talk(&self, mut t: Talker, end: &Ending, out: &mut dyn FnMut(Out)) -> Option<Trouble> {
        if !self.exe.is_file() {
            return Some(Trouble::NoProgram);
        }
        let plain = match t.model().map(|m| self.plain(m)) {
            Some(None) => return Some(Trouble::OldProgram),
            p => p.flatten(),
        };
        let a = codex::arguments(plain.as_ref().and_then(|p| p.0.to_str()));
        let Ok(mut c) = self.command().args(a).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() else { return Some(Trouble::OldProgram) };
        let (to, from) = (c.stdin.take(), c.stdout.take());
        let held = end.hold(&mut c);
        let (Some(mut to), Some(lines)) = (to, from.filter(|_| held).and_then(lines)) else {
            end.let_go();
            let _ = c.wait();
            return Some(Trouble::OldProgram);
        };
        let mut tell = |s: &str| to.write_all(s.as_bytes()).and_then(|_| to.write_all(b"\n")).and_then(|_| to.flush()).is_ok();
        let mut there = tell(&t.hello(env!("CARGO_PKG_VERSION")));
        let mut slow = false;
        while there && !t.over() {
            let line = match lines.recv_timeout(self.patience[t.asked() as usize]) {
                Ok(l) => l,
                Err(e) => {
                    slow = e == RecvTimeoutError::Timeout;
                    break;
                }
            };
            for o in t.hear(&String::from_utf8_lossy(&line)) {
                match o {
                    Out::Tell(s) => there &= tell(&s),
                    o => out(o),
                }
            }
        }
        let over = t.over();
        if over && t.signing_in() {
            // The browser still gets its last page from it.
            for _ in 0..30 {
                if end.is_over() {
                    break;
                }
                std::thread::sleep(self.last / 30);
            }
        }
        end.let_go();
        let _ = c.wait();
        (!over).then(|| {
            if slow {
                return if t.asked() { Trouble::Lost } else { Trouble::Busy };
            }
            t.gone()
        })
    }
    /// The one model that is asked, without any tools, in a file of its own.
    fn plain(&self, model: &str) -> Option<Plain> {
        // The same names every time, so that nothing piles up should the program ever end in the middle.
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let p = Plain(self.folder.with_extension(format!("{}.json", COUNT.fetch_add(1, Relaxed))));
        std::fs::write(&p.0, codex::plain(model)).ok()?;
        Some(p)
    }
}
/// The model it is started with. Gone when nobody needs it any more.
struct Plain(PathBuf);
impl Drop for Plain {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
/// What somebody says, line by line, read by a thread of its own: only that way one can stop waiting for the next one. It ends
/// with whoever speaks, or when nobody listens any more.
fn lines(from: impl Read + Send + 'static) -> Option<Receiver<Vec<u8>>> {
    let (to, lines) = sync_channel(64);
    let read = move || {
        let mut from = BufReader::new(from);
        loop {
            let mut line = vec![];
            match from.by_ref().take(64 << 20).read_until(b'\n', &mut line) {
                Ok(n) if n > 0 && to.send(line).is_ok() => {}
                _ => return,
            }
        }
    };
    std::thread::Builder::new().name("helper".into()).stack_size(256 << 10).spawn(read).ok()?;
    Some(lines)
}

#[cfg(test)]
mod tests;
