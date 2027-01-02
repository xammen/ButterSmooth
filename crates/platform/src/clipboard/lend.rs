// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A text that goes into another program in one block: it is in the clipboard only until that program has taken it, and then what was
//! there before is back.
//!
//! The text is only promised. So Windows asks us for it at the moment somebody wants it, and says who that is: the program it is meant for
//! gets it, and anybody else who has a window gets nothing. That way it is certain when it was taken. That it never will be is only certain
//! once that program has gone through all keys that wait for it: until then the paste may still come, and what was there before must not be
//! what it finds.
//!
//! What somebody has copied is never lost. If not all of it could be put back as it was, nothing is touched at all.
use super::*;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::SeqCst};

/// Until it is promised. Another program may have to make what it has copied first, and a picture takes its time.
const READY: Duration = Duration::from_millis(500);
/// Between the promise and the keys there is one more look at the field, and that may hang. The clipboard is not kept for it.
const HOLDS: Duration = Duration::from_millis(1000);
/// So long the other program has to ask for it, if it does nothing else.
const ASKS: Duration = Duration::from_millis(1000);
/// And so long whoever dictates waits for one that is busy, or does not show what it does.
const PATIENT: Duration = Duration::from_millis(4000);
/// The keys may still wait in a program that hangs. If it wakes up within this time it finds the text, and not what was there before.
const STALLED: Duration = Duration::from_secs(30);
/// How often it is tried to put everything back if Windows takes only a part of it.
const TRIES: u32 = 20;
/// An editor may look at the same thing several times over while it pastes. That is over by then.
const SETTLES: Duration = Duration::from_millis(400);
/// Nobody knows who has taken it, or it may still be on its way to a program that is too busy.
const LATE: Duration = Duration::from_millis(2000);
/// More than this is not carried around for a sentence.
const MOST: usize = 128 << 20;

// What it has come to. Whoever wants to go on from one to the next has to be the one who does it.
const READS: u8 = 0;
/// All of what was there is in our hands, and goes from the clipboard now.
const TAKES: u8 = 1;
const PROMISED: u8 = 2;
/// The keys are pressed, and from now on it may be asked for.
const PRESSED: u8 = 3;
const TAKEN: u8 = 4;
/// Nobody gets it any more.
const BACK: u8 = 5;
/// It was not touched, or is being put back already.
const FAILED: u8 = 6;
/// It is asked for this moment, and not there yet.
const GIVING: u8 = 7;
/// Nobody waits for it any more, and the keys may still be on their way: it is there if they arrive.
const WAITS: u8 = 8;

/// Whom it is for.
#[derive(Clone)]
pub struct Whom {
    pub pids: Vec<u32>,
    /// The window that gets the keys.
    pub window: isize,
    /// Whether that window has done what it says it has. Those of browsers answer while the page in them hangs.
    pub tells: bool,
}
/// Finds out whether a window has gone through all that waits for it. Windows tells nobody, but a thread that answers at once, several
/// times in a row, has nothing else to do. One that answers while it waits for something else looks the same.
struct Idle {
    whom: Whom,
    row: u32,
    next: Instant,
}
impl Idle {
    fn new(whom: &Whom) -> Idle {
        Idle { whom: whom.clone(), row: 0, next: Instant::now() }
    }
    /// Ask once more, if it is time to. Whether it is certain by now.
    fn is(&mut self) -> bool {
        let h = crate::util::hwnd(self.whom.window);
        if !unsafe { IsWindow(Some(h)) }.as_bool() {
            return true;
        }
        if !self.whom.tells || Instant::now() < self.next {
            return false;
        }
        self.row = if answers(h, 50) { self.row + 1 } else { 0 };
        self.next = Instant::now() + Duration::from_millis(30);
        self.row >= 5
    }
}
fn answers(h: HWND, ms: u32) -> bool {
    unsafe { SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, ms, None) }.0 != 0
}
/// What came of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Taken {
    Whole,
    /// And it never will be.
    Nothing,
    /// Not yet, and nobody can say whether it will be.
    Open,
    CalledBack,
}

struct Common {
    state: AtomicU8,
    was_pressed: AtomicBool,
    /// The program that took it did not say who it is.
    vague: AtomicBool,
    /// The keys have certainly arrived, or were never sent.
    quiet: AtomicBool,
    /// It came for the text when there was none any more.
    came: AtomicBool,
    text: String,
    whom: Whom,
}
impl Common {
    fn goes(&self, from: u8, to: u8) -> bool {
        self.state.compare_exchange(from, to, SeqCst, SeqCst).is_ok()
    }
    fn is(&self, s: u8) -> bool {
        self.state.load(SeqCst) == s
    }
    /// The keys may still be waiting somewhere.
    fn is_open(&self) -> bool {
        let sent = match self.state.load(SeqCst) {
            WAITS => true,
            BACK => self.was_pressed.load(SeqCst),
            // By somebody who doesn't say who it is, and that may have been another one.
            TAKEN => self.vague.load(SeqCst),
            _ => false,
        };
        sent && !self.quiet.load(SeqCst) && !self.came.load(SeqCst)
    }
}
/// The one that is out.
static NOW: Mutex<Option<Arc<Common>>> = Mutex::new(None);
fn now() -> std::sync::MutexGuard<'static, Option<Arc<Common>>> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}
/// Whether an earlier text may still be on its way, and if so, whether it is on its way to one of these programs.
pub fn open_for(pids: &[u32]) -> Option<bool> {
    now().as_ref().filter(|c| c.is_open()).map(|c| c.whom.pids.iter().any(|p| pids.contains(p)))
}
/// How many are not back yet. Whoever is next, or the end of the program, asks them to hurry.
static OUT: AtomicUsize = AtomicUsize::new(0);
static HURRY: AtomicBool = AtomicBool::new(false);
static ONE: Mutex<()> = Mutex::new(());

/// Dropping it takes it back, unless it was taken.
pub struct Lent(Arc<Common>);
impl Lent {
    /// Promise this text to these programs. `None`: the clipboard is as it was, and stays so.
    pub fn new(text: &str, whom: Whom) -> Option<Lent> {
        // Keys that still wait somewhere would paste this one as well.
        if aside() || open_for(&[]).is_some() {
            return None;
        }
        super::left_alone();
        let c =
            Arc::new(Common { state: AtomicU8::new(READS), was_pressed: Default::default(), vague: Default::default(), quiet: Default::default(), came: Default::default(), text: text.into(), whom });
        HURRY.store(OUT.fetch_add(1, SeqCst) > 0, SeqCst);
        let mine = c.clone();
        crate::util::urgent_thread("lend", move || {
            struct Out;
            impl Drop for Out {
                fn drop(&mut self) {
                    OUT.fetch_sub(1, SeqCst);
                }
            }
            let _out = Out;
            let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            // That was for the one before. Whoever ends the program says it again.
            HURRY.store(false, SeqCst);
            if !lend(&mine) {
                mine.state.store(FAILED, SeqCst);
            }
        });
        let end = Instant::now() + READY;
        loop {
            match c.state.load(SeqCst) {
                PROMISED => return Some(Lent(c)),
                FAILED => return None,
                READS if Instant::now() > end && c.goes(READS, BACK) => return None,
                // Windows tells the program that has copied it that it goes, and waits for that. As soon as it is done it is put back.
                TAKES if Instant::now() > end + READY && c.goes(TAKES, BACK) => return None,
                _ => std::thread::sleep(Duration::from_millis(1)),
            }
        }
    }
    /// `press` makes the other program paste. Whether it has taken the text. If it may still do so, it is there for a while.
    pub fn give(self, press: impl FnOnce() -> bool, stop: &AtomicBool) -> Taken {
        if !self.0.goes(PROMISED, PRESSED) {
            return Taken::Nothing;
        }
        self.0.was_pressed.store(true, SeqCst);
        if !press() {
            self.0.quiet.store(true, SeqCst);
            return Taken::Nothing;
        }
        let (since, mut idle) = (Instant::now(), Idle::new(&self.0.whom));
        loop {
            match self.0.state.load(SeqCst) {
                TAKEN => return Taken::Whole,
                WAITS => return Taken::Open,
                _ => {}
            }
            if stop.load(SeqCst) && self.0.goes(PRESSED, BACK) {
                return Taken::CalledBack;
            }
            if since.elapsed() > ASKS && idle.is() && self.0.goes(PRESSED, BACK) {
                self.0.quiet.store(true, SeqCst);
                return Taken::Nothing;
            }
            if since.elapsed() > PATIENT && self.0.goes(PRESSED, WAITS) {
                return Taken::Open;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
impl Drop for Lent {
    fn drop(&mut self) {
        let _ = self.0.goes(PROMISED, BACK) || self.0.goes(PRESSED, BACK);
    }
}
/// The program is about to end: whoever has the clipboard gives it back as soon as possible, and nobody waits for it here.
pub fn hurry() {
    if OUT.load(SeqCst) > 0 {
        HURRY.store(true, SeqCst);
    }
}
/// The program ends: what somebody has copied has to be back first.
pub fn all_back(time: Duration) {
    let end = Instant::now() + time;
    while OUT.load(SeqCst) > 0 && Instant::now() < end {
        hurry();
        std::thread::sleep(Duration::from_millis(5));
    }
}

thread_local! {
    static MINE: std::cell::RefCell<Option<Arc<Common>>> = const { std::cell::RefCell::new(None) };
}
extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_RENDERFORMAT if w.0 as u32 == CF_UNICODETEXT.0 as u32 => {
            MINE.with_borrow(|c| c.as_ref().map(|c| asked(c)));
            LRESULT(0)
        }
        // This window goes, and what is only promised goes with it.
        WM_RENDERFORMAT | WM_RENDERALLFORMATS => LRESULT(0),
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}
/// Somebody has the clipboard open and wants the text. Whoever gets none may ask again, and so may everybody else.
fn asked(c: &Common) {
    windows_core::link!("user32.dll" "system" fn GetOpenClipboardWindow() -> HWND);
    let who = crate::wins::pid(unsafe { GetOpenClipboardWindow() });
    if who != 0 && !c.whom.pids.contains(&who) {
        return;
    }
    let data: Vec<u8> = c.text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    // It is only taken when it is there. Until then nobody may decide that it won't be.
    for from in [PRESSED, WAITS] {
        if c.goes(from, GIVING) {
            let there = put(CF_UNICODETEXT.0 as u32, &data);
            c.vague.fetch_or(there && who == 0, SeqCst);
            c.state.store(if there { TAKEN } else { from }, SeqCst);
            return;
        }
    }
    if c.is(TAKEN) {
        put(CF_UNICODETEXT.0 as u32, &data);
    } else if who != 0 {
        c.came.store(true, SeqCst);
    }
}
fn window() -> Option<HWND> {
    const NAME: PCWSTR = w!("ButterSmoothLends");
    static CLASS: OnceLock<u16> = OnceLock::new();
    unsafe {
        CLASS.get_or_init(|| RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: NAME, ..Default::default() }));
        CreateWindowExW(Default::default(), NAME, None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).ok()
    }
}
/// All of it, from what is there now until that is back. Whether anything of it was done.
fn lend(c: &Arc<Common>) -> bool {
    let Some(h) = window() else { return false };
    struct Gone(HWND);
    impl Drop for Gone {
        fn drop(&mut self) {
            MINE.set(None);
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
    let _gone = Gone(h);
    MINE.set(Some(c.clone()));
    let was = {
        let Some(_open) = Open::within(crate::util::id(h), 40) else { return false };
        let Some(was) = all_there() else { return false };
        // Whoever waited for this may have gone on without it.
        if !c.goes(READS, TAKES) {
            return true;
        }
        if unsafe { EmptyClipboard() }.is_err() {
            return false;
        }
        // Without the marks others would keep it, so better not at all.
        let marked = mark();
        unsafe { SetLastError(ERROR_SUCCESS) };
        if !marked || unsafe { SetClipboardData(CF_UNICODETEXT.0 as u32, None).is_err() && GetLastError() != ERROR_SUCCESS } {
            c.state.store(FAILED, SeqCst);
        }
        was
    };
    if !c.is(FAILED) {
        *now() = Some(c.clone());
        // If nobody waits for it any more, it goes back at once.
        c.goes(TAKES, PROMISED);
        until_over(c);
        *now() = None;
    }
    put_back(h, &was);
    true
}
/// Answer whoever asks, for so many milliseconds or until something comes.
fn answer(ms: u32) {
    let mut m = MSG::default();
    unsafe {
        MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
}
/// From the promise until the clipboard can go back.
fn until_over(c: &Common) {
    let (mut since, mut idle) = ((c.state.load(SeqCst), false, Instant::now()), Idle::new(&c.whom));
    loop {
        answer(if c.is_open() { 20 } else { 3 });
        let (s, came, hurry) = (c.state.load(SeqCst), c.came.load(SeqCst), HURRY.load(SeqCst));
        if (since.0, since.1) != (s, came) {
            since = (s, came, Instant::now());
        }
        let passed = since.2.elapsed();
        match s {
            PROMISED if hurry || passed > HOLDS => _ = c.goes(PROMISED, BACK),
            PRESSED if hurry => _ = c.goes(PRESSED, WAITS),
            PROMISED | PRESSED | GIVING => {}
            _ if c.is_open() && !hurry && passed < STALLED => {
                if idle.is() {
                    c.quiet.store(true, SeqCst);
                    // It has done all it was told to and did not want it: it is not to come out of nowhere later.
                    c.goes(WAITS, BACK);
                }
            }
            _ => {
                let waits = match s {
                    TAKEN if hurry => SETTLES / 3,
                    TAKEN if !c.vague.load(SeqCst) => SETTLES,
                    // Never asked for, and nobody is about to.
                    BACK if !c.was_pressed.load(SeqCst) => Duration::ZERO,
                    _ if hurry || came => SETTLES,
                    _ => LATE,
                };
                if passed >= waits {
                    c.goes(WAITS, BACK);
                    return;
                }
            }
        }
    }
}
/// Another program may have it open just now. As long as nobody has copied anything new, what was there is owed to somebody.
fn put_back(h: HWND, was: &[Piece]) {
    let ours = || unsafe { GetClipboardOwner() }.unwrap_or_default() == h;
    let (since, mut pause, mut tries, mut said) = (Instant::now(), 5, 0, false);
    // Somebody has copied something since: that is what they want to have there.
    while ours() {
        if let Some(_open) = Open::within(crate::util::id(h), 1) {
            if !ours() {
                return;
            }
            let done = put_all(was, &mut Windows);
            if done != Err(Lost::Nothing) && !was.is_empty() {
                mark_missing();
                put(unsafe { RegisterClipboardFormatW(LISTED) }, &[1]);
            }
            tries += (done == Err(Lost::Some)) as u32;
            if done.is_ok() {
                return;
            }
            if tries == TRIES {
                return smooth_core::report::slip("a part of the clipboard could not be put back", None);
            }
        }
        if !said && since.elapsed() > Duration::from_secs(10) {
            said = true;
            smooth_core::report::slip("the clipboard could not be put back yet", None);
        }
        let end = Instant::now() + Duration::from_millis(pause);
        while let Some(left) = end.checked_duration_since(Instant::now()).filter(|l| !l.is_zero()) {
            answer(left.as_millis() as u32 + 1);
        }
        pause = (pause * 2).min(250);
    }
}

/// One thing in one format.
enum Piece {
    Bytes(u32, Vec<u8>),
    /// The drawing of a program, which is no block of memory.
    Drawing(Vec<u8>),
}
/// All that is in the open clipboard, in its order. `None`: some of it would not be what it was if we put it back.
fn all_there() -> Option<Vec<Piece>> {
    // It would have to make what it has promised, and be told that it goes. Windows waits for both.
    let owner = unsafe { GetClipboardOwner() }.unwrap_or_default();
    if !owner.is_invalid() && unsafe { IsWindow(Some(owner)) }.as_bool() && !answers(owner, 200) {
        return None;
    }
    if unsafe { CountClipboardFormats() } == 0 {
        return Some(vec![]);
    }
    let (mut f, mut all, mut size) = (0, vec![], 0);
    let picture = has(CF_DIB.0 as u32) || has(CF_DIBV5.0 as u32);
    let files = has(CF_HDROP.0 as u32);
    loop {
        unsafe { SetLastError(ERROR_SUCCESS) };
        f = unsafe { EnumClipboardFormats(f) };
        if f == 0 {
            // At the end, and not because it does not work.
            return (unsafe { GetLastError() } == ERROR_SUCCESS).then_some(all);
        }
        match CLIPBOARD_FORMAT(f as u16) {
            // Windows makes these out of the others.
            CF_BITMAP | CF_PALETTE if picture => continue,
            CF_METAFILEPICT if has(CF_ENHMETAFILE.0 as u32) => continue,
            CF_ENHMETAFILE => {
                let bits = drawing()?;
                size += bits.len();
                all.push(Piece::Drawing(bits));
                continue;
            }
            // Handles of others, and things only their program can draw.
            CF_BITMAP | CF_PALETTE | CF_METAFILEPICT | CF_OWNERDISPLAY | CF_DSPBITMAP | CF_DSPENHMETAFILE | CF_DSPMETAFILEPICT => return None,
            _ if (0x200..0x400).contains(&f) => return None,
            _ => {}
        }
        match kind(&name(f), files) {
            Kind::Leave => continue,
            Kind::Lives => return None,
            Kind::Is => {}
        }
        let b = bytes(f)?;
        size += b.len();
        if size > MOST {
            return None;
        }
        all.push(Piece::Bytes(f, b));
    }
}
#[derive(Debug, PartialEq)]
enum Kind {
    Is,
    /// Only a sign that leads to a program, and nothing without it. Windows does without, as it does when that program has ended.
    Leave,
    /// It is more than what is in the clipboard, and its program ends it when the clipboard is another one's.
    Lives,
}
fn kind(name: &str, files: bool) -> Kind {
    match name {
        "DataObject" | "Ole Private Data" => Kind::Leave,
        // The names are there as well, and that is what is pasted.
        "FileContents" if files => Kind::Leave,
        // Files that are none yet: an attachment, or something in an archive.
        "FileContents" => Kind::Lives,
        // Cells of Excel. If they were cut they would stay where they are, and a formula would not follow to its new place.
        "Biff12" | "Biff8" => Kind::Lives,
        _ => Kind::Is,
    }
}
fn name(f: u32) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetClipboardFormatNameW(f, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn drawing() -> Option<Vec<u8>> {
    unsafe {
        let e = HENHMETAFILE(GetClipboardData(CF_ENHMETAFILE.0 as u32).ok()?.0);
        let mut b = vec![0; GetEnhMetaFileBits(e, None) as usize];
        (!b.is_empty() && GetEnhMetaFileBits(e, Some(&mut b)) as usize == b.len()).then_some(b)
    }
}
/// A piece on its way back. What Windows does not take is freed.
enum Made {
    Block(HGLOBAL),
    Drawing(HENHMETAFILE),
}
impl Made {
    fn of(p: &Piece) -> Option<(u32, Made)> {
        match p {
            Piece::Bytes(f, b) => Some((*f, Made::Block(block(b)?))),
            Piece::Drawing(b) => {
                let e = unsafe { SetEnhMetaFileBits(b) };
                (!e.is_invalid()).then_some((CF_ENHMETAFILE.0 as u32, Made::Drawing(e)))
            }
        }
    }
    fn handle(&self) -> HANDLE {
        match self {
            Made::Block(g) => HANDLE(g.0),
            Made::Drawing(e) => HANDLE(e.0),
        }
    }
}
impl Drop for Made {
    fn drop(&mut self) {
        unsafe {
            match self {
                Made::Block(g) => _ = GlobalFree(Some(*g)),
                Made::Drawing(e) => _ = DeleteEnhMetaFile(Some(*e)),
            }
        }
    }
}
/// The open clipboard, so that a test can be one that refuses.
trait Board {
    fn empty(&mut self) -> bool;
    fn set(&mut self, format: u32, h: HANDLE) -> bool;
}
struct Windows;
impl Board for Windows {
    fn empty(&mut self) -> bool {
        unsafe { EmptyClipboard() }.is_ok()
    }
    fn set(&mut self, format: u32, h: HANDLE) -> bool {
        unsafe { SetClipboardData(format, Some(h)) }.is_ok()
    }
}
/// What it costs that it did not work.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lost {
    /// Everything is as it was before.
    Nothing,
    /// Only a part of it is there.
    Some,
}
/// Into the open clipboard. Whoever keeps a history has it already, from when it was copied: nothing of it is new. Everything is made
/// before anything goes, and the pieces stay with whoever calls, to try it again.
fn put_all(all: &[Piece], board: &mut impl Board) -> std::result::Result<(), Lost> {
    let made: Vec<_> = all.iter().map(Made::of).collect::<Option<_>>().ok_or(Lost::Nothing)?;
    if !board.empty() {
        return Err(Lost::Nothing);
    }
    let mut whole = true;
    for (f, m) in made {
        if board.set(f, m.handle()) {
            // It belongs to Windows now.
            std::mem::forget(m);
        } else {
            whole = false;
        }
    }
    if whole {
        Ok(())
    } else {
        Err(Lost::Some)
    }
}
fn mark_missing() {
    for name in MARKS {
        let f = unsafe { RegisterClipboardFormatW(name) };
        if !has(f) {
            put(f, &0u32.to_le_bytes());
        }
    }
}

/// What is there, for a test that must not lose it: how it looks, and never what it is.
#[cfg(test)]
pub fn seen() -> Option<Vec<(u32, u64)>> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let _open = Open::within(0, 200)?;
    let of = |b: &[u8]| {
        let mut h = DefaultHasher::new();
        b.hash(&mut h);
        h.finish()
    };
    let ours: Vec<u32> = MARKS.into_iter().chain([LISTED]).map(|n| unsafe { RegisterClipboardFormatW(n) }).collect();
    let all = all_there()?.into_iter().map(|p| match p {
        Piece::Bytes(f, b) => (f, of(&b)),
        Piece::Drawing(b) => (CF_ENHMETAFILE.0 as u32, of(&b)),
    });
    let mut all: Vec<_> = all.filter(|p| !ours.contains(&p.0)).collect();
    all.sort();
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_lives_in_its_program_is_left_alone() {
        assert_eq!(["HTML Format", "Rich Text Format", "PNG", "Preferred DropEffect", ""].map(|n| kind(n, false)), [Kind::Is, Kind::Is, Kind::Is, Kind::Is, Kind::Is]);
        assert_eq!((kind("FileContents", true), kind("FileContents", false)), (Kind::Leave, Kind::Lives));
        assert_eq!((kind("Biff12", false), kind("DataObject", false)), (Kind::Lives, Kind::Leave));
    }
    #[test]
    fn a_test_never_lends_the_clipboard_of_somebody() {
        assert!(Lent::new("never", Whom { pids: vec![0], window: 0, tells: false }).is_none());
    }
    #[derive(Default)]
    struct Refuses {
        emptied: u32,
        /// It does not even let itself be emptied.
        shut: bool,
        /// So many are not taken.
        not: usize,
        has: Vec<u32>,
    }
    impl Board for Refuses {
        fn empty(&mut self) -> bool {
            self.emptied += !self.shut as u32;
            self.has.clear();
            !self.shut
        }
        fn set(&mut self, format: u32, h: HANDLE) -> bool {
            if self.not > 0 {
                self.not -= 1;
                return false;
            }
            // Windows would have it now, and frees it some day.
            let _ = unsafe { GlobalFree(Some(HGLOBAL(h.0))) };
            self.has.push(format);
            true
        }
    }
    #[test]
    fn nothing_goes_before_all_of_it_can_come_back() {
        let some = || Piece::Bytes(13, vec![1; 8]);
        let mut b = Refuses::default();
        // That is no drawing.
        assert_eq!(put_all(&[some(), Piece::Drawing(vec![1, 2, 3])], &mut b), Err(Lost::Nothing));
        assert_eq!(b.emptied, 0);
        let mut b = Refuses { shut: true, ..Default::default() };
        assert_eq!(put_all(&[some()], &mut b), Err(Lost::Nothing));
        assert!(b.has.is_empty());
        // One is not taken: the others are there, and with the same pieces it works the next time.
        let (all, mut b) = ([some(), Piece::Bytes(8, vec![2; 8])], Refuses { not: 1, ..Default::default() });
        assert_eq!((put_all(&all, &mut b), &*b.has), (Err(Lost::Some), &[8][..]));
        assert_eq!((put_all(&all, &mut b), &*b.has), (Ok(()), &[13, 8][..]));
    }
    #[test]
    fn what_windows_does_not_take_back_is_freed() {
        use windows::Win32::System::ProcessStatus::*;
        let held = || {
            let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
            unsafe { GetProcessMemoryInfo(windows::Win32::System::Threading::GetCurrentProcess(), &mut c as *mut _ as _, size_of_val(&c) as u32) }.unwrap();
            c.PrivateUsage >> 20
        };
        let (all, before) = ([Piece::Bytes(13, vec![1u8; 4 << 20])], held());
        for shut in [false, true] {
            (0..24).for_each(|_| assert!(put_all(&all, &mut Refuses { shut, not: 1, ..Default::default() }).is_err()));
        }
        // It would be 192. Other tests run beside this one and hold some as well.
        let more = held().saturating_sub(before);
        assert!(more < 90, "{more} MB are still held");
    }
}
