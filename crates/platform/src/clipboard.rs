//! Reading and writing the clipboard. Anything a password manager marks as secret is ignored.
use crate::image::Pixels;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

windows_core::link!("user32.dll" "system" fn GetProcessWindowStation() -> HANDLE);
windows_core::link!("user32.dll" "system" fn GetUserObjectInformationW(o: HANDLE, what: i32, to: *mut [u32; 3], size: u32, needed: *mut u32) -> BOOL);

pub mod lend;

#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    Text(String),
    Files(Vec<String>),
    Image(Pixels),
    /// A picture as a PNG file has it, with whatever is transparent in it.
    Png(Vec<u8>),
}

/// Whether the clipboard belongs to somebody this program has nothing to do with: it only tries something out, and is where they work.
/// A test may have a window station of its own, which nobody sees, and that has a clipboard of its own.
fn aside() -> bool {
    #[cfg(test)]
    if AWAY.load(Relaxed) {
        return false;
    }
    /// Whether it is inherited, nothing, and what it is like.
    const FLAGS: i32 = 1;
    const VISIBLE: u32 = 1;
    let mut f = [0u32; 3];
    crate::util::tries_out() && (!unsafe { GetUserObjectInformationW(GetProcessWindowStation(), FLAGS, &mut f, size_of_val(&f) as u32, std::ptr::null_mut()) }.as_bool() || f[2] & VISIBLE != 0)
}

/// For a test that waits until nobody is there, and compares what they have copied before and after.
#[cfg(test)]
pub static AWAY: AtomicBool = AtomicBool::new(false);

struct Open;
impl Open {
    fn new(owner: isize) -> Option<Open> {
        Open::within(owner, 8)
    }
    fn within(owner: isize, tries: u32) -> Option<Open> {
        if aside() {
            return None;
        }
        // Another program may be holding it for a moment.
        for _ in 0..tries {
            if unsafe { OpenClipboard(Some(crate::util::hwnd(owner))) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// The window that last put something in.
pub fn owner() -> isize {
    unsafe { GetClipboardOwner() }.map_or(0, crate::util::id)
}
/// The program that window belongs to, if it can be told.
pub fn owner_program() -> Option<String> {
    let h = unsafe { GetClipboardOwner() }.ok()?;
    crate::util::process_path(crate::wins::pid(h))
}
/// The Snipping Tool gives up saving its file when somebody opens the clipboard while it is still working on it. So this waits until
/// nothing has changed there for a moment, without opening it, for two seconds at most. `rest` waits for that long, and says whether to go
/// on. Whoever else can wait does so meanwhile: see `left_alone`.
pub fn settle(rest: impl FnMut(Duration) -> bool) {
    struct Over;
    impl Drop for Over {
        fn drop(&mut self) {
            *BUSY.0.lock().unwrap_or_else(|e| e.into_inner()) = false;
            BUSY.1.notify_all();
        }
    }
    *BUSY.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
    let _over = Over;
    settled(|| unsafe { GetClipboardSequenceNumber() }, rest);
}
const STEP: Duration = Duration::from_millis(50);
fn settled(sequence: impl Fn() -> u32, mut rest: impl FnMut(Duration) -> bool) {
    let (mut last, mut still) = (sequence(), 0);
    for _ in 0..40 {
        if !rest(STEP) {
            return;
        }
        let now = sequence();
        still = if now == last { still + 1 } else { 0 };
        last = now;
        if still == 6 {
            return;
        }
    }
}
static BUSY: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
/// Another program is still working on what it has copied: wait until it is done. Not for the thread with the windows.
pub(crate) fn left_alone() {
    let busy = BUSY.0.lock().unwrap_or_else(|e| e.into_inner());
    drop(BUSY.1.wait_timeout_while(busy, STEP * 42, |b| *b));
}
/// Ask to be told, through `WM_CLIPBOARDUPDATE`, when the clipboard changes.
pub fn watch(h: isize) {
    if crate::stage::on() {
        return;
    }
    unsafe {
        let _ = AddClipboardFormatListener(crate::util::hwnd(h));
    }
}

/// More than this is not something to keep a note of.
const LONGEST: usize = 200_000;
/// Nor are more files than this. A part of them would look like all, and long lists take Windows ever longer.
const MOST_FILES: u32 = 2_000;
/// The name under which programs leave a picture as a PNG file.
const PNG: PCWSTR = w!("PNG");

/// Text in a block of memory that another program filled, with or without a zero at its end.
/// # Safety
/// `g` must be a live handle.
pub unsafe fn text_in(g: HGLOBAL) -> Option<String> {
    let b = unsafe { copy(g) }?;
    let t = crate::util::text(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>());
    (!t.trim().is_empty() && t.len() < LONGEST).then_some(t)
}
fn bytes(format: u32) -> Option<Vec<u8>> {
    unsafe { copy(HGLOBAL(GetClipboardData(format).ok()?.0)) }
}
unsafe fn copy(g: HGLOBAL) -> Option<Vec<u8>> {
    unsafe {
        let p = GlobalLock(g) as *const u8;
        if p.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
        let _ = GlobalUnlock(g);
        Some(v)
    }
}

// A program may only promise what it copied, and make it when somebody asks. Windows waits for that without an end, also when the
// program hangs. So whoever draws asks for the next three with `patience::ask_or`.

pub fn paste_password(owner: isize) -> Option<String> {
    let _open = Open::new(owner)?;
    unsafe { text_in(HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0)) }
}

/// For pasting, so secrets are read too.
pub fn read(owner: isize) -> Option<Clip> {
    let _open = Open::new(owner)?;
    read_open()
}

pub fn read_text(owner: isize) -> Option<String> {
    let _open = Open::new(owner)?;
    if has(CF_HDROP.0 as u32) || !has(CF_UNICODETEXT.0 as u32) {
        return None;
    }
    match read_open()? {
        Clip::Text(text) => Some(text),
        _ => None,
    }
}

/// A window for a thread to read with. Windows lets everyone in who names the same window, or none at
/// all, and whoever closes the clipboard first closes it for the others too.
pub fn reader() -> isize {
    unsafe { CreateWindowExW(Default::default(), w!("STATIC"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) }.map_or(0, crate::util::id)
}

/// For keeping, so secrets are left out.
/// Several notifications may refer to the same clipboard contents. Check while
/// open, before copying or decoding a potentially large bitmap. Zero is unknown.
/// Nobody tells twice, so this waits up to two seconds for its turn: not for the thread with the windows.
pub fn read_changed(owner: isize, last: &mut u32) -> Option<Clip> {
    unsafe {
        let _open = Open::within(owner, 400)?;
        let sequence = GetClipboardSequenceNumber();
        if sequence != 0 && sequence == *last {
            return None;
        }
        if secret() || has(RegisterClipboardFormatW(LISTED)) {
            return None;
        }
        let clip = read_open()?;
        *last = GetClipboardSequenceNumber();
        Some(clip)
    }
}

fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}
fn secret() -> bool {
    let named = |name| Some(unsafe { RegisterClipboardFormatW(name) }).filter(|f| has(*f));
    named(w!("ExcludeClipboardContentFromMonitorProcessing")).is_some()
        || named(w!("Clipboard Viewer Ignore")).is_some()
        || named(w!("CanIncludeInClipboardHistory")).and_then(bytes).is_some_and(|b| b.first() == Some(&0))
        // A page cannot mark anything as secret, but Chrome, Edge and the like leave its address.
        || named(w!("Chromium internal source URL")).and_then(bytes).is_some_and(|b| from_passwords(&b))
}
/// Pages that are there for nothing but passwords. With a dot in front, whatever stands before it belongs to the same people.
const PASSWORDS: [&str; 13] = [
    "https://passwords.google.com/",
    "https://myaccount.google.com/apppasswords",
    "https://vault.bitwarden.com/",
    "https://vault.bitwarden.eu/",
    "https://.1password.com/",
    "https://.1password.eu/",
    "https://.1password.ca/",
    "https://pass.proton.me/",
    "https://app.dashlane.com/",
    "https://lastpass.com/vault",
    "https://keepersecurity.com/vault",
    "https://keepersecurity.eu/vault",
    "chrome://password-manager/",
];
/// Whether an address is one of these pages.
fn from_passwords(url: &[u8]) -> bool {
    let url = String::from_utf8_lossy(url).to_ascii_lowercase();
    PASSWORDS.iter().any(|p| match p.split_once("//.") {
        Some((scheme, rest)) => {
            let host = url.strip_prefix(scheme).and_then(|u| u.strip_prefix("//"));
            host.and_then(|u| u.find('/').map(|n| (&u[..n], &u[n..]))).is_some_and(|(host, _)| host.strip_suffix(rest.trim_end_matches('/')).is_some_and(|sub| sub.ends_with('.')))
        }
        None => url.starts_with(p),
    })
}

fn read_open() -> Option<Clip> {
    unsafe {
        if has(CF_HDROP.0 as u32) {
            let d = HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0);
            return Some(Clip::Files(dropped(d))).filter(|c| *c != Clip::Files(vec![]));
        }
        if has(CF_UNICODETEXT.0 as u32) {
            return text_in(HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0)).map(Clip::Text);
        }
        // The usual bitmap knows nothing of transparency.
        let png = RegisterClipboardFormatW(PNG);
        if let Some(b) = has(png).then(|| bytes(png)).flatten().filter(|b| b.starts_with(b"\x89PNG\r\n\x1a\n")) {
            return Some(Clip::Png(b));
        }
        if has(CF_DIB.0 as u32) {
            return dib(&bytes(CF_DIB.0 as u32)?).map(Clip::Image);
        }
        None
    }
}

/// Paths carried by a drag or a file copy; none if there are too many.
pub fn dropped(d: HDROP) -> Vec<String> {
    unsafe {
        let n = DragQueryFileW(d, u32::MAX, None);
        if n > MOST_FILES {
            return vec![];
        }
        (0..n)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
                DragQueryFileW(d, i, Some(&mut b));
                crate::util::text(&b)
            })
            .collect()
    }
}

/// A device-independent bitmap. GDI converts every variant for us.
fn dib(b: &[u8]) -> Option<Pixels> {
    unsafe {
        if b.len() < size_of::<BITMAPINFOHEADER>() {
            return None;
        }
        let h = std::ptr::read_unaligned(b.as_ptr() as *const BITMAPINFOHEADER);
        let (w, rows) = (h.biWidth, h.biHeight.unsigned_abs());
        if h.biSize < 40 || w <= 0 || rows == 0 || w > 20_000 || rows > 20_000 || !matches!(h.biBitCount, 8 | 16 | 24 | 32) {
            return None;
        }
        let colors = if h.biBitCount <= 8 {
            if h.biClrUsed > 0 {
                h.biClrUsed.min(256)
            } else {
                1 << h.biBitCount
            }
        } else {
            h.biClrUsed.min(256)
        };
        let masks = if h.biCompression == BI_BITFIELDS.0 && h.biSize == 40 { 12 } else { 0 };
        let start = h.biSize as usize + masks + colors as usize * 4;
        let stride = (w as usize * h.biBitCount as usize).div_ceil(32) * 4;
        if b.len() < start + stride * rows as usize {
            return None;
        }
        let dc = GetDC(None);
        let bmp = CreateDIBitmap(dc, Some(&h), CBM_INIT as u32, Some(b.as_ptr().add(start) as _), Some(b.as_ptr() as *const BITMAPINFO), DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let p = crate::image::from_hbitmap(bmp);
        let _ = DeleteObject(bmp.into());
        let mut p = p?;
        p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
        Some(p)
    }
}

/// The picture on white paper, from the bottom row up.
fn as_dib(p: &Pixels) -> Vec<u8> {
    let h = BITMAPINFOHEADER { biSize: 40, biWidth: p.w as i32, biHeight: p.h as i32, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut b = Vec::with_capacity(40 + p.bgra.len());
    b.extend_from_slice(unsafe { std::slice::from_raw_parts(&h as *const _ as *const u8, 40) });
    for row in p.bgra.chunks_exact(p.w as usize * 4).rev() {
        b.extend(row.as_chunks::<4>().0.iter().flat_map(|q| {
            let rest = 255 - q[3];
            [q[0].saturating_add(rest), q[1].saturating_add(rest), q[2].saturating_add(rest), 255]
        }));
    }
    b
}
fn block(data: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        // Windows gives none of no size, and some mark something by being there and empty.
        let g = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)).ok()?;
        let p = GlobalLock(g) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(g));
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(g);
        Some(g)
    }
}
fn put(format: u32, data: &[u8]) -> bool {
    unsafe {
        let Some(g) = block(data) else { return false };
        let taken = SetClipboardData(format, Some(HANDLE(g.0))).is_ok();
        // Only what Windows has taken is its own to free.
        if !taken {
            let _ = GlobalFree(Some(g));
        }
        taken
    }
}
/// Something on its way into the clipboard.
///
/// The program that copied something last is told that it goes, and Windows waits for it, for five seconds if it hangs. So a thread
/// of its own does the writing, one thing after the other.
pub struct Writing(Receiver<bool>);
impl Writing {
    /// Is it there, or has it failed? `None`: not yet.
    pub fn done(&self) -> Option<bool> {
        match self.0.try_recv() {
            Ok(done) => Some(done),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(false),
        }
    }
    /// For whoever draws: a moment is enough to hear of nearly every failure. What takes longer gets there as a rule.
    pub fn soon(self) -> bool {
        const SOON: Duration = Duration::from_millis(100);
        let since = Instant::now();
        loop {
            if let Ok(done) = self.0.recv_timeout(Duration::from_millis(1)) {
                return done;
            }
            if since.elapsed() > SOON {
                return self.done().unwrap_or(true);
            }
            // The last one to copy something may have been this program, and then it is one of our own windows that is told, and
            // waited for. This lets it answer, and nothing else.
            let _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE) };
        }
    }
    /// However long it takes. Not for a thread with windows.
    pub fn wait(self) -> bool {
        self.0.recv().unwrap_or(false)
    }
}
pub fn write(owner: isize, c: Clip) -> Writing {
    begin(owner, c, false)
}
/// The same for a login code, a password or an emoji on its way: it can be pasted, but Windows is asked not to keep it in its clipboard history
/// or send it to other devices, and other programs that keep what is copied are asked to leave it out.
pub fn write_secret(owner: isize, t: &str) -> Writing {
    begin(owner, Clip::Text(t.into()), true)
}
/// The same for a screenshot that our own list has.
pub fn write_shot(owner: isize, png: Vec<u8>, wanted: Arc<AtomicBool>) -> Writing {
    begin_if(owner, Clip::Png(png), true, wanted)
}
/// A screenshot, at once, and like `write_secret` in nobody's history: what is covered on it later could not be taken back from there.
/// It says under which number it is in there, or 0. If it is not `wanted` any more when its turn comes it does not get there: that is asked
/// with the clipboard open, so what takes its place always comes after it. Not for a thread with windows.
pub fn write_picture(owner: isize, p: &Pixels, wanted: impl Fn() -> bool) -> u32 {
    write_with(owner, p, None, wanted)
}
/// The same with its PNG, both at once, so nothing of somebody else gets in between.
pub fn write_whole(owner: isize, p: &Pixels, png: &[u8], wanted: impl Fn() -> bool) -> u32 {
    write_with(owner, p, Some(png), wanted)
}
/// Under which number the clipboard is now. Whoever puts something in there changes it.
pub fn number() -> u32 {
    if aside() {
        return NUMBER.load(Relaxed);
    }
    unsafe { GetClipboardSequenceNumber() }
}
fn write_with(owner: isize, p: &Pixels, png: Option<&[u8]>, wanted: impl Fn() -> bool) -> u32 {
    if aside() {
        std::thread::sleep(Duration::from_millis(SLOW.load(Relaxed)));
        if !wanted() {
            return 0;
        }
        return pretend(Kept::Picture(p.clone(), true));
    }
    let data = as_dib(p);
    let Some(_open) = Open::within(owner, 100).filter(|_| wanted()) else { return 0 };
    unsafe {
        let _ = EmptyClipboard();
        if !mark() || !put(CF_DIB.0 as u32, &data) || !png.is_none_or(|b| put(RegisterClipboardFormatW(PNG), b)) {
            return 0;
        }
        put(RegisterClipboardFormatW(LISTED), &[1]);
        GetClipboardSequenceNumber()
    }
}
/// The same picture as a PNG beside it, unless something else is in there by now: that takes longer to make, and nobody waits for it.
/// Under which number both are there then, or 0.
pub fn add_png(owner: isize, number: u32, png: &[u8]) -> u32 {
    if aside() {
        return number;
    }
    let Some(_open) = Open::within(owner, 100) else { return 0 };
    unsafe {
        if number != 0 && GetClipboardSequenceNumber() == number && put(RegisterClipboardFormatW(PNG), png) {
            GetClipboardSequenceNumber()
        } else {
            0
        }
    }
}
/// A text that was read from the screen. Like any other it stays in the history of whoever keeps one. If it is not `wanted` any more when
/// its turn comes it does not get there.
pub fn write_text(owner: isize, t: String, wanted: Arc<AtomicBool>) -> Writing {
    begin_if(owner, Clip::Text(t), false, wanted)
}
/// What a test, a guest or a stage has copied. The real clipboard belongs to somebody who is at work, on whichever desktop this is.
#[derive(Clone, Debug)]
pub enum Kept {
    Text(String),
    /// Nobody was to keep it.
    Secret(String),
    Picture(Pixels, bool),
    Other(Clip),
}
pub static KEPT: Mutex<Vec<Kept>> = Mutex::new(vec![]);
/// For a test: another program keeps the pretended one to itself.
pub static REFUSES: AtomicBool = AtomicBool::new(false);
/// And here it has the pretended one open for so many milliseconds.
pub static SLOW: AtomicU64 = AtomicU64::new(0);
static NUMBER: AtomicU32 = AtomicU32::new(0);
/// Under which number it is there, or 0.
fn pretend(k: Kept) -> u32 {
    if REFUSES.load(Relaxed) {
        return 0;
    }
    let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if !crate::util::tests() {
        // Nobody asks a guest for all of them.
        all.clear();
    }
    all.push(k);
    NUMBER.fetch_add(1, Relaxed) + 1
}
/// Beside a picture of ours: our own list has it already.
const LISTED: PCWSTR = w!("ButterSmoothListed");
const MARKS: [PCWSTR; 3] = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")];
/// Ask everybody not to keep what is put in now. Better not copied than kept where nobody expects it.
fn mark() -> bool {
    MARKS.into_iter().all(|name| put(unsafe { RegisterClipboardFormatW(name) }, &0u32.to_le_bytes()))
}
fn begin(owner: isize, c: Clip, secret: bool) -> Writing {
    begin_if(owner, c, secret, Arc::new(AtomicBool::new(true)))
}
fn begin_if(owner: isize, c: Clip, secret: bool, wanted: Arc<AtomicBool>) -> Writing {
    if aside() {
        let (tx, rx) = channel();
        let kept = match c {
            Clip::Text(t) if secret => Kept::Secret(t),
            Clip::Text(t) => Kept::Text(t),
            Clip::Png(b) if secret => crate::image::decode(&b, 0).map_or(Kept::Other(Clip::Png(b)), |p| Kept::Picture(p, true)),
            c => Kept::Other(c),
        };
        let write = move || _ = tx.send(wanted.load(Relaxed) && 0 != pretend(kept));
        match SLOW.load(Relaxed) {
            0 => write(),
            ms => crate::util::thread("copy", move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                write();
            }),
        }
        return Writing(rx);
    }
    type Job = (isize, Clip, bool, Arc<AtomicBool>, Sender<bool>);
    static WRITER: OnceLock<Sender<Job>> = OnceLock::new();
    let writer = WRITER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        crate::util::urgent_thread("copy", move || {
            for (owner, c, secret, wanted, done) in rx {
                let _ = done.send(write_as(owner, &c, secret, &wanted));
            }
        });
        tx
    });
    let (tx, rx) = channel();
    let _ = writer.send((owner, c, secret, wanted, tx));
    Writing(rx)
}
fn write_as(owner: isize, c: &Clip, secret: bool, wanted: &AtomicBool) -> bool {
    unsafe {
        let Some(_open) = Open::new(owner) else { return false };
        if !wanted.load(Relaxed) {
            return false;
        }
        let _ = EmptyClipboard();
        if secret && !mark() {
            return false;
        }
        match c {
            Clip::Text(t) => put(CF_UNICODETEXT.0 as u32, &t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>()),
            Clip::Files(f) => {
                // DROPFILES: offset 20, unicode names, a double zero at the end.
                let mut b = vec![0u8; 20];
                b[0] = 20;
                b[16] = 1;
                b.extend(f.iter().flat_map(|f| f.encode_utf16().chain([0])).chain([0]).flat_map(u16::to_le_bytes));
                put(CF_HDROP.0 as u32, &b)
            }
            Clip::Image(p) => put(CF_DIB.0 as u32, &as_dib(p)),
            // Both, because half of all programs know only one of them.
            Clip::Png(b) => {
                let plain = crate::image::decode(b, 0).is_ok_and(|p| put(CF_DIB.0 as u32, &as_dib(&p)));
                put(RegisterClipboardFormatW(PNG), b) || plain
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_waits_until_the_clipboard_is_left_alone() {
        let rests = |changes: &dyn Fn(u32) -> u32, most: u32| {
            let n = std::cell::Cell::new(0);
            settled(
                || changes(n.get()),
                |_| {
                    n.set(n.get() + 1);
                    n.get() < most
                },
            );
            n.get()
        };
        assert_eq!(rests(&|_| 7, 99), 6, "nobody is at it");
        assert_eq!(rests(&|n| n.min(4), 99), 10, "from the last change on");
        assert_eq!(rests(&|n| n, 99), 40, "not for ever");
        assert_eq!(rests(&|n| n, 3), 3, "something else is more urgent");
        // Whoever else of ours wants it waits for that, and no longer.
        left_alone();
        let (says, begun) = channel();
        let one = std::thread::spawn(move || {
            settle(|_| {
                let _ = says.send(());
                std::thread::sleep(Duration::from_millis(120));
                false
            });
        });
        begun.recv().unwrap();
        let since = Instant::now();
        left_alone();
        assert!(since.elapsed() > Duration::from_millis(80) && since.elapsed() < Duration::from_millis(1500), "{:?}", since.elapsed());
        one.join().unwrap();
    }
    /// The clipboard is not open here, so nothing gets there.
    #[test]
    fn what_windows_does_not_take_is_given_back() {
        use windows::Win32::System::ProcessStatus::*;
        let held = || {
            let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
            unsafe { GetProcessMemoryInfo(windows::Win32::System::Threading::GetCurrentProcess(), &mut c as *mut _ as _, size_of_val(&c) as u32) }.unwrap();
            c.PrivateUsage >> 20
        };
        let (data, before) = (vec![1u8; 4 << 20], held());
        assert!((0..32).all(|_| !put(CF_UNICODETEXT.0 as u32, &data)));
        let more = held().saturating_sub(before);
        // It would be 128. Other tests run beside this one and hold some as well.
        assert!(more < 64, "{more} MB are still held");
    }
    #[test]
    fn pages_with_passwords_are_told_apart() {
        for page in
            ["passwords.google.com/entry/1?x=2\0", "vault.bitwarden.com/#/vault", "my.1password.com/app", "team.1password.eu/", "myaccount.google.com/apppasswords?rapt=1", "Pass.Proton.me/u/0/"]
        {
            assert!(from_passwords(format!("https://{page}").as_bytes()), "{page}");
        }
        for other in [
            "https://www.google.com/search?q=passwords.google.com",
            "https://passwords.google.com.example.com/",
            "https://example.com/https://passwords.google.com/",
            "https://1password.com/pricing",
            "https://not1password.com/",
            "https://example.com/.1password.com/",
            "https://my.1password.com.example.com/",
            "https://myaccount.google.com/security",
            "http://my.1password.com/",
            "",
        ] {
            assert!(!from_passwords(other.as_bytes()), "{other}");
        }
    }
    #[test]
    fn transparent_pictures_lie_on_white() {
        // Clear, half red (premultiplied), solid blue, above a row of black.
        let top = [[0, 0, 0, 0], [0, 0, 128, 128], [255, 0, 0, 255]];
        let p = Pixels { w: 3, h: 2, bgra: top.into_iter().chain([[0, 0, 0, 255]; 3]).flatten().collect() };
        let back = dib(&as_dib(&p)).unwrap();
        let want = [[255, 255, 255, 255], [127, 127, 255, 255], [255, 0, 0, 255]];
        assert_eq!((back.w, back.h), (3, 2));
        assert_eq!(back.bgra, want.into_iter().chain([[0, 0, 0, 255]; 3]).flatten().collect::<Vec<u8>>());
    }
    #[test]
    fn many_files_are_kept_whole_or_not_at_all() {
        let kept = |n: u32| {
            let paths: Vec<String> = (0..n).map(|i| format!(r"C:\Trip\{i}.jpg")).collect();
            // DROPFILES, as in `write`.
            let mut b = vec![0u8; 20];
            b[0] = 20;
            b[16] = 1;
            b.extend(paths.iter().flat_map(|p| p.encode_utf16().chain([0])).chain([0]).flat_map(u16::to_le_bytes));
            unsafe {
                let g = GlobalAlloc(GMEM_FIXED, b.len()).unwrap();
                std::ptr::copy_nonoverlapping(b.as_ptr(), g.0 as *mut u8, b.len());
                let v = dropped(HDROP(g.0));
                let _ = GlobalFree(Some(g));
                (v == paths, v.len())
            }
        };
        assert_eq!(kept(800), (true, 800));
        assert_eq!(kept(MOST_FILES), (true, 2000));
        assert_eq!(kept(MOST_FILES + 1), (false, 0));
    }
}
